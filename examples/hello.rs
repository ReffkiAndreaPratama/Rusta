//! `cargo run --example hello` then `curl http://127.0.0.1:8000/`
use rusta::app::App;
use rusta::http::{Json, Response};
use rusta::middleware::{Cors, LogRequests, StartSession, VerifyCsrfToken};

fn main() -> std::io::Result<()> {
    let mut app = App::new();
    app.routes(|r| {
        r.get("/", |_req| Response::html("<h1>Hello, Rusta!</h1>"))
            .name("home");

        r.get("/api/user/{id}", |req| {
            Json(serde_json::json!({ "id": req.param("id"), "name": "Rusta" }))
        });

        r.get("/time", |_req| {
            Json(serde_json::json!({"now": chrono::Utc::now().to_rfc3339()}))
        });

        r.group("/api", |g| {
            g.use_middleware(Cors::default());
            g.get("/ping", |_req| Json(serde_json::json!({"pong": true})));
        });
    });
    app.use_middleware(LogRequests);
    app.use_middleware(StartSession);
    app.use_middleware(VerifyCsrfToken); // safe: only enforced on POST/PUT/PATCH/DELETE

    let app = app.arc();
    app.listen(8000)
}
