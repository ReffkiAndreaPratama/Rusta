//! Routing: pattern matching, route groups, named routes, middleware, fallback.

use std::collections::HashMap;
use std::sync::Arc;

use crate::http::{IntoResponse, Method, Request, Response};
use crate::middleware::Middleware;

/// Erased request handler.
pub type Handler = Arc<dyn Fn(Request) -> Response + Send + Sync + 'static>;

/// Wrap any `Fn(Request) -> R where R: IntoResponse` into a `Handler`.
pub fn handler<F, R>(f: F) -> Handler
where
    F: Fn(Request) -> R + Send + Sync + 'static,
    R: IntoResponse + 'static,
{
    Arc::new(move |req| f(req).into_response())
}

/// A registered route.
#[derive(Clone)]
pub struct Route {
    pub method: Method,
    pub path: String,
    pub handler: Handler,
    pub name: Option<String>,
    pub middleware: Vec<Arc<dyn Middleware>>,
}

impl Route {
    pub fn matches_method(&self, method: &Method) -> bool {
        &self.method == method || (method == &Method::Head && self.method == Method::Get)
    }

    /// Fluent: name this route.
    pub fn name(&mut self, name: &str) -> &mut Self {
        self.name = Some(name.to_string());
        self
    }

    /// Fluent: attach middleware.
    pub fn middleware<M: Middleware + 'static>(&mut self, mw: M) -> &mut Self {
        self.middleware.push(Arc::new(mw));
        self
    }
}

/// Result of matching a request to a route.
pub struct MatchedRoute {
    pub route: Route,
    pub params: HashMap<String, String>,
}

/// The router.
#[derive(Default)]
pub struct Router {
    pub routes: Vec<Route>,
    pub global_middleware: Vec<Arc<dyn Middleware>>,
    pub fallback: Option<Handler>,
    prefix: String,
    middleware_stack: Vec<Arc<dyn Middleware>>,
}

const ALL_METHODS: [Method; 6] = [
    Method::Get,
    Method::Post,
    Method::Put,
    Method::Patch,
    Method::Delete,
    Method::Options,
];

impl Router {
    pub fn new() -> Self {
        Router::default()
    }

    fn full_path(&self, path: &str) -> String {
        let prefix = self.prefix.trim_end_matches('/');
        let path = path.trim_start_matches('/');
        let combined = if prefix.is_empty() {
            format!("/{path}")
        } else if path.is_empty() {
            prefix.to_string()
        } else {
            format!("{prefix}/{path}")
        };
        if combined.len() > 1 {
            combined.trim_end_matches('/').to_string()
        } else {
            combined
        }
    }

    fn push(&mut self, method: Method, path: &str, h: Handler) {
        self.routes.push(Route {
            method,
            path: self.full_path(path),
            handler: h,
            name: None,
            middleware: self.middleware_stack.clone(),
        });
    }

    pub fn get<F, R>(&mut self, path: &str, f: F) -> &mut Route
    where
        F: Fn(Request) -> R + Send + Sync + 'static,
        R: IntoResponse + 'static,
    {
        self.push(Method::Get, path, handler(f));
        self.routes.last_mut().unwrap()
    }

    pub fn post<F, R>(&mut self, path: &str, f: F) -> &mut Route
    where
        F: Fn(Request) -> R + Send + Sync + 'static,
        R: IntoResponse + 'static,
    {
        self.push(Method::Post, path, handler(f));
        self.routes.last_mut().unwrap()
    }

    pub fn put<F, R>(&mut self, path: &str, f: F) -> &mut Route
    where
        F: Fn(Request) -> R + Send + Sync + 'static,
        R: IntoResponse + 'static,
    {
        self.push(Method::Put, path, handler(f));
        self.routes.last_mut().unwrap()
    }

    pub fn patch<F, R>(&mut self, path: &str, f: F) -> &mut Route
    where
        F: Fn(Request) -> R + Send + Sync + 'static,
        R: IntoResponse + 'static,
    {
        self.push(Method::Patch, path, handler(f));
        self.routes.last_mut().unwrap()
    }

    pub fn delete<F, R>(&mut self, path: &str, f: F) -> &mut Route
    where
        F: Fn(Request) -> R + Send + Sync + 'static,
        R: IntoResponse + 'static,
    {
        self.push(Method::Delete, path, handler(f));
        self.routes.last_mut().unwrap()
    }

    pub fn options<F, R>(&mut self, path: &str, f: F) -> &mut Route
    where
        F: Fn(Request) -> R + Send + Sync + 'static,
        R: IntoResponse + 'static,
    {
        self.push(Method::Options, path, handler(f));
        self.routes.last_mut().unwrap()
    }

    /// Register `f` for all common HTTP methods.
    pub fn any<F, R>(&mut self, path: &str, f: F) -> &mut Route
    where
        F: Fn(Request) -> R + Send + Sync + 'static,
        R: IntoResponse + 'static,
    {
        let h = handler(f);
        for m in ALL_METHODS.iter().cloned() {
            self.push(m, path, h.clone());
        }
        self.routes.last_mut().unwrap()
    }

    /// Register a full resource controller set (Laravel `Route::resource`).
    pub fn resource(
        &mut self,
        name: &str,
        controller: Arc<dyn crate::app::ResourceController + Send + Sync>,
    ) {
        let name = name.trim_matches('/');
        let c = controller;
        self.push(
            Method::Get,
            name,
            handler({
                let c = c.clone();
                move |req| c.index(req)
            }),
        );
        self.push(
            Method::Get,
            &format!("{name}/create"),
            handler({
                let c = c.clone();
                move |req| c.create(req)
            }),
        );
        self.push(
            Method::Post,
            name,
            handler({
                let c = c.clone();
                move |req| c.store(req)
            }),
        );
        self.push(
            Method::Get,
            &format!("{name}/{{id}}"),
            handler({
                let c = c.clone();
                move |req| c.show(req)
            }),
        );
        self.push(
            Method::Get,
            &format!("{name}/{{id}}/edit"),
            handler({
                let c = c.clone();
                move |req| c.edit(req)
            }),
        );
        self.push(
            Method::Put,
            &format!("{name}/{{id}}"),
            handler({
                let c = c.clone();
                move |req| c.update(req)
            }),
        );
        self.push(
            Method::Patch,
            &format!("{name}/{{id}}"),
            handler({
                let c = c.clone();
                move |req| c.update(req)
            }),
        );
        self.push(
            Method::Delete,
            &format!("{name}/{{id}}"),
            handler({
                let c = c.clone();
                move |req| c.destroy(req)
            }),
        );
    }

    /// Group routes under a path prefix.
    pub fn group<F>(&mut self, prefix: &str, f: F)
    where
        F: FnOnce(&mut Router),
    {
        let saved_prefix = self.prefix.clone();
        let saved_mw = self.middleware_stack.clone();
        let joined = if saved_prefix.is_empty() {
            prefix.trim_matches('/').to_string()
        } else {
            format!(
                "{}/{}",
                saved_prefix.trim_end_matches('/'),
                prefix.trim_matches('/')
            )
        };
        self.prefix = joined;
        f(self);
        self.prefix = saved_prefix;
        self.middleware_stack = saved_mw;
    }

    /// Apply middleware to routes registered inside `f`.
    pub fn middleware<M, F>(&mut self, mw: M, f: F)
    where
        M: Middleware + 'static,
        F: FnOnce(&mut Router),
    {
        let saved = self.middleware_stack.clone();
        self.middleware_stack.push(Arc::new(mw));
        f(self);
        self.middleware_stack = saved;
    }

    /// Add global middleware applied to every request.
    pub fn use_middleware<M: Middleware + 'static>(&mut self, mw: M) {
        self.global_middleware.push(Arc::new(mw));
    }

    pub fn fallback<F, R>(&mut self, f: F)
    where
        F: Fn(Request) -> R + Send + Sync + 'static,
        R: IntoResponse + 'static,
    {
        self.fallback = Some(handler(f));
    }

    /// Find a matching route (method-aware).
    pub fn match_route(&self, method: &Method, path: &str) -> Option<MatchedRoute> {
        let norm_path = normalize_path(path);
        for route in &self.routes {
            if !route.matches_method(method) {
                continue;
            }
            if let Some(params) = match_pattern(&route.path, &norm_path) {
                return Some(MatchedRoute {
                    route: route.clone(),
                    params,
                });
            }
        }
        None
    }

    /// Methods allowed for a path (for 405 responses).
    pub fn allowed_methods(&self, path: &str) -> Vec<Method> {
        let norm_path = normalize_path(path);
        let mut out = Vec::new();
        for route in &self.routes {
            if match_pattern(&route.path, &norm_path).is_some() {
                out.push(route.method.clone());
            }
        }
        out
    }

    pub fn path_exists(&self, path: &str) -> bool {
        let norm_path = normalize_path(path);
        self.routes
            .iter()
            .any(|r| match_pattern(&r.path, &norm_path).is_some())
    }

    /// Generate a URL for a named route, substituting `{params}`.
    pub fn url_for(&self, name: &str, params: &HashMap<String, String>) -> Option<String> {
        let route = self
            .routes
            .iter()
            .find(|r| r.name.as_deref() == Some(name))?;
        Some(substitute(&route.path, params))
    }

    pub fn named(&self, name: &str) -> Option<&Route> {
        self.routes.iter().find(|r| r.name.as_deref() == Some(name))
    }

    pub fn list(&self) -> &[Route] {
        &self.routes
    }
}

/// Normalize path: leading slash, no trailing slash (except root).
pub fn normalize_path(path: &str) -> String {
    let mut p = if path.is_empty() {
        "/".to_string()
    } else {
        path.to_string()
    };
    if !p.starts_with('/') {
        p = format!("/{p}");
    }
    if p.len() > 1 && p.ends_with('/') {
        p = p.trim_end_matches('/').to_string();
    }
    p
}

/// Match a route pattern against a concrete path, extracting params.
///
/// Supported segments: `{name}`, `{name?}` (optional, last), `*`, `{*name}`, `{*}`.
pub fn match_pattern(pattern: &str, path: &str) -> Option<HashMap<String, String>> {
    let pat = normalize_path(pattern);
    let target = normalize_path(path);

    let pat_segs: Vec<&str> = pat.split('/').filter(|s| !s.is_empty()).collect();
    let tgt_segs: Vec<&str> = target.split('/').filter(|s| !s.is_empty()).collect();

    let mut params = HashMap::new();
    let mut i = 0;

    while i < pat_segs.len() {
        let seg = pat_segs[i];

        // Wildcard captures the rest.
        if seg == "*" || seg == "{*}" {
            params.insert("*".to_string(), tgt_segs.get(i..).unwrap_or(&[]).join("/"));
            return Some(params);
        }
        if seg.starts_with("{*") && seg.ends_with('}') {
            let name = &seg[2..seg.len() - 1];
            params.insert(name.to_string(), tgt_segs.get(i..).unwrap_or(&[]).join("/"));
            return Some(params);
        }
        if seg.starts_with('{') && seg.ends_with("*}") {
            let name = &seg[1..seg.len() - 2];
            params.insert(name.to_string(), tgt_segs.get(i..).unwrap_or(&[]).join("/"));
            return Some(params);
        }

        // Optional trailing param.
        if seg.starts_with('{') && seg.ends_with("?}") {
            let name = &seg[1..seg.len() - 2];
            if i < tgt_segs.len() {
                params.insert(name.to_string(), tgt_segs[i].to_string());
                i += 1;
            }
            break;
        }

        if i >= tgt_segs.len() {
            return None;
        }

        if seg.starts_with('{') && seg.ends_with('}') {
            let name = &seg[1..seg.len() - 1];
            params.insert(name.to_string(), tgt_segs[i].to_string());
        } else if seg != tgt_segs[i] {
            return None;
        }

        i += 1;
    }

    if tgt_segs.len() <= i {
        Some(params)
    } else {
        None
    }
}

/// Substitute `{name}` placeholders in a pattern with params.
pub fn substitute(pattern: &str, params: &HashMap<String, String>) -> String {
    let mut out = pattern.to_string();
    for (k, v) in params {
        out = out.replace(&format!("{{{k}}}"), &crate::http::url_encode(v));
        out = out.replace(&format!("{{{k}?}}"), &crate::http::url_encode(v));
    }
    out
}
