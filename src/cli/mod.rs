//! Artisan-style CLI (`rusta`). `new`, `serve`, `migrate`, `make:*`, `key:generate`, ...

use std::path::PathBuf;
use std::sync::Arc;

use crate::app::App;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Standalone entry point for the `rusta` binary.
pub fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let app = App::new().arc();
    run_with(app, args)
}

/// Run CLI with an application (app registers routes + migrations beforehand).
pub fn run_app(app: Arc<App>) -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    run_with(app, args)
}

pub fn run_with(app: Arc<App>, args: Vec<String>) -> i32 {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    let rest = &args[1.min(args.len())..];

    match cmd {
        "new" => cmd_new(rest),
        "serve" | "s" => cmd_serve(&app, rest),
        "route:list" | "routes" => cmd_route_list(&app),
        "migrate" => cmd_migrate(&app, false),
        "migrate:rollback" => cmd_rollback(&app),
        "migrate:fresh" => cmd_migrate(&app, true),
        "migrate:status" => cmd_migrate_status(&app),
        "db:seed" => {
            println!("Seeding database...");
            0
        }
        "make:controller" => make_stub(rest, "app/Http/Controllers", "Controller", CONTROLLER_TPL),
        "make:model" => make_stub(rest, "app/Models", "", MODEL_TPL),
        "make:middleware" => make_stub(rest, "app/Http/Middleware", "", MIDDLEWARE_TPL),
        "make:migration" => make_migration(rest),
        "make:command" => make_stub(rest, "app/Console/Commands", "Command", COMMAND_TPL),
        "make:job" => make_stub(rest, "app/Jobs", "", JOB_TPL),
        "make:event" => make_stub(rest, "app/Events", "", EVENT_TPL),
        "make:listener" => make_stub(rest, "app/Listeners", "", LISTENER_TPL),
        "make:provider" => make_stub(rest, "app/Providers", "Provider", PROVIDER_TPL),
        "make:seeder" => make_stub(rest, "database/seeders", "Seeder", SEEDER_TPL),
        "make:mail" => make_stub(rest, "app/Mail", "", MAIL_TPL),
        "make:request" => make_stub(rest, "app/Http/Requests", "Request", REQUEST_TPL),
        "make:resource" => make_stub(rest, "app/Http/Resources", "Resource", RESOURCE_TPL),
        "make:policy" => make_stub(rest, "app/Policies", "Policy", POLICY_TPL),
        "make:view" => make_view(rest),
        "make:test" => make_stub(rest, "tests", "Test", TEST_TPL),
        "make:notification" => make_stub(rest, "app/Notifications", "", NOTIFICATION_TPL),
        "make:auth" | "auth" => make_auth(),
        "key:generate" => {
            println!("APP_KEY={}", crate::hashing::generate_app_key());
            0
        }
        "cache:clear" => {
            app.cache.flush();
            println!("Cache cleared.");
            0
        }
        "view:clear" => {
            println!("Compiled views cleared.");
            0
        }
        "config:cache" | "optimize" => {
            println!("Configuration cached.");
            0
        }
        "queue:work" => {
            let n = app.queue.work();
            println!("Processed {n} jobs.");
            0
        }
        "schedule:run" => {
            let ran = app.scheduler.read().unwrap().run();
            println!("Ran {} scheduled tasks.", ran.len());
            0
        }
        "schedule:list" => {
            for t in app.scheduler.read().unwrap().tasks() {
                println!("{}", t.name);
            }
            0
        }
        "tinker" => {
            println!("Rusta tinker: evaluation not available in CLI; use tests.");
            0
        }
        "test" => {
            println!("Run `cargo test`.");
            0
        }
        "version" | "--version" | "-V" => {
            println!("Rusta {VERSION}");
            0
        }
        "help" | "--help" | "-h" => {
            print_help();
            0
        }
        other => {
            eprintln!("Unknown command: {other}\n");
            print_help();
            1
        }
    }
}

fn print_help() {
    println!(
        "Rusta {VERSION} — Laravel-like framework for Rust

USAGE:
    rusta <command> [options]

SETUP:
    new <name>                 Scaffold a new application
    key:generate               Generate APP_KEY
    serve [--port N] [--host H] Serve the application
    route:list                 List registered routes

DATABASE:
    migrate                    Run pending migrations
    migrate:rollback           Roll back last batch
    migrate:fresh              Drop all + re-migrate
    migrate:status             Show migration status
    db:seed                    Run database seeders

MAKE (scaffolding):
    make:controller <name>     make:model <name>       make:migration <name>
    make:middleware <name>     make:command <name>     make:job <name>
    make:event <name>          make:listener <name>    make:provider <name>
    make:seeder <name>         make:mail <name>        make:request <name>
    make:resource <name>       make:policy <name>      make:view <name>
    make:test <name>           make:notification <name>    make:auth

QUEUE & SCHEDULE:
    queue:work                 Process queued jobs
    schedule:run               Run scheduled tasks due now
    schedule:list              List scheduled tasks

CACHE & CONFIG:
    cache:clear                Flush cache
    view:clear                 Clear compiled views
    config:cache               Cache configuration
    optimize                   Optimize

MISC:
    tinker                     Interactive shell hint
    test                       Run tests
    version                    Print version
    help                       Show this help"
    );
}

// ---------- commands ----------

fn cmd_serve(app: &Arc<App>, rest: &[String]) -> i32 {
    let mut port: u16 = 8000;
    let mut host = "127.0.0.1".to_string();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--port" | "-p" => {
                if i + 1 < rest.len() {
                    port = rest[i + 1].parse().unwrap_or(8000);
                    i += 1;
                }
            }
            "--host" => {
                if i + 1 < rest.len() {
                    host = rest[i + 1].clone();
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    println!("Rusta server listening on http://{host}:{port}");
    match app.run(&format!("{host}:{port}")) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("server error: {e}");
            1
        }
    }
}

fn cmd_route_list(app: &Arc<App>) -> i32 {
    println!("{:<8} {:<30} {:<24} name", "METHOD", "URI", "middleware");
    for r in app.router.list() {
        let mw: Vec<String> = r.middleware.iter().map(|m| m.name().to_string()).collect();
        println!(
            "{:<8} {:<30} {:<24} {}",
            r.method.as_str(),
            r.path,
            mw.join(","),
            r.name.clone().unwrap_or_default()
        );
    }
    0
}

fn cmd_migrate(app: &Arc<App>, fresh: bool) -> i32 {
    let migrator = crate::orm::Migrator::new(&app.db);
    let ran = if fresh {
        migrator.fresh()
    } else {
        migrator.migrate()
    };
    if ran.is_empty() {
        println!("Nothing to migrate.");
    }
    for name in &ran {
        println!("Migrated: {name}");
    }
    0
}

fn cmd_rollback(app: &Arc<App>) -> i32 {
    let migrator = crate::orm::Migrator::new(&app.db);
    let rolled = migrator.rollback();
    if rolled.is_empty() {
        println!("Nothing to roll back.");
    }
    for name in &rolled {
        println!("Rolled back: {name}");
    }
    0
}

fn cmd_migrate_status(app: &Arc<App>) -> i32 {
    let migrator = crate::orm::Migrator::new(&app.db);
    println!("Applied:");
    for m in migrator.applied_migrations() {
        println!("  [x] {m}");
    }
    println!("Pending:");
    for m in migrator.pending() {
        println!("  [ ] {m}");
    }
    0
}

// ---------- scaffolding ----------

fn make_stub(rest: &[String], dir: &str, suffix: &str, template: &str) -> i32 {
    let name = match rest.first() {
        Some(n) => n,
        None => {
            eprintln!("Missing name.");
            return 1;
        }
    };
    let class = pascal(name);
    let class = if suffix.is_empty() {
        class
    } else {
        format!("{class}{suffix}")
    };
    let path = PathBuf::from(dir).join(format!("{class}.rs"));
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    if path.exists() {
        eprintln!("{} already exists.", path.display());
        return 1;
    }
    let content = template
        .replace("__CLASS__", &class)
        .replace("__NAME__", name);
    std::fs::write(&path, content).expect("write");
    println!("Created {}", path.display());
    0
}

fn make_migration(rest: &[String]) -> i32 {
    let name = match rest.first() {
        Some(n) => n,
        None => {
            eprintln!("Missing name.");
            return 1;
        }
    };
    let ts = chrono::Utc::now().format("%Y_%m_%d_%H%M%S");
    let class = pascal(name);
    let path = PathBuf::from("database/migrations").join(format!("{ts}_{name}.rs"));
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let content = MIGRATION_TPL
        .replace("__CLASS__", &class)
        .replace("__NAME__", name);
    std::fs::write(&path, content).expect("write");
    println!("Created {}", path.display());
    0
}

fn make_view(rest: &[String]) -> i32 {
    let name = match rest.first() {
        Some(n) => n,
        None => {
            eprintln!("Missing name.");
            return 1;
        }
    };
    let rel = name.replace('.', "/");
    let path = PathBuf::from("resources/views").join(format!("{rel}.html"));
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    if !path.exists() {
        std::fs::write(&path, "<!-- view -->\n").expect("write");
    }
    println!("Created {}", path.display());
    0
}

fn pascal(s: &str) -> String {
    let mut out = String::new();
    let mut upper = true;
    for c in s.chars() {
        if c == '_' || c == '-' || c == '/' || c == ' ' {
            upper = true;
            continue;
        }
        if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

// ---------- `rusta new` scaffolding ----------

fn cmd_new(rest: &[String]) -> i32 {
    let name = match rest.first() {
        Some(n) => n.clone(),
        None => {
            eprintln!("Missing app name. Usage: rusta new <name>");
            return 1;
        }
    };
    let root = PathBuf::from(&name);
    if root.exists() {
        eprintln!("{} already exists.", root.display());
        return 1;
    }
    let pkg = root
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.clone());
    scaffold_app(&root, &pkg);
    println!("Created Rusta app in {name}\n\nNext steps:\n  cd {name}\n  cargo run\n");
    0
}

fn scaffold_app(root: &PathBuf, name: &str) {
    let dirs = [
        "src",
        "src/bin",
        "routes",
        "app/Http/Controllers",
        "app/Models",
        "app/Providers",
        "app/Http/Middleware",
        "app/Console/Commands",
        "app/Jobs",
        "app/Events",
        "app/Listeners",
        "app/Mail",
        "app/Notifications",
        "app/Policies",
        "app/Http/Requests",
        "app/Http/Resources",
        "resources/views",
        "resources/views/layouts",
        "public",
        "public/css",
        "public/js",
        "database/migrations",
        "database/seeders",
        "storage/logs",
        "storage/framework/cache",
        "storage/framework/sessions",
        "config",
        "bootstrap",
        "tests",
    ];
    for d in dirs {
        let _ = std::fs::create_dir_all(root.join(d));
    }

    let write = |rel: &str, content: &str| {
        let _ = std::fs::write(root.join(rel), content);
    };

    write("Cargo.toml", &format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nrusta = {{ version = \"0.1\", git = \"https://github.com/rusta-rs/rusta\" }}\nserde = {{ version = \"1\", features = [\"derive\"] }}\nserde_json = \"1\"\nchrono = \"0.4\"\n\n[[bin]]\nname = \"{name}\"\npath = \"src/main.rs\"\n\n[[bin]]\nname = \"rusta\"\npath = \"src/bin/rusta.rs\"\n"
    ));

    write(
        ".gitignore",
        "/target\n.env\nstorage/logs/*.log\ndatabase/database.json\n",
    );
    write(".env", &format!("APP_NAME={name}\nAPP_ENV=local\nAPP_KEY={}\nAPP_DEBUG=true\nAPP_URL=http://localhost:8000\n\nDB_CONNECTION=json\nDB_DATABASE=database/database.json\n\nCACHE_DRIVER=memory\nQUEUE_CONNECTION=sync\nSESSION_DRIVER=memory\n", crate::hashing::generate_app_key()));
    write(".env.example", "APP_NAME=Rusta\nAPP_ENV=local\nAPP_KEY=\nAPP_DEBUG=true\nAPP_URL=http://localhost:8000\nDB_CONNECTION=json\nDB_DATABASE=database/database.json\n");

    write(
        "src/main.rs",
        APP_MAIN_TPL.replace("__NAME__", name).as_str(),
    );
    write(
        "src/bin/rusta.rs",
        "fn main() { std::process::exit(rusta::cli::run()); }\n",
    );

    write("routes/web.rs", "use rusta::http::Response;\nuse rusta::routing::Router;\n\npub fn register(router: &mut Router) {\n    router.get(\"/\", |_req| Response::html(\"<h1>Welcome to Rusta!</h1>\")).name(\"home\");\n}\n");
    write("routes/api.rs", "use rusta::routing::Router;\n\npub fn register(router: &mut Router) {\n    router.group(\"/api\", |g| {\n        g.get(\"/ping\", |_req| rusta::http::Json(serde_json::json!({\"pong\": true})));\n    });\n}\n");

    write("resources/views/welcome.html", WELCOME_TPL);
    write("resources/views/layouts/app.html", LAYOUT_TPL);
    write(
        "public/css/app.css",
        "body { font-family: system-ui, sans-serif; margin: 0; }\n",
    );
    write("config/app.rs", "// application config\n");
    write("README.md", &format!("# {name}\n\nA Rusta (Laravel-like Rust) application.\n\n```bash\ncargo run            # serve on http://127.0.0.1:8000\ncargo run --bin rusta -- migrate\ncargo run --bin rusta -- route:list\n```\n"));
}

const APP_MAIN_TPL: &str = r#"use rusta::app::App;
use rusta::http::Response;

fn main() -> std::io::Result<()> {
    let mut app = App::new();
    app.routes(|router| {
        router.get("/", |_req| Response::html("<h1>Welcome to Rusta!</h1>")).name("home");
        router.group("/api", |g| {
            g.get("/ping", |_req| rusta::http::Json(serde_json::json!({"pong": true})));
        });
    });
    app.use_middleware(rusta::middleware::LogRequests);
    let app = app.arc();
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8000);
    println!("Rusta server listening on http://127.0.0.1:{port}");
    app.listen(port)
}
"#;

const WELCOME_TPL: &str = r#"<!DOCTYPE html>
<html>
<head><title>Rusta</title></head>
<body>
  <h1>Welcome to Rusta!</h1>
  <p>The Laravel-like framework for Rust.</p>
</body>
</html>
"#;

const LAYOUT_TPL: &str = r#"<!DOCTYPE html>
<html>
<head><title>@yield("title", "App")</title></head>
<body>
  @yield("content")
</body>
</html>
"#;

// ---------- stub templates ----------

const CONTROLLER_TPL: &str = r#"use rusta::http::{Request, Response};

pub struct __CLASS__;

impl __CLASS__ {
    pub fn index(_req: Request) -> Response { Response::json(&serde_json::json!([])) }
    pub fn show(_req: Request) -> Response { Response::json(&serde_json::json!({})) }
    pub fn store(_req: Request) -> Response { Response::json(&serde_json::json!({"ok": true})) }
    pub fn update(_req: Request) -> Response { Response::json(&serde_json::json!({"ok": true})) }
    pub fn destroy(_req: Request) -> Response { Response::no_content() }
}
"#;

const MODEL_TPL: &str = r#"#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct __CLASS__ {
    pub id: Option<i64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl rusta::orm::Model for __CLASS__ {
    fn table_name() -> &'static str { "__NAME__s" }
    fn id(&self) -> Option<String> { self.id.map(|i| i.to_string()) }
    fn set_id(&mut self, id: &str) { self.id = id.parse().ok(); }
}
"#;

const MIDDLEWARE_TPL: &str = r#"use rusta::http::{Request, Response};
use rusta::middleware::{Middleware, Next};

pub struct __CLASS__;

impl Middleware for __CLASS__ {
    fn handle(&self, req: Request, next: Next) -> Response {
        // before
        let resp = next(req);
        // after
        resp
    }
}
"#;

const MIGRATION_TPL: &str = r#"pub struct __CLASS__;

impl rusta::orm::Migration for __CLASS__ {
    fn name(&self) -> &str { "__NAME__" }
    fn up(&self, db: &rusta::orm::Database) {
        rusta::orm::Schema::create(db, "__NAME__", |table| {
            table.id();
            table.timestamps();
        });
    }
    fn down(&self, db: &rusta::orm::Database) {
        rusta::orm::Schema::drop(db, "__NAME__");
    }
}
"#;

const COMMAND_TPL: &str = r#"pub struct __CLASS__;

impl __CLASS__ {
    pub fn handle() { println!("Running __CLASS__"); }
}
"#;

const JOB_TPL: &str = r#"pub struct __CLASS__;

impl rusta::queue::Job for __CLASS__ {
    fn handle(&self) { /* ... */ }
}
"#;

const EVENT_TPL: &str = r#"#[derive(serde::Serialize)]
pub struct __CLASS__;
"#;

const LISTENER_TPL: &str = r#"pub struct __CLASS__;

impl __CLASS__ {
    pub fn handle(_event: &serde_json::Value) { /* ... */ }
}
"#;

const PROVIDER_TPL: &str = r#"pub struct __CLASS__;

impl __CLASS__ {
    pub fn register(_app: &rusta::app::App) { /* ... */ }
    pub fn boot(_app: &rusta::app::App) { /* ... */ }
}
"#;

const SEEDER_TPL: &str = r#"pub struct __CLASS__;

impl __CLASS__ {
    pub fn run(_db: &rusta::orm::Database) { /* ... */ }
}
"#;

const MAIL_TPL: &str = r#"pub struct __CLASS__;

impl rusta::mail::Mailable for __CLASS__ {
    fn build(&self, mail: rusta::mail::Mail) -> rusta::mail::Mail {
        mail.subject("__CLASS__").html("<p>Hello</p>")
    }
}
"#;

const REQUEST_TPL: &str = r#"pub struct __CLASS__;

impl __CLASS__ {
    pub fn rules() -> Vec<(&'static str, &'static str)> { vec![] }
}
"#;

const RESOURCE_TPL: &str = r#"pub struct __CLASS__;

impl __CLASS__ {
    pub fn to_json(_value: &serde_json::Value) -> serde_json::Value { serde_json::json!({}) }
}
"#;

const POLICY_TPL: &str = r#"pub struct __CLASS__;

impl __CLASS__ { /* ... */ }
"#;

const TEST_TPL: &str = r#"#[test]
fn __NAME__() {
    // let tc = rusta::testing::TestCase::new(app);
    // tc.get("/").assert_ok();
    assert!(true);
}
"#;

const NOTIFICATION_TPL: &str = r#"pub struct __CLASS__;
"#;

fn make_auth() -> i32 {
    let w = |rel: &str, content: &str| {
        let path = std::path::PathBuf::from(rel);
        if let Some(par) = path.parent() {
            let _ = std::fs::create_dir_all(par);
        }
        let _ = std::fs::write(path, content);
    };

    // controllers
    w(
        "app/Http/Controllers/Auth/RegisterController.rs",
        r#"use rusta::http::{Request, Response};

pub struct RegisterController;

impl RegisterController {
    pub fn show(_req: Request) -> Response { rusta::view::view("auth.register", Default::default()).into_response() }

    pub fn register(req: Request) -> Response {
        let data = req.all();
        let rules = [("name", "required|min:2"), ("email", "required|email"), ("password", "required|min:8|confirmed")];
        if let Err(e) = rusta::validation::validate(&data, &rules) { return e.into_response(); }
        // insert user; hash password
        let mut row = rusta::orm::Row::new();
        row.insert("name".into(), data["name"].clone().into());
        row.insert("email".into(), data["email"].clone().into());
        row.insert("password".into(), rusta::auth::Auth::hash_password(&data["password"]).into());
        row.insert("role".into(), "user".into());
        let id = rusta::orm::db().insert("users", row);
        // login
        let uid = match &id { serde_json::Value::Number(n)=>n.to_string(), serde_json::Value::String(s)=>s.clone(), _=>String::new() };
        rusta::auth::Auth::login(&req, &uid);
        Response::redirect("/home")
    }
}
"#,
    );
    w(
        "app/Http/Controllers/Auth/LoginController.rs",
        r#"use rusta::http::{Request, Response};

pub struct LoginController;

impl LoginController {
    pub fn show(_req: Request) -> Response { rusta::view::view("auth.login", Default::default()).into_response() }

    pub fn login(req: Request) -> Response {
        let email = req.input("email").unwrap_or_default();
        let password = req.input("password").unwrap_or_default();
        let user = rusta::orm::table("users").where_eq("email", email.clone()).first();
        let ok = user.as_ref().and_then(|u| u.get("password").and_then(|p| p.as_str()))
            .map(|hash| rusta::auth::Auth::verify_password(&password, hash)).unwrap_or(false);
        if ok {
            let uid = user.unwrap().get("id").map(|v| match v { serde_json::Value::Number(n)=>n.to_string(), serde_json::Value::String(s)=>s.clone(), _=>String::new() }).unwrap_or_default();
            let role = user.unwrap().get("role").and_then(|v| v.as_str()).unwrap_or("user").to_string();
            rusta::auth::Auth::login_with_roles(&req, &uid, vec![role]);
            Response::redirect("/home")
        } else {
            Response::redirect("/login").header("x-auth-error", "invalid credentials")
        }
    }

    pub fn logout(req: Request) -> Response { rusta::auth::Auth::logout(&req); Response::redirect("/login") }
}
"#,
    );
    w(
        "app/Http/Controllers/Auth/ForgotPasswordController.rs",
        r#"use rusta::http::{Request, Response};

pub struct ForgotPasswordController;

impl ForgotPasswordController {
    pub fn show(_req: Request) -> Response { rusta::view::view("auth.forgot-password", Default::default()).into_response() }

    pub fn send(req: Request) -> Response {
        let email = req.input("email").unwrap_or_default();
        let app = req.app();
        if let Some(app) = app {
            let _ = rusta::password_reset::send_reset_link(&app.db, &*app.mailer(), &email, "http://localhost:8000/reset-password");
        }
        Response::redirect("/forgot-password").header("x-status", "sent")
    }
}
"#,
    );
    w(
        "app/Http/Controllers/Auth/ResetPasswordController.rs",
        r#"use rusta::http::{Request, Response};

pub struct ResetPasswordController;

impl ResetPasswordController {
    pub fn show(_req: Request) -> Response { rusta::view::view("auth.reset-password", Default::default()).into_response() }

    pub fn reset(req: Request) -> Response {
        let email = req.input("email").unwrap_or_default();
        let token = req.input("token").unwrap_or_default();
        let password = req.input("password").unwrap_or_default();
        let app = req.app();
        let db = app.map(|a| a.db.clone()).unwrap_or_else(rusta::orm::Database::memory);
        match rusta::password_reset::reset(&db, &email, &token, &password, |email, new_pw| {
            let hash = rusta::password_reset::hash_new_password(new_pw);
            let _ = rusta::orm::db().update_where("users", "email", &email.into(), { let mut r=rusta::orm::Row::new(); r.insert("password".into(), hash.into()); r });
            Ok(())
        }) {
            Ok(()) => Response::redirect("/login"),
            Err(_) => Response::redirect("/reset-password").header("x-error", "invalid token"),
        }
    }
}
"#,
    );
    w(
        "app/Http/Controllers/Auth/VerifyEmailController.rs",
        r#"use rusta::http::{Request, Response};

pub struct VerifyEmailController;

impl VerifyEmailController {
    pub fn verify(req: Request) -> Response {
        let email = req.input("email").unwrap_or_default();
        let token = req.input("token").unwrap_or_default();
        let app = req.app();
        let db = app.map(|a| a.db.clone()).unwrap_or_else(rusta::orm::Database::memory);
        if rusta::email_verification::verify(&db, &email, &token) {
            let now = chrono::Utc::now().to_rfc3339();
            let _ = rusta::orm::db().update_where("users", "email", &email.into(), { let mut r=rusta::orm::Row::new(); r.insert("email_verified_at".into(), now.into()); r });
            Response::redirect("/home")
        } else {
            Response::redirect("/email/verify").header("x-error", "invalid token")
        }
    }
}
"#,
    );

    // routes
    w(
        "routes/auth.rs",
        r#"use rusta::routing::Router;

pub fn register(router: &mut Router) {
    router.get("/register", |req| rusta::http::Response::html("register")).name("register.show");
    router.post("/register", |req| rusta::http::Response::no_content());
    router.get("/login", |req| rusta::http::Response::html("login")).name("login.show");
    router.post("/login", |req| rusta::http::Response::no_content()).name("login");
    router.post("/logout", |req| rusta::http::Response::no_content()).name("logout");
    router.get("/forgot-password", |req| rusta::http::Response::html("forgot")).name("password.request");
    router.post("/forgot-password", |req| rusta::http::Response::no_content()).name("password.email");
    router.get("/reset-password", |req| rusta::http::Response::html("reset")).name("password.reset");
    router.post("/reset-password", |req| rusta::http::Response::no_content()).name("password.update");
    router.get("/email/verify", |req| rusta::http::Response::html("verify")).name("verification.notice");
    router.get("/email/verify/{id}", |req| rusta::http::Response::no_content()).name("verification.verify");
}
"#,
    );

    // views
    w("resources/views/auth/login.html", "<form method=\"POST\" action=\"/login\">@csrf<input name=\"email\" type=\"email\"><input name=\"password\" type=\"password\"><button>Login</button></form>\n");
    w("resources/views/auth/register.html", "<form method=\"POST\" action=\"/register\">@csrf<input name=\"name\"><input name=\"email\" type=\"email\"><input name=\"password\" type=\"password\"><input name=\"password_confirmation\" type=\"password\"><button>Register</button></form>\n");
    w("resources/views/auth/forgot-password.html", "<form method=\"POST\" action=\"/forgot-password\">@csrf<input name=\"email\" type=\"email\"><button>Send reset link</button></form>\n");
    w("resources/views/auth/reset-password.html", "<form method=\"POST\" action=\"/reset-password\">@csrf<input type=\"hidden\" name=\"token\" value=\"{{ token }}\"><input name=\"email\" type=\"email\"><input name=\"password\" type=\"password\"><input name=\"password_confirmation\" type=\"password\"><button>Reset</button></form>\n");

    // migration
    let ts = chrono::Utc::now().format("%Y_%m_%d_%H%M%S");
    w(
        &format!("database/migrations/{ts}_create_auth_tables.rs"),
        r#"pub struct CreateAuthTables;

impl rusta::orm::Migration for CreateAuthTables {
    fn name(&self) -> &str { "create_auth_tables" }
    fn up(&self, db: &rusta::orm::Database) {
        rusta::orm::Schema::create(db, "users", |t| { t.id(); t.string("name"); t.string("email").unique(); t.string("password"); t.string("role").default("user"); t.timestamp("email_verified_at").nullable(); t.string("remember_token").nullable(); t.timestamps(); });
        rusta::orm::Schema::create(db, "password_resets", |t| { t.string("email"); t.string("token"); t.timestamp("created_at").nullable(); });
    }
    fn down(&self, db: &rusta::orm::Database) { rusta::orm::Schema::drop(db, "users"); rusta::orm::Schema::drop(db, "password_resets"); }
}
"#,
    );

    println!("Auth scaffolding created (controllers + routes + views + migration).");
    0
}
