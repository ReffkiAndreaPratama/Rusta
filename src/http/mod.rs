//! HTTP types: `Method`, `Request`, `Response`, `Headers`, `Cookie`, `IntoResponse`.

pub mod server;

use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;

/// HTTP method.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Options,
    Head,
    Connect,
    Trace,
    Other(String),
}

impl Method {
    pub fn as_str(&self) -> &str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
            Method::Options => "OPTIONS",
            Method::Head => "HEAD",
            Method::Connect => "CONNECT",
            Method::Trace => "TRACE",
            Method::Other(s) => s.as_str(),
        }
    }

    pub fn parse(s: &str) -> Method {
        match s.to_ascii_uppercase().as_str() {
            "GET" => Method::Get,
            "POST" => Method::Post,
            "PUT" => Method::Put,
            "PATCH" => Method::Patch,
            "DELETE" => Method::Delete,
            "OPTIONS" => Method::Options,
            "HEAD" => Method::Head,
            "CONNECT" => Method::Connect,
            "TRACE" => Method::Trace,
            other => Method::Other(other.to_string()),
        }
    }
}

impl std::fmt::Display for Method {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A multi-map of HTTP headers. Keys are stored lower-cased.
#[derive(Debug, Clone, Default)]
pub struct Headers {
    inner: Vec<(String, String)>,
}

impl Headers {
    pub fn new() -> Self {
        Headers { inner: Vec::new() }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        let key = key.to_ascii_lowercase();
        self.inner
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn get_all(&self, key: &str) -> Vec<&str> {
        let key = key.to_ascii_lowercase();
        self.inner
            .iter()
            .filter(|(k, _)| *k == key)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    pub fn set<K: Into<String>, V: Into<String>>(&mut self, key: K, value: V) {
        let key = key.into().to_ascii_lowercase();
        let value = value.into();
        self.inner.retain(|(k, _)| *k != key);
        self.inner.push((key, value));
    }

    pub fn add<K: Into<String>, V: Into<String>>(&mut self, key: K, value: V) {
        self.inner
            .push((key.into().to_ascii_lowercase(), value.into()));
    }

    pub fn remove(&mut self, key: &str) {
        let key = key.to_ascii_lowercase();
        self.inner.retain(|(k, _)| *k != key);
    }

    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.inner.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
}

/// A parsed HTTP cookie.
#[derive(Debug, Clone, Default)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub path: Option<String>,
    pub domain: Option<String>,
    pub max_age: Option<i64>,
    pub expires: Option<String>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: Option<String>,
}

impl Cookie {
    pub fn new<N: Into<String>, V: Into<String>>(name: N, value: V) -> Self {
        Cookie {
            name: name.into(),
            value: value.into(),
            path: Some("/".to_string()),
            http_only: true,
            ..Default::default()
        }
    }

    /// Render the `Set-Cookie` header value.
    pub fn to_set_cookie(&self) -> String {
        let mut s = format!("{}={}", self.name, url_encode(&self.value));
        if let Some(p) = &self.path {
            s.push_str(&format!("; Path={p}"));
        }
        if let Some(d) = &self.domain {
            s.push_str(&format!("; Domain={d}"));
        }
        if let Some(a) = self.max_age {
            s.push_str(&format!("; Max-Age={a}"));
        }
        if let Some(e) = &self.expires {
            s.push_str(&format!("; Expires={e}"));
        }
        if self.secure {
            s.push_str("; Secure");
        }
        if self.http_only {
            s.push_str("; HttpOnly");
        }
        if let Some(ss) = &self.same_site {
            s.push_str(&format!("; SameSite={ss}"));
        }
        s
    }
}

/// Parse a `Cookie` header into name/value pairs.
pub fn parse_cookies(header: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for part in header.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some(eq) = part.find('=') {
            let name = part[..eq].trim().to_string();
            let value = url_decode(part[eq + 1..].trim());
            out.insert(name, value);
        }
    }
    out
}

/// Percent-encode a string for use in URLs.
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Percent-decode a string.
pub fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 3 <= bytes.len() => match (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h * 16 + l);
                    i += 3;
                }
                _ => {
                    out.push(b'%');
                    i += 1;
                }
            },
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parse `a=1&b=2` query/form strings. Later keys overwrite earlier ones.
pub fn parse_urlencoded(s: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for pair in s.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.find('=') {
            Some(eq) => (&pair[..eq], &pair[eq + 1..]),
            None => (pair, ""),
        };
        out.insert(url_decode(k), url_decode(v));
    }
    out
}

/// Incoming HTTP request.
#[derive(Clone)]
pub struct Request {
    pub method: Method,
    pub path: String,
    pub raw_query: String,
    pub query: HashMap<String, String>,
    pub headers: Headers,
    pub body: Vec<u8>,
    /// Route parameters extracted by the router, e.g. `{id}`.
    pub params: HashMap<String, String>,
    /// The matched route name, if any.
    pub route_name: Option<String>,
    pub cookies: HashMap<String, String>,
    /// Free-form attributes set by middleware (e.g. authenticated user id).
    pub attributes: HashMap<String, String>,
    /// Reference to the application for service resolution.
    pub app: Option<Arc<crate::app::App>>,
}

impl Request {
    pub fn new(method: Method, path: &str) -> Self {
        let (path, raw_query) = match path.find('?') {
            Some(i) => (path[..i].to_string(), path[i + 1..].to_string()),
            None => (path.to_string(), String::new()),
        };
        let query = parse_urlencoded(&raw_query);
        Request {
            method,
            path,
            raw_query,
            query,
            headers: Headers::new(),
            body: Vec::new(),
            params: HashMap::new(),
            route_name: None,
            cookies: HashMap::new(),
            attributes: HashMap::new(),
            app: None,
        }
    }

    pub fn header(&self, key: &str) -> Option<&str> {
        self.headers.get(key)
    }

    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.cookies.get(name).map(|s| s.as_str())
    }

    /// Route parameter, e.g. `req.param("id")`.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.get(name).map(|s| s.as_str())
    }

    pub fn route(&self, name: &str) -> Option<&str> {
        self.param(name)
    }

    /// Bearer token from the `Authorization` header.
    pub fn bearer_token(&self) -> Option<&str> {
        self.header("authorization").and_then(|h| {
            h.strip_prefix("Bearer ")
                .or_else(|| h.strip_prefix("bearer "))
        })
    }

    /// HTTP Basic auth `(user, password)`.
    pub fn basic_auth(&self) -> Option<(String, String)> {
        let h = self.header("authorization")?;
        let b64 = h
            .strip_prefix("Basic ")
            .or_else(|| h.strip_prefix("basic "))?;
        let decoded =
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64.trim()).ok()?;
        let s = String::from_utf8_lossy(&decoded);
        let mut it = s.splitn(2, ':');
        let user = it.next()?.to_string();
        let pass = it.next().unwrap_or("").to_string();
        Some((user, pass))
    }

    pub fn is_ajax(&self) -> bool {
        self.header("x-requested-with")
            .map(|v| v.eq_ignore_ascii_case("XMLHttpRequest"))
            .unwrap_or(false)
    }

    pub fn wants_json(&self) -> bool {
        self.header("accept")
            .map(|a| a.contains("application/json") || a.contains("+json"))
            .unwrap_or(false)
            || self.is_ajax()
    }

    pub fn ip(&self) -> String {
        self.header("x-forwarded-for")
            .and_then(|v| v.split(',').next())
            .map(|s| s.trim().to_string())
            .or_else(|| self.header("x-real-ip").map(|s| s.to_string()))
            .unwrap_or_else(|| "127.0.0.1".to_string())
    }

    /// Raw body as string.
    pub fn body_string(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Parsed `application/x-www-form-urlencoded` body.
    pub fn form(&self) -> HashMap<String, String> {
        let ct = self.header("content-type").unwrap_or("");
        if ct.contains("application/x-www-form-urlencoded") {
            parse_urlencoded(&self.body_string())
        } else {
            HashMap::new()
        }
    }

    /// Parsed JSON body (returns `Value::Null` if not JSON).
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or(serde_json::Value::Null)
    }

    /// Unified input lookup: query string, then form body, then JSON body.
    pub fn input(&self, name: &str) -> Option<String> {
        if let Some(v) = self.query.get(name) {
            return Some(v.clone());
        }
        let form = self.form();
        if let Some(v) = form.get(name) {
            return Some(v.clone());
        }
        let json = self.json();
        if let Some(v) = json.get(name) {
            return Some(json_value_to_string(v));
        }
        // dot notation for nested json
        if name.contains('.') {
            if let Some(v) = dig(&json, name) {
                return Some(json_value_to_string(v));
            }
        }
        None
    }

    pub fn input_or(&self, name: &str, default: &str) -> String {
        self.input(name).unwrap_or_else(|| default.to_string())
    }

    /// All merged inputs (query + form + json).
    pub fn all(&self) -> HashMap<String, String> {
        let mut out = self.query.clone();
        for (k, v) in self.form() {
            out.insert(k, v);
        }
        if let serde_json::Value::Object(map) = self.json() {
            for (k, v) in map {
                out.insert(k, json_value_to_string(&v));
            }
        }
        out
    }

    /// Set an attribute (used by middleware).
    pub fn set_attribute(&mut self, key: &str, value: &str) {
        self.attributes.insert(key.to_string(), value.to_string());
    }

    pub fn attribute(&self, key: &str) -> Option<&str> {
        self.attributes.get(key).map(|s| s.as_str())
    }

    /// Currently authenticated user id, if any (set by auth middleware).
    pub fn user_id(&self) -> Option<&str> {
        self.attribute("auth.user_id")
    }

    /// Reference to the application.
    pub fn app(&self) -> Option<Arc<crate::app::App>> {
        self.app.clone()
    }

    /// Flashed session data / old input placeholder.
    pub fn old(&self, name: &str) -> Option<&str> {
        self.attribute(&format!("old.{name}"))
    }
}

fn dig<'a>(v: &'a serde_json::Value, dot: &str) -> Option<&'a serde_json::Value> {
    let mut cur = v;
    for seg in dot.split('.') {
        cur = cur.get(seg)?;
    }
    Some(cur)
}

fn json_value_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => String::new(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Common HTTP status codes.
pub mod status {
    pub const OK: u16 = 200;
    pub const CREATED: u16 = 201;
    pub const ACCEPTED: u16 = 202;
    pub const NO_CONTENT: u16 = 204;
    pub const MOVED_PERMANENTLY: u16 = 301;
    pub const FOUND: u16 = 302;
    pub const SEE_OTHER: u16 = 303;
    pub const NOT_MODIFIED: u16 = 304;
    pub const TEMPORARY_REDIRECT: u16 = 307;
    pub const PERMANENT_REDIRECT: u16 = 308;
    pub const BAD_REQUEST: u16 = 400;
    pub const UNAUTHORIZED: u16 = 401;
    pub const FORBIDDEN: u16 = 403;
    pub const NOT_FOUND: u16 = 404;
    pub const METHOD_NOT_ALLOWED: u16 = 405;
    pub const CONFLICT: u16 = 409;
    pub const UNPROCESSABLE_ENTITY: u16 = 422;
    pub const TOO_MANY_REQUESTS: u16 = 429;
    pub const INTERNAL_SERVER_ERROR: u16 = 500;
    pub const NOT_IMPLEMENTED: u16 = 501;
    pub const SERVICE_UNAVAILABLE: u16 = 503;
}

/// Reason phrase for a status code.
pub fn reason_phrase(status: u16) -> &'static str {
    match status {
        100 => "Continue",
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "OK",
    }
}

/// Outgoing HTTP response.
#[derive(Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Headers,
    pub body: Vec<u8>,
}

impl Response {
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Response {
            status,
            headers: Headers::new(),
            body: body.into(),
        }
    }

    pub fn ok(body: impl Into<Vec<u8>>) -> Self {
        Response::new(status::OK, body)
    }

    pub fn text(body: impl Into<String>) -> Self {
        let mut r = Response::new(status::OK, body.into().into_bytes());
        r.headers.set("content-type", "text/plain; charset=utf-8");
        r
    }

    pub fn html(body: impl Into<String>) -> Self {
        let mut r = Response::new(status::OK, body.into().into_bytes());
        r.headers.set("content-type", "text/html; charset=utf-8");
        r
    }

    pub fn json(value: &impl Serialize) -> Self {
        let mut r = Response::new(status::OK, serde_json::to_vec(value).unwrap_or_default());
        r.headers.set("content-type", "application/json");
        r
    }

    pub fn json_status(status: u16, value: &impl Serialize) -> Self {
        let mut r = Response::new(status, serde_json::to_vec(value).unwrap_or_default());
        r.headers.set("content-type", "application/json");
        r
    }

    pub fn no_content() -> Self {
        Response::new(status::NO_CONTENT, Vec::new())
    }

    pub fn not_found(body: impl Into<String>) -> Self {
        let mut r = Response::new(status::NOT_FOUND, body.into().into_bytes());
        r.headers.set("content-type", "text/plain; charset=utf-8");
        r
    }

    pub fn error(status: u16, body: impl Into<String>) -> Self {
        let mut r = Response::new(status, body.into().into_bytes());
        r.headers.set("content-type", "text/plain; charset=utf-8");
        r
    }

    /// Redirect to a location. Default 302.
    pub fn redirect(location: impl Into<String>) -> Self {
        let mut r = Response::new(status::FOUND, Vec::new());
        r.headers.set("location", location.into());
        r
    }

    pub fn redirect_status(status: u16, location: impl Into<String>) -> Self {
        let mut r = Response::new(status, Vec::new());
        r.headers.set("location", location.into());
        r
    }

    /// Serve a file download.
    pub fn download(bytes: impl Into<Vec<u8>>, filename: &str, content_type: &str) -> Self {
        let mut r = Response::new(status::OK, bytes.into());
        r.headers.set("content-type", content_type);
        r.headers.set(
            "content-disposition",
            format!("attachment; filename=\"{}\"", filename),
        );
        r
    }

    pub fn header(mut self, key: &str, value: &str) -> Self {
        self.headers.set(key, value);
        self
    }

    pub fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }

    pub fn cookie(mut self, cookie: Cookie) -> Self {
        self.headers.add("set-cookie", cookie.to_set_cookie());
        self
    }

    /// Forget a cookie by name.
    pub fn forget_cookie(mut self, name: &str) -> Self {
        let mut c = Cookie::new(name, "");
        c.max_age = Some(0);
        self.headers.add("set-cookie", c.to_set_cookie());
        self
    }

    pub fn body_string(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

impl Default for Response {
    fn default() -> Self {
        Response::new(status::OK, Vec::new())
    }
}

/// Convert various types into a `Response`.
pub trait IntoResponse {
    fn into_response(self) -> Response;
}

impl IntoResponse for Response {
    fn into_response(self) -> Response {
        self
    }
}

impl IntoResponse for String {
    fn into_response(self) -> Response {
        Response::html(self)
    }
}

impl IntoResponse for &str {
    fn into_response(self) -> Response {
        Response::html(self.to_string())
    }
}

impl IntoResponse for () {
    fn into_response(self) -> Response {
        Response::no_content()
    }
}

impl IntoResponse for Vec<u8> {
    fn into_response(self) -> Response {
        Response::new(status::OK, self)
    }
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        Response::json(&self.0)
    }
}

impl IntoResponse for serde_json::Value {
    fn into_response(self) -> Response {
        Response::json(&self)
    }
}

impl IntoResponse for Result<Response, Response> {
    fn into_response(self) -> Response {
        match self {
            Ok(r) => r,
            Err(e) => e,
        }
    }
}

/// JSON response wrapper.
pub struct Json<T>(pub T);

/// Error type for `Result<Response, RustaError>`.
#[derive(Debug)]
pub enum RustaError {
    NotFound(String),
    BadRequest(String),
    Unauthorized(String),
    Forbidden(String),
    Internal(String),
    Validation(String),
}

impl std::fmt::Display for RustaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RustaError::NotFound(m) => write!(f, "not found: {m}"),
            RustaError::BadRequest(m) => write!(f, "bad request: {m}"),
            RustaError::Unauthorized(m) => write!(f, "unauthorized: {m}"),
            RustaError::Forbidden(m) => write!(f, "forbidden: {m}"),
            RustaError::Internal(m) => write!(f, "internal error: {m}"),
            RustaError::Validation(m) => write!(f, "validation: {m}"),
        }
    }
}

impl std::error::Error for RustaError {}

impl IntoResponse for RustaError {
    fn into_response(self) -> Response {
        let (status, msg) = match &self {
            RustaError::NotFound(m) => (status::NOT_FOUND, m.clone()),
            RustaError::BadRequest(m) => (status::BAD_REQUEST, m.clone()),
            RustaError::Unauthorized(m) => (status::UNAUTHORIZED, m.clone()),
            RustaError::Forbidden(m) => (status::FORBIDDEN, m.clone()),
            RustaError::Validation(m) => (status::UNPROCESSABLE_ENTITY, m.clone()),
            RustaError::Internal(m) => (status::INTERNAL_SERVER_ERROR, m.clone()),
        };
        Response::json_status(status, &serde_json::json!({ "error": msg }))
    }
}

impl IntoResponse for Result<Response, RustaError> {
    fn into_response(self) -> Response {
        match self {
            Ok(r) => r,
            Err(e) => e.into_response(),
        }
    }
}
