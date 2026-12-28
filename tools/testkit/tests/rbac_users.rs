//! Users and their assignments: two tenants, a member without rights, and the seniority guard.
use fw_testkit::Env;
use serde_json::{json, Value};

struct World {
    env: Env,
    admin: (i64, String),
    other: (i64, String),
    member: (i64, String),
    root: (i64, String),
}

async fn world() -> World {
    let env = Env::new().await;
    let admin = env.user("admin-one", 1, &["admin"]).await;
    let other = env.user("admin-two", 2, &["admin"]).await;
    let member = env.user("member-one", 1, &["member"]).await;
    let root = env.user("root", 1, &["platform_admin"]).await;
    World {
        env,
        admin,
        other,
        member,
        root,
    }
}

async fn role(env: &Env, name: &str) -> i64 {
    env.value(&format!("select id from roles where name = '{name}'")).await
}

async fn new_user(w: &World, name: &str) -> i64 {
    let body = json!({"email": format!("dev.by.raza+{name}@gmail.com"), "full_name": name});
    let res = w.env.call("POST", "/admin/users", &w.admin.1, body).await;
    assert_eq!(res.status, 200, "{}", res.body);
    res.body["data"]["id"].as_i64().expect("id")
}

#[tokio::test]
async fn create_read_update_deactivate_reactivate() {
    let w = world().await;
    let id = new_user(&w, "hire").await;
    let one = format!("/admin/users/{id}");
    let res = w.env.call("GET", &one, &w.admin.1, Value::Null).await;
    assert_eq!(res.body["data"]["roles"][0]["role_id"], role(&w.env, "member").await);
    let token = w.env.token(id).await;

    let change = json!({"full_name": "Renamed", "phone": "+923001234567"});
    let res = w.env.call("PUT", &one, &w.admin.1, change).await;
    assert_eq!(res.body["data"]["full_name"], "Renamed", "{}", res.body);
    let again = json!({"email": "dev.by.raza+hire@gmail.com", "full_name": "twice"});
    assert_eq!(w.env.call("POST", "/admin/users", &w.admin.1, again).await.status, 409);
    let dead = json!({"email": "x@nowhere.invalid", "full_name": "no mx"});
    assert_eq!(w.env.call("POST", "/admin/users", &w.admin.1, dead).await.status, 400);

    let res = w.env.call("DELETE", &one, &w.admin.1, Value::Null).await;
    assert_eq!(res.body["data"]["account"], true, "{}", res.body);
    assert_eq!(w.env.call("GET", "/profile", &token, Value::Null).await.status, 401);
    let res = w.env.call("PUT", &one, &w.admin.1, json!({"active": true})).await;
    assert_eq!(res.body["data"]["active"], true, "{}", res.body);
    let token = w.env.token(id).await;
    assert_eq!(w.env.call("GET", "/profile", &token, Value::Null).await.status, 200);
    let audited: i64 = w
        .env
        .value("select count(*) from admin_audit where action like 'user.%'")
        .await;
    assert_eq!(audited, 4);
}

#[tokio::test]
async fn others_cannot_touch_the_user() {
    let w = world().await;
    let id = new_user(&w, "mine").await;
    let one = format!("/admin/users/{id}");
    let roles = format!("{one}/roles");
    let calls = [
        ("GET", one.as_str(), Value::Null),
        ("PUT", one.as_str(), json!({"full_name": "stolen"})),
        ("DELETE", one.as_str(), Value::Null),
        ("PUT", roles.as_str(), json!({"roles": []})),
    ];
    for (method, path, body) in calls {
        let res = w.env.call(method, path, &w.member.1, body.clone()).await;
        assert_eq!(res.status, 403, "member: {method} {path}");
        let res = w.env.call(method, path, &w.other.1, body).await;
        assert_eq!(res.status, 404, "other tenant: {method} {path}: {}", res.body);
    }
    // Nobody acts on themselves or on someone more senior.
    for target in [w.admin.0, w.root.0] {
        let path = format!("/admin/users/{target}");
        assert_eq!(w.env.call("DELETE", &path, &w.admin.1, Value::Null).await.status, 403);
    }
}

#[tokio::test]
async fn a_shared_user_only_loses_this_tenant() {
    let w = world().await;
    let id = new_user(&w, "shared").await;
    let member = role(&w.env, "member").await;
    w.env
        .sql(&format!(
            "insert into user_roles (user_id, role_id, tenant_id) values ({id}, {member}, 2)"
        ))
        .await;
    let one = format!("/admin/users/{id}");
    let res = w.env.call("PUT", &one, &w.admin.1, json!({"full_name": "no"})).await;
    assert_eq!(res.status, 403, "the account belongs to two tenants");
    let res = w.env.call("DELETE", &one, &w.admin.1, Value::Null).await;
    assert_eq!(res.body["data"]["account"], false, "{}", res.body);
    let left: i64 = w
        .env
        .value(&format!(
            "select tenant_id from user_roles where user_id = {id} and active"
        ))
        .await;
    assert_eq!(left, 2);
    assert!(
        w.env
            .value::<bool>(&format!("select active from users where id = {id}"))
            .await
    );
}

#[tokio::test]
async fn assignments_stay_inside_the_tenant_and_the_callers_rights() {
    let w = world().await;
    let id = new_user(&w, "staff").await;
    w.env
        .sql(
            "insert into departments (tenant_id, name) values (2, 'theirs');
             insert into roles (name, seniority) values ('boss', 0), ('odd', 50);
             insert into permissions (name) values ('odd.thing');
             insert into role_permissions select r.id, p.id from roles r, permissions p
             where r.name = 'odd' and p.name = 'odd.thing'",
        )
        .await;
    let theirs: i64 = w.env.value("select id from departments where name = 'theirs'").await;
    let member = role(&w.env, "member").await;
    let assign =
        |role_id: i64, department: Option<i64>| json!({"user_id": id, "role_id": role_id, "department_id": department});
    let res = w
        .env
        .call("POST", "/admin/user-roles", &w.admin.1, assign(member, Some(theirs)))
        .await;
    assert_eq!(res.status, 404, "another tenant's department: {}", res.body);
    for name in ["boss", "odd", "platform_admin"] {
        let body = assign(role(&w.env, name).await, None);
        let res = w.env.call("POST", "/admin/user-roles", &w.admin.1, body).await;
        assert_eq!(res.status, 403, "{name}: {}", res.body);
    }
    let tree = json!({"user_id": id, "role_id": member, "scope": "tree"});
    assert_eq!(
        w.env.call("POST", "/admin/user-roles", &w.admin.1, tree).await.status,
        403
    );

    let res = w
        .env
        .call("POST", "/admin/user-roles", &w.admin.1, assign(member, None))
        .await;
    let link = res.body["data"]["id"].as_i64().expect("link");
    let one = format!("/admin/user-roles/{link}");
    let change = json!({"scope": "own"});
    assert_eq!(w.env.call("PUT", &one, &w.member.1, change.clone()).await.status, 403);
    assert_eq!(w.env.call("PUT", &one, &w.other.1, change.clone()).await.status, 404);
    let res = w.env.call("PUT", &one, &w.admin.1, change).await;
    assert_eq!(res.body["data"]["scope"], "own", "{}", res.body);

    let roles = format!("/admin/users/{id}/roles");
    let res = w
        .env
        .call("PUT", &roles, &w.admin.1, json!({"roles": [{"role_id": 1}]}))
        .await;
    assert_eq!(res.status, 200, "{}", res.body);
    let held: String = w
        .env
        .value(&format!(
            "select string_agg(role_id::text, ',') from user_roles where user_id = {id} and active"
        ))
        .await;
    assert_eq!(held, "1");
    let res = w.env.call("DELETE", &one, &w.other.1, Value::Null).await;
    assert_eq!(res.status, 404);
}

#[tokio::test]
async fn permissions_can_be_added_to_and_taken_from_one_assignment() {
    let w = world().await;
    let id = new_user(&w, "tuned").await;
    let token = w.env.token(id).await;
    let link: i64 = w
        .env
        .value(&format!("select id from user_roles where user_id = {id}"))
        .await;
    let permission = |name: &str| format!("select id from permissions where name = '{name}'");
    let read: i64 = w.env.value(&permission("items.read")).await;
    let write: i64 = w.env.value(&permission("items.write")).await;
    let platform: i64 = w.env.value(&permission("platform.admin")).await;
    let path = format!("/admin/user-roles/{link}/permissions");
    let body = json!({"assign": [write, platform], "revoke": [read]});
    assert_eq!(w.env.call("POST", &path, &w.member.1, body.clone()).await.status, 403);
    assert_eq!(w.env.call("POST", &path, &w.other.1, body.clone()).await.status, 404);
    let res = w.env.call("POST", &path, &w.admin.1, body).await;
    assert_eq!(res.body["data"]["skipped"], json!([platform]), "{}", res.body);
    let res = w.env.call("GET", "/profile", &token, Value::Null).await;
    assert_eq!(res.body["data"]["permissions"], json!(["items.write"]), "{}", res.body);
}

#[tokio::test]
async fn a_dropped_assignment_forgets_its_extras_and_platform_rights_are_never_extras() {
    let w = world().await;
    let id = new_user(&w, "again").await;
    let token = w.env.token(id).await;
    let member = role(&w.env, "member").await;
    let link: i64 = w
        .env
        .value(&format!("select id from user_roles where user_id = {id}"))
        .await;
    let write: i64 = w
        .env
        .value("select id from permissions where name = 'items.write'")
        .await;
    let platform: i64 = w
        .env
        .value("select id from permissions where name = 'platform.admin'")
        .await;
    let path = format!("/admin/user-roles/{link}/permissions");
    let res = w
        .env
        .call("POST", &path, &w.root.1, json!({"assign": [write, platform]}))
        .await;
    assert_eq!(res.body["data"]["skipped"], json!([platform]), "{}", res.body);

    let permissions = || async {
        let res = w.env.call("GET", "/profile", &token, Value::Null).await;
        res.body["data"]["permissions"].clone()
    };
    let one = format!("/admin/user-roles/{link}");
    let roles = format!("/admin/users/{id}/roles");
    for (method, path, body) in [("DELETE", &one, Value::Null), ("PUT", &roles, json!({"roles": []}))] {
        w.env
            .call(
                "POST",
                &format!("{one}/permissions"),
                &w.admin.1,
                json!({"assign": [write]}),
            )
            .await;
        assert_eq!(
            w.env.call(method, path, &w.admin.1, body).await.status,
            200,
            "{method} {path}"
        );
        let again = json!({"user_id": id, "role_id": member});
        assert_eq!(
            w.env.call("POST", "/admin/user-roles", &w.admin.1, again).await.status,
            200
        );
        assert_eq!(permissions().await, json!(["items.read"]), "{method} {path}");
    }
}

#[tokio::test]
async fn a_department_scoped_admin_reaches_only_their_department() {
    let w = world().await;
    let inside = new_user(&w, "inside").await;
    let outside = new_user(&w, "outside").await;
    let member = role(&w.env, "member").await;
    w.env
        .sql(&format!(
            "insert into departments (tenant_id, name) values (1, 'sales');
             update user_roles set department_id = (select id from departments where name = 'sales'),
                 scope = 'department' where user_id = {};
             update user_roles set department_id = (select id from departments where name = 'sales')
                 where user_id = {inside}",
            w.admin.0
        ))
        .await;
    for (user, status) in [(inside, 200), (outside, 403)] {
        let one = format!("/admin/users/{user}");
        assert_eq!(w.env.call("GET", &one, &w.admin.1, Value::Null).await.status, status);
        let change = json!({"full_name": "checked"});
        assert_eq!(w.env.call("PUT", &one, &w.admin.1, change).await.status, status);
    }
    let wider = json!({"user_id": inside, "role_id": member, "scope": "tenant"});
    assert_eq!(
        w.env.call("POST", "/admin/user-roles", &w.admin.1, wider).await.status,
        403
    );
}
