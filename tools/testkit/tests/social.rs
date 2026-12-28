use axum::{routing::get, Json, Router};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use fw_testkit::Env;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde_json::{json, Value};
use std::process::Command;

fn openssl(args: &[&str]) -> Vec<u8> {
    let out = Command::new("openssl").args(args).output().expect("openssl");
    assert!(out.status.success());
    out.stdout
}

/// A throwaway RSA key and a local server publishing it the way Google does.
async fn provider() -> EncodingKey {
    let path = std::env::temp_dir().join(format!("fw-jwks-{}", uuid::Uuid::new_v4()));
    let path = path.to_str().expect("path");
    openssl(&["genrsa", "-out", path, "2048"]);
    let pem = std::fs::read(path).expect("key");
    let modulus = String::from_utf8(openssl(&["rsa", "-in", path, "-noout", "-modulus"])).expect("modulus");
    let hex = modulus.trim().trim_start_matches("Modulus=");
    let n: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
        .collect();
    std::fs::remove_file(path).expect("remove");
    let keys = json!({"keys": [{"kty": "RSA", "kid": "k1", "alg": "RS256", "use": "sig",
        "n": URL_SAFE_NO_PAD.encode(n), "e": "AQAB"}]});
    let app = Router::new().route("/jwks", get(move || async move { Json(keys) }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}/jwks", listener.local_addr().expect("addr"));
    tokio::spawn(async move { axum::serve(listener, app).await });
    std::env::set_var("GOOGLE_JWKS_URL", url);
    std::env::set_var("GOOGLE_CLIENT_ID", "test-client");
    EncodingKey::from_rsa_pem(&pem).expect("pem")
}

#[tokio::test]
async fn a_new_social_user_can_use_the_api() {
    let key = provider().await;
    let env = Env::new().await;
    let claims = json!({"sub": "g-1", "email": "dev.by.raza+social@gmail.com", "email_verified": true,
        "aud": "test-client", "iss": "accounts.google.com", "exp": chrono::Utc::now().timestamp() + 600});
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("k1".into());
    let id_token = jsonwebtoken::encode(&header, &claims, &key).expect("token");

    let signed = env
        .call("POST", "/auth/social/google", "", json!({"id_token": id_token}))
        .await;
    assert_eq!(signed.status, 200, "{}", signed.body);
    let token = signed.body["data"]["access_token"].as_str().expect("token");
    let inbox = env.call("GET", "/notifications", token, Value::Null).await;
    assert_eq!(inbox.status, 200, "{}", inbox.body);
}
