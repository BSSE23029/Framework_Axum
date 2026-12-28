//! Compiled and run against freshly generated code by `tests/generate.rs`.
mod apis;

use fw_testkit::Env;
use serde_json::{json, Value};

async fn ok(env: &Env, method: &str, path: &str, token: &str, body: Value) -> Value {
    let res = env.call(method, path, token, body).await;
    assert_eq!(res.status, 200, "{method} {path}: {}", res.body);
    res.body["data"].clone()
}

#[tokio::test]
async fn generated_apis_work_and_keep_tenants_apart() {
    let mut routes = apis::categories::routes();
    routes.extend(apis::orders::routes());
    let env = Env::with(|_| {}, routes).await;
    env.sql(include_str!("schema.sql")).await;
    for grants in [
        include_str!("apis/categories/permissions.sql"),
        include_str!("apis/orders/permissions.sql"),
    ] {
        env.sql(grants).await;
    }
    let (one, first) = env.user("crud-one", 1, &["admin"]).await;
    let (two, second) = env.user("crud-two", 2, &["admin"]).await;
    env.sql("update users set full_name = 'Person ' || id").await;

    let tools = ok(&env, "POST", "/categories", &first, json!({"name": "tools"})).await["id"].clone();
    let old = json!({"name": "old"});
    let old = ok(&env, "POST", "/categories", &first, old).await["id"].clone();
    let path = format!("/categories/{old}");
    ok(&env, "PUT", &path, &first, json!({"name": "old", "active": false})).await;
    let secret = ok(&env, "POST", "/categories", &second, json!({"name": "secret"})).await["id"].clone();

    // Dropdown: this tenant's active rows.
    let choices = ok(&env, "GET", "/categories/dropdown", &first, Value::Null).await;
    assert_eq!(choices, json!([{"value": tools, "label": "tools"}]));

    // Joined: labels beside the ids, none for another tenant's rows.
    let mine = json!({"name": "a", "category_id": tools, "owner_id": one});
    let mine = ok(&env, "POST", "/orders", &first, mine).await["id"].clone();
    let got = ok(&env, "GET", &format!("/orders/{mine}"), &first, Value::Null).await;
    assert_eq!(got["category_label"], "tools", "{got}");
    assert_eq!(got["owner_label"], format!("Person {one}"), "{got}");
    let foreign = json!({"name": "b", "category_id": secret, "owner_id": two});
    let foreign = ok(&env, "POST", "/orders", &first, foreign).await["id"].clone();
    let got = ok(&env, "GET", &format!("/orders/{foreign}"), &first, Value::Null).await;
    assert_eq!((&got["category_label"], &got["owner_label"]), (&Value::Null, &Value::Null), "{got}");
    let listed = ok(&env, "GET", "/orders?filter=category_label:tools", &first, Value::Null).await;
    assert_eq!(listed["total"], 1, "{listed}");
    assert_eq!(listed["rows"][0]["owner_label"], format!("Person {one}"), "{listed}");

    // Grouped: written together, read together, another tenant gets nothing.
    let lines = json!([{"title": "x", "qty": 1, "price": 2.5}, {"title": "y", "qty": 2}]);
    let group = json!({"name": "g", "category_id": tools, "order_lines": lines});
    let made = ok(&env, "POST", "/orders/grouped", &first, group).await;
    assert_eq!(made["order_lines"].as_array().map(Vec::len), Some(2), "{made}");
    let path = format!("/orders/{}/grouped", made["id"]);
    let read = ok(&env, "GET", &path, &first, Value::Null).await;
    assert_eq!(read["order_lines"][1]["title"], "y", "{read}");
    for (method, body) in [
        ("GET", Value::Null),
        ("PUT", json!({"name": "taken", "order_lines": []})),
        ("DELETE", Value::Null),
    ] {
        let res = env.call(method, &path, &second, body).await;
        assert_eq!(res.status, 404, "{method}: {}", res.body);
    }
    let change = json!({"name": "g2", "order_lines": [{"title": "z", "qty": 3}]});
    let changed = ok(&env, "PUT", &path, &first, change).await;
    assert_eq!(changed["name"], "g2");
    assert_eq!(changed["order_lines"].as_array().map(Vec::len), Some(1), "{changed}");

    // A bad child row leaves nothing behind.
    let count = "select count(*) from orders";
    let before: i64 = env.value(count).await;
    let bad = json!({"name": "bad", "order_lines": [{"title": "x", "qty": 0}]});
    let res = env.call("POST", "/orders/grouped", &first, bad).await;
    assert!(res.status.is_client_error(), "{}", res.body);
    assert_eq!(env.value::<i64>(count).await, before);
    let bad = json!({"name": "bad", "order_lines": [{"title": "x", "qty": 0}]});
    assert!(env.call("PUT", &path, &first, bad).await.status.is_client_error());
    let kept = ok(&env, "GET", &path, &first, Value::Null).await;
    assert_eq!((&kept["name"], &kept["order_lines"][0]["title"]), (&json!("g2"), &json!("z")));

    let (_, member) = env.user("crud-member", 1, &["member"]).await;
    assert_eq!(env.call("GET", &path, &member, Value::Null).await.status, 403);
    ok(&env, "DELETE", &path, &first, Value::Null).await;
    let left: i64 = env.value("select count(*) from order_lines").await;
    assert_eq!(left, 0);
}
