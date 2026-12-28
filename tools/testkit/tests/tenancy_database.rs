//! A database per tenant: business tables must accept rows for tenants and users that live in `main`.
use fw_core::{sqlx, Ctx, Tenancy};
use fw_payments::apis::apple::apply;
use fw_testkit::Env;
use serde_json::{json, Value};

#[tokio::test]
async fn a_tenant_database_accepts_the_tenants_own_rows() {
    let mut env = Env::with(|c| c.tenancy = Tenancy::PerDatabase, Vec::new()).await;
    env.tenant_database(2).await;
    let (user, token) = env.user("own-db", 2, &["admin"]).await;

    let theme = json!({"name": "t", "header_html": ""});
    let res = env.call("POST", "/template-themes", &token, theme).await;
    assert_eq!(res.status, 200, "{}", res.body);
    let send = json!({"user_id": user, "title": "hello", "channels": ["in_app"]});
    let res = env.call("POST", "/notifications/send", &token, send).await;
    assert_eq!(res.body["data"][0]["ok"], true, "{}", res.body);
    let here: i64 = env.value("select count(*) from notifications").await;
    assert_eq!(here, 0, "the row belongs in the tenant's database");
}

#[tokio::test]
async fn a_subscription_in_a_tenant_database_unlocks_routes() {
    let mut env = Env::with(|c| c.tenancy = Tenancy::PerDatabase, Vec::new()).await;
    env.tenant_database(2).await;
    let (user, token) = env.user("subscriber", 2, &["member"]).await;
    let ctx = Ctx {
        tenant_id: 2,
        user_id: user,
        ..Ctx::default()
    };
    sqlx::query(
        "insert into payment_plans (tenant_id, name, price_cents, currency, duration_days, grants, apple_product_id)
         values (2, 'pro', 100, 'USD', 30, '{payments.plans.read}', 'pro.monthly')",
    )
    .execute(&env.app.db(&ctx).await.expect("tenant database"))
    .await
    .expect("plan");
    env.sql(&format!(
        "insert into payment_refs (reference, tenant_id, user_id, gateway, gateway_ref)
         values ('r', 2, {user}, 'apple', 'orig')"
    ))
    .await;
    let plans = || env.call("GET", "/payments/plans", &token, Value::Null);
    assert_eq!(plans().await.status, 403);
    let month = chrono::Utc::now() + chrono::Duration::days(30);
    apply(&env.app, "n1", "SUBSCRIBED", "orig", "pro.monthly", month)
        .await
        .expect("apply");
    assert_eq!(plans().await.status, 200);
}
