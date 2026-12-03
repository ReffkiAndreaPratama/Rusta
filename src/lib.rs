//! # Rusta
//!
//! A Laravel-like web framework for Rust.
//!
//! Features: routing + middleware, service container, `.env` config,
//! Eloquent-style ORM with migrations on a built-in JSON document store,
//! Blade-like templating, validation, sessions, CSRF, auth, password hashing,
//! events, queues, cache, mail, scheduler, logging, testing, and an
//! Artisan-style CLI (`rusta`).
//!
//! ```no_run
//! use rusta::app::App;
//! use rusta::http::Response;
//!
//! let mut app = App::new();
//! app.routes(|r| {
//!     r.get("/", |_req| Response::html("<h1>Hello, Rusta!</h1>"));
//! });
//! let app = app.arc();
//! app.listen(8000).unwrap();
//! ```

pub mod app;
pub mod auth;
pub mod authorization;
pub mod cache;
pub mod cli;
pub mod config;
pub mod container;
pub mod csrf;
pub mod email_verification;
pub mod events;
pub mod hashing;
pub mod http;
pub mod logging;
pub mod mail;
pub mod middleware;
pub mod notifications;
pub mod orm;
pub mod password_reset;
pub mod queue;
pub mod resource;
pub mod routing;
pub mod scheduler;
pub mod seeder;
pub mod session;
pub mod testing;
pub mod validation;
pub mod view;

// ---- Facades / conveniences ----

pub use app::App;
pub use http::{IntoResponse, Json, Method, Request, Response, RustaError};
pub use routing::{handler, Route, Router};
pub use view::{view, View};

/// `route(...)` style helpers.
pub mod route {
    pub use crate::routing::{handler, match_pattern, substitute, Router};
}

/// Re-export serde_json.
pub use serde_json;

/// Re-export chrono.
pub use chrono;

/// `config()` helper.
pub fn config(app: &App, key: &str) -> Option<String> {
    app.config.get(key)
}

/// `view()` helper.
pub fn render_view(name: &str, data: view::Scope) -> String {
    view::view(name, data).render()
}
