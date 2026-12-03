# Rusta

**Rusta** is a Laravel-like web framework for Rust. Familiar conventions, batteries included, no external services required.

> Laravel's ergonomics, Rust's safety and performance.

```rust
use rusta::app::App;
use rusta::http::Response;

fn main() -> std::io::Result<()> {
    let mut app = App::new();
    app.routes(|r| {
        r.get("/", |_req| Response::html("<h1>Hello, Rusta!</h1>")).name("home");
        r.get("/api/user/{id}", |req| {
            rusta::http::Json(serde_json::json!({ "id": req.param("id") }))
        });
    });
    let app = app.arc();
    app.listen(8000)
}
```

## Features

- **Routing** — `GET/POST/PUT/PATCH/DELETE/OPTIONS`, `{param}`, `{param?}`, wildcards `*`/`{*name}`, route groups + prefixes, named routes + URL generation, fallback, `resource` controllers, method override.
- **Middleware** — global + per-route `handle(req, next)`, built-ins: `Cors`, `LogRequests`, `Throttle`, `Authenticate`, `VerifyCsrfToken`, `StartSession`, `ForceHttps`, `TrimStrings`, `ConvertEmptyStringsToNull`.
- **Service container** — `bind`, `singleton`, `instance`, `make`, `alias`, `forget`.
- **Configuration** — `.env` + `.env.local`, `config.get`, `env()`, typed getters.
- **Eloquent-style ORM** — `Model`, `query()`, `find`, `where_*`, `order_by`, `paginate`, `insert`, `save`, `delete`, `create`, relations-ready, timestamps, **soft deletes**, **relations** (`has_one`, `has_many`, `belongs_to`, `belongs_to_many`, `attach`/`detach`); **query builder**; **migrations** (`Schema`, `Blueprint`, `Migration`, `Migrator`, `migrate`, `migrate:rollback`, `migrate:fresh`); built-in **JSON document database** + in-memory (no external server).
- **Blade-like templating** — `{{ expr }}` (escaped), `{!! expr !!}` (raw), `{{-- comments --}}`, `@if/@elseif/@else`, `@unless`, `@isset`, `@empty`, `@foreach`, `@for`, `@while`, `@extends`, `@section`, `@yield`, `@include`, `@csrf`, `@method`, `@json`, `@verbatim`, `@json`, dot access, `??`, comparisons.
- **Validation** — `required`, `nullable`, `string`, `numeric`, `integer`, `boolean`, `email`, `url`, `ip`, `alpha`, `alpha_num`, `alpha_dash`, `min`, `max`, `between`, `size`, `in`, `not_in`, `confirmed`, `same`, `different`, `date`, `regex`, `starts_with`, `ends_with`, `json`, `uuid`, `required_if`, 422 responses.
- **Sessions** — memory + file drivers, flash, regenerate.
- **CSRF** — `@csrf`, `_token`, `X-CSRF-TOKEN`, `X-XSRF-TOKEN`, `VerifyCsrfToken`.
- **Auth** — `Auth::login/logout/check/id`, `attempt`, `Authenticatable`, password verification, personal access tokens, **remember-me**, **roles + permissions**, **`Gate` + `Policy`**, `Auth::can/authorize`, `RequireRole`/`RequirePermission`/`Authorize` middleware, **password reset** (`Password::send_reset_link`/`reset`, hashed tokens, TTL), **email verification** (`MustVerifyEmail`, tokens), `make:auth` scaffolding.
- **Hashing** — PBKDF2-HMAC-SHA256 `hash_password`/`verify_password`, SHA-256, HMAC, `generate_app_key`, secure random.
- **Events** — `listen`, `dispatch`, `Event`.
- **Notifications** — `Notification`, `Notifiable`, `mail` + `database` channels, unread, mark-read.
- **Queues** — `Job`, `dispatch`, `queue:work`, sync + async drivers.
- **Cache** — memory + file, `get/put/forget/remember/forever/has/increment`, TTL.
- **Mail** — `Mailable`, `Mailer`, `LogMailer`, `NullMailer`, minimal SMTP.
- **Scheduler** — 5-field cron, `every_minute`, `hourly`, `daily`, `daily_at`, `weekly`, `monthly`, `schedule:run`.
- **Logging** — levels, stderr + file.
- **API resources** — `JsonResource`, `ResourceCollection`, `data`-wrapped responses.
- **Seeding** — `Seeder`, `db:seed`.
- **Testing** — `TestCase`, `TestResponse` assertions (`assert_ok`, `assert_status`, `assert_see`, `assert_json`, `assert_redirect`, `assert_header`).
- **Static files** — serves `public/`, MIME types, traversal protection.
- **Artisan-style CLI** (`rusta`) — see below.

## CLI

```bash
rusta new myapp                 # scaffold an app
rusta serve --port 8000         # serve
rusta route:list                # list routes
rusta migrate                   # run migrations
rusta migrate:rollback
rusta migrate:fresh
rusta migrate:status
rusta db:seed
rusta make:controller Name
rusta make:model Name
rusta make:migration create_users_table
rusta make:middleware Name
rusta make:command Name
rusta make:job Name
rusta make:event Name
rusta make:listener Name
rusta make:provider Name
rusta make:seeder Name
rusta make:mail Name
rusta make:request Name
rusta make:resource Name
rusta make:policy Name
rusta make:view name
rusta make:test Name
rusta make:notification Name
rusta key:generate
rusta cache:clear
rusta view:clear
rusta config:cache
rusta optimize
rusta queue:work
rusta schedule:run
rusta schedule:list
rusta tinker
rusta test
rusta version
rusta help
```

Inside an app, `src/bin/rusta.rs` calls `rusta::cli::run()`. Use `rusta::cli::run_app(app)` to expose app routes/migrations to the CLI.

## ORM example

```rust
use rusta::orm::{Database, Model, Schema};

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct User { id: Option<i64>, name: String, email: String,
              created_at: Option<String>, updated_at: Option<String> }

impl rusta::orm::Model for User {
    fn table_name() -> &'static str { "users" }
    fn id(&self) -> Option<String> { self.id.map(|i| i.to_string()) }
    fn set_id(&mut self, id: &str) { self.id = id.parse().ok(); }
}

let db = Database::memory(); // or Database::json_file("database/database.json")
Schema::create(&db, "users", |t| { t.id(); t.string("name"); t.string("email").unique(); t.timestamps(); });

let mut u = User { name: "Alice".into(), email: "a@x.com".into(), ..Default::default() };
u.save();
let user = User::find(u.id.unwrap());
let page = User::query().where_eq("name", "Alice").paginate(15, 1);
```

## Middleware example

```rust
use rusta::http::{Request, Response};
use rusta::middleware::{Middleware, Next};

struct AddHeader;
impl Middleware for AddHeader {
    fn handle(&self, req: Request, next: Next) -> Response {
        let mut r = next(req);
        r.headers.set("x-my-header", "hello");
        r
    }
}
```

## Blade example

```blade
@extends("layouts.app")

@section("title", "Dashboard")

@section("content")
  <h1>Hello, {{ user.name }}!</h1>
  @if(user.admin)<span class="badge">admin</span>@endif
  <ul>
    @foreach(items as item)
      <li>{{ loop.index }}: {{ item.name }}</li>
    @endforeach
  </ul>
  <form method="POST" action="/users">@csrf ... </form>
@endsection
```

## Running

```bash
cargo run            # serve
cargo test           # tests
cargo run --example hello
```

## License

MIT.
