//! CSRF protection (Laravel `VerifyCsrfToken`, `@csrf`, `csrf_token()`).

use crate::http::Request;

pub const SESSION_KEY: &str = "_token";

/// Generate a random CSRF token.
pub fn generate_token() -> String {
    crate::hashing::random_token(40)
}

/// The CSRF token for the current session (creating it if needed).
pub fn token(req: &Request) -> String {
    let sid = req.attribute("session.id").unwrap_or("").to_string();
    if let Some(app) = req.app() {
        if let Some(existing) = app.sessions.get_value(&sid, SESSION_KEY) {
            return existing;
        }
        let tok = generate_token();
        app.sessions.put(&sid, SESSION_KEY, tok.clone());
        return tok;
    }
    String::new()
}

/// Verify the request's CSRF token against the session token.
pub fn verify(req: &Request) -> bool {
    let sid = req.attribute("session.id").unwrap_or("");
    let expected = match req.app() {
        Some(app) => app.sessions.get_value(sid, SESSION_KEY),
        None => None,
    };
    let expected = match expected {
        Some(t) => t,
        None => return false,
    };

    // token from input, header, or query
    let provided = req
        .input("_token")
        .or_else(|| req.input("_csrf"))
        .or_else(|| req.header("x-csrf-token").map(|s| s.to_string()))
        .or_else(|| req.header("x-xsrf-token").map(|s| s.to_string()))
        .or_else(|| req.cookie("XSRF-TOKEN").map(|s| crate::http::url_decode(s)));

    match provided {
        Some(p) => constant_time_eq(p.as_bytes(), expected.as_bytes()),
        None => false,
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
