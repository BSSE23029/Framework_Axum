//! With encryption on, only the routes marked plain may be called unencrypted.
use fw_core::{api, sqlx};
use fw_testkit::Env;
use serde_json::{json, Value};

#[tokio::test]
async fn only_exact_plain_routes_skip_encryption() {
    std::env::set_var("ENC_PRIVATE_KEY", "11".repeat(32));
    let env = Env::new().await;
    let (_, token) = env.user("enc", 1, &["admin"]).await;

    let res = env
        .call("POST", "/files/upload-url", &token, json!({"file_name": "a.txt"}))
        .await;
    assert_eq!(res.status, 400, "{}", res.body);
    assert_eq!(res.body["error"]["message"], "could not read encrypted request");

    assert_eq!(env.call("GET", "/health", "", Value::Null).await.status, 200);
    // A webhook with a path parameter stays plain: it fails on its own check, not on encryption.
    let res = env.call("POST", "/payments/webhook/nope", "", json!({})).await;
    assert_ne!(
        res.body["error"]["message"], "could not read encrypted request",
        "{}",
        res.body
    );
}

#[derive(serde::Deserialize, validator::Validate)]
pub struct Nothing {}

#[derive(serde::Serialize)]
pub struct Item {
    id: i64,
    name: String,
}

macro_rules! open_route {
    ($name:ident, $method:ident $path:literal $(, $key:ident : $value:tt)*) => {
        api! {
            name: $name, route: $method $path, auth: public, input: Nothing, output: Item,
            sql: "tests/sql/list_items.sql", params: [ctx.tenant_id], fetch: all, $($key: $value,)*
        }
    };
}
open_route!(read_open, GET "/t/x/{id}", encryption: false, max_body: 10);
open_route!(write_closed, POST "/t/x/{id}");
open_route!(literal_closed, GET "/t/x/secret");

#[tokio::test]
async fn exemptions_follow_method_and_the_most_specific_path() {
    std::env::set_var("ENC_PRIVATE_KEY", "11".repeat(32));
    let env = Env::with(|_| {}, vec![read_open(), write_closed(), literal_closed()]).await;
    let sealed = "could not read encrypted request";
    let get = env.call("GET", "/t/x/1", "", Value::Null).await;
    assert_eq!(get.status, 200, "{}", get.body);
    for (method, path) in [("POST", "/t/x/1"), ("GET", "/t/x/secret")] {
        let res = env.call(method, path, "", Value::Null).await;
        assert_eq!(res.body["error"]["message"], sealed, "{method} {path}: {}", res.body);
    }
    let large = env
        .call("GET", "/t/x/1", "", json!({"padding": "more than ten bytes"}))
        .await;
    assert_eq!(large.status, 400, "max_body: {}", large.body);
}
