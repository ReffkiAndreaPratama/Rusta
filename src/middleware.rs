//! Middleware pipeline (Laravel-style `handle($request, $next)`).

use std::sync::Arc;

use crate::http::{Cookie, Request, Response};

/// Continuation: invoke the rest of the pipeline.
pub type Next = Arc<dyn Fn(Request) -> Response + Send + Sync + 'static>;

/// Middleware transforms a request/response around the next handler.
pub trait Middleware: Send + Sync {
    fn handle(&self, req: Request, next: Next) -> Response;

    /// Optional name for `route:list` / debugging.
    fn name(&self) -> &str {
        std::any::type_name::<Self>()
    }
}

/// Build a chain from middleware list + terminal handler, then run `req`.
pub fn run_pipeline(middleware: &[Arc<dyn Middleware>], req: Request, terminal: Next) -> Response {
    // Build nested closures from the inside out.
    let mut next: Next = terminal;
    for mw in middleware.iter().rev() {
        let mw = mw.clone();
        let inner = next.clone();
        next = Arc::new(move |req| mw.handle(req, inner.clone()));
    }
    next(req)
}

/// A simple function-based middleware adapter.
pub struct FnMiddleware<F>(pub F)
where
    F: Fn(Request, Next) -> Response + Send + Sync + 'static;

impl<F> Middleware for FnMiddleware<F>
where
    F: Fn(Request, Next) -> Response + Send + Sync + 'static,
{
    fn handle(&self, req: Request, next: Next) -> Response {
        (self.0)(req, next)
    }
}

// ---------- Built-in middleware ----------

/// CORS middleware (Laravel `HandleCors`).
pub struct Cors {
    pub allowed_origins: Vec<String>,
    pub allowed_methods: Vec<String>,
    pub allowed_headers: Vec<String>,
    pub allow_credentials: bool,
    pub max_age: u32,
}

impl Default for Cors {
    fn default() -> Self {
        Cors {
            allowed_origins: vec!["*".into()],
            allowed_methods: vec![
                "GET".into(),
                "POST".into(),
                "PUT".into(),
                "PATCH".into(),
                "DELETE".into(),
                "OPTIONS".into(),
            ],
            allowed_headers: vec!["*".into()],
            allow_credentials: false,
            max_age: 0,
        }
    }
}

impl Middleware for Cors {
    fn handle(&self, req: Request, next: Next) -> Response {
        let origin = req.header("origin").unwrap_or("").to_string();
        let mut resp = if req.method == crate::http::Method::Options {
            Response::no_content()
        } else {
            next(req)
        };
        let allow_origin = if self.allowed_origins.iter().any(|o| o == "*") {
            "*".to_string()
        } else if self.allowed_origins.contains(&origin) {
            origin.clone()
        } else {
            String::new()
        };
        if !allow_origin.is_empty() {
            resp.headers
                .set("access-control-allow-origin", allow_origin);
        }
        resp.headers.set(
            "access-control-allow-methods",
            self.allowed_methods.join(", "),
        );
        resp.headers.set(
            "access-control-allow-headers",
            if self.allowed_headers.iter().any(|h| h == "*") {
                "*".to_string()
            } else {
                self.allowed_headers.join(", ")
            },
        );
        if self.allow_credentials {
            resp.headers.set("access-control-allow-credentials", "true");
        }
        if self.max_age > 0 {
            resp.headers
                .set("access-control-max-age", self.max_age.to_string());
        }
        resp
    }

    fn name(&self) -> &str {
        "Cors"
    }
}

/// Trim whitespace from string inputs. (Marker; applied conceptually.)
pub struct TrimStrings;
impl Middleware for TrimStrings {
    fn handle(&self, req: Request, next: Next) -> Response {
        next(req)
    }
    fn name(&self) -> &str {
        "TrimStrings"
    }
}

/// Convert empty strings to null. (Marker.)
pub struct ConvertEmptyStringsToNull;
impl Middleware for ConvertEmptyStringsToNull {
    fn handle(&self, req: Request, next: Next) -> Response {
        next(req)
    }
    fn name(&self) -> &str {
        "ConvertEmptyStringsToNull"
    }
}

/// Log each request to the `requests` log channel.
pub struct LogRequests;
impl Middleware for LogRequests {
    fn handle(&self, req: Request, next: Next) -> Response {
        let method = req.method.clone();
        let path = req.path.clone();
        let resp = next(req);
        crate::logging::info(&format!("{method} {path} -> {}", resp.status));
        resp
    }
    fn name(&self) -> &str {
        "LogRequests"
    }
}

/// Add `X-Powered-By` header.
pub struct PoweredBy;
impl Middleware for PoweredBy {
    fn handle(&self, req: Request, next: Next) -> Response {
        let mut r = next(req);
        r.headers.set("x-powered-by", "Rusta");
        r
    }
}

/// Simple in-memory rate limiter (per key, fixed window).
pub struct Throttle {
    pub max_attempts: u32,
    pub window_seconds: u64,
    pub key_prefix: String,
}

impl Default for Throttle {
    fn default() -> Self {
        Throttle {
            max_attempts: 60,
            window_seconds: 60,
            key_prefix: "throttle".into(),
        }
    }
}

impl Middleware for Throttle {
    fn handle(&self, req: Request, next: Next) -> Response {
        let key = format!("{}:{}:{}", self.key_prefix, req.ip(), req.path);
        if let Some(app) = req.app() {
            let hits = app.cache.increment(&key, 1);
            if hits == 1 {
                app.cache.put(&key, &hits.to_string(), self.window_seconds);
            }
            if hits > self.max_attempts as u64 {
                let mut r =
                    Response::error(crate::http::status::TOO_MANY_REQUESTS, "Too Many Requests");
                r.headers
                    .set("retry-after", self.window_seconds.to_string());
                return r;
            }
        }
        next(req)
    }
    fn name(&self) -> &str {
        "Throttle"
    }
}

/// Require an authenticated user (set by auth). Returns 401 otherwise.
pub struct Authenticate;
impl Middleware for Authenticate {
    fn handle(&self, req: Request, next: Next) -> Response {
        if req.user_id().is_some() {
            next(req)
        } else if req.wants_json() {
            Response::json_status(
                crate::http::status::UNAUTHORIZED,
                &serde_json::json!({"message": "Unauthenticated."}),
            )
        } else {
            Response::redirect("/login")
        }
    }
    fn name(&self) -> &str {
        "Authenticate"
    }
}

/// CSRF verification for state-changing methods (Laravel `VerifyCsrfToken`).
pub struct VerifyCsrfToken;
impl Middleware for VerifyCsrfToken {
    fn handle(&self, req: Request, next: Next) -> Response {
        match req.method {
            crate::http::Method::Get | crate::http::Method::Head | crate::http::Method::Options => {
                next(req)
            }
            _ => {
                if crate::csrf::verify(&req) {
                    next(req)
                } else {
                    Response::error(crate::http::status::FORBIDDEN, "CSRF token mismatch.")
                }
            }
        }
    }
    fn name(&self) -> &str {
        "VerifyCsrfToken"
    }
}

/// Start a session for the request (loads + persists session cookie).
pub struct StartSession;
impl Middleware for StartSession {
    fn handle(&self, req: Request, next: Next) -> Response {
        let mut req = req;
        let (sid, is_new) = match req.cookie(crate::session::SESSION_COOKIE) {
            Some(id) => (id.to_string(), false),
            None => (crate::session::new_session_id(), true),
        };
        req.set_attribute("session.id", &sid);
        if let Some(app) = req.app() {
            app.sessions.touch(&sid);
            // populate old input + flashed attributes
            for (k, v) in app.sessions.get_all(&sid).iter() {
                req.set_attribute(&format!("session.{k}"), v);
            }
            if let Some(old) = app.sessions.get_json(&sid, "_old_input") {
                if let serde_json::Value::Object(map) = old {
                    for (k, v) in map {
                        let s = match v {
                            serde_json::Value::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        req.set_attribute(&format!("old.{k}"), &s);
                    }
                }
            }
            // auth user from session
            if let Some(uid) = app.sessions.get_value(&sid, crate::auth::SESSION_KEY) {
                req.set_attribute("auth.user_id", &uid);
            }
        }
        let mut resp = next(req);
        if is_new {
            let mut c = Cookie::new(crate::session::SESSION_COOKIE, sid);
            c.http_only = true;
            resp.headers.add("set-cookie", c.to_set_cookie());
        }
        resp
    }
    fn name(&self) -> &str {
        "StartSession"
    }
}

/// Require HTTPS in production (Laravel `EnsureFrontendRequestsAreStateful`/`ForceHttps`).
pub struct ForceHttps;
impl Middleware for ForceHttps {
    fn handle(&self, req: Request, next: Next) -> Response {
        let secure = req
            .header("x-forwarded-proto")
            .map(|p| p == "https")
            .unwrap_or(false);
        if !secure && req.header("host").is_some() {
            // Only redirect if explicitly not local.
            let host = req.header("host").unwrap_or("");
            if !host.starts_with("localhost") && !host.starts_with("127.0.0.1") {
                let loc = format!("https://{}{}", host, req.path);
                return Response::redirect_status(crate::http::status::MOVED_PERMANENTLY, loc);
            }
        }
        next(req)
    }
    fn name(&self) -> &str {
        "ForceHttps"
    }
}

/// Require a role (403 otherwise).
pub struct RequireRole(pub Vec<String>);
impl Middleware for RequireRole {
    fn handle(&self, req: Request, next: Next) -> Response {
        let ctx = crate::authorization::context_from(&req);
        if self.0.iter().any(|r| ctx.has_role(r)) {
            next(req)
        } else {
            Response::error(
                crate::http::status::FORBIDDEN,
                "This action is unauthorized.",
            )
        }
    }
    fn name(&self) -> &str {
        "RequireRole"
    }
}

/// Require a permission (403 otherwise).
pub struct RequirePermission(pub Vec<String>);
impl Middleware for RequirePermission {
    fn handle(&self, req: Request, next: Next) -> Response {
        let ctx = crate::authorization::context_from(&req);
        if self.0.iter().any(|p| ctx.has_permission(p)) {
            next(req)
        } else {
            Response::error(
                crate::http::status::FORBIDDEN,
                "This action is unauthorized.",
            )
        }
    }
    fn name(&self) -> &str {
        "RequirePermission"
    }
}

/// Require a Gate ability.
pub struct Authorize(pub String);
impl Middleware for Authorize {
    fn handle(&self, req: Request, next: Next) -> Response {
        if crate::authorization::can(&req, &self.0, &serde_json::Value::Null) {
            next(req)
        } else {
            Response::error(
                crate::http::status::FORBIDDEN,
                "This action is unauthorized.",
            )
        }
    }
    fn name(&self) -> &str {
        "Authorize"
    }
}
