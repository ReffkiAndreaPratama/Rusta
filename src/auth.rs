//! Authentication (Laravel `Auth`). Session guard + password verification + roles.

use crate::http::Request;

pub const SESSION_KEY: &str = "auth_user_id";
pub const REMEMBER_COOKIE: &str = "rusta_remember";
pub const ROLES_KEY: &str = "auth.roles";
pub const PERMISSIONS_KEY: &str = "auth.permissions";

/// A model that can authenticate.
pub trait Authenticatable {
    /// Unique id stored in session.
    fn auth_id(&self) -> String;
    /// Hashed password, if password-based.
    fn password_hash(&self) -> Option<String> {
        None
    }
    /// Role names (for authorization).
    fn roles(&self) -> Vec<String> {
        vec![]
    }
    /// Permission names (for authorization).
    fn permissions(&self) -> Vec<String> {
        vec![]
    }
    /// Email, if any.
    fn email(&self) -> Option<String> {
        None
    }
}

pub struct Auth;

impl Auth {
    /// Current authenticated user id.
    pub fn id(req: &Request) -> Option<String> {
        req.user_id().map(|s| s.to_string()).or_else(|| {
            let sid = req.attribute("session.id").unwrap_or("");
            req.app()
                .and_then(|app| app.sessions.get_value(sid, SESSION_KEY))
        })
    }

    pub fn check(req: &Request) -> bool {
        Self::id(req).is_some()
    }

    pub fn guest(req: &Request) -> bool {
        !Self::check(req)
    }

    /// Log a user in by id (writes to session).
    pub fn login(req: &Request, user_id: &str) {
        let sid = req.attribute("session.id").unwrap_or("").to_string();
        if let Some(app) = req.app() {
            app.sessions.put(&sid, SESSION_KEY, user_id.to_string());
        }
    }

    /// Log a user in + store roles/permissions.
    pub fn login_user<T: Authenticatable>(req: &Request, user: &T) {
        let sid = req.attribute("session.id").unwrap_or("").to_string();
        if let Some(app) = req.app() {
            app.sessions.put(&sid, SESSION_KEY, user.auth_id());
            app.sessions
                .put(&sid, ROLES_KEY, serde_json::json!(user.roles()));
            app.sessions
                .put(&sid, PERMISSIONS_KEY, serde_json::json!(user.permissions()));
            if let Some(email) = user.email() {
                app.sessions.put(&sid, "auth.email", email);
            }
        }
    }

    /// Login with explicit roles.
    pub fn login_with_roles(req: &Request, user_id: &str, roles: Vec<String>) {
        let sid = req.attribute("session.id").unwrap_or("").to_string();
        if let Some(app) = req.app() {
            app.sessions.put(&sid, SESSION_KEY, user_id.to_string());
            app.sessions.put(&sid, ROLES_KEY, serde_json::json!(roles));
        }
    }

    /// Log in + set remember-me token (caller stores `remember_token` on user + sets cookie).
    pub fn login_remember(req: &Request, user_id: &str, remember_token: &str) {
        Self::login(req, user_id);
        let sid = req.attribute("session.id").unwrap_or("").to_string();
        if let Some(app) = req.app() {
            app.sessions
                .put(&sid, REMEMBER_COOKIE, remember_token.to_string());
        }
    }

    /// A `Cookie` for remember-me to attach to a response.
    pub fn remember_cookie(user_id: &str, remember_token: &str) -> crate::http::Cookie {
        let mut c =
            crate::http::Cookie::new(REMEMBER_COOKIE, format!("{user_id}|{remember_token}"));
        c.max_age = Some(60 * 60 * 24 * 30);
        c.http_only = true;
        c
    }

    /// Recall user id from remember-me cookie (`user_id|token`). Caller verifies token.
    pub fn recall(req: &Request) -> Option<(String, String)> {
        req.cookie(REMEMBER_COOKIE).and_then(|v| {
            let mut it = v.splitn(2, '|');
            let uid = it.next()?.to_string();
            let tok = it.next()?.to_string();
            Some((uid, tok))
        })
    }

    /// Log out.
    pub fn logout(req: &Request) {
        let sid = req.attribute("session.id").unwrap_or("").to_string();
        if let Some(app) = req.app() {
            app.sessions.forget(&sid, SESSION_KEY);
            app.sessions.forget(&sid, ROLES_KEY);
            app.sessions.forget(&sid, PERMISSIONS_KEY);
            app.sessions.forget(&sid, REMEMBER_COOKIE);
        }
    }

    /// Generate a remember-me token (store hash on user).
    pub fn generate_remember_token() -> String {
        crate::hashing::random_token(40)
    }

    // ---- authorization ----

    pub fn roles(req: &Request) -> Vec<String> {
        crate::authorization::context_from(req).roles
    }

    pub fn has_role(req: &Request, role: &str) -> bool {
        crate::authorization::context_from(req).has_role(role)
    }

    pub fn has_any_role(req: &Request, roles: &[&str]) -> bool {
        crate::authorization::context_from(req).has_any_role(roles)
    }

    pub fn has_all_roles(req: &Request, roles: &[&str]) -> bool {
        crate::authorization::context_from(req).has_all_roles(roles)
    }

    pub fn has_permission(req: &Request, permission: &str) -> bool {
        crate::authorization::context_from(req).has_permission(permission)
    }

    /// `can(ability, args)`.
    pub fn can(req: &Request, ability: &str, args: &serde_json::Value) -> bool {
        crate::authorization::can(req, ability, args)
    }

    /// `cannot(...)`.
    pub fn cannot(req: &Request, ability: &str, args: &serde_json::Value) -> bool {
        !Self::can(req, ability, args)
    }

    /// `authorize(...)` -> 403.
    pub fn authorize(
        req: &Request,
        ability: &str,
        args: &serde_json::Value,
    ) -> Result<(), crate::authorization::Forbidden> {
        crate::authorization::authorize(req, ability, args)
    }

    /// `isAdmin` shorthand.
    pub fn is_admin(req: &Request) -> bool {
        Self::has_role(req, "admin") || Self::has_role(req, "super-admin")
    }

    // ---- verify / attempt ----

    pub fn verify_password(password: &str, hashed: &str) -> bool {
        crate::hashing::verify_password(password, hashed)
    }

    pub fn attempt<T, F>(req: &Request, password: &str, find_user: F) -> Option<T>
    where
        T: Authenticatable,
        F: FnOnce() -> Option<T>,
    {
        let user = find_user()?;
        let hash = user.password_hash()?;
        if crate::hashing::verify_password(password, &hash) {
            Self::login_user(req, &user);
            Some(user)
        } else {
            None
        }
    }

    pub fn hash_password(password: &str) -> String {
        crate::hashing::hash_password(password)
    }
}

/// Generate a personal access token (`token` guard).
pub fn generate_token() -> String {
    crate::hashing::random_token(40)
}

/// Check a bearer token against a stored hash.
pub fn verify_token(token: &str, stored_hash: &str) -> bool {
    crate::hashing::sha256_hex(token) == stored_hash
}

/// Hash a token for storage.
pub fn hash_token(token: &str) -> String {
    crate::hashing::sha256_hex(token)
}
