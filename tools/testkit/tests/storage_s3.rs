//! The S3 flow against a local stand-in: direct upload, confirmation, redirect on download.
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{Method, StatusCode};
use axum::response::IntoResponse;
use axum::Router;
use fw_testkit::Env;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

type Object = Arc<Mutex<Option<Bytes>>>;

async fn bucket(State(object): State<Object>, method: Method, body: Bytes) -> axum::response::Response {
    let mut stored = object.lock().expect("lock");
    match (method, stored.clone()) {
        (Method::PUT, _) => {
            *stored = Some(body);
            StatusCode::OK.into_response()
        }
        (_, Some(bytes)) => bytes.into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

#[tokio::test]
async fn a_direct_upload_is_confirmed_and_downloaded() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let endpoint = format!("http://{}", listener.local_addr().expect("addr"));
    let app = Router::new().fallback(bucket).with_state(Object::default());
    tokio::spawn(async move { axum::serve(listener, app).await });
    for (key, value) in [
        ("FILE_STORAGE_PROVIDER", "s3"),
        ("FILE_TOKEN_KEY", "test-file-key"),
        ("S3_ENDPOINT", endpoint.as_str()),
        ("S3_REGION", "test"),
        ("S3_ACCESS_KEY", "a"),
        ("S3_SECRET_ACCESS_KEY", "s"),
        ("S3_BUCKET", "b"),
    ] {
        std::env::set_var(key, value);
    }
    let env = Env::new().await;
    let (_, token) = env.user("s3", 1, &["admin"]).await;
    let made = env
        .call("POST", "/files/upload-url", &token, json!({"file_name": "a.txt"}))
        .await;
    assert_eq!(made.body["data"]["method"], "PUT", "{}", made.body);
    let id = made.body["data"]["attachmentId"].as_i64().expect("id");
    let complete = format!("/files/{id}/complete");
    let early = env.call("POST", &complete, &token, Value::Null).await;
    assert_eq!(early.status, 404, "nothing uploaded yet: {}", early.body);

    let url = made.body["data"]["uploadUrl"].as_str().expect("url");
    let put = reqwest::Client::new().put(url).body("hello").send().await.expect("put");
    assert!(put.status().is_success());
    let done = env.call("POST", &complete, &token, Value::Null).await;
    assert_eq!(done.body["data"]["sizeBytes"], 5, "{}", done.body);
    let link = env.call("GET", &format!("/files/{id}/link"), &token, Value::Null).await;
    let file = env
        .call("GET", link.body["data"]["url"].as_str().expect("url"), "", Value::Null)
        .await;
    assert_eq!(file.status, 307);
    assert!(file.headers["location"].to_str().expect("url").starts_with(&endpoint));
}
