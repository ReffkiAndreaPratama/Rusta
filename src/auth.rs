//! Authentication (Laravel `Auth`). Session guard + password verification.

use crate::http::Request;

pub const SESSION_KEY: &str = "auth_user_id";
pub const REMEMBER_COOKIE: &str = "rusta_remember";

/// A model that can authenticate.
pub trait Authenticatable {
    /// Unique id stored in session.
    fn auth_id(&self) -> String;
    /// Hashed password, if password-based.
    fn password_hash(&self) -> Option<String> {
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

    /// Log a user in.
    pub fn login_user<T: Authenticatable>(req: &Request, user: &T) {
        Self::login(req, &user.auth_id());
    }

    /// Log out.
    pub fn logout(req: &Request) {
        let sid = req.attribute("session.id").unwrap_or("").to_string();
        if let Some(app) = req.app() {
            app.sessions.forget(&sid, SESSION_KEY);
        }
    }

    /// Verify a password attempt against a stored hash.
    pub fn verify_password(password: &str, hashed: &str) -> bool {
        crate::hashing::verify_password(password, hashed)
    }

    /// `attempt`: find user, verify password, login on success.
    pub fn attempt<T, F>(req: &Request, password: &str, find_user: F) -> Option<T>
    where
        T: Authenticatable,
        F: FnOnce() -> Option<T>,
    {
        let user = find_user()?;
        let hash = user.password_hash()?;
        if crate::hashing::verify_password(password, &hash) {
            Self::login(req, &user.auth_id());
            Some(user)
        } else {
            None
        }
    }

    /// Hash a password for storage.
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
