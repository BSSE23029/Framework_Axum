//! Translations: success messages, lookup dropdowns, enum labels and translate-all, per tenant.
use async_trait::async_trait;
use axum::body::Body;
use axum::http::Request;
use fw_core::{api, locale::Translator, Result};
use fw_testkit::{Env, Response, DEVICE};
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(serde::Deserialize, validator::Validate)]
struct Named {
    name: String,
}

#[derive(serde::Serialize)]
struct Made {
    id: i64,
    name: String,
}

api! {
    name: add_named, route: POST "/t/named", permission: "items.write",
    input: Named, output: Made, sql: "tests/sql/add_item.sql", params: [ctx.tenant_id, input.name],
    fetch: one, message: "item.created",
}

struct Shout;

#[async_trait]
impl Translator for Shout {
    async fn translate(&self, texts: &[String], language: &str) -> Result<Vec<String>> {
        Ok(texts.iter().map(|t| format!("{language}:{t}")).collect())
    }
}

async fn ask(env: &Env, method: &str, path: &str, token: &str, language: &str, body: Value) -> Response {
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("x-device-id", DEVICE)
        .header("x-platform", "web")
        .header("authorization", format!("Bearer {token}"))
        .header("accept-language", language)
        .header("content-type", "application/json")
        .body(match body {
            Value::Null => Body::empty(),
            body => Body::from(body.to_string()),
        })
        .expect("request");
    env.send(req).await
}

fn label<'a>(res: &'a Response, value: &str) -> &'a str {
    res.body["data"]
        .as_array()
        .expect("choices")
        .iter()
        .find(|c| c["value"] == json!(value))
        .and_then(|c| c["label"].as_str())
        .expect("choice")
}

#[tokio::test]
async fn success_messages_follow_the_language() {
    let env = Env::with(|_| {}, vec![add_named()]).await;
    let (_, admin) = env.user("i18n-msg", 1, &["admin"]).await;
    env.sql("insert into messages (code, language, body) values ('item.created', 'ur', 'ur created')")
        .await;
    for (language, want) in [
        ("ur-PK,en", "ur created"),
        ("fr", "Item created."),
        ("", "Item created."),
    ] {
        let res = ask(&env, "POST", "/t/named", &admin, language, json!({"name": "a"})).await;
        assert_eq!(res.body["message"], want, "{language}: {} {}", res.status, res.body);
    }
    let res = ask(
        &env,
        "POST",
        "/t/named?language_code=ur",
        &admin,
        "en",
        json!({"name": "a"}),
    )
    .await;
    assert_eq!(res.body["message"], "ur created", "{}", res.body);
    let list = ask(&env, "GET", "/admin/roles", &admin, "ur", Value::Null).await;
    assert!(list.body.get("message").is_none(), "{}", list.body);
}

#[tokio::test]
async fn translations_stay_in_their_tenant() {
    let env = Env::new().await;
    let (_, admin) = env.user("i18n-one", 1, &["admin"]).await;
    let (_, second) = env.user("i18n-two", 2, &["admin"]).await;
    let (_, member) = env.user("i18n-member", 1, &["member"]).await;
    let saved = json!({"entity": "permission_groups", "key": "general", "language": "UR", "text": "aam"});

    let denied = ask(&env, "PUT", "/translations", &member, "en", saved.clone()).await;
    assert_eq!(denied.status, 403, "{}", denied.body);
    let res = ask(&env, "PUT", "/translations", &admin, "en", saved.clone()).await;
    assert_eq!(res.status, 200, "{}", res.body);

    let groups = "/admin/dropdowns/permission_groups";
    let mine = ask(&env, "GET", groups, &admin, "ur", Value::Null).await;
    assert_eq!(label(&mine, "general"), "aam");
    let theirs = ask(&env, "GET", groups, &second, "ur", Value::Null).await;
    assert_eq!(label(&theirs, "general"), "general");
    let listed = ask(&env, "GET", "/translations", &second, "en", Value::Null).await;
    assert_eq!(listed.body["data"], json!([]), "{}", listed.body);
    let target = json!({"entity": "permission_groups", "key": "general", "language": "ur"});
    let foreign = ask(&env, "DELETE", "/translations", &second, "en", target.clone()).await;
    assert_eq!(foreign.status, 404, "{}", foreign.body);
    let gone = ask(&env, "DELETE", "/translations", &admin, "en", target).await;
    assert_eq!(gone.status, 200, "{}", gone.body);
}

#[tokio::test]
async fn enum_labels_and_translate_all() {
    let mut env = Env::new().await;
    env.sql("create type colour as enum ('red', 'blue')").await;
    let (_, admin) = env.user("i18n-all", 1, &["admin"]).await;
    let all = json!({"language": "ur"});
    let none = ask(&env, "POST", "/translations/translate-all", &admin, "en", all.clone()).await;
    assert_eq!(none.status, 501, "{}", none.body);

    let by_hand = json!({"entity": "enum:colour", "key": "red", "language": "ur", "text": "laal"});
    ask(&env, "PUT", "/translations", &admin, "en", by_hand).await;
    let labels = ask(&env, "GET", "/enums/translations?langs=ur", &admin, "en", Value::Null).await;
    assert_eq!(labels.body["data"]["colour"]["red"], json!({"en": "red", "ur": "laal"}));
    assert_eq!(
        labels.body["data"]["colour"]["blue"],
        json!({"en": "blue", "ur": "blue"})
    );

    env.app = env.app.clone().with_translator(Arc::new(Shout));
    env.router = fw_server::router(&env.app, Vec::new()).expect("router");
    loop {
        let res = ask(&env, "POST", "/translations/translate-all", &admin, "en", all.clone()).await;
        assert_eq!(res.status, 200, "{}", res.body);
        if res.body["data"]["remaining"] == json!(0) {
            break;
        }
    }
    let labels = ask(&env, "GET", "/enums/translations?lang=ur", &admin, "en", Value::Null).await;
    assert_eq!(labels.body["data"]["colour"]["red"]["ur"], "laal");
    assert_eq!(labels.body["data"]["colour"]["blue"]["ur"], "ur:blue");
    let roles = ask(&env, "GET", "/admin/dropdowns/roles", &admin, "ur", Value::Null).await;
    assert!(roles.body.to_string().contains("ur:member"), "{}", roles.body);
}
