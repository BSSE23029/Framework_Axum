//! Two tenants: a tenant admin must see and change only their own.
use fw_testkit::Env;
use serde_json::{json, Value};

struct World {
    env: Env,
    admin: (i64, String),
    stranger: (i64, String),
}

async fn world() -> World {
    let env = Env::new().await;
    let admin = env.user("admin-one", 1, &["admin"]).await;
    let stranger = env.user("member-two", 2, &["member"]).await;
    // The stranger has activity of their own.
    env.call("GET", "/notifications", &stranger.1, Value::Null).await;
    World { env, admin, stranger }
}

#[tokio::test]
async fn listings_show_only_the_callers_tenant() {
    let w = world().await;
    let stranger = w.stranger.0;
    for (path, field) in [
        ("/admin/users", "id"),
        ("/admin/devices", "user_id"),
        ("/admin/activity", "user_id"),
        ("/admin/dropdowns/users", "value"),
    ] {
        let res = w.env.call("GET", path, &w.admin.1, Value::Null).await;
        assert_eq!(res.status, 200, "{path}: {}", res.body);
        let data = &res.body["data"];
        let rows = data["rows"].as_array().or(data.as_array()).expect("rows");
        assert!(!rows.is_empty(), "{path} is empty");
        assert!(rows.iter().all(|r| r[field] != stranger), "{path} leaks: {rows:?}");
    }
    let one = format!("/admin/dashboard/user?user_id={stranger}");
    let res = w.env.call("GET", &one, &w.admin.1, Value::Null).await;
    assert_eq!(res.status, 404, "{}", res.body);
    let res = w.env.call("GET", "/admin/users", &w.stranger.1, Value::Null).await;
    assert_eq!(res.status, 403, "a member is not an admin");
}

#[tokio::test]
async fn a_tenant_admin_cannot_reach_another_tenants_user() {
    let w = world().await;
    let send = json!({"user_id": w.stranger.0, "title": "hello", "channels": ["in_app"]});
    let res = w.env.call("POST", "/notifications/send", &w.admin.1, send).await;
    assert_eq!(res.status, 404, "{}", res.body);
    let assign = json!({"user_id": w.stranger.0, "role_id": 2});
    let res = w.env.call("POST", "/admin/user-roles", &w.admin.1, assign).await;
    assert_eq!(res.status, 404, "{}", res.body);
}

#[tokio::test]
async fn platform_wide_views_need_the_platform_permission() {
    let w = world().await;
    let calls: [(&str, &str, Value); 9] = [
        ("GET", "/admin/db/tables", Value::Null),
        ("POST", "/admin/db/query", json!({"sql": "select 1 as one"})),
        ("GET", "/admin/logs/requests", Value::Null),
        ("GET", "/admin/dashboard", Value::Null),
        ("GET", "/admin/project/status", Value::Null),
        ("GET", "/admin/enums", Value::Null),
        ("PUT", "/admin/messages", json!({"code": "x", "body": "y"})),
        ("POST", "/admin/roles", json!({"name": "boss", "seniority": 1})),
        ("POST", "/admin/roles/2/permissions", json!({"permission_id": 1})),
    ];
    for (method, path, body) in &calls {
        let res = w.env.call(method, path, &w.admin.1, body.clone()).await;
        assert_eq!(res.status, 403, "{method} {path}: {}", res.body);
    }
    let (_, root) = w.env.user("root", 1, &["platform_admin"]).await;
    for (method, path, body) in &calls {
        let res = w.env.call(method, path, &root, body.clone()).await;
        assert_eq!(res.status, 200, "{method} {path}: {}", res.body);
    }
}

#[tokio::test]
async fn a_tenant_admin_cannot_become_platform_admin() {
    let w = world().await;
    let platform_role: i64 = w.env.value("select id from roles where name = 'platform_admin'").await;
    let mine = json!({"user_id": w.admin.0, "role_id": platform_role});
    let res = w.env.call("POST", "/admin/user-roles", &w.admin.1, mine).await;
    assert_eq!(res.status, 403, "{}", res.body);
    let plan = json!({"name": "p", "price_cents": 1, "currency": "USD", "duration_days": 1,
        "grants": ["platform.admin"]});
    let res = w.env.call("POST", "/payments/plans", &w.admin.1, plan).await;
    assert_eq!(res.status, 400, "{}", res.body);
    // Even a grant that slipped into the table gives nothing platform-wide.
    w.env
        .sql(&format!(
            "insert into permission_grants (tenant_id, user_id, subscription_id, permission, expires_at)
             values (1, {}, 1, 'platform.admin', now() + interval '1 day')",
            w.admin.0
        ))
        .await;
    let res = w.env.call("GET", "/admin/db/tables", &w.admin.1, Value::Null).await;
    assert_eq!(res.status, 403, "{}", res.body);
}
