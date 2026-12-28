//! Permissions across several roles, and telling a client to reload them.
use axum::body::Body;
use axum::http::Request;
use fw_testkit::{Env, DEVICE};
use serde_json::{json, Value};

#[tokio::test]
async fn roles_add_up_unless_one_is_named() {
    let env = Env::new().await;
    env.sql(
        "insert into roles (name) values ('planner');
         insert into role_permissions select r.id, p.id from roles r, permissions p
         where r.name = 'planner' and p.name = 'payments.plans.read'",
    )
    .await;
    let (user, token) = env.user("two-roles", 1, &["member", "planner"]).await;
    let res = env.call("GET", "/payments/plans", &token, Value::Null).await;
    assert_eq!(res.status, 200, "{}", res.body);

    let member: i64 = env
        .value(&format!(
            "select id from user_roles where user_id = {user} order by id limit 1"
        ))
        .await;
    let acting = Request::get("/payments/plans")
        .header("authorization", format!("Bearer {token}"))
        .header("x-device-id", DEVICE)
        .header("x-acting-role", member.to_string())
        .body(Body::empty())
        .expect("request");
    assert_eq!(env.send(acting).await.status, 403);
}

#[tokio::test]
async fn a_role_change_asks_the_client_to_refresh() {
    let env = Env::new().await;
    let (_, admin) = env.user("boss", 1, &["admin"]).await;
    let (user, token) = env.user("changed", 1, &["member"]).await;
    let flagged = || async {
        let res = env.call("GET", "/notifications", &token, Value::Null).await;
        res.headers.contains_key("x-needs-refresh")
    };
    assert!(!flagged().await);
    let res = env
        .call(
            "POST",
            "/admin/user-roles",
            &admin,
            json!({"user_id": user, "role_id": 1}),
        )
        .await;
    assert_eq!(res.status, 200, "{}", res.body);
    assert!(flagged().await);
}
