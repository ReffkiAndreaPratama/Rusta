//! Authorization: roles, permissions, gates, policies (Laravel `Gate`, `Policy`, `can`).

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::http::Request;

/// Context passed to authorization checks.
#[derive(Clone, Default, Debug)]
pub struct AuthContext {
    pub user_id: Option<String>,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
    pub extra: serde_json::Value,
}

impl AuthContext {
    pub fn guest() -> Self {
        AuthContext::default()
    }

    pub fn has_role(&self, role: &str) -> bool {
        self.roles
            .iter()
            .any(|r| r == role || r == "*" || r == "admin")
    }

    pub fn has_any_role(&self, roles: &[&str]) -> bool {
        roles.iter().any(|r| self.has_role(r))
    }

    pub fn has_all_roles(&self, roles: &[&str]) -> bool {
        roles.iter().all(|r| self.has_role(r))
    }

    pub fn has_permission(&self, permission: &str) -> bool {
        self.permissions
            .iter()
            .any(|p| p == permission || p == "*" || p == "*.*" || wildcard_match(p, permission))
            // admin role implies all permissions
            || self.has_role("admin")
            || self.has_role("super-admin")
    }

    pub fn has_any_permission(&self, permissions: &[&str]) -> bool {
        permissions.iter().any(|p| self.has_permission(p))
    }

    pub fn has_all_permissions(&self, permissions: &[&str]) -> bool {
        permissions.iter().all(|p| self.has_permission(p))
    }

    pub fn check(&self, ability: &str) -> bool {
        self.has_permission(ability)
    }
}

/// Simple `*` wildcard matching for permissions like `users.*`.
pub fn wildcard_match(pattern: &str, value: &str) -> bool {
    if pattern == value {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix(".*") {
        return value.starts_with(prefix) || value == prefix.trim_end_matches('.');
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return value.starts_with(prefix);
    }
    false
}

type AbilityCheck = Arc<dyn Fn(&AuthContext, &serde_json::Value) -> bool + Send + Sync + 'static>;

/// Gate: define abilities + check.
#[derive(Default)]
pub struct Gate {
    abilities: RwLock<HashMap<String, AbilityCheck>>,
}

impl Gate {
    pub fn new() -> Self {
        Gate::default()
    }

    /// Define an ability check.
    pub fn define<F>(&self, ability: &str, check: F)
    where
        F: Fn(&AuthContext, &serde_json::Value) -> bool + Send + Sync + 'static,
    {
        self.abilities
            .write()
            .unwrap()
            .insert(ability.to_string(), Arc::new(check));
    }

    /// Define a simple boolean ability.
    pub fn define_simple<F>(&self, ability: &str, check: F)
    where
        F: Fn(&AuthContext) -> bool + Send + Sync + 'static,
    {
        self.define(ability, move |ctx, _| check(ctx));
    }

    /// `allows(ability, args)`.
    pub fn allows(&self, ctx: &AuthContext, ability: &str, args: &serde_json::Value) -> bool {
        // explicit gate check first
        let check = { self.abilities.read().unwrap().get(ability).cloned() };
        if let Some(check) = check {
            return check(ctx, args);
        }
        // fall back to permission name
        ctx.has_permission(ability)
    }

    pub fn denies(&self, ctx: &AuthContext, ability: &str, args: &serde_json::Value) -> bool {
        !self.allows(ctx, ability, args)
    }

    pub fn any(&self, ctx: &AuthContext, abilities: &[&str], args: &serde_json::Value) -> bool {
        abilities.iter().any(|a| self.allows(ctx, a, args))
    }

    pub fn none(&self, ctx: &AuthContext, abilities: &[&str], args: &serde_json::Value) -> bool {
        !self.any(ctx, abilities, args)
    }

    pub fn all(&self, ctx: &AuthContext, abilities: &[&str], args: &serde_json::Value) -> bool {
        abilities.iter().all(|a| self.allows(ctx, a, args))
    }

    /// `authorize`: return `Result<(), Forbidden>`.
    pub fn authorize(
        &self,
        ctx: &AuthContext,
        ability: &str,
        args: &serde_json::Value,
    ) -> Result<(), Forbidden> {
        if self.allows(ctx, ability, args) {
            Ok(())
        } else {
            Err(Forbidden)
        }
    }
}

#[derive(Debug)]
pub struct Forbidden;
impl std::fmt::Display for Forbidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "This action is unauthorized.")
    }
}
impl std::error::Error for Forbidden {}

impl crate::http::IntoResponse for Forbidden {
    fn into_response(self) -> crate::http::Response {
        crate::http::Response::error(
            crate::http::status::FORBIDDEN,
            "This action is unauthorized.",
        )
    }
}

/// A policy for a model type.
pub trait Policy {
    fn view_any(&self, _ctx: &AuthContext) -> bool {
        true
    }
    fn view(&self, _ctx: &AuthContext, _model: &serde_json::Value) -> bool {
        true
    }
    fn create(&self, _ctx: &AuthContext) -> bool {
        false
    }
    fn update(&self, _ctx: &AuthContext, _model: &serde_json::Value) -> bool {
        false
    }
    fn delete(&self, _ctx: &AuthContext, _model: &serde_json::Value) -> bool {
        false
    }
    fn restore(&self, _ctx: &AuthContext, _model: &serde_json::Value) -> bool {
        false
    }
    fn force_delete(&self, _ctx: &AuthContext, _model: &serde_json::Value) -> bool {
        false
    }
}

/// Extract auth context from a request.
pub fn context_from(req: &Request) -> AuthContext {
    let app = req.app();
    let sid = req.attribute("session.id").unwrap_or("").to_string();
    let user_id = crate::auth::Auth::id(req);
    let roles = req
        .attribute("auth.roles")
        .map(|s| {
            s.split(',')
                .filter(|x| !x.is_empty())
                .map(|x| x.to_string())
                .collect()
        })
        .or_else(|| {
            app.as_ref().and_then(|a| {
                a.sessions
                    .get_json(&sid, "auth.roles")
                    .and_then(|v| v.as_array().cloned())
                    .map(|arr| {
                        arr.into_iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
            })
        })
        .unwrap_or_default();
    let permissions = req
        .attribute("auth.permissions")
        .map(|s| {
            s.split(',')
                .filter(|x| !x.is_empty())
                .map(|x| x.to_string())
                .collect()
        })
        .or_else(|| {
            app.as_ref().and_then(|a| {
                a.sessions
                    .get_json(&sid, "auth.permissions")
                    .and_then(|v| v.as_array().cloned())
                    .map(|arr| {
                        arr.into_iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
            })
        })
        .unwrap_or_default();

    AuthContext {
        user_id,
        roles,
        permissions,
        extra: serde_json::Value::Null,
    }
}

/// Check ability for a request using a global gate or permission.
pub fn can(req: &Request, ability: &str, args: &serde_json::Value) -> bool {
    let ctx = context_from(req);
    if let Some(app) = req.app() {
        return app.gate.allows(&ctx, ability, args);
    }
    ctx.has_permission(ability)
}

pub fn authorize(req: &Request, ability: &str, args: &serde_json::Value) -> Result<(), Forbidden> {
    if can(req, ability, args) {
        Ok(())
    } else {
        Err(Forbidden)
    }
}
