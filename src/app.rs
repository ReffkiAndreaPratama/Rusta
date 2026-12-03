//! The application: service container + router + config + middleware pipeline.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use crate::cache::Cache;
use crate::config::Config;
use crate::container::Container;
use crate::events::EventDispatcher;
use crate::http::{Request, Response};
use crate::mail::{LogMailer, Mailer};
use crate::middleware::{run_pipeline, Middleware};
use crate::orm::Database;
use crate::queue::Queue;
use crate::routing::Router;
use crate::scheduler::Scheduler;
use crate::session::SessionStore;

/// Resource controller (Laravel `Route::resource` controller).
pub trait ResourceController {
    fn index(&self, req: Request) -> Response;
    fn create(&self, req: Request) -> Response;
    fn store(&self, req: Request) -> Response;
    fn show(&self, req: Request) -> Response;
    fn edit(&self, req: Request) -> Response;
    fn update(&self, req: Request) -> Response;
    fn destroy(&self, req: Request) -> Response;
}

pub struct App {
    pub router: Router,
    pub config: Config,
    pub container: Container,
    pub cache: Cache,
    pub sessions: SessionStore,
    pub events: EventDispatcher,
    pub gate: crate::authorization::Gate,
    pub queue: Queue,
    pub scheduler: RwLock<Scheduler>,
    pub db: Arc<Database>,
    pub mailer: RwLock<Arc<dyn Mailer + Send + Sync>>,
    pub views_path: PathBuf,
    pub public_path: PathBuf,
    pub app_key: String,
    pub debug: bool,
    pub name: String,
}

impl App {
    pub fn new() -> Self {
        let config = Config::new();
        // Load .env if present.
        let _ = config.load_env_file(".env");
        let _ = config.load_env_file(".env.local");

        let app_key = config.get_or("APP_KEY", &crate::hashing::generate_app_key());
        let debug = config.get_bool("APP_DEBUG", true);
        let name = config.get_or("APP_NAME", "Rusta");

        // Database: JSON file by default, or memory.
        let db = match config.get_or("DB_CONNECTION", "json").as_str() {
            "memory" => Database::memory(),
            _ => {
                let path = config.get_or("DB_DATABASE", "database/database.json");
                Database::json_file(path)
            }
        };
        crate::orm::set_global_db(db.clone());

        let views_path = PathBuf::from(config.get_or("VIEWS_PATH", "resources/views"));
        let public_path = PathBuf::from(config.get_or("PUBLIC_PATH", "public"));
        crate::view::set_views_path(views_path.clone());

        let app = App {
            router: Router::new(),
            config,
            container: Container::new(),
            cache: Cache::memory(),
            sessions: SessionStore::memory(),
            events: EventDispatcher::new(),
            gate: crate::authorization::Gate::new(),
            queue: Queue::sync(),
            scheduler: RwLock::new(Scheduler::new()),
            db,
            mailer: RwLock::new(Arc::new(LogMailer) as Arc<dyn Mailer + Send + Sync>),
            views_path,
            public_path,
            app_key,
            debug,
            name,
        };

        // Register `self` is done in `arc()`.
        app
    }

    /// Build `Arc<App>`, wiring `self` into the container.
    pub fn arc(self) -> Arc<App> {
        let app = Arc::new(self);
        app.container.instance("app", app.clone());
        app
    }

    /// Register routes.
    pub fn routes<F: FnOnce(&mut Router)>(&mut self, f: F) -> &mut Self {
        f(&mut self.router);
        self
    }

    pub fn route<F: FnOnce(&mut Router)>(mut self, f: F) -> Self {
        f(&mut self.router);
        self
    }

    /// Add global middleware.
    pub fn use_middleware<M: Middleware + 'static>(&mut self, mw: M) -> &mut Self {
        self.router.use_middleware(mw);
        self
    }

    /// Service container helpers.
    pub fn bind<F>(&self, name: &str, factory: F)
    where
        F: Fn(&Container) -> Arc<dyn std::any::Any + Send + Sync> + Send + Sync + 'static,
    {
        self.container.bind(name, factory);
    }

    pub fn singleton<F>(&self, name: &str, factory: F)
    where
        F: Fn(&Container) -> Arc<dyn std::any::Any + Send + Sync> + Send + Sync + 'static,
    {
        self.container.singleton(name, factory);
    }

    pub fn make<T: Send + Sync + 'static>(&self, name: &str) -> Option<Arc<T>> {
        self.container.make(name)
    }

    /// Set the database.
    pub fn set_db(&mut self, db: Arc<Database>) -> &mut Self {
        self.db = db.clone();
        crate::orm::set_global_db(db);
        self
    }

    /// Set the mailer.
    pub fn set_mailer<M: Mailer + Send + Sync + 'static>(&self, mailer: M) {
        *self.mailer.write().unwrap() = Arc::new(mailer);
    }

    pub fn mailer(&self) -> Arc<dyn Mailer + Send + Sync> {
        self.mailer.read().unwrap().clone()
    }

    /// Dispatch an event.
    pub fn event(&self, name: &str, payload: &serde_json::Value) -> usize {
        self.events.dispatch(name, payload)
    }

    /// Dispatch a job.
    pub fn dispatch<J: crate::queue::Job>(&self, job: J) -> usize {
        self.queue.dispatch(job)
    }

    /// Register a scheduled task.
    pub fn schedule<F: Fn() + Send + Sync + 'static>(&self, name: &str, cron: &str, f: F) {
        self.scheduler.write().unwrap().schedule(name, cron, f);
    }

    // ---- request handling ----

    /// Build the middleware + handler pipeline for `req`.
    pub fn handle(self: &Arc<Self>, mut req: Request) -> Response {
        req.app = Some(self.clone());

        // Catch panics -> 500.
        let app = self.clone();
        let req2 = req.clone();
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.route_request(req2)));
        match result {
            Ok(resp) => resp,
            Err(_) => {
                if app.debug {
                    Response::error(
                        crate::http::status::INTERNAL_SERVER_ERROR,
                        "Internal Server Error",
                    )
                } else {
                    Response::error(
                        crate::http::status::INTERNAL_SERVER_ERROR,
                        "Internal Server Error",
                    )
                }
            }
        }
    }

    fn route_request(self: &Arc<Self>, req: Request) -> Response {
        // Laravel-style method spoofing via `_method` on POST.
        let mut method = req.method.clone();
        if req.method == crate::http::Method::Post {
            if let Some(m) = req.input("_method") {
                if !m.is_empty() {
                    method = crate::http::Method::parse(&m);
                }
            }
        }
        let path = req.path.clone();

        let matched = self.router.match_route(&method, &path);

        match matched {
            Some(m) => {
                let mut req = req;
                req.params = m.params;
                req.route_name = m.route.name.clone();

                let mut middleware: Vec<Arc<dyn Middleware>> =
                    self.router.global_middleware.clone();
                middleware.extend(m.route.middleware.clone());

                let terminal_handler = m.route.handler.clone();
                let terminal = Arc::new(move |r: Request| terminal_handler(r));

                run_pipeline(&middleware, req, terminal)
            }
            None => {
                // Static files from public/ for GET.
                if method == crate::http::Method::Get || method == crate::http::Method::Head {
                    if let Some(resp) = self.try_static(&path) {
                        return resp;
                    }
                }
                // Fallback or 405/404.
                if self.router.path_exists(&path) {
                    let allowed = self.router.allowed_methods(&path);
                    let mut r = Response::error(
                        crate::http::status::METHOD_NOT_ALLOWED,
                        "Method Not Allowed",
                    );
                    let allow: Vec<String> = allowed.iter().map(|m| m.to_string()).collect();
                    r.headers.set("allow", allow.join(", "));
                    return r;
                }
                if let Some(fb) = &self.router.fallback {
                    let middleware = self.router.global_middleware.clone();
                    let fb = fb.clone();
                    let terminal = Arc::new(move |r: Request| fb(r));
                    return run_pipeline(&middleware, req, terminal);
                }
                Response::not_found("Not Found")
            }
        }
    }

    fn try_static(&self, path: &str) -> Option<Response> {
        // prevent traversal
        let rel = path.trim_start_matches('/');
        if rel.contains("..") {
            return None;
        }
        let full = self.public_path.join(rel);
        if full.is_file() {
            let bytes = std::fs::read(&full).ok()?;
            let mut r = Response::new(crate::http::status::OK, bytes);
            r.headers.set("content-type", mime_for(&full));
            return Some(r);
        }
        None
    }

    // ---- run ----

    /// Run the HTTP server. Blocks.
    pub fn run(self: &Arc<Self>, addr: &str) -> std::io::Result<()> {
        let app = self.clone();
        let handler = Arc::new(move |req: Request| app.handle(req));
        crate::http::server::serve(addr, handler)
    }

    /// `listen(port)`.
    pub fn listen(self: &Arc<Self>, port: u16) -> std::io::Result<()> {
        let host = self.config.get_or("HOST", "0.0.0.0");
        self.run(&format!("{host}:{port}"))
    }

    /// Build `Arc<App>` then run. `App::new().route(...).boot(|a|{}).run_on(addr)`.
    pub fn run_on(self: Arc<Self>, addr: &str) -> std::io::Result<()> {
        self.run(addr)
    }

    // ---- helpers for tests ----

    /// Simulate a request (used by testing).
    pub fn handle_request(self: &Arc<Self>, req: Request) -> Response {
        self.handle(req)
    }
}

impl Default for App {
    fn default() -> Self {
        App::new()
    }
}

fn mime_for(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "txt" => "text/plain; charset=utf-8",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "xml" => "application/xml",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}
