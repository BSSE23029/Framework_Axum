//! Own profile, and ending sessions and devices: your own, or as an admin of the user's tenant.
use fw_testkit::Env;
use serde_json::{json, Value};

async fn status(env: &Env, method: &str, path: &str, token: &str) -> u16 {
    env.call(method, path, token, Value::Null).await.status.as_u16()
}

#[tokio::test]
async fn a_user_manages_only_their_own_account() {
    let env = Env::new().await;
    let (id, token) = env.user("me", 1, &["member"]).await;
    let (_, stranger) = env.user("stranger", 2, &["member"]).await;
    let second = env.token(id).await;

    let res = env
        .call("PUT", "/profile", &token, json!({"full_name": "Me", "language": "ur"}))
        .await;
    assert_eq!(res.body["data"]["language"], "ur", "{}", res.body);
    let res = env.call("GET", "/profile", &token, Value::Null).await;
    assert_eq!(res.body["data"]["full_name"], "Me");

    let password = json!({"new_password": "first-password"});
    assert_eq!(env.call("PUT", "/profile/password", &token, password).await.status, 200);
    assert_eq!(
        status(&env, "GET", "/profile", &second).await,
        401,
        "other sessions end"
    );
    let wrong = json!({"current_password": "nope-nope", "new_password": "second-password"});
    assert_eq!(env.call("PUT", "/profile/password", &token, wrong).await.status, 403);

    let second = env.token(id).await;
    let res = env.call("GET", "/profile/sessions", &token, Value::Null).await;
    let rows = res.body["data"].as_array().expect("sessions").clone();
    assert_eq!(rows.len(), 2, "{rows:?}");
    let other = rows.iter().find(|r| r["current"] == false).expect("other");
    let one = format!("/profile/sessions/{}", other["id"].as_str().expect("id"));
    assert_eq!(status(&env, "DELETE", &one, &stranger).await, 404);
    assert_eq!(status(&env, "DELETE", &one, &token).await, 200);
    assert_eq!(status(&env, "GET", "/profile", &second).await, 401);

    let device = format!("/profile/devices/{}", other["device_id"]);
    assert_eq!(status(&env, "DELETE", &device, &stranger).await, 404);
    assert_eq!(status(&env, "DELETE", &device, &token).await, 200);
    assert_eq!(status(&env, "GET", "/profile", &token).await, 401);
}

#[tokio::test]
async fn an_admin_ends_sessions_of_their_tenant_only() {
    let env = Env::new().await;
    let (_, admin) = env.user("admin-one", 1, &["admin"]).await;
    let (_, other) = env.user("admin-two", 2, &["admin"]).await;
    let (_, member) = env.user("member", 1, &["member"]).await;
    let (id, token) = env.user("target", 1, &["member"]).await;
    let session: String = env
        .value(&format!("select id::text from sessions where user_id = {id}"))
        .await;
    let device: i64 = env.value(&format!("select id from devices where user_id = {id}")).await;
    let paths = [
        format!("/admin/sessions/{session}"),
        format!("/admin/devices/{device}"),
        format!("/admin/users/{id}/sessions"),
    ];
    for path in &paths {
        assert_eq!(status(&env, "DELETE", path, &member).await, 403, "{path}");
        assert_eq!(status(&env, "DELETE", path, &other).await, 404, "{path}");
    }
    assert_eq!(status(&env, "GET", "/profile", &token).await, 200);
    for path in &paths {
        let token = env.token(id).await;
        let session: String = env
            .value(&format!(
                "select id::text from sessions where user_id = {id} order by created_at desc limit 1"
            ))
            .await;
        let path = match path.starts_with("/admin/sessions") {
            true => format!("/admin/sessions/{session}"),
            false => path.clone(),
        };
        assert_eq!(status(&env, "DELETE", &path, &admin).await, 200, "{path}");
        assert_eq!(status(&env, "GET", "/profile", &token).await, 401, "{path}");
    }
}
