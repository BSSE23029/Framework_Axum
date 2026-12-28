use fw_testkit::Env;
use serde_json::Value;

#[tokio::test]
async fn a_live_grant_unlocks_the_route_for_that_tenant_only() {
    let env = Env::new().await;
    let (user, token) = env.user("member", 1, &["member"]).await;
    let plans = || env.call("GET", "/payments/plans", &token, Value::Null);
    let grant = |tenant: i64, sub: i64, days: i32| {
        format!(
            "insert into permission_grants (tenant_id, user_id, subscription_id, permission, expires_at)
             values ({tenant}, {user}, {sub}, 'payments.plans.read', now() + interval '{days} days')"
        )
    };
    assert_eq!(plans().await.status, 403);
    env.sql(&grant(2, 1, 30)).await;
    assert_eq!(plans().await.status, 403, "another tenant's grant");
    env.sql(&grant(1, 2, -1)).await;
    assert_eq!(plans().await.status, 403, "expired grant");
    env.sql(&grant(1, 3, 30)).await;
    let res = plans().await;
    assert_eq!(res.status, 200, "{}", res.body);
}
