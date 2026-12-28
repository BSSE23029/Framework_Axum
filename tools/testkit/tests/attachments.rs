//! Multipart uploads on APIs and files linked to records, with tenant and permission cases.
use axum::body::Body;
use axum::http::Request;
use fw_testkit::{Env, Response, DEVICE};
use serde_json::{json, Value};

/// `files` are (file name, content); `fields` are text parts.
async fn multipart(env: &Env, path: &str, token: &str, fields: &[(&str, &str)], files: &[(&str, &[u8])]) -> Response {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend(format!("--x\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").bytes());
    }
    for (name, content) in files {
        body.extend(
            format!("--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: text/html\r\n\r\n")
                .bytes(),
        );
        body.extend_from_slice(content);
        body.extend(b"\r\n");
    }
    body.extend(b"--x--\r\n");
    let request = Request::post(path)
        .header("content-type", "multipart/form-data; boundary=x")
        .header("authorization", format!("Bearer {token}"))
        .header("x-device-id", DEVICE)
        .header("x-platform", "web")
        .body(Body::from(body))
        .expect("request");
    env.send(request).await
}

/// Both tests share one process, so they share one upload folder.
fn configure() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fw-attachments-{}", std::process::id()));
    std::env::set_var("FILE_TOKEN_KEY", "test-file-key");
    std::env::set_var("FILE_UPLOAD_DIR", &dir);
    std::env::set_var("FILE_MAX_BYTES", "3000000");
    dir
}

const RECORD: [(&str, &str); 2] = [("table_name", "invoices"), ("record_id", "7")];
const LIST: &str = "/attachments?table_name=invoices&record_id=7";

#[tokio::test]
async fn files_are_uploaded_linked_listed_and_removed_within_one_tenant() {
    let dir = configure();
    let env = Env::new().await;
    let (_, admin) = env.user("att-admin", 1, &["admin"]).await;
    let (_, second) = env.user("att-second", 2, &["admin"]).await;
    let (_, member) = env.user("att-member", 1, &["member"]).await;

    // Over axum's own 2 MB default: the route's limit applies to multipart too.
    let big = vec![b'a'; 2_500_000];
    let made = multipart(
        &env,
        "/attachments/upload",
        &admin,
        &RECORD,
        &[("a.txt", b"hello"), ("b.pdf", &big)],
    )
    .await;
    assert_eq!(made.status, 200, "{}", made.body);
    let link = made.body["data"][0]["id"].as_i64().expect("link");
    let file = made.body["data"][0]["attachment_id"].as_i64().expect("file");

    let listed = env.call("GET", LIST, &admin, Value::Null).await;
    assert_eq!(listed.body["data"][0]["file_name"], "a.txt", "{}", listed.body);
    assert_eq!(listed.body["data"][1]["size_bytes"], 2_500_000);
    // The type comes from the extension, not from the part's header.
    assert_eq!(listed.body["data"][0]["content_type"], "text/plain; charset=utf-8");
    let url = listed.body["data"][0]["url"].as_str().expect("url");
    assert_eq!(env.call("GET", url, "", Value::Null).await.body, "hello");

    // Another tenant sees nothing and can neither link, unlink nor delete.
    let other = env.call("GET", LIST, &second, Value::Null).await;
    assert_eq!(other.body["data"], json!([]), "{}", other.body);
    let linking = json!({"table_name": "invoices", "record_id": 7, "attachment_id": file});
    assert_eq!(
        env.call("POST", "/attachments", &second, linking.clone()).await.status,
        404
    );
    for path in [format!("/attachments/{link}"), format!("/files/{file}")] {
        assert_eq!(
            env.call("DELETE", &path, &second, Value::Null).await.status,
            404,
            "{path}"
        );
    }

    // No permission.
    assert_eq!(env.call("GET", LIST, &member, Value::Null).await.status, 403);
    assert_eq!(
        env.call("POST", "/attachments", &member, linking.clone()).await.status,
        403
    );
    assert_eq!(
        env.call("DELETE", &format!("/attachments/{link}"), &member, Value::Null)
            .await
            .status,
        403
    );
    assert_eq!(
        env.call("DELETE", &format!("/files/{file}"), &member, Value::Null)
            .await
            .status,
        403
    );
    assert_eq!(
        multipart(&env, "/attachments/upload", &member, &RECORD, &[("a.txt", b"x")])
            .await
            .status,
        403
    );

    // With the permissions but without files.any, someone else's file stays out of reach.
    env.sql("insert into role_permissions select r.id, p.id from roles r, permissions p where r.name = 'member' and p.name in ('files.write', 'attachments.write')")
        .await;
    let theirs = json!({"table_name": "notes", "record_id": 1, "attachment_id": file});
    assert_eq!(
        env.call("POST", "/attachments", &member, theirs.clone()).await.status,
        404
    );
    assert_eq!(
        env.call("DELETE", &format!("/files/{file}"), &member, Value::Null)
            .await
            .status,
        404
    );

    assert_eq!(env.call("POST", "/attachments", &admin, theirs).await.status, 200);
    let again = env.call("POST", "/attachments", &admin, linking).await;
    assert_eq!(again.status, 409, "{}", again.body);
    let held = env.call("DELETE", &format!("/files/{file}"), &admin, Value::Null).await;
    assert_eq!(held.status, 409, "still linked: {}", held.body);
    let key: String = env
        .value("select object_key from attachments order by id limit 1")
        .await;
    assert!(dir.join(&key).exists());
    env.sql("delete from record_attachments where record_table = 'notes'")
        .await;
    assert_eq!(
        env.call("DELETE", &format!("/attachments/{link}"), &admin, Value::Null)
            .await
            .status,
        200
    );
    assert!(dir.join(&key).exists(), "unlinking keeps the file");
    assert_eq!(
        env.call("DELETE", &format!("/files/{file}"), &admin, Value::Null)
            .await
            .status,
        200
    );
    assert!(!dir.join(&key).exists());

    // Refusals leave no row behind.
    let before: i64 = env.value("select count(*) from attachments").await;
    let huge = vec![b'a'; 3_000_001];
    let refused = multipart(
        &env,
        "/attachments/upload",
        &admin,
        &RECORD,
        &[("a.txt", b"x"), ("h.txt", &huge)],
    )
    .await;
    assert_eq!(refused.status, 400, "{}", refused.body);
    let bad_table = [("table_name", "No Spaces"), ("record_id", "7")];
    let refused = multipart(&env, "/attachments/upload", &admin, &bad_table, &[("a.txt", b"x")]).await;
    assert_eq!(refused.status, 400, "{}", refused.body);
    let empty = multipart(&env, "/attachments/upload", &admin, &RECORD, &[]).await;
    assert_eq!(empty.status, 400, "{}", empty.body);
    assert_eq!(env.value::<i64>("select count(*) from attachments").await, before);

    // An API without `files: true` refuses file parts.
    let fields = [("table_name", "invoices"), ("record_id", "7"), ("attachment_id", "1")];
    let refused = multipart(&env, "/attachments", &admin, &fields, &[("a.txt", b"x")]).await;
    assert_eq!(
        refused.body["error"]["message"], "this API takes no files",
        "{}",
        refused.body
    );
}

#[tokio::test]
async fn links_work_in_a_tenant_database() {
    configure();
    let mut env = Env::with(|cfg| cfg.tenancy = fw_core::Tenancy::PerDatabase, Vec::new()).await;
    env.tenant_database(1).await;
    env.tenant_database(2).await;
    let (_, admin) = env.user("att-own-db", 2, &["admin"]).await;
    let made = multipart(&env, "/attachments/upload", &admin, &RECORD, &[("a.txt", b"hello")]).await;
    assert_eq!(made.status, 200, "{}", made.body);
    let listed = env.call("GET", LIST, &admin, Value::Null).await;
    assert_eq!(listed.body["data"][0]["file_name"], "a.txt", "{}", listed.body);
    assert_eq!(
        env.value::<i64>("select count(*) from record_attachments").await,
        0,
        "not in the main database"
    );
}
