//! Route listing, settings, migrations, server log and single API-log views: platform admin, web only.
use axum::body::Body;
use axum::http::{header, Request};
use fw_core::Tenancy;
use fw_testkit::{Env, Response, DEVICE};
use serde_json::{json, Value};
use std::io::Write;

const VIEWS: [&str; 4] = [
    "/admin/dev/routes",
    "/admin/dev/env",
    "/admin/dev/migrations",
    "/admin/dev/server-log",
];

async fn from_platform(env: &Env, path: &str, token: &str, platform: Option<&str>) -> Response {
    let mut req = Request::get(path)
        .header("x-device-id", DEVICE)
        .header(header::AUTHORIZATION, format!("Bearer {token}"));
    if let Some(p) = platform {
        req = req.header("x-platform", p);
    }
    env.send(req.body(Body::empty()).expect("request")).await
}

#[tokio::test]
async fn installation_views_are_for_platform_admins_on_the_web() {
    let env = Env::new().await;
    let (_, admin) = env.user("dev-admin", 1, &["admin"]).await;
    let (_, root) = env.user("dev-root", 1, &["platform_admin"]).await;
    for path in VIEWS {
        let res = env.call("GET", path, &admin, Value::Null).await;
        assert_eq!(res.status, 403, "{path}: a tenant admin: {}", res.body);
        let res = env.call("GET", path, &root, Value::Null).await;
        assert_eq!(res.status, 200, "{path}: {}", res.body);
        for platform in [Some("ios"), None] {
            let res = from_platform(&env, path, &root, platform).await;
            assert_eq!(res.status, 403, "{path} from {platform:?}: {}", res.body);
        }
        // The views exist from version 1.0.
        let res = env
            .call("GET", &format!("{path}?version=1.0"), &root, Value::Null)
            .await;
        assert_eq!(res.status, 200, "{path}: {}", res.body);
        let res = env
            .call("GET", &format!("{path}?version=0.5"), &root, Value::Null)
            .await;
        assert_eq!(res.status, 404, "{path}: {}", res.body);
    }
}

#[tokio::test]
async fn the_route_listing_describes_what_is_mounted() {
    let env = Env::new().await;
    let (_, root) = env.user("lister", 1, &["platform_admin"]).await;
    let res = env.call("GET", "/admin/dev/routes", &root, Value::Null).await;
    let routes = res.body["data"].as_array().expect("routes");
    let find = |method: &str, path: &str| {
        routes
            .iter()
            .find(|r| r["method"] == method && r["path"] == path)
            .unwrap_or_else(|| panic!("{method} {path} is not listed"))
    };
    assert_eq!(find("POST", "/template-themes")["auth"], json!(["templates.write"]));
    assert_eq!(find("GET", "/notifications")["auth"], "session");
    assert_eq!(find("GET", "/health")["encrypted"], false);
    let own = find("GET", "/admin/dev/routes");
    assert_eq!((&own["platforms"], &own["version"]), (&json!(["web"]), &json!(1.0)));
}

#[tokio::test]
async fn settings_show_no_secret_and_every_view_is_audited() {
    let secrets = [
        ("JWT_SECRET", "shh-jwt-shh-jwt-shh-jwt-shh-jwt-shh"),
        ("DATABASE_URL_UNUSED", ""),
        ("STRIPE_SECRET_KEY", "shh-stripe"),
        ("BACKUP_KEY", "shh-backup"),
        ("EMAIL_PASS", "shh-mail"),
        ("S3_SECRET_ACCESS_KEY", "shh-s3"),
    ];
    let env = Env::new().await;
    for (key, value) in secrets {
        std::env::set_var(key, value);
    }
    std::env::set_var("BACKUP_DIR", "/var/backups/fw");
    let (_, root) = env.user("env-root", 1, &["platform_admin"]).await;
    let res = env.call("GET", "/admin/dev/env", &root, Value::Null).await;
    let text = res.body.to_string();
    assert!(!text.contains("shh"), "a secret value leaked: {text}");
    assert!(!text.contains("postgres://"), "a database URL leaked: {text}");
    let vars = res.body["data"].as_array().expect("vars");
    let var = |key: &str| vars.iter().find(|v| v["key"] == key).expect("key").clone();
    assert_eq!(var("BACKUP_DIR")["value"], "/var/backups/fw");
    assert_eq!(
        var("STRIPE_SECRET_KEY"),
        json!({"key": "STRIPE_SECRET_KEY", "set": true})
    );
    let audited: i64 = env
        .value("select count(*) from admin_audit where action = 'env.view'")
        .await;
    assert_eq!(audited, 1);
}

#[tokio::test]
async fn migrations_are_reported_for_every_database() {
    let mut env = Env::with(|c| c.tenancy = Tenancy::PerDatabase, Vec::new()).await;
    env.tenant_database(1).await;
    let (_, root) = env.user("migrations", 1, &["platform_admin"]).await;
    let res = env.call("GET", "/admin/dev/migrations", &root, Value::Null).await;
    assert_eq!(res.status, 200, "{}", res.body);
    let databases = res.body["data"].as_array().expect("databases");
    let names: Vec<&str> = databases.iter().filter_map(|d| d["database"].as_str()).collect();
    assert_eq!(names, ["main", "security", "tenant-1"]);
    for database in databases {
        let files = database["migrations"].as_array().expect("migrations");
        assert!(!files.is_empty());
        assert!(
            files.iter().all(|m| m["applied"] == true && m["changed"] == false),
            "{database}"
        );
    }
    env.sql("delete from _sqlx_migrations where version = 1").await;
    let res = env.call("GET", "/admin/dev/migrations", &root, Value::Null).await;
    assert_eq!(res.body["data"][0]["migrations"][0]["applied"], false, "{}", res.body);
}

#[tokio::test]
async fn logs_can_be_read_back() {
    let env = Env::new().await;
    let (_, root) = env.user("log-root", 1, &["platform_admin"]).await;

    // The subscriber writes one whole event per call.
    let mut keep = fw_console::apis::dev::server_log::Keep;
    for i in 0..600 {
        keep.write_all(format!("line {i}\n").as_bytes()).expect("write");
    }
    let res = env.call("GET", "/admin/dev/server-log", &root, Value::Null).await;
    let lines = res.body["data"].as_array().expect("lines");
    assert_eq!((lines.len(), &lines[499]), (500, &json!("line 599")));

    let id = uuid::Uuid::new_v4();
    for sql in [
        "insert into request_log (id, method, path, status) values ($1::uuid, 'GET', '/boom', 500)",
        "insert into error_log (request_id, code, detail) values ($1::uuid, 'internal', 'it broke')",
    ] {
        fw_core::sqlx::query(sql)
            .bind(id.to_string())
            .execute(&env.app.security)
            .await
            .expect("log row");
    }
    let path = format!("/admin/logs/requests/{id}");
    let res = env.call("GET", &path, &root, Value::Null).await;
    assert_eq!(res.body["data"]["path"], "/boom", "{}", res.body);
    assert_eq!(res.body["data"]["errors"][0]["detail"], "it broke", "{}", res.body);
    let none = format!("/admin/logs/requests/{}", uuid::Uuid::new_v4());
    assert_eq!(env.call("GET", &none, &root, Value::Null).await.status, 404);
    let (_, admin) = env.user("log-admin", 1, &["admin"]).await;
    assert_eq!(env.call("GET", &path, &admin, Value::Null).await.status, 403);
}
