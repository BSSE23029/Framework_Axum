//! Money paths against a local stub of every gateway. Nothing here talks to a real provider, so
//! these prove our side only, not what the providers really send.
use axum::body::{to_bytes, Body};
use axum::extract::Request as Incoming;
use axum::http::{Request, StatusCode};
use fw_payments::util::{hmac_sha256_hex, hmac_sha512_hex};
use fw_testkit::{Env, Response};
use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};

/// Every request the stub got, as (path, body).
static SEEN: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Requests to `path` carrying `needle`. Tests run side by side, so each counts its own.
fn seen(path: &str, needle: &str) -> usize {
    let all = SEEN.lock().expect("seen");
    all.iter().filter(|(p, b)| p == path && b.contains(needle)).count()
}

fn jazz_hash(fields: &mut Vec<(String, String)>) {
    fields.sort();
    let mut parts = vec!["salt".to_owned()];
    parts.extend(fields.iter().filter(|(_, v)| !v.is_empty()).map(|(_, v)| v.clone()));
    let hash = hmac_sha256_hex(b"salt", parts.join("&").as_bytes()).to_uppercase();
    fields.push(("pp_SecureHash".into(), hash));
}

async fn answer(req: Incoming) -> (StatusCode, String) {
    let path = req.uri().path().to_owned();
    let body = to_bytes(req.into_body(), 1 << 20).await.expect("body");
    let body = String::from_utf8_lossy(&body).into_owned();
    SEEN.lock().expect("seen").push((path.clone(), body.clone()));
    let ok = |v: Value| (StatusCode::OK, v.to_string());
    // An amount of 7.77 or price of 999 stands for "the gateway never answered properly".
    let lost = (StatusCode::INTERNAL_SERVER_ERROR, "lost".to_owned());
    match path.as_str() {
        "/KPToken" => ok(json!({ "auth_token": "kp-token" })),
        "/PaymentInquiry/Inquire" => ok(json!({ "pp_ResponseCode": "000", "pp_PaymentResponseCode": "121",
            "pp_TxnType": "MWALLET" })),
        "/Purchase/DoMWalletRefundTransaction" if body.contains("\"pp_Amount\":\"777\"") => lost,
        "/Purchase/DoMWalletRefundTransaction" => ok(json!({ "pp_ResponseCode": "000" })),
        "/xml/v1/request.api" if body.starts_with("{\"createCustomerProfileRequest\"") => {
            ok(json!({ "messages": { "resultCode": "Ok" }, "customerProfileId": "c1",
                "customerPaymentProfileIdList": ["p1"] }))
        }
        "/xml/v1/request.api" if body.contains("\"9.99\"") => lost,
        "/xml/v1/request.api" if body.contains("\"6.66\"") => {
            ok(json!({ "transactionResponse": { "responseCode": "2" } }))
        }
        "/xml/v1/request.api" => ok(json!({ "transactionResponse": { "responseCode": "1", "transId": "t-1" } })),
        "/v1/customers" => ok(json!({ "id": if body.contains("tenant_id%5D=2") { "cus_two" } else { "cus_one" } })),
        "/v1/setup_intents" => ok(json!({ "client_secret": "seti_secret" })),
        "/v1/payment_methods/pm_mine" => ok(json!({ "id": "pm_mine", "customer": null })),
        "/v1/payment_methods/pm_mine/attach" => {
            ok(json!({ "id": "pm_mine", "card": { "brand": "visa", "last4": "4242" } }))
        }
        "/v1/payment_methods/pm_theirs" => ok(json!({ "id": "pm_theirs", "customer": "cus_other" })),
        "/v1/payment_methods/pm_mine/detach" => ok(json!({ "id": "pm_mine" })),
        "/v1/products" => ok(json!({ "id": "prod_1" })),
        "/v1/prices" => ok(json!({ "id": "price_1" })),
        "/v1/subscriptions" => ok(json!({ "id": "sub_1", "status": "active" })),
        "/v1/subscriptions/sub_1" => ok(json!({ "id": "sub_1", "items": { "data": [{ "id": "si_1" }] } })),
        _ => (StatusCode::NOT_FOUND, "{}".to_owned()),
    }
}

/// One stub for the whole binary, on its own runtime so no test's shutdown takes it away.
fn stub() {
    static STUB: OnceLock<()> = OnceLock::new();
    STUB.get_or_init(|| {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        std::thread::spawn(move || {
            tokio::runtime::Runtime::new().expect("runtime").block_on(async {
                let listener = tokio::net::TcpListener::from_std(listener).expect("listener");
                axum::serve(listener, axum::Router::new().fallback(answer))
                    .await
                    .expect("stub");
            })
        });
        for key in [
            "STRIPE_API_BASE",
            "JAZZCASH_API_URL",
            "KUICKPAY_BASE_URL",
            "AUTHORIZE_NET_API_URL",
        ] {
            std::env::set_var(key, &base);
        }
        for (key, value) in [
            ("STRIPE_SECRET_KEY", "sk_stub"),
            ("STRIPE_PUBLISHABLE_KEY", "pk_stub"),
            ("STRIPE_WEBHOOK_SECRET", "whsec_stub"),
            ("JAZZCASH_MERCHANT_ID", "m"),
            ("JAZZCASH_PASSWORD", "pw"),
            ("JAZZCASH_INTEGRITY_SALT", "salt"),
            ("JAZZCASH_CHECKOUT_URL", "http://127.0.0.1:1/pay"),
            ("JAZZCASH_MERCHANT_MPIN", "0000"),
            ("KUICKPAY_INSTITUTION_ID", "i"),
            ("KUICKPAY_SECURED_KEY", "k"),
            ("AUTHORIZE_NET_LOGIN_ID", "l"),
            ("AUTHORIZE_NET_TRANSACTION_KEY", "t"),
            ("AUTHORIZE_NET_SIGNATURE_KEY", "6162"),
            ("PAYMENTS_RETURN_BASE", "http://api.local"),
            ("FRONTEND_URL", "http://web.local"),
        ] {
            std::env::set_var(key, value);
        }
    });
}

/// An admin of each tenant, and a plan of tenant 1.
struct World {
    env: Env,
    one: (i64, String),
    two: (i64, String),
}

async fn world() -> World {
    stub();
    let env = Env::new().await;
    let one = env.user("one", 1, &["admin"]).await;
    let two = env.user("two", 2, &["admin"]).await;
    World { env, one, two }
}

impl World {
    async fn plan(&self, price: i64, currency: &str, extra: &str) -> i64 {
        let (cols, vals) = extra.split_once('|').unwrap_or(("", ""));
        let n = self.env.value::<i64>("select count(*) from payment_plans").await;
        self.env
            .value(&format!(
                "insert into payment_plans (tenant_id, name, price_cents, currency, duration_days{cols})
                 values (1, 'plan {n}', {price}, '{currency}', 30{vals}) returning id"
            ))
            .await
    }

    async fn call(&self, method: &str, path: &str, body: Value) -> Response {
        self.env.call(method, path, &self.one.1, body).await
    }

    async fn other(&self, method: &str, path: &str, body: Value) -> Response {
        self.env.call(method, path, &self.two.1, body).await
    }

    async fn count(&self, table_and_where: &str) -> i64 {
        self.env.value(&format!("select count(*) from {table_and_where}")).await
    }

    async fn text(&self, sql: &str) -> String {
        self.env.value(sql).await
    }

    async fn jazz_return(&self, path: &str, reference: &str, code: &str, amount: &str) -> (StatusCode, Value, String) {
        let mut fields: Vec<(String, String)> = [
            ("pp_TxnRefNo", reference),
            ("pp_ResponseCode", code),
            ("pp_Amount", amount),
            ("pp_TxnType", "MWALLET"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        jazz_hash(&mut fields);
        let body: Vec<String> = fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let res = self.form(path, body.join("&")).await;
        let to = res
            .headers
            .get("location")
            .map(|v| v.to_str().expect("location").to_owned());
        (res.status, res.body, to.unwrap_or_default())
    }

    async fn form(&self, path: &str, body: String) -> Response {
        let req = Request::post(path)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(body))
            .expect("request");
        self.env.send(req).await
    }

    async fn stripe_event(&self, event: Value) -> Response {
        let body = event.to_string();
        let ts = chrono::Utc::now().timestamp();
        let sig = hmac_sha256_hex(b"whsec_stub", format!("{ts}.{body}").as_bytes());
        let req = Request::post("/payments/webhook/stripe")
            .header("stripe-signature", format!("t={ts},v1={sig}"))
            .body(Body::from(body))
            .expect("request");
        self.env.send(req).await
    }
}

#[tokio::test]
async fn jazzcash_settles_once_and_refunds_stay_in_their_tenant() {
    let w = world().await;
    let plan = w.plan(1250, "PKR", ", credits, grants|, 10, '{items.write}'").await;
    let res = w
        .call(
            "POST",
            "/payments/checkout",
            json!({ "plan_id": plan, "gateway": "jazzcash" }),
        )
        .await;
    assert_eq!(res.status, 200, "{}", res.body);
    let reference = res.body["data"]["fields"]["pp_TxnRefNo"]
        .as_str()
        .expect("ref")
        .to_owned();
    let other = w
        .other(
            "POST",
            "/payments/checkout",
            json!({ "plan_id": plan, "gateway": "jazzcash" }),
        )
        .await;
    assert_eq!(other.status, 404, "another tenant's plan");

    let hook = "/payments/webhook/jazzcash";
    let forged = format!("pp_TxnRefNo={reference}&pp_ResponseCode=000&pp_Amount=1250&pp_SecureHash=AA");
    let res = w.form(hook, forged).await;
    assert_eq!((res.status.as_u16(), res.body), (401, json!(199)));
    assert_eq!(w.jazz_return(hook, &reference, "000", "1").await.0, 400);
    // A voucher waiting for cash is neither paid nor failed.
    assert_eq!(w.jazz_return(hook, &reference, "124", "1250").await.0, 200);
    assert_eq!(w.text("select status from transactions").await, "pending");
    let (status, body, _) = w.jazz_return(hook, &reference, "000", "1250").await;
    assert_eq!((status.as_u16(), body), (200, json!("000")));
    let (status, _, to) = w
        .jazz_return("/payments/return/jazzcash", &reference, "000", "1250")
        .await;
    assert_eq!(
        (status.as_u16(), to.as_str()),
        (303, "http://web.local/payment/success?gateway=jazzcash")
    );
    assert_eq!(w.count("invoices").await, 1);
    assert_eq!(w.count("subscriptions").await, 1);

    let id: i64 = w.env.value("select id from transactions").await;
    let path = format!("/payments/transactions/{id}");
    assert_eq!(w.call("GET", &path, Value::Null).await.body["data"]["status"], "paid");
    assert_eq!(w.other("GET", &path, Value::Null).await.status, 404);
    let refund = format!("{path}/refund");
    assert_eq!(w.other("POST", &refund, json!({})).await.status, 404);
    assert_eq!(
        w.call("POST", &refund, json!({ "amount_cents": 1251 })).await.status,
        400
    );
    let res = w.call("POST", &refund, json!({ "amount_cents": 250 })).await;
    assert_eq!(res.body["data"]["status"], "partially_refunded", "{}", res.body);
    let res = w.call("POST", &refund, json!({})).await;
    assert_eq!(res.body["data"]["status"], "refunded", "{}", res.body);
    assert_eq!(res.body["data"]["refunded_cents"], 1000);
    assert_eq!(w.call("POST", &refund, json!({})).await.status, 400, "nothing left");
    assert_eq!(w.text("select status from subscriptions").await, "cancelled");
    assert_eq!(w.count("permission_grants").await, 0);
    assert_eq!(
        w.env.value::<i64>("select sum(delta)::bigint from credit_ledger").await,
        0
    );
    assert_eq!(seen("/Purchase/DoMWalletRefundTransaction", &reference), 2);
}

#[tokio::test]
async fn an_unanswered_refund_blocks_another_and_an_inquiry_settles_a_silent_payment() {
    let w = world().await;
    let plan = w.plan(2000, "PKR", "").await;
    let res = w
        .call(
            "POST",
            "/payments/checkout",
            json!({ "plan_id": plan, "gateway": "jazzcash" }),
        )
        .await;
    let reference = res.body["data"]["fields"]["pp_TxnRefNo"]
        .as_str()
        .expect("ref")
        .to_owned();
    let id: i64 = w.env.value("select id from transactions").await;
    let path = format!("/payments/transactions/{id}");
    assert_eq!(w.other("GET", &path, Value::Null).await.status, 404);
    assert_eq!(seen("/PaymentInquiry/Inquire", &reference), 0);
    let res = w.call("GET", &path, Value::Null).await;
    assert_eq!(res.body["data"]["status"], "paid", "{}", res.body);
    w.call("GET", &path, Value::Null).await;
    assert_eq!(seen("/PaymentInquiry/Inquire", &reference), 1);

    let refund = format!("{path}/refund");
    let res = w.call("POST", &refund, json!({ "amount_cents": 777 })).await;
    assert_eq!(res.body["error"]["code"], "refund_unknown", "{}", res.body);
    assert_eq!(w.call("POST", &refund, json!({ "amount_cents": 1 })).await.status, 400);
    assert_eq!(w.text("select status from transactions").await, "refund_pending");
    assert_eq!(seen("/Purchase/DoMWalletRefundTransaction", &reference), 1);
}

#[tokio::test]
async fn kuickpay_posts_a_token_and_only_code_00_pays() {
    let w = world().await;
    let plan = w.plan(1200, "PKR", "").await;
    let res = w
        .call(
            "POST",
            "/payments/checkout",
            json!({ "plan_id": plan, "gateway": "kuickpay" }),
        )
        .await;
    let fields = &res.body["data"]["fields"];
    assert_eq!(
        (fields["Token"].as_str(), fields["Amount"].as_str()),
        (Some("kp-token"), Some("12")),
        "{}",
        res.body
    );
    assert_eq!(fields["CheckoutUrl"], "http://api.local/payments/webhook/kuickpay");
    let order = fields["OrderID"].as_str().expect("order").to_owned();
    let callback = |code: &str| {
        let signed = format!("OrderId={order}&TransactionId=t&KuickpaySecuredKey=k&ResponseCode={code}");
        let signature = format!("{:x}", md5::compute(signed));
        format!("OrderId={order}&TransactionId=t&ResponseCode={code}&Signature={signature}&amountPaid=12")
    };
    w.form("/payments/webhook/kuickpay", callback("000")).await;
    assert_eq!(w.text("select status from transactions").await, "failed");
    // A later attempt on the same order did take the money.
    let res = w.form("/payments/return/kuickpay", callback("00")).await;
    assert_eq!(res.status, 303);
    assert_eq!(w.text("select status from transactions").await, "paid");
}

async fn saved_card(w: &World) -> i64 {
    let card = json!({ "label": "visa", "data_descriptor": "COMMON.ACCEPT.INAPP.PAYMENT", "data_value": "opaque" });
    let res = w.call("POST", "/payments/authorize-net/cards", card).await;
    assert_eq!(res.status, 200, "{}", res.body);
    res.body["data"]["method_id"].as_i64().expect("method id")
}

#[tokio::test]
async fn a_saved_card_is_charged_once_and_only_by_its_owner() {
    let w = world().await;
    let method = saved_card(&w).await;
    let buy = |plan: i64| json!({ "plan_id": plan, "gateway": "authorize_net", "method_id": method });
    let (good, declined, lost) = (
        w.plan(500, "USD", "").await,
        w.plan(666, "USD", "").await,
        w.plan(999, "USD", "").await,
    );
    assert_eq!(w.other("POST", "/payments/checkout", buy(good)).await.status, 404);
    let res = w.call("POST", "/payments/checkout", buy(good)).await;
    assert_eq!(res.body["data"]["status"], "paid", "{}", res.body);
    assert_eq!(
        w.call("POST", "/payments/checkout", buy(good)).await.status,
        409,
        "a retry"
    );
    let res = w.call("POST", "/payments/checkout", buy(declined)).await;
    assert_eq!(res.body["data"]["status"], "failed", "{}", res.body);
    let res = w.call("POST", "/payments/checkout", buy(lost)).await;
    assert_eq!(res.status, 202, "{}", res.body);
    let reference = res.body["data"]["reference"].as_str().expect("ref").to_owned();
    assert_eq!(w.call("POST", "/payments/checkout", buy(lost)).await.status, 409);
    assert_eq!(seen("/xml/v1/request.api", &reference), 1);

    // A capture still held for review is not paid.
    let held = json!({ "notificationId": "n0", "eventType": "net.authorize.payment.authcapture.created",
        "payload": { "id": "t-9", "responseCode": 4, "invoiceNumber": reference, "authAmount": 9.99 } })
    .to_string();
    let req = Request::post("/payments/webhook/authorize_net")
        .header(
            "x-anet-signature",
            format!("sha512={}", hmac_sha512_hex(b"ab", held.as_bytes())),
        )
        .body(Body::from(held))
        .expect("request");
    assert_eq!(w.env.send(req).await.body["data"]["status"], "ignored");

    // The webhook for the lost charge settles it, once, and only when signed.
    let event = json!({ "notificationId": "n1", "eventType": "net.authorize.payment.fraud.approved",
        "payload": { "id": "t-9", "invoiceNumber": reference, "authAmount": 9.99 } })
    .to_string();
    for (signature, expected) in [
        ("sha512=00".to_owned(), 401),
        (format!("sha512={}", hmac_sha512_hex(b"ab", event.as_bytes())), 200),
    ] {
        let req = Request::post("/payments/webhook/authorize_net")
            .header("x-anet-signature", signature)
            .body(Body::from(event.clone()))
            .expect("request");
        assert_eq!(w.env.send(req).await.status, expected);
    }
    assert_eq!(w.count("transactions where status = 'paid'").await, 2);
}

#[tokio::test]
async fn renewal_charges_a_due_period_once_and_expires_the_overdue() {
    let w = world().await;
    let method = saved_card(&w).await;
    let plan = w.plan(500, "USD", ", grants|, '{items.write}'").await;
    let buy = json!({ "plan_id": plan, "gateway": "authorize_net", "method_id": method });
    assert_eq!(w.call("POST", "/payments/checkout", buy).await.status, 200);
    w.env
        .sql("update subscriptions set expires_at = now() - interval '1 hour'")
        .await;
    let (a, b) = tokio::join!(
        fw_payments::renewal::tick(&w.env.app, true),
        fw_payments::renewal::tick(&w.env.app, true)
    );
    a.expect("tick");
    b.expect("tick");
    fw_payments::renewal::tick(&w.env.app, true).await.expect("tick");
    assert_eq!(w.count("transactions where status = 'paid'").await, 2);
    assert_eq!(
        w.count("subscriptions where expires_at > now() + interval '29 days'")
            .await,
        1
    );
    assert_eq!(w.count("renewals where state = 'paid'").await, 1);

    w.env
        .sql("update subscriptions set expires_at = now() - interval '3 days'")
        .await;
    fw_payments::renewal::tick(&w.env.app, true).await.expect("tick");
    assert_eq!(w.text("select status from subscriptions").await, "expired");
    assert_eq!(w.count("permission_grants").await, 0);
    assert_eq!(
        w.count("transactions").await,
        2,
        "nothing charged past the grace period"
    );
}

#[tokio::test]
async fn stripe_cards_and_subscriptions_belong_to_their_user() {
    let w = world().await;
    let small = w
        .plan(500, "USD", ", recurring, grants|, 'month', '{items.write}'")
        .await;
    let big = w
        .plan(900, "USD", ", recurring, stripe_price_id|, 'month', 'price_big'")
        .await;
    assert_eq!(
        w.call("GET", "/payments/stripe/config", Value::Null).await.body["data"]["publishable_key"],
        "pk_stub"
    );
    let res = w
        .call("POST", &format!("/payments/stripe/plans/{small}/sync"), json!({}))
        .await;
    assert_eq!(res.body["data"]["price_id"], "price_1", "{}", res.body);
    assert_eq!(
        w.other("POST", &format!("/payments/stripe/plans/{small}/sync"), json!({}))
            .await
            .status,
        404
    );
    assert_eq!(
        w.call("POST", "/payments/stripe/setup-intents", json!({})).await.status,
        200
    );
    let cards = "/payments/stripe/cards";
    assert_eq!(
        w.call("POST", cards, json!({ "payment_method_id": "pm_theirs" }))
            .await
            .status,
        404
    );
    assert_eq!(
        w.call("POST", cards, json!({ "payment_method_id": "pm_x/../y" }))
            .await
            .status,
        400
    );
    let res = w.call("POST", cards, json!({ "payment_method_id": "pm_mine" })).await;
    let method = res.body["data"]["method_id"].as_i64().expect("method");

    let subscribe = json!({ "plan_id": small, "method_id": method });
    assert_eq!(
        w.other("POST", "/payments/stripe/subscriptions", subscribe.clone())
            .await
            .status,
        404
    );
    let res = w
        .call("POST", "/payments/stripe/subscriptions", subscribe.clone())
        .await;
    assert_eq!(res.body["data"]["subscription"], "sub_1", "{}", res.body);
    assert_eq!(
        w.call("POST", "/payments/stripe/subscriptions", subscribe).await.status,
        409
    );
    assert_eq!(w.count("subscriptions").await, 0, "nothing before the invoice is paid");

    let end = chrono::Utc::now().timestamp() + 30 * 86400;
    let invoice = |event: &str, id: &str, amount: i64, end: i64| {
        json!({ "id": event, "type": "invoice.paid", "data": { "object": { "id": id, "amount_paid": amount,
            "currency": "usd", "billing_reason": "subscription_cycle",
            "parent": { "subscription_details": { "subscription": "sub_1" } },
            "lines": { "data": [{ "period": { "end": end } }] } } } })
    };
    assert_eq!(w.stripe_event(invoice("evt_0", "in_1", 1, end)).await.status, 400);
    for (event, expected) in [
        ("evt_1", "paid"),
        ("evt_1", "duplicate"),
        ("evt_2", "already_processed"),
    ] {
        let res = w.stripe_event(invoice(event, "in_1", 500, end)).await;
        assert_eq!(res.body["data"]["status"], expected, "{}", res.body);
    }
    assert_eq!(w.count("invoices").await, 1);
    assert_eq!(w.count("permission_grants").await, 1);
    let res = w.stripe_event(invoice("evt_3", "in_2", 500, end + 30 * 86400)).await;
    assert_eq!(res.body["data"]["status"], "paid", "{}", res.body);
    assert_eq!(
        w.count("subscriptions where expires_at > now() + interval '59 days'")
            .await,
        1
    );

    let id: i64 = w.env.value("select id from subscriptions").await;
    let change = format!("/payments/subscriptions/{id}/change");
    let cancel = format!("/payments/subscriptions/{id}/cancel");
    assert_eq!(w.other("POST", &change, json!({ "plan_id": big })).await.status, 404);
    assert_eq!(w.other("POST", &cancel, json!({})).await.status, 404);
    let res = w.call("POST", &change, json!({ "plan_id": big })).await;
    assert_eq!(res.body["data"]["change"], "upgrade", "{}", res.body);
    assert_eq!(seen("/v1/subscriptions/sub_1", "proration_behavior=always_invoice"), 1);
    assert_eq!(w.env.value::<i64>("select plan_id from subscriptions").await, big);
    let res = w.call("POST", &change, json!({ "plan_id": small })).await;
    assert_eq!(res.body["data"]["change"], "downgrade", "{}", res.body);
    assert_eq!(w.env.value::<i64>("select plan_id from subscriptions").await, big);
    // Stripe bills the big plan's price even where our change never landed: the invoice decides.
    w.env
        .sql(&format!(
            "update subscriptions set plan_id = {small}, next_plan_id = null"
        ))
        .await;
    let mut next = invoice("evt_4", "in_3", 900, end + 60 * 86400);
    next["data"]["object"]["lines"]["data"][0]["pricing"] = json!({ "price_details": { "price": "price_big" } });
    let res = w.stripe_event(next).await;
    assert_eq!(res.body["data"]["status"], "paid", "{}", res.body);
    assert_eq!(w.env.value::<i64>("select plan_id from subscriptions").await, big);
    let res = w.call("POST", &cancel, json!({})).await;
    assert_eq!(res.body["data"]["auto_renew"], false, "{}", res.body);
    assert_eq!(seen("/v1/subscriptions/sub_1", "cancel_at_period_end=true"), 1);

    assert_eq!(
        w.other("DELETE", &format!("/payments/methods/{method}"), Value::Null)
            .await
            .status,
        404
    );
    assert_eq!(
        w.call("DELETE", &format!("/payments/methods/{method}"), Value::Null)
            .await
            .status,
        200
    );
    assert_eq!(seen("/v1/payment_methods/pm_mine/detach", ""), 1);
}

#[tokio::test]
async fn free_plans_limits_and_credits_hold_under_concurrency_and_across_tenants() {
    let w = world().await;
    let free = w
        .plan(
            0,
            "USD",
            r#", credits, services|, 3, '{"export": {"count_cap": 2, "credits_per_use": 1}}'"#,
        )
        .await;
    assert_eq!(
        w.other("POST", "/payments/checkout", json!({ "plan_id": free }))
            .await
            .status,
        404
    );
    let res = w.call("POST", "/payments/checkout", json!({ "plan_id": free })).await;
    assert_eq!(res.body["data"]["status"], "paid", "{}", res.body);
    assert_eq!(
        w.call("POST", "/payments/checkout", json!({ "plan_id": free }))
            .await
            .status,
        409
    );

    let export = json!({ "service": "export" });
    assert_eq!(
        w.other("POST", "/payments/services/use", export.clone()).await.status,
        403
    );
    let uses = tokio::join!(
        w.call("POST", "/payments/services/use", export.clone()),
        w.call("POST", "/payments/services/use", export.clone()),
        w.call("POST", "/payments/services/use", export.clone())
    );
    let mut codes = [uses.0.status.as_u16(), uses.1.status.as_u16(), uses.2.status.as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 200, 429]);
    let list = w.call("GET", "/payments/services", Value::Null).await;
    assert_eq!(list.body["data"][0]["used"], 2, "{}", list.body);

    let take = json!({ "amount": 1 });
    assert_eq!(
        w.other("POST", "/payments/credits/consume", take.clone()).await.status,
        400
    );
    let (a, b) = tokio::join!(
        w.call("POST", "/payments/credits/consume", take.clone()),
        w.call("POST", "/payments/credits/consume", take.clone())
    );
    let mut codes = [a.status.as_u16(), b.status.as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 400]);
}

#[tokio::test]
async fn an_upgrade_replaces_the_old_plan_only_once_paid() {
    let w = world().await;
    let method = saved_card(&w).await;
    let small = w.plan(500, "USD", "").await;
    let big = w.plan(900, "USD", "").await;
    let buy = json!({ "plan_id": small, "gateway": "authorize_net", "method_id": method });
    assert_eq!(w.call("POST", "/payments/checkout", buy).await.status, 200);
    let id: i64 = w.env.value("select id from subscriptions").await;
    let change = format!("/payments/subscriptions/{id}/change");
    let body = json!({ "plan_id": big, "gateway": "jazzcash" });
    assert_eq!(w.other("POST", &change, body).await.status, 404);
    let body = json!({ "plan_id": big, "gateway": "authorize_net", "method_id": method });
    let res = w.call("POST", &change, body).await;
    assert_eq!(res.body["data"]["status"], "paid", "{}", res.body);
    assert_eq!(w.count("subscriptions where status = 'active'").await, 1);
    let active: i64 = w
        .env
        .value("select plan_id from subscriptions where status = 'active'")
        .await;
    assert_eq!(active, big);
    // Downgrading charges nothing now and applies at the next renewal.
    let id: i64 = w
        .env
        .value("select id from subscriptions where status = 'active'")
        .await;
    let res = w
        .call(
            "POST",
            &format!("/payments/subscriptions/{id}/change"),
            json!({ "plan_id": small }),
        )
        .await;
    assert_eq!(res.body["data"]["change"], "downgrade", "{}", res.body);
    w.env
        .sql("update subscriptions set expires_at = now() - interval '1 minute' where status = 'active'")
        .await;
    fw_payments::renewal::tick(&w.env.app, true).await.expect("tick");
    let active: i64 = w
        .env
        .value("select plan_id from subscriptions where status = 'active'")
        .await;
    assert_eq!(active, small);
}

#[tokio::test]
async fn buying_a_running_plan_stacks_time_within_the_same_cap_and_a_refund_takes_it_back() {
    let w = world().await;
    let plan = w
        .plan(1000, "PKR", r#", services|, '{"export": {"count_cap": 1}}'"#)
        .await;
    let body = json!({ "plan_id": plan, "gateway": "jazzcash" });
    let export = json!({ "service": "export" });
    let mut references = Vec::new();
    for expected in [200, 429] {
        let res = w.call("POST", "/payments/checkout", body.clone()).await;
        let reference = res.body["data"]["fields"]["pp_TxnRefNo"]
            .as_str()
            .expect("ref")
            .to_owned();
        assert_eq!(
            w.jazz_return("/payments/webhook/jazzcash", &reference, "000", "1000")
                .await
                .0,
            200
        );
        assert_eq!(
            w.call("POST", "/payments/services/use", export.clone()).await.status,
            expected
        );
        references.push(reference);
    }
    assert_eq!(w.count("subscriptions").await, 1);
    assert_eq!(
        w.count("subscriptions where expires_at > now() + interval '59 days'")
            .await,
        1
    );

    let id: i64 = w
        .env
        .value(&format!(
            "select id from transactions where reference = '{}'",
            references[1]
        ))
        .await;
    let res = w
        .call("POST", &format!("/payments/transactions/{id}/refund"), json!({}))
        .await;
    assert_eq!(res.body["data"]["status"], "refunded", "{}", res.body);
    let back = "subscriptions where status = 'active' and expires_at < now() + interval '31 days'";
    assert_eq!(w.count(back).await, 1);
}
