use std::sync::Arc;

use rusta::app::App;
use rusta::http::{Method, Request, Response};
use rusta::orm::{Database, Model, Row, Schema};
use rusta::routing::match_pattern;
use rusta::testing::TestCase;
use rusta::validation::validate;

// ---------- routing ----------

#[test]
fn route_pattern_matching() {
    let p = match_pattern("/users/{id}", "/users/42").unwrap();
    assert_eq!(p.get("id").unwrap(), "42");
    assert!(match_pattern("/users/{id}", "/users/42/posts").is_none());
    assert!(match_pattern("/users/*", "/users/42/posts").is_some());
    let w = match_pattern("/files/{path*}", "/files/a/b/c").unwrap();
    assert_eq!(w.get("path").unwrap(), "a/b/c");
    let opt = match_pattern("/page/{n?}", "/page").unwrap();
    assert!(!opt.contains_key("n"));
    let opt2 = match_pattern("/page/{n?}", "/page/3").unwrap();
    assert_eq!(opt2.get("n").unwrap(), "3");
}

#[test]
fn app_routes_and_middleware() {
    let mut app = App::new();
    app.set_db(Database::memory());
    app.routes(|r| {
        r.get("/", |_req| Response::html("<h1>hi</h1>"))
            .name("home");
        r.get("/users/{id}", |req| {
            Response::json(&serde_json::json!({"id": req.param("id")}))
        });
        r.group("/api", |g| {
            g.get("/ping", |_req| {
                rusta::http::Json(serde_json::json!({"pong": true}))
            });
        });
    });
    let app = app.arc();
    let tc = TestCase::new(app);

    tc.get("/").assert_ok().assert_see("hi");
    tc.get("/users/7")
        .assert_ok()
        .assert_json("id", &serde_json::json!("7"));
    tc.get("/api/ping")
        .assert_ok()
        .assert_json("pong", &serde_json::json!(true));
    tc.get("/nope").assert_status(404);
    tc.post("/", b"").assert_status(405);
}

#[test]
fn post_json_and_validation() {
    let mut app = App::new();
    app.set_db(Database::memory());
    app.routes(|r| {
        r.post("/users", |req| {
            let data = req.json();
            let rules = [("name", "required|min:2"), ("email", "required|email")];
            match rusta::validation::validate_json(&data, &rules) {
                Ok(()) => Response::json_status(201, &data),
                Err(e) => e.into_response(),
            }
        });
    });
    let app = app.arc();
    let tc = TestCase::new(app);
    tc.post_json(
        "/users",
        &serde_json::json!({"name":"Al","email":"a@b.com"}),
    )
    .assert_status(201);
    tc.post_json("/users", &serde_json::json!({"name":"A","email":"nope"}))
        .assert_status(422);
}

// ---------- ORM ----------

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct User {
    id: Option<i64>,
    name: String,
    email: String,
    created_at: Option<String>,
    updated_at: Option<String>,
}

impl Model for User {
    fn table_name() -> &'static str {
        "users"
    }
    fn id(&self) -> Option<String> {
        self.id.map(|i| i.to_string())
    }
    fn set_id(&mut self, id: &str) {
        self.id = id.parse().ok();
    }
}

#[test]
fn orm_model_crud() {
    let db = Database::memory();
    rusta::orm::set_global_db(db.clone());
    Schema::create(&db, "users", |t| {
        t.id();
        t.string("name");
        t.string("email");
        t.timestamps();
    });

    let mut u = User {
        name: "Alice".into(),
        email: "a@x.com".into(),
        ..Default::default()
    };
    u.save();
    assert!(u.id.is_some());

    let found = User::find(u.id.unwrap()).unwrap();
    assert_eq!(found.name, "Alice");

    assert_eq!(User::count(), 1);
    assert_eq!(User::where_eq("name", "Alice").len(), 1);

    // update
    let mut found = found;
    found.name = "Alicia".into();
    found.save();
    assert_eq!(User::find(found.id.unwrap()).unwrap().name, "Alicia");

    // query builder
    let rows = rusta::orm::table("users")
        .where_eq("email", "a@x.com")
        .get();
    assert_eq!(rows.len(), 1);

    // delete
    found.delete();
    assert_eq!(User::count(), 0);
}

#[test]
fn migrations() {
    let db = Database::memory();
    let migrator = rusta::orm::Migrator::new(&db);
    let migrator = migrator.register(CreateUsers);
    struct CreateUsers;
    impl rusta::orm::Migration for CreateUsers {
        fn name(&self) -> &str {
            "2024_01_01_000000_create_users_table"
        }
        fn up(&self, db: &Database) {
            Schema::create(db, "users", |t| {
                t.id();
                t.string("name");
            });
        }
        fn down(&self, db: &Database) {
            Schema::drop(db, "users");
        }
    }
    let ran = migrator.migrate();
    assert_eq!(ran.len(), 1);
    assert!(db.has_table("users"));
    assert_eq!(migrator.applied_migrations().len(), 1);
}

// ---------- view ----------

#[test]
fn blade_rendering() {
    let mut data = rusta::view::Scope::new();
    data.insert("name".into(), "World".into());
    data.insert("items".into(), serde_json::json!(["a", "b", "c"]));
    let root = std::path::PathBuf::from("/tmp/opencode/nonexistent");

    let s = rusta::view::render_string("Hello {{ name }}!", &data, &root);
    assert_eq!(s, "Hello World!");

    let s = rusta::view::render_string("{{ name }}", &data, &root);
    assert_eq!(s, "World");

    let s = rusta::view::render_string("@if(name == \"World\")Y@else N@endif", &data, &root);
    assert_eq!(s, "Y");

    let s =
        rusta::view::render_string("@foreach(items as item){{ item }}@endforeach", &data, &root);
    assert_eq!(s, "abc");

    // escaping
    let mut d2 = rusta::view::Scope::new();
    d2.insert("x".into(), "<b>".into());
    assert_eq!(
        rusta::view::render_string("{{ x }}", &d2, &root),
        "&lt;b&gt;"
    );
    assert_eq!(rusta::view::render_string("{!! x !!}", &d2, &root), "<b>");
}

// ---------- validation ----------

#[test]
fn validation_rules() {
    let mut data = std::collections::HashMap::new();
    data.insert("name".into(), "A".into());
    data.insert("email".into(), "not-an-email".into());
    data.insert("age".into(), "x".into());
    let err = validate(
        &data,
        &[
            ("name", "required|min:2"),
            ("email", "required|email"),
            ("age", "integer"),
        ],
    )
    .unwrap_err();
    assert!(err.has("name"));
    assert!(err.has("email"));
    assert!(err.has("age"));
}

// ---------- hashing / auth ----------

#[test]
fn password_hashing() {
    let hash = rusta::hashing::hash_password("secret");
    assert!(rusta::hashing::verify_password("secret", &hash));
    assert!(!rusta::hashing::verify_password("wrong", &hash));
}

// ---------- events / queue / cache ----------

#[test]
fn events_and_cache() {
    let app = App::new().arc();
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    app.events.listen("user.created", |_payload| {
        COUNT.fetch_add(1, Ordering::SeqCst);
    });
    app.event("user.created", &serde_json::json!({"id":1}));
    app.event("user.created", &serde_json::json!({"id":2}));
    assert_eq!(COUNT.load(Ordering::SeqCst), 2);

    app.cache.put("k", "v", 60);
    assert_eq!(app.cache.get("k").as_deref(), Some("v"));
    assert_eq!(
        app.cache.remember("k2", 60, || "computed".into()),
        "computed"
    );
    assert_eq!(app.cache.get("k2").as_deref(), Some("computed"));
}

#[test]
fn queue_sync() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static RAN: AtomicUsize = AtomicUsize::new(0);
    struct MyJob;
    impl rusta::queue::Job for MyJob {
        fn handle(&self) {
            RAN.fetch_add(1, Ordering::SeqCst);
        }
    }
    let app = App::new().arc();
    app.dispatch(MyJob);
    assert_eq!(RAN.load(Ordering::SeqCst), 1);
}

// ---------- static file & method override handled by app ----------

#[test]
fn request_input_and_query() {
    let mut req = Request::new(Method::Post, "/path?a=1&b=two");
    req.body = b"name=Rusta&c=3".to_vec();
    req.headers
        .set("content-type", "application/x-www-form-urlencoded");
    assert_eq!(req.query.get("a").unwrap(), "1");
    assert_eq!(req.input("b").unwrap(), "two");
    assert_eq!(req.input("name").unwrap(), "Rusta");
    assert_eq!(req.input("c").unwrap(), "3");
}

#[test]
fn json_body() {
    let mut req = Request::new(Method::Post, "/");
    req.body = br#"{"user":{"name":"X"},"n":5}"#.to_vec();
    req.headers.set("content-type", "application/json");
    assert_eq!(req.input("n").unwrap(), "5");
    assert_eq!(req.input("user.name").unwrap(), "X");
    assert_eq!(req.json().get("user").unwrap().get("name").unwrap(), "X");
}

// ---------- container ----------

#[test]
fn service_container() {
    let app = App::new();
    app.bind("greeting", |_| {
        Arc::new("hello".to_string()) as Arc<dyn std::any::Any + Send + Sync>
    });
    let g: Arc<String> = app.make("greeting").unwrap();
    assert_eq!(&*g, "hello");
    assert!(app.container.bound("greeting"));
}

// unused import guard
#[allow(dead_code)]
fn _row(_r: Row) {}

// ---------- authorization / roles ----------

#[allow(dead_code)]
struct Member {
    id: String,
    roles: Vec<String>,
    permissions: Vec<String>,
}
impl rusta::auth::Authenticatable for Member {
    fn auth_id(&self) -> String {
        self.id.clone()
    }
    fn roles(&self) -> Vec<String> {
        self.roles.clone()
    }
    fn permissions(&self) -> Vec<String> {
        self.permissions.clone()
    }
}

#[test]
fn roles_and_permissions() {
    let mut app = App::new();
    app.set_db(Database::memory());
    app.routes(|r| {
        r.get("/who", |req| {
            let ctx = rusta::authorization::context_from(&req);
            rusta::http::Json(serde_json::json!({
                "check": rusta::auth::Auth::check(&req),
                "is_admin": rusta::auth::Auth::is_admin(&req),
                "roles": ctx.roles,
            }))
        });
        r.get("/admin", |req| {
            if rusta::auth::Auth::has_role(&req, "admin") {
                Response::html("admin")
            } else {
                Response::error(403, "no")
            }
        });
    });
    let app = app.arc();

    // gate
    app.gate.define("update-post", |ctx, _| {
        ctx.has_permission("posts.update") || ctx.has_role("admin")
    });
    let admin = rusta::authorization::AuthContext {
        user_id: Some("1".into()),
        roles: vec!["admin".into()],
        ..Default::default()
    };
    assert!(app
        .gate
        .allows(&admin, "update-post", &serde_json::Value::Null));
    let guest = rusta::authorization::AuthContext::guest();
    assert!(app
        .gate
        .denies(&guest, "update-post", &serde_json::Value::Null));
    assert!(guest.has_permission("x") == false);
    assert!(admin.has_permission("anything")); // admin implies all
    assert!(rusta::authorization::wildcard_match(
        "users.*",
        "users.delete"
    ));

    // login user with roles + check via request
    let tc = TestCase::new(app.clone());
    // simulate logged-in admin by manually constructing request attributes isn't via TestCase; use session:
    // simpler: gate already tested. test guest 403:
    tc.get("/admin").assert_status(403);
}

#[test]
fn password_reset_tokens() {
    let db = Database::memory();
    let token = rusta::password_reset::create_token(&db, "a@b.com");
    assert!(rusta::password_reset::verify_token(&db, "a@b.com", &token));
    assert!(!rusta::password_reset::verify_token(
        &db, "a@b.com", "wrong"
    ));
    assert!(!rusta::password_reset::verify_token(&db, "x@y.com", &token));

    let ok =
        rusta::password_reset::reset(&db, "a@b.com", &token, "newsecret", |_email, _pw| Ok(()));
    assert!(ok.is_ok());
    // token consumed
    assert!(!rusta::password_reset::verify_token(&db, "a@b.com", &token));
}

#[test]
fn email_verification_tokens() {
    let db = Database::memory();
    let token = rusta::email_verification::create_verification(&db, "a@b.com");
    assert!(rusta::email_verification::verify(&db, "a@b.com", &token));
    assert!(!rusta::email_verification::verify(&db, "a@b.com", &token)); // consumed
}

#[test]
fn authenticatable_roles() {
    use rusta::auth::Authenticatable;
    let m = Member {
        id: "1".into(),
        roles: vec!["editor".into()],
        permissions: vec!["posts.create".into()],
    };
    assert!(m.roles().contains(&"editor".to_string()));
    assert!(m.permissions().contains(&"posts.create".to_string()));
    assert_eq!(m.auth_id(), "1");
}

// ---------- soft deletes / relations ----------

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Post {
    id: Option<i64>,
    user_id: Option<i64>,
    title: String,
    deleted_at: Option<String>,
    created_at: Option<String>,
    updated_at: Option<String>,
}
impl rusta::orm::Model for Post {
    fn table_name() -> &'static str {
        "posts"
    }
    fn id(&self) -> Option<String> {
        self.id.map(|i| i.to_string())
    }
    fn set_id(&mut self, id: &str) {
        self.id = id.parse().ok();
    }
    fn soft_deletes() -> bool {
        true
    }
}

#[test]
fn soft_deletes() {
    let db = Database::memory();
    rusta::orm::set_global_db(db.clone());
    rusta::orm::Schema::create(&db, "posts", |t| {
        t.id();
        t.integer("user_id").nullable();
        t.string("title");
        t.timestamp("deleted_at").nullable();
        t.timestamps();
    });
    let mut p = Post {
        title: "hello".into(),
        ..Default::default()
    };
    p.save();
    assert_eq!(Post::count(), 1);
    p.delete();
    assert_eq!(Post::count(), 0); // hidden
    assert_eq!(Post::with_trashed().count(), 1);
    assert_eq!(Post::only_trashed().count(), 1);
    p.restore();
    assert_eq!(Post::count(), 1);
    p.delete();
    p.force_delete();
    assert_eq!(Post::with_trashed().count(), 0);
}

#[test]
fn relations() {
    let db = Database::memory();
    rusta::orm::set_global_db(db.clone());
    rusta::orm::Schema::create(&db, "users", |t| {
        t.id();
        t.string("name");
    });
    rusta::orm::Schema::create(&db, "posts", |t| {
        t.id();
        t.integer("user_id").nullable();
        t.string("title");
        t.timestamp("deleted_at").nullable();
        t.timestamps();
    });
    // user
    let mut u = User {
        name: "A".into(),
        email: "a@x".into(),
        ..Default::default()
    };
    u.save();
    let uid = u.id.unwrap();
    let mut p = Post {
        user_id: Some(uid),
        title: "t".into(),
        ..Default::default()
    };
    p.save();
    let posts: Vec<Post> = rusta::orm::has_many::<User, Post>(&u, "user_id");
    assert_eq!(posts.len(), 1);
    let owner: Option<User> = rusta::orm::belongs_to::<Post, User>(&p, "user_id");
    assert_eq!(owner.unwrap().name, "A");
}

// ---------- notifications ----------

struct WelcomeMail;
impl rusta::notifications::Notification for WelcomeMail {
    fn channels(&self) -> Vec<String> {
        vec!["mail".into(), "database".into()]
    }
    fn to_mail(&self, _n: &dyn rusta::notifications::Notifiable) -> rusta::mail::Mail {
        rusta::mail::Mail::new().subject("Welcome").text("hi")
    }
    fn to_database(&self, _n: &dyn rusta::notifications::Notifiable) -> serde_json::Value {
        serde_json::json!({"msg":"welcome"})
    }
}

struct Recipient;
impl rusta::notifications::Notifiable for Recipient {
    fn notifiable_id(&self) -> String {
        "1".into()
    }
    fn route_email(&self) -> Option<String> {
        Some("a@b.com".into())
    }
}

#[test]
fn notifications() {
    let db = Database::memory();
    let mailer = rusta::mail::NullMailer;
    rusta::notifications::send(&db, &mailer, &Recipient, &WelcomeMail).unwrap();
    assert_eq!(rusta::notifications::unread_count(&db, "1"), 1);
}

// ---------- seeder + resource ----------

#[test]
fn seeder_runs() {
    let db = Database::memory();
    let db_arc = db.clone();
    rusta::orm::set_global_db(db.clone());
    rusta::orm::Schema::create(&db, "users", |t| {
        t.id();
        t.string("name");
    });
    let seeders: Vec<Box<dyn rusta::seeder::Seeder>> =
        vec![Box::new(rusta::seeder::FnSeeder(move |d| {
            let mut r = rusta::orm::Row::new();
            r.insert("name".into(), "seed".into());
            d.insert("users", r);
        }))];
    let ran = rusta::seeder::seed(&db_arc, &seeders);
    assert_eq!(ran.len(), 1);
    assert_eq!(db.count("users"), 1);
}

struct UserResource(rusta::serde_json::Value);
impl rusta::resource::JsonResource for UserResource {
    fn to_json(&self) -> rusta::serde_json::Value {
        self.0.clone()
    }
}

#[test]
fn api_resource() {
    use rusta::resource::JsonResource;
    let r = UserResource(serde_json::json!({"name":"x"}));
    assert_eq!(r.to_json()["name"], "x");
    let coll =
        rusta::resource::ResourceCollection::new(vec![UserResource(serde_json::json!({"a":1}))]);
    assert_eq!(coll.to_json()["data"].as_array().unwrap().len(), 1);
}
