//! Roles, permissions, groups, departments, designations, attributes and tenants.
use fw_core::Tenancy;
use fw_testkit::Env;
use serde_json::{json, Value};
use sqlx::Connection;

struct World {
    env: Env,
    root: String,
    admin: String,
    other: String,
    member: (i64, String),
}

async fn world() -> World {
    let env = Env::new().await;
    let root = env.user("root", 1, &["platform_admin"]).await.1;
    let admin = env.user("admin-one", 1, &["admin"]).await.1;
    let other = env.user("admin-two", 2, &["admin"]).await.1;
    let member = env.user("member-one", 1, &["member"]).await;
    World {
        env,
        root,
        admin,
        other,
        member,
    }
}

async fn ok(env: &Env, method: &str, path: &str, token: &str, body: Value) -> Value {
    let res = env.call(method, path, token, body).await;
    assert_eq!(res.status, 200, "{method} {path}: {}", res.body);
    res.body["data"].clone()
}

#[tokio::test]
async fn roles_permissions_and_groups_need_the_platform_permission() {
    let w = world().await;
    let env = &w.env;
    let calls = [
        ("POST", "/admin/permissions", json!({"name": "reports.read"})),
        ("PUT", "/admin/permissions/1", json!({"group_name": "x"})),
        ("DELETE", "/admin/permissions/1", Value::Null),
        (
            "POST",
            "/admin/permission-groups",
            json!({"name": "x", "permission_ids": [1]}),
        ),
        ("PUT", "/admin/permission-groups/files", json!({"name": "x"})),
        ("DELETE", "/admin/permission-groups/files", Value::Null),
        ("PUT", "/admin/roles/2", json!({"seniority": 5})),
        ("DELETE", "/admin/roles/2", Value::Null),
        ("PUT", "/admin/roles/2/permissions", json!({"permission_ids": []})),
        ("DELETE", "/admin/roles/2/permissions/1", Value::Null),
        ("GET", "/admin/tenants", Value::Null),
        ("POST", "/admin/tenants", json!({"name": "mine"})),
        ("PUT", "/admin/tenants/2", json!({"name": "mine"})),
    ];
    for (method, path, body) in calls {
        for token in [&w.admin, &w.other, &w.member.1] {
            let res = env.call(method, path, token, body.clone()).await;
            assert_eq!(res.status, 403, "{method} {path}: {}", res.body);
        }
    }
}

#[tokio::test]
async fn roles_permissions_and_groups_change() {
    let w = world().await;
    let (env, root) = (&w.env, w.root.as_str());
    let id = |v: &Value| v["id"].as_i64().expect("id");
    let read = id(&ok(env, "POST", "/admin/permissions", root, json!({"name": "reports.read"})).await);
    let write = id(&ok(env, "POST", "/admin/permissions", root, json!({"name": "reports.send"})).await);
    ok(
        env,
        "PUT",
        &format!("/admin/permissions/{write}"),
        root,
        json!({"name": "reports.write"}),
    )
    .await;
    let group = json!({"name": "reports", "permission_ids": [read, write]});
    ok(env, "POST", "/admin/permission-groups", root, group.clone()).await;
    assert_eq!(
        env.call("POST", "/admin/permission-groups", root, group).await.status,
        409
    );
    let renamed = json!({"name": "reporting", "permission_ids": [read]});
    ok(env, "PUT", "/admin/permission-groups/reports", root, renamed).await;
    let moved: String = env
        .value(&format!("select group_name from permissions where id = {write}"))
        .await;
    assert_eq!(moved, "general");

    let role = id(&ok(
        env,
        "POST",
        "/admin/roles",
        root,
        json!({"name": "analyst", "seniority": 20}),
    )
    .await);
    let one = format!("/admin/roles/{role}");
    let holds = format!("{one}/permissions");
    ok(
        env,
        "PUT",
        &holds,
        root,
        json!({"groups": ["reporting"], "permission_ids": [write]}),
    )
    .await;
    let got = ok(env, "GET", &one, root, Value::Null).await;
    assert_eq!(got["permissions"], json!(["reports.read", "reports.write"]));
    ok(env, "DELETE", &format!("{holds}/{write}"), root, Value::Null).await;
    ok(env, "PUT", &one, root, json!({"name": "analysts"})).await;
    assert_eq!(env.call("GET", &one, &w.member.1, Value::Null).await.status, 403);

    env.sql(&format!(
        "insert into user_roles (user_id, role_id, tenant_id) values ({}, {role}, 1)",
        w.member.0
    ))
    .await;
    assert!(
        env.call("DELETE", &one, root, Value::Null)
            .await
            .status
            .is_client_error(),
        "in use"
    );
    env.sql(&format!("delete from user_roles where role_id = {role}")).await;
    ok(env, "DELETE", &one, root, Value::Null).await;
    ok(env, "DELETE", "/admin/permission-groups/reporting", root, Value::Null).await;
    ok(env, "DELETE", &format!("/admin/permissions/{read}"), root, Value::Null).await;
    // Built-in names stay.
    for (method, path, body) in [
        ("DELETE", "/admin/roles/2", Value::Null),
        ("PUT", "/admin/roles/2", json!({"name": "guest"})),
        ("POST", "/admin/permissions", json!({"name": "platform.other"})),
    ] {
        assert_eq!(env.call(method, path, root, body).await.status, 400, "{method} {path}");
    }
}

#[tokio::test]
async fn departments_and_designations_belong_to_one_tenant() {
    let w = world().await;
    let env = &w.env;
    for kind in ["departments", "designations"] {
        let base = format!("/admin/{kind}");
        let new = json!({"name": "head"});
        assert_eq!(env.call("POST", &base, &w.member.1, new.clone()).await.status, 403);
        let id = ok(env, "POST", &base, &w.admin, new).await["id"].clone();
        let one = format!("{base}/{id}");
        let change = json!({"name": "chief"});
        assert_eq!(env.call("PUT", &one, &w.member.1, change.clone()).await.status, 403);
        assert_eq!(env.call("DELETE", &one, &w.member.1, Value::Null).await.status, 403);
        assert!(env
            .call("PUT", &one, &w.other, change.clone())
            .await
            .status
            .is_client_error());
        assert_eq!(env.call("DELETE", &one, &w.other, Value::Null).await.status, 404);
        ok(env, "PUT", &one, &w.admin, change).await;
        let theirs = ok(env, "GET", &base, &w.other, Value::Null).await;
        assert_eq!(theirs["rows"], json!([]));
        let dropdown = format!("/admin/dropdowns/{kind}");
        assert_eq!(
            ok(env, "GET", &dropdown, &w.admin, Value::Null).await[0]["label"],
            "chief"
        );
        assert_eq!(ok(env, "GET", &dropdown, &w.other, Value::Null).await, json!([]));
        assert_eq!(env.call("GET", &dropdown, &w.member.1, Value::Null).await.status, 403);
        ok(env, "DELETE", &one, &w.admin, Value::Null).await;
    }
    let top = ok(env, "POST", "/admin/designations", &w.admin, json!({"name": "top"})).await["id"].clone();
    let below = json!({"name": "below", "senior_id": top});
    assert_eq!(
        env.call("POST", "/admin/designations", &w.other, below.clone())
            .await
            .status,
        400
    );
    let below = ok(env, "POST", "/admin/designations", &w.admin, below).await["id"].clone();
    let looped = json!({"name": "top", "senior_id": below});
    assert_eq!(
        env.call("PUT", &format!("/admin/designations/{top}"), &w.admin, looped)
            .await
            .status,
        400
    );
}

#[tokio::test]
async fn attributes_merge_with_the_most_specific_winning() {
    let w = world().await;
    let env = &w.env;
    let attributes =
        |pairs: &[(&str, i64)]| Value::Array(pairs.iter().map(|(l, v)| json!({"label": l, "value": v})).collect());
    let body = json!({"attributes": attributes(&[("limit", 1), ("seats", 5)])});
    ok(env, "PUT", "/admin/roles/2", &w.root, body).await;
    let dept = json!({"name": "sales", "attributes": attributes(&[("limit", 2)])});
    let dept = ok(env, "POST", "/admin/departments", &w.admin, dept).await["id"].clone();
    env.sql(&format!(
        "update user_roles set department_id = {dept} where user_id = {}",
        w.member.0
    ))
    .await;
    let got = ok(env, "GET", "/profile/attributes", &w.member.1, Value::Null).await;
    assert_eq!(got, attributes(&[("limit", 2), ("seats", 5)]));
    assert_eq!(
        env.call("GET", "/profile/attributes", "", Value::Null).await.status,
        401
    );
}

#[tokio::test]
async fn a_new_tenant_has_its_creator_as_admin() {
    let w = world().await;
    let env = &w.env;
    let made = ok(
        env,
        "POST",
        "/admin/tenants",
        &w.root,
        json!({"name": "third", "parent_id": 1}),
    )
    .await;
    let id = made["id"].as_i64().expect("id");
    let admins: i64 = env
        .value(&format!(
            "select count(*) from user_roles where tenant_id = {id} and role_id = 1"
        ))
        .await;
    assert_eq!(admins, 1);
    let one = format!("/admin/tenants/{id}");
    ok(
        env,
        "PUT",
        &one,
        &w.root,
        json!({"name": "third-renamed", "parent_id": 2}),
    )
    .await;
    let looped = json!({"name": "second", "parent_id": id});
    assert_eq!(env.call("PUT", "/admin/tenants/2", &w.root, looped).await.status, 400);
    let default = json!({"name": "other"});
    assert_eq!(env.call("PUT", "/admin/tenants/1", &w.root, default).await.status, 400);
    assert_eq!(
        ok(env, "GET", "/admin/tenants", &w.root, Value::Null)
            .await
            .as_array()
            .map(Vec::len),
        Some(3)
    );
}

#[tokio::test]
async fn with_a_database_per_tenant_a_new_tenants_database_is_migrated() {
    let mut env = Env::with(|c| c.tenancy = Tenancy::PerDatabase, Vec::new()).await;
    let root = env.user("root", 1, &["platform_admin"]).await.1;
    let url = env.scratch.create("tenant").await;
    let without = json!({"name": "third"});
    assert_eq!(env.call("POST", "/admin/tenants", &root, without).await.status, 400);
    for taken in [
        env.app.cfg.database_url.clone(),
        "postgres://nobody@127.0.0.1:1/none".into(),
    ] {
        let body = json!({"name": "third", "database_url": taken});
        assert_eq!(env.call("POST", "/admin/tenants", &root, body).await.status, 400);
    }
    let body = json!({"name": "third", "database_url": url});
    let res = env.call("POST", "/admin/tenants", &root, body).await;
    assert_eq!(res.status, 200, "{}", res.body);
    assert!(res.body.get("warning").is_none(), "{}", res.body);
    let mut db = sqlx::PgConnection::connect(&url).await.expect("tenant database");
    let tables: i64 = sqlx::query_scalar("select count(*) from information_schema.tables where table_name = 'items'")
        .fetch_one(&mut db)
        .await
        .expect("count");
    assert_eq!(tables, 1);
}
