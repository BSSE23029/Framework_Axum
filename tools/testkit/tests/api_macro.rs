//! `api!`: transaction handlers, hooks inside the transaction, and the per-API switches.
use fw_core::{api, sqlx, App, Ctx, Db, Error, Result, Route};
use fw_testkit::Env;
use serde_json::{json, Value};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct NewItem {
    name: String,
}

#[derive(serde::Serialize, Clone)]
pub struct Item {
    id: i64,
    name: String,
}

#[derive(serde::Deserialize, Validate)]
pub struct Nothing {}

async fn two_queries(_app: &App, ctx: &Ctx, db: &mut Db, input: NewItem) -> Result<Item> {
    let item = sqlx::query_file_as!(Item, "tests/sql/add_item.sql", ctx.tenant_id, input.name)
        .fetch_one(&mut *db)
        .await?;
    sqlx::query_file!("tests/sql/add_note.sql", ctx.tenant_id, item.id, "noted")
        .execute(db)
        .await?;
    match item.name.as_str() {
        "bad" => Err(Error::BadRequest("refused".into())),
        _ => Ok(item),
    }
}

async fn upper(_app: &App, _ctx: &Ctx, _db: &mut Db, input: &mut NewItem) -> Result<()> {
    input.name = input.name.to_uppercase();
    Ok(())
}

async fn suffix(_app: &App, _ctx: &Ctx, _db: &mut Db, out: &mut Item) -> Result<()> {
    if out.name == "NOPE" {
        return Err(Error::Conflict);
    }
    out.name.push('!');
    Ok(())
}

async fn mail_down(_app: &App, _ctx: &Ctx, _out: &Item) -> Result<()> {
    Err(Error::Upstream("mail".into()))
}

api! {
    name: in_transaction, route: POST "/t/tx", permission: ["items.read", "items.write"],
    input: NewItem, output: Item, transaction: two_queries, audit: "item.add",
}

api! {
    name: hooked, route: POST "/t/hooked", permission: "items.write",
    input: NewItem, output: Item, sql: "tests/sql/add_item.sql", params: [ctx.tenant_id, input.name],
    fetch: one, before: upper, after: suffix, committed: mail_down,
}

macro_rules! listing {
    ($name:ident, $path:literal $(, $key:ident : $value:tt)*) => {
        api! {
            name: $name, route: GET $path, auth: session, input: Nothing, output: Item,
            sql: "tests/sql/list_items.sql", params: [ctx.tenant_id], fetch: all, $($key: $value,)*
        }
    };
}

listing!(phones_only, "/t/phones", platforms: ["ios", "android"]);
listing!(verified_only, "/t/otp", otp: true);
listing!(v1, "/t/v", version: 1.0);

async fn v2_marker(_app: &App, _ctx: &Ctx, _db: &mut Db, out: &mut Vec<Item>) -> Result<()> {
    out.push(Item {
        id: 2,
        name: "v2".into(),
    });
    Ok(())
}
async fn step_marker(_app: &App, _ctx: &Ctx, _db: &mut Db, out: &mut Vec<Item>) -> Result<()> {
    out.push(Item {
        id: 9,
        name: "step2".into(),
    });
    Ok(())
}
listing!(v2, "/t/v", version: 2.0, after: v2_marker);
listing!(step1, "/t/steps", step: 1);
listing!(step2, "/t/steps", step: 2, after: step_marker);

fn routes() -> Vec<Route> {
    vec![
        in_transaction(),
        hooked(),
        phones_only(),
        verified_only(),
        v1(),
        v2(),
        step1(),
        step2(),
    ]
}

async fn env() -> (Env, String) {
    let env = Env::with(|_| {}, routes()).await;
    let (_, token) = env.user("maker", 1, &["admin"]).await;
    (env, token)
}

const ITEMS: &str = "select count(*) from items";

#[tokio::test]
async fn a_transaction_handler_commits_all_or_nothing() {
    let (env, token) = env().await;
    let res = env.call("POST", "/t/tx", &token, json!({"name": "bad"})).await;
    assert_eq!(res.status, 400, "{}", res.body);
    assert_eq!(env.value::<i64>(ITEMS).await, 0);
    assert_eq!(env.value::<i64>("select count(*) from admin_audit").await, 0);

    let res = env.call("POST", "/t/tx", &token, json!({"name": "good"})).await;
    assert_eq!(res.status, 200, "{}", res.body);
    let noted: String = env.value("select description from items").await;
    assert_eq!(noted, "noted");
    let action: String = env.value("select action || ' ' || target from admin_audit").await;
    assert_eq!(action, "item.add /t/tx");
}

#[tokio::test]
async fn hooks_run_inside_the_transaction_and_after_changes_the_output() {
    let (env, token) = env().await;
    let res = env.call("POST", "/t/hooked", &token, json!({"name": "nope"})).await;
    assert_eq!(res.status, 409, "{}", res.body);
    assert_eq!(env.value::<i64>(ITEMS).await, 0, "a failing after hook rolls back");

    let res = env.call("POST", "/t/hooked", &token, json!({"name": "ok"})).await;
    assert_eq!(res.body["data"]["name"], "OK!", "{}", res.body);
    assert_eq!(res.body["warning"], "saved, but a follow-up step failed");
    assert_eq!(env.value::<i64>(ITEMS).await, 1);
}

#[tokio::test]
async fn platform_otp_version_and_step_switches() {
    let (env, token) = env().await;
    let get = |path: &'static str| env.call("GET", path, &token, Value::Null);
    assert_eq!(get("/t/phones").await.status, 403, "the harness sends x-platform: web");

    assert_eq!(get("/t/otp").await.body["error"]["code"], "otp_required");
    env.sql("insert into trusted_devices (device_id) select id from devices")
        .await;
    assert_eq!(get("/t/otp").await.status, 200);

    let names = |res: fw_testkit::Response| res.body["data"].to_string();
    assert!(names(get("/t/v").await).contains("v2"));
    assert!(!names(get("/t/v?version=1.5").await).contains("v2"));
    assert_eq!(get("/t/v?version=0.5").await.status, 404);

    assert!(!names(get("/t/steps").await).contains("step2"));
    assert!(names(get("/t/steps?step=2").await).contains("step2"));
    assert_eq!(get("/t/steps?step=3").await.status, 404);
}
