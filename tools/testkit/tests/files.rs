use axum::body::Body;
use axum::http::Request;
use fw_testkit::Env;
use serde_json::{json, Value};

#[tokio::test]
async fn only_the_owner_or_a_file_admin_gets_a_download_link() {
    std::env::set_var("FILE_TOKEN_KEY", "test-file-key");
    let env = Env::new().await;
    env.sql("insert into role_permissions select r.id, p.id from roles r, permissions p where r.name = 'member' and p.name = 'files.write'")
        .await;
    let (_, owner) = env.user("owner", 1, &["member"]).await;
    let (_, other) = env.user("other", 1, &["member"]).await;
    let (_, admin) = env.user("files-admin", 1, &["admin"]).await;

    let made = env
        .call("POST", "/files/upload-url", &owner, json!({"file_name": "a.txt"}))
        .await;
    assert_eq!(made.status, 200, "{}", made.body);
    let id = made.body["data"]["attachmentId"].as_i64().expect("id");
    env.sql("update attachments set status = 'uploaded'").await;
    let link = format!("/files/{id}/link");

    let res = env.call("GET", &link, &other, Value::Null).await;
    assert_eq!(res.status, 404, "{}", res.body);
    assert_eq!(env.call("GET", &link, &owner, Value::Null).await.status, 200);
    assert_eq!(env.call("GET", &link, &admin, Value::Null).await.status, 200);
}

#[tokio::test]
async fn a_local_file_goes_up_and_comes_back() {
    std::env::set_var("FILE_TOKEN_KEY", "test-file-key");
    let dir = std::env::temp_dir().join(format!("fw-files-{}", uuid::Uuid::new_v4()));
    std::env::set_var("FILE_UPLOAD_DIR", &dir);
    let env = Env::new().await;
    let (_, token) = env.user("uploader", 1, &["admin"]).await;
    let made = env
        .call("POST", "/files/upload-url", &token, json!({"file_name": "a.txt"}))
        .await;
    let url = made.body["data"]["uploadUrl"].as_str().expect("url").to_owned();
    let form = "--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\n\r\nhello\r\n--x--\r\n";
    let request = Request::post(url)
        .header("content-type", "multipart/form-data; boundary=x")
        .body(Body::from(form))
        .expect("request");
    let res = env.send(request).await;
    assert_eq!(res.status, 200, "{}", res.body);
    let id = made.body["data"]["attachmentId"].as_i64().expect("id");
    let link = env.call("GET", &format!("/files/{id}/link"), &token, Value::Null).await;
    let url = link.body["data"]["url"].as_str().expect("url");
    let file = env.call("GET", url, "", Value::Null).await;
    assert_eq!(file.body, "hello");
    std::fs::remove_dir_all(dir).expect("cleanup");
}
