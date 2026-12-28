//! Password lockout and client IPs behind a proxy. Socket limits are in sockets.rs.
use axum::body::Body;
use axum::http::Request;
use fw_core::sqlx;
use fw_testkit::Env;
use serde_json::json;
use std::time::Duration;

#[tokio::test]
async fn repeated_wrong_passwords_lock_the_account() {
    let env = Env::new().await;
    let email = "dev.by.raza+lock@gmail.com";
    let register = json!({"email": email, "password": "right-password"});
    assert_eq!(
        env.call("POST", "/auth/register", "", register.clone()).await.status,
        200
    );
    let wrong = json!({"email": email, "password": "wrong-password"});
    for attempt in 1..=5 {
        let res = env.call("POST", "/auth/login", "", wrong.clone()).await;
        assert_eq!(res.status, 401, "attempt {attempt}");
    }
    let res = env.call("POST", "/auth/login", "", register.clone()).await;
    assert_eq!(res.status, 429, "{}", res.body);
    // An unknown address answers the same way, so nothing is learned from the lock.
    let ghost = json!({"email": "dev.by.raza+ghost@gmail.com", "password": "wrong-password"});
    for _ in 1..=5 {
        env.call("POST", "/auth/login", "", ghost.clone()).await;
    }
    assert_eq!(env.call("POST", "/auth/login", "", ghost).await.status, 429);
    env.sql("update login_attempts set locked_until = now() - interval '1 second'")
        .await;
    assert_eq!(env.call("POST", "/auth/login", "", register).await.status, 200);
}

#[tokio::test]
async fn forwarded_addresses_are_believed_only_from_a_trusted_proxy() {
    let logged = |env: &Env| {
        let db = env.app.security.clone();
        async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            sqlx::query_scalar::<_, String>("select client_ip from request_log")
                .fetch_one(&db)
                .await
                .expect("log")
        }
    };
    let request = || {
        Request::get("/health")
            .header("x-forwarded-for", "6.6.6.6, 9.9.9.9")
            .body(Body::empty())
            .expect("request")
    };
    let env = Env::new().await;
    env.send(request()).await;
    assert_eq!(logged(&env).await, "127.0.0.1", "anyone can write the header");

    let env = Env::with(
        |c| c.trusted_proxies = vec!["127.0.0.1".parse().expect("ip")],
        Vec::new(),
    )
    .await;
    env.send(request()).await;
    assert_eq!(
        logged(&env).await,
        "9.9.9.9",
        "the hop the proxy saw, not the one the client claimed"
    );
}
