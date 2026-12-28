//! A feature crate's own backend, plugged in with `App::with_storage`.
use async_trait::async_trait;
use axum::body::Body;
use axum::http::Request;
use fw_core::storage::Storage;
use fw_core::{Error, Result};
use fw_testkit::Env;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Memory(Mutex<HashMap<String, Vec<u8>>>);

#[async_trait]
impl Storage for Memory {
    fn name(&self) -> &'static str {
        "memory"
    }
    async fn put(&self, key: &str, bytes: &[u8], _: &str) -> Result<()> {
        self.0.lock().expect("lock").insert(key.to_owned(), bytes.to_vec());
        Ok(())
    }
    async fn get(&self, key: &str) -> Result<Vec<u8>> {
        self.0.lock().expect("lock").get(key).cloned().ok_or(Error::NotFound)
    }
    async fn delete(&self, key: &str) -> Result<()> {
        self.0.lock().expect("lock").remove(key);
        Ok(())
    }
    async fn size(&self, key: &str) -> Result<i64> {
        Ok(self.get(key).await?.len() as i64)
    }
}

#[tokio::test]
async fn files_go_through_a_plugged_backend() {
    std::env::set_var("FILE_TOKEN_KEY", "test-file-key");
    let mut env = Env::new().await;
    let memory = Arc::new(Memory::default());
    let app = env.app.clone().with_storage(memory.clone());
    env.router = fw_server::router(&app, Vec::new()).expect("router");
    let (_, token) = env.user("plugged", 1, &["admin"]).await;

    let made = env
        .call("POST", "/files/upload-url", &token, json!({"file_name": "a.txt"}))
        .await;
    let url = made.body["data"]["uploadUrl"].as_str().expect("url").to_owned();
    let form = "--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\n\r\nhello\r\n--x--\r\n";
    let request = Request::post(url)
        .header("content-type", "multipart/form-data; boundary=x")
        .body(Body::from(form))
        .expect("request");
    assert_eq!(env.send(request).await.status, 200);
    assert_eq!(memory.0.lock().expect("lock").len(), 1);
    let id = made.body["data"]["attachmentId"].as_i64().expect("id");
    let link = env.call("GET", &format!("/files/{id}/link"), &token, Value::Null).await;
    let file = env
        .call("GET", link.body["data"]["url"].as_str().expect("url"), "", Value::Null)
        .await;
    assert_eq!(file.body, "hello");
}
