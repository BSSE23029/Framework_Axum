//! Push tokens, phone numbers and each channel's provider call, against a local stand-in only.
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use fw_core::{sqlx, Tenancy};
use fw_testkit::Env;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Provider {
    /// Verifies the assertion the app signs.
    public_key: String,
    minted: u32,
    /// Access tokens the FCM stand-in now refuses.
    refused: Vec<String>,
    received: Vec<(String, String, Value)>,
}

type Shared = Arc<Mutex<Provider>>;

async fn token(State(p): State<Shared>, axum::Form(form): axum::Form<Vec<(String, String)>>) -> Json<Value> {
    let field = |name: &str| {
        form.iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .expect("field")
    };
    assert_eq!(field("grant_type"), "urn:ietf:params:oauth:grant-type:jwt-bearer");
    let mut p = p.lock().expect("lock");
    let mut rules = Validation::new(Algorithm::RS256);
    rules.validate_aud = false;
    let key = DecodingKey::from_rsa_pem(p.public_key.as_bytes()).expect("public key");
    let claims = jsonwebtoken::decode::<Value>(&field("assertion"), &key, &rules)
        .expect("signature")
        .claims;
    assert_eq!(claims["iss"], "sender@stub.invalid");
    assert_eq!(claims["scope"], "https://www.googleapis.com/auth/firebase.messaging");
    assert!(claims["aud"].as_str().expect("aud").ends_with("/token"));
    p.minted += 1;
    Json(json!({ "access_token": format!("access-{}", p.minted), "expires_in": 3600 }))
}

async fn gateway(
    State(p): State<Shared>,
    uri: axum::http::Uri,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> axum::response::Response {
    let bearer = headers["authorization"]
        .to_str()
        .expect("bearer")
        .replace("Bearer ", "");
    let mut p = p.lock().expect("lock");
    if p.refused.contains(&bearer) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let device = body["message"]["token"].clone();
    p.received.push((uri.path().to_owned(), bearer, body));
    let error = |status: StatusCode, code: &str| {
        (status, Json(json!({ "error": { "details": [{ "errorCode": code }] } }))).into_response()
    };
    match device.as_str() {
        Some("dead-phone") => error(StatusCode::NOT_FOUND, "UNREGISTERED"),
        Some("odd-phone") => error(StatusCode::BAD_REQUEST, "INVALID_ARGUMENT"),
        _ => Json(json!({})).into_response(),
    }
}

fn openssl(args: &[&str]) {
    let done = std::process::Command::new("openssl")
        .args(args)
        .output()
        .expect("openssl");
    assert!(done.status.success(), "openssl {args:?}");
}

/// A throwaway key and account file, and the stand-in for Google, SMS and WhatsApp.
async fn provider() -> Shared {
    let dir = std::env::temp_dir().join(format!("fw-fcm-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).expect("dir");
    let file = |name: &str| dir.join(name).to_str().expect("path").to_owned();
    openssl(&["genrsa", "-out", &file("key.pem"), "2048"]);
    openssl(&["rsa", "-in", &file("key.pem"), "-pubout", "-out", &file("pub.pem")]);
    let shared = Shared::default();
    shared.lock().expect("lock").public_key = std::fs::read_to_string(file("pub.pem")).expect("public");

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("address"));
    let router = Router::new()
        .route("/token", post(token))
        .fallback(gateway)
        .with_state(shared.clone());
    tokio::spawn(async move { axum::serve(listener, router).await });

    let account = json!({
        "project_id": "stub-project",
        "client_email": "sender@stub.invalid",
        "private_key": std::fs::read_to_string(file("key.pem")).expect("key"),
        "token_uri": format!("{base}/token"),
    });
    std::fs::write(file("account.json"), account.to_string()).expect("account");
    std::env::set_var("NOTIFY_FCM_SERVICE_ACCOUNT", file("account.json"));
    std::env::set_var("NOTIFY_FCM_BASE_URL", &base);
    std::env::set_var("NOTIFY_SMS_URL", format!("{base}/sms"));
    std::env::set_var("NOTIFY_SMS_KEY", "sms-key");
    std::env::set_var("NOTIFY_WHATSAPP_URL", format!("{base}/whatsapp"));
    std::env::set_var("NOTIFY_WHATSAPP_KEY", "wa-key");
    shared
}

async fn register(env: &Env, token: &str, push: Value) {
    let res = env
        .call("PUT", "/devices/push-token", token, json!({ "push_token": push }))
        .await;
    assert_eq!(res.status, 200, "{}", res.body);
}

async fn tokens(env: &Env) -> Vec<(i64, String)> {
    sqlx::query_as("select user_id, push_token from devices where push_token is not null order by user_id")
        .fetch_all(&env.app.main)
        .await
        .expect("tokens")
}

async fn send(env: &Env, admin: &str, user: i64, extra: Value) -> Value {
    let mut body = json!({ "user_id": user, "title": "Hello", "body": "World" });
    body.as_object_mut()
        .expect("object")
        .extend(extra.as_object().expect("object").clone());
    let res = env.call("POST", "/notifications/send", admin, body).await;
    assert_eq!(res.status, 200, "{}", res.body);
    res.body["data"].clone()
}

fn outcome(channel: &str, error: Option<&str>) -> Value {
    json!([{ "channel": channel, "ok": error.is_none(), "error": error }])
}

// One test: the provider settings are environment variables of the whole process.
#[tokio::test]
async fn registered_devices_and_phones_are_reached_and_only_in_their_tenant() {
    let stub = provider().await;
    // Database per tenant: tokens and phones must still be written to the main database.
    let mut env = Env::with(|c| c.tenancy = Tenancy::PerDatabase, Vec::new()).await;
    env.tenant_database(1).await;
    env.tenant_database(2).await;
    let (_, admin) = env.user("push-admin", 1, &["admin"]).await;
    let (_, outsider) = env.user("push-outsider", 2, &["admin"]).await;
    let (user, token) = env.user("push-user", 1, &["member"]).await;
    let (other, other_token) = env.user("push-other", 2, &["member"]).await;

    // A shared phone's token follows whoever registered it last.
    register(&env, &token, json!("shared-phone")).await;
    register(&env, &other_token, json!("shared-phone")).await;
    assert_eq!(tokens(&env).await, [(other, "shared-phone".to_owned())]);
    register(&env, &token, json!("my-phone")).await;
    register(&env, &other_token, Value::Null).await;
    assert_eq!(tokens(&env).await, [(user, "my-phone".to_owned())]);

    for bad in ["0300", "+0300123456", "+92abc"] {
        let res = env
            .call("PUT", "/notification-phone", &token, json!({ "phone": bad }))
            .await;
        assert_eq!(res.status, 400, "{bad}");
    }
    let res = env
        .call(
            "PUT",
            "/notification-phone",
            &token,
            json!({ "phone": "+923001234567" }),
        )
        .await;
    assert_eq!(res.status, 200, "{}", res.body);
    let others: Option<String> = sqlx::query_scalar("select phone from users where id = $1")
        .bind(other)
        .fetch_one(&env.app.main)
        .await
        .expect("phone");
    assert_eq!(others, None);

    // Another tenant's admin cannot reach the user.
    let res = env
        .call(
            "POST",
            "/notifications/send",
            &outsider,
            json!({ "user_id": user, "title": "x" }),
        )
        .await;
    assert_eq!(res.status, 404);

    let push = json!({ "channels": ["push"], "data": { "id": 7 } });
    assert_eq!(send(&env, &admin, user, push.clone()).await, outcome("push", None));
    assert_eq!(send(&env, &admin, user, push.clone()).await, outcome("push", None));
    {
        let mut p = stub.lock().expect("lock");
        assert_eq!(p.minted, 1, "the access token is reused");
        let (path, bearer, body) = &p.received[0];
        assert_eq!(path, "/v1/projects/stub-project/messages:send");
        assert_eq!(bearer, "access-1");
        assert_eq!(body["message"]["token"], "my-phone");
        assert_eq!(body["message"]["data"]["id"], "7");
        p.refused.push("access-1".into());
    }
    assert_eq!(send(&env, &admin, user, push.clone()).await, outcome("push", None));
    assert_eq!(stub.lock().expect("lock").minted, 2, "a refused token is minted again");

    // Only an unregistered token is removed.
    register(&env, &token, json!("odd-phone")).await;
    assert_eq!(
        send(&env, &admin, user, push.clone()).await,
        outcome("push", Some("upstream_failed"))
    );
    assert_eq!(tokens(&env).await.len(), 1);
    register(&env, &token, json!("dead-phone")).await;
    assert_eq!(
        send(&env, &admin, user, push.clone()).await,
        outcome("push", Some("bad_request"))
    );
    assert_eq!(tokens(&env).await, []);

    // A signed-out device is not pushed to.
    register(&env, &token, json!("my-phone")).await;
    env.sql(&format!(
        "update sessions set revoked_at = now() where user_id = {user}"
    ))
    .await;
    assert_eq!(
        send(&env, &admin, user, push).await,
        outcome("push", Some("bad_request"))
    );
    let token = env.token(user).await;

    let long = json!({ "channels": ["sms"], "body": "x".repeat(400) });
    assert_eq!(send(&env, &admin, user, long).await, outcome("sms", None));
    let wa = json!({ "channels": ["whatsapp"], "template": "reminder", "template_params": ["9am"] });
    assert_eq!(
        send(&env, &admin, user, wa.clone()).await,
        outcome("whatsapp", Some("not_opted_in"))
    );
    let res = env
        .call(
            "PUT",
            "/notification-preferences/whatsapp",
            &token,
            json!({ "enabled": true }),
        )
        .await;
    assert_eq!(res.status, 200, "{}", res.body);
    assert_eq!(send(&env, &admin, user, wa).await, outcome("whatsapp", None));

    let received = stub.lock().expect("lock").received.clone();
    let sent = |path: &str| received.iter().filter(|r| r.0 == path).collect::<Vec<_>>();
    let sms = sent("/sms");
    assert_eq!((sms.len(), sms[0].1.as_str()), (1, "sms-key"));
    assert_eq!(sms[0].2["to"], "+923001234567");
    let text = sms[0].2["text"].as_str().expect("text");
    assert!(text.starts_with("Hello: x") && text.len() == 320);
    let whatsapp = sent("/whatsapp");
    assert_eq!(whatsapp.len(), 1, "nothing before the opt-in");
    assert_eq!(
        whatsapp[0].2,
        json!({ "to": "+923001234567", "templateName": "reminder", "templateParams": ["9am"], "text": "Hello: World" })
    );
    let logged: String = sqlx::query_scalar("select coalesce(string_agg(payload::text, ' '), '') from request_log")
        .fetch_one(&env.app.security)
        .await
        .expect("log");
    for secret in ["my-phone", "+923001234567"] {
        assert!(!logged.contains(secret), "{secret} reached the request log");
    }
}
