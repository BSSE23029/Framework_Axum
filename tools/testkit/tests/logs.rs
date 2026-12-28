//! What the request, security and crash logs record.
use fw_core::{sqlx, Route};
use fw_testkit::Env;
use serde_json::{json, Value};
use std::time::Duration;

async fn boom() -> &'static str {
    panic!("handler blew up")
}

#[tokio::test]
async fn requests_carry_who_and_what_without_secrets() {
    let env = Env::with(|_| {}, vec![Route::new("GET", "/t/boom", boom)]).await;
    let (user, token) = env.user("logged", 1, &["admin"]).await;
    let body = json!({"name": "t", "password": "hunter22", "nested": [{"refresh_token": "abc", "keep": 1}]});
    env.call("POST", "/template-themes", &token, body).await;
    for _ in 0..5 {
        env.call("GET", "/notifications", "junk", Value::Null).await;
    }
    let res = env.call("GET", "/t/boom", "", Value::Null).await;
    assert_eq!(res.status, 500, "{}", res.body);
    tokio::time::sleep(Duration::from_millis(300)).await;

    let db = &env.app.security;
    let (who, tenant, payload): (Option<i64>, Option<i64>, Value) =
        sqlx::query_as("select user_id, tenant_id, payload from request_log where path = '/template-themes'")
            .fetch_one(db)
            .await
            .expect("row");
    assert_eq!((who, tenant), (Some(user), Some(1)));
    assert_eq!(payload["name"], "t");
    assert_eq!(payload["password"], "***");
    assert_eq!(payload["nested"][0]["refresh_token"], "***");
    assert_eq!(payload["nested"][0]["keep"], 1);
    let count = |sql: &'static str| sqlx::query_scalar::<_, i64>(sql).fetch_one(db);
    let events = count("select count(*) from security_log where kind = 'unauthorised'")
        .await
        .unwrap();
    assert_eq!(events, 1, "one row per client and kind per minute");
    let crashes = count("select count(*) from crash_log where detail like '%handler blew up%'")
        .await
        .unwrap();
    assert_eq!(crashes, 1);
}
