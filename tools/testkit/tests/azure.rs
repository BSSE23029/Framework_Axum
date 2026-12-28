//! The Azure Blob flow against a local stand-in, and (ignored by default) against Azurite, which
//! checks the signatures. Azurite: run `azurite-blob` with AZURITE_ACCOUNTS=account:base64key, create a
//! container, then set AZURE_BLOB_ENDPOINT, AZURE_STORAGE_ACCOUNT, _KEY, _CONTAINER and pass `--ignored`.
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, Method, Request, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::Router;
use fw_testkit::Env;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// (method, query, blob type header) of every call, and the one stored blob.
#[derive(Default)]
struct Blob {
    calls: Vec<(Method, String, String)>,
    bytes: Option<Bytes>,
}

async fn blob(
    State(blob): State<Arc<Mutex<Blob>>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> axum::response::Response {
    let mut blob = blob.lock().expect("lock");
    let kind = headers
        .get("x-ms-blob-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    blob.calls.push((
        method.clone(),
        uri.query().unwrap_or_default().to_owned(),
        kind.to_owned(),
    ));
    match method {
        Method::PUT => {
            blob.bytes = Some(body);
            StatusCode::CREATED.into_response()
        }
        Method::DELETE => {
            blob.bytes = None;
            StatusCode::ACCEPTED.into_response()
        }
        _ => blob
            .bytes
            .clone()
            .map_or_else(|| StatusCode::NOT_FOUND.into_response(), IntoResponse::into_response),
    }
}

/// Uploads through the server, reads through the direct link, deletes. Returns that link.
async fn round_trip(env: &Env) -> String {
    let (_, token) = env.user("azure", 1, &["admin"]).await;
    let made = env
        .call("POST", "/files/upload-url", &token, json!({"file_name": "a.txt"}))
        .await;
    assert_eq!(made.body["data"]["method"], "POST", "{}", made.body);
    let form = "--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\n\r\nhello\r\n--x--\r\n";
    let request = Request::post(made.body["data"]["uploadUrl"].as_str().expect("url"))
        .header("content-type", "multipart/form-data; boundary=x")
        .body(Body::from(form))
        .expect("request");
    let up = env.send(request).await;
    assert_eq!(up.status, 200, "{}", up.body);
    let id = made.body["data"]["attachmentId"].as_i64().expect("id");
    let link = env.call("GET", &format!("/files/{id}/link"), &token, Value::Null).await;
    let res = env
        .call("GET", link.body["data"]["url"].as_str().expect("url"), "", Value::Null)
        .await;
    assert_eq!(res.status, 307, "{}", res.body);
    let direct = res.headers["location"].to_str().expect("url").to_owned();
    let got = reqwest::get(&direct).await.expect("get").text().await.expect("text");
    assert_eq!(got, "hello");
    let gone = env.call("DELETE", &format!("/files/{id}"), &token, Value::Null).await;
    assert_eq!(gone.status, 200, "{}", gone.body);
    assert!(gone.body["warning"].is_null(), "{}", gone.body);
    direct
}

fn configure() {
    std::env::set_var("FILE_STORAGE_PROVIDER", "azure");
    std::env::set_var("FILE_TOKEN_KEY", "test-file-key");
}

#[tokio::test]
async fn a_file_goes_to_a_blob_and_back() {
    if std::env::var("AZURE_BLOB_ENDPOINT").is_ok() {
        return; // the Azurite run owns the environment
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let endpoint = format!("http://{}", listener.local_addr().expect("addr"));
    let state = Arc::new(Mutex::new(Blob::default()));
    let app = Router::new().fallback(blob).with_state(state.clone());
    tokio::spawn(async move { axum::serve(listener, app).await });
    configure();
    for (key, value) in [
        ("AZURE_BLOB_ENDPOINT", endpoint.as_str()),
        ("AZURE_STORAGE_ACCOUNT", "acct"),
        ("AZURE_STORAGE_KEY", "c2VjcmV0"),
        ("AZURE_STORAGE_CONTAINER", "files"),
    ] {
        std::env::set_var(key, value);
    }
    let env = Env::new().await;
    let direct = round_trip(&env).await;
    assert!(direct.starts_with(&format!("{endpoint}/files/uploads/")), "{direct}");
    let calls = state.lock().expect("lock").calls.clone();
    let (method, query, kind) = &calls[0];
    assert_eq!((method, kind.as_str()), (&Method::PUT, "BlockBlob"));
    assert!(
        query.contains("sv=2020-12-06&sr=b&sp=cw&se=") && query.contains("&sig="),
        "{query}"
    );
    assert!(calls
        .last()
        .is_some_and(|c| c.0 == Method::DELETE && c.1.contains("sp=d&")));
}

#[tokio::test]
#[ignore = "needs Azurite"]
async fn azurite_accepts_the_signatures() {
    configure();
    round_trip(&Env::new().await).await;
}
