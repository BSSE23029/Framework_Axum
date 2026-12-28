use axum::body::Body;
use axum::http::Request;
use chrono::{Duration, Utc};
use fw_payments::apis::apple::apply;
use fw_testkit::Env;

#[tokio::test]
async fn apple_renewal_extends_grants_and_revocation_ends_them() {
    let env = Env::new().await;
    let (user, _) = env.user("buyer", 1, &["member"]).await;
    env.sql(&format!(
        "insert into payment_plans (tenant_id, name, price_cents, currency, duration_days, grants, apple_product_id)
         values (1, 'pro', 100, 'USD', 30, '{{items.write}}', 'pro.monthly');
         insert into payment_refs (reference, tenant_id, user_id, gateway, gateway_ref)
         values ('r1', 1, {user}, 'apple', 'orig-1')"
    ))
    .await;
    let live = "select count(*) from permission_grants where permission = 'items.write' and expires_at > now()";

    let month = Utc::now() + Duration::days(30);
    let status = apply(&env.app, "n1", "SUBSCRIBED", "orig-1", "pro.monthly", month).await;
    assert_eq!(status.unwrap(), "active");
    assert_eq!(env.value::<i64>(live).await, 1);

    let later = Utc::now() + Duration::days(60);
    apply(&env.app, "n2", "DID_RENEW", "orig-1", "pro.monthly", later)
        .await
        .unwrap();
    let until: chrono::DateTime<Utc> = env.value("select expires_at from permission_grants").await;
    assert!(until > month + Duration::days(29), "{until}");

    apply(&env.app, "n3", "REFUND", "orig-1", "pro.monthly", later)
        .await
        .unwrap();
    assert_eq!(env.value::<i64>(live).await, 0);
}

#[tokio::test]
async fn a_paid_callback_must_carry_the_plan_price() {
    for (key, value) in [
        ("KUICKPAY_INSTITUTION_ID", "i"),
        ("KUICKPAY_SECURED_KEY", "k"),
        ("KUICKPAY_BASE_URL", "http://127.0.0.1:1"),
    ] {
        std::env::set_var(key, value);
    }
    let env = Env::new().await;
    let (user, _) = env.user("payer", 1, &["member"]).await;
    env.sql(&format!(
        "insert into payment_plans (tenant_id, name, price_cents, currency, duration_days)
         values (1, 'pro', 1250, 'PKR', 30);
         insert into payment_refs (reference, tenant_id, user_id, gateway) values ('o1', 1, {user}, 'kuickpay');
         insert into transactions (tenant_id, user_id, plan_id, reference, gateway, amount_cents, currency, status)
         select 1, {user}, id, 'o1', 'kuickpay', 1250, 'PKR', 'pending' from payment_plans"
    ))
    .await;
    let callback = |amount: &str| {
        let signature = format!(
            "{:x}",
            md5::compute("OrderId=o1&TransactionId=t1&KuickpaySecuredKey=k&ResponseCode=00")
        );
        let body = format!("OrderId=o1&TransactionId=t1&ResponseCode=00&Signature={signature}{amount}");
        let req = Request::post("/payments/webhook/kuickpay")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(body))
            .expect("request");
        env.send(req)
    };
    let status = "select status from transactions";
    for wrong in ["&amountPaid=1.00", ""] {
        let res = callback(wrong).await;
        assert_eq!(res.status, 400, "{wrong:?}: {}", res.body);
        assert_eq!(env.value::<String>(status).await, "pending");
    }
    let res = callback("&amountPaid=12.50").await;
    assert_eq!(res.status, 200, "{}", res.body);
    assert_eq!(env.value::<String>(status).await, "paid");
}
