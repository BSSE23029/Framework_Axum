//! Row scoping: what `ctx` and `scope::users` give a query to bind.
use axum::extract::State;
use fw_core::{authorise, scope, Access, App, Incoming, Reply, Result, Route};
use fw_testkit::Env;
use serde_json::{json, Value};

async fn visible(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Session).await?;
    let mut users = scope::users(&app, &ctx).await?;
    users.sort_unstable();
    Reply::ok(&json!({ "users": users, "tenants": ctx.tenant_ids }))
}

#[tokio::test]
async fn each_scope_sees_its_own_slice() {
    let env = Env::with(|_| {}, vec![Route::new("GET", "/t/visible", visible)]).await;
    let (boss, token) = env.user("boss", 1, &["admin"]).await;
    let (lead, _) = env.user("lead", 1, &["member"]).await;
    let (junior, _) = env.user("junior", 1, &["member"]).await;
    let (branch, _) = env.user("branch", 2, &["member"]).await;
    env.sql(&format!(
        "update tenants set parent_id = 1 where id = 2;
         insert into departments (tenant_id, name) values (1, 'sales');
         insert into designations (tenant_id, name) values (1, 'head');
         insert into designations (tenant_id, name, senior_id) select 1, 'lead', id from designations where name = 'head';
         insert into designations (tenant_id, name, senior_id) select 1, 'rep', id from designations where name = 'lead';
         update user_roles set designation_id = (select id from designations where name = 'head') where user_id = {boss};
         update user_roles set designation_id = (select id from designations where name = 'rep') where user_id = {junior};
         update user_roles set department_id = (select id from departments) where user_id in ({boss}, {lead})"
    ))
    .await;

    for (rule, users, tenants) in [
        ("own", vec![boss], vec![1]),
        ("department", vec![boss, lead], vec![1]),
        ("team", vec![boss, junior], vec![1]),
        ("seniority", vec![boss, lead, junior], vec![1]),
        ("tenant", vec![boss, lead, junior], vec![1]),
        ("tree", vec![boss, lead, junior, branch], vec![1, 2]),
    ] {
        env.sql(&format!(
            "update user_roles set scope = '{rule}' where user_id = {boss}"
        ))
        .await;
        let res = env.call("GET", "/t/visible", &token, Value::Null).await;
        assert_eq!(res.body["data"]["users"], json!(users), "{rule}");
        let mut got: Vec<i64> = serde_json::from_value(res.body["data"]["tenants"].clone()).expect("tenants");
        got.sort_unstable();
        assert_eq!(got, tenants, "{rule}");
    }
}
