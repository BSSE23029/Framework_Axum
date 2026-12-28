//! Headers, device-header validation, settings validation and graceful shutdown.
use axum::body::Body;
use axum::http::Request;
use fw_core::{Config, Reply, Result, Route};
use fw_testkit::Env;
use serde_json::{json, Value};
use std::time::Duration;

#[tokio::test]
async fn security_headers_and_device_header_checks() {
    let env = Env::new().await;
    let res = env.call("GET", "/health", "", Value::Null).await;
    assert!(res.headers.contains_key("strict-transport-security"));
    assert!(res.headers.contains_key("content-security-policy"));
    let body = json!({"email": "dev.by.raza+dev@gmail.com", "password": "password-1"});
    for device in ["x".repeat(129), "two words".into()] {
        let request = Request::post("/auth/login")
            .header("x-device-id", &device)
            .body(Body::from(body.to_string()))
            .expect("request");
        let res = env.send(request).await;
        assert_eq!(res.status, 400, "{}", res.body);
    }
}

#[test]
fn settings_are_checked_all_at_once() {
    let settings = |key: &str| {
        Some(
            match key {
                "DATABASE_URL" | "SECURITY_DATABASE_URL" => "postgres://x/y",
                "JWT_SECRET" => "short",
                "TENANCY" => "sharde",
                "RATE_PER_MINUTE" => "lots",
                "TRUSTED_PROXIES" => "10.0.0.1,nope",
                _ => return None,
            }
            .to_owned(),
        )
    };
    let error = Config::read(settings).err().expect("refused").to_string();
    for key in ["JWT_SECRET", "TENANCY", "RATE_PER_MINUTE", "TRUSTED_PROXIES"] {
        assert!(error.contains(key), "{error}");
    }
}

async fn slow() -> Result<Reply> {
    tokio::time::sleep(Duration::from_millis(400)).await;
    Reply::ok(&"done").map(|r| r.status(axum::http::StatusCode::ACCEPTED))
}

#[tokio::test]
async fn shutdown_lets_a_request_in_flight_finish() {
    let env = Env::with(|_| {}, vec![Route::new("GET", "/t/slow", slow)]).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}/t/slow", listener.local_addr().expect("addr"));
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(fw_server::serve(listener, env.router.clone(), async move {
        let _ = stopped.await;
    }));
    let request = tokio::spawn(reqwest::get(url));
    tokio::time::sleep(Duration::from_millis(100)).await;
    stop.send(()).expect("stop");
    let res = request.await.expect("task").expect("response");
    assert_eq!(res.status(), 202, "a custom status");
    server.await.expect("task").expect("serve");
}
