//! OTP-verified sign-up and the public form checks. Mail goes to a catcher in this process.
use fw_testkit::Env;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

type Inbox = Arc<Mutex<Vec<String>>>;

/// Just enough SMTP to take a message.
async fn catcher() -> Inbox {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::env::set_var("SMTP_HOST", "127.0.0.1");
    std::env::set_var("SMTP_PORT", port.to_string());
    std::env::set_var("SMTP_PLAIN", "1");
    std::env::set_var("EMAIL_USER", "dev.by.raza+sender@gmail.com");
    std::env::remove_var("EMAIL_PASS");
    let inbox = Inbox::default();
    let kept = inbox.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let kept = kept.clone();
            tokio::spawn(async move {
                let (read, mut write) = stream.split();
                let mut lines = BufReader::new(read).lines();
                let _ = write.write_all(b"220 test\r\n").await;
                let mut message: Option<String> = None;
                while let Ok(Some(line)) = lines.next_line().await {
                    let answer = match &mut message {
                        Some(text) if line == "." => {
                            kept.lock().expect("inbox").push(std::mem::take(text));
                            message = None;
                            "250 ok"
                        }
                        Some(text) => {
                            text.push_str(&line);
                            continue;
                        }
                        None if line.starts_with("DATA") => {
                            message = Some(String::new());
                            "354 go"
                        }
                        None => "250 ok",
                    };
                    let _ = write.write_all(format!("{answer}\r\n").as_bytes()).await;
                }
            });
        }
    });
    inbox
}

#[tokio::test]
async fn sign_up_needs_the_mailed_code() {
    let inbox = catcher().await;
    let env = Env::new().await;
    let email = "dev.by.raza+fresh@gmail.com";
    let ask = json!({ "email": email });
    let res = env.call("POST", "/auth/signup/request", "", ask.clone()).await;
    assert_eq!(res.status, 200, "{}", res.body);
    let mail = inbox.lock().expect("inbox").pop().expect("mail");
    let code = mail.split("<b>").nth(1).expect("code")[..6].to_owned();
    // A second request inside a minute answers the same and sends nothing.
    assert_eq!(
        env.call("POST", "/auth/signup/request", "", ask.clone()).await.status,
        200
    );
    assert!(inbox.lock().expect("inbox").is_empty());

    let wrong = if code == "000000" { "111111" } else { "000000" };
    let body = |code: &str| json!({"email": email, "code": code, "full_name": "Fresh", "password": "a-good-password"});
    assert_eq!(
        env.call("POST", "/auth/signup/verify", "", body(wrong)).await.status,
        401
    );
    assert_eq!(env.value::<i64>("select count(*) from users").await, 0);
    let res = env.call("POST", "/auth/signup/verify", "", body(&code)).await;
    assert_eq!(res.status, 200, "{}", res.body);
    let token = res.body["data"]["access_token"].as_str().expect("token").to_owned();
    let profile = env.call("GET", "/profile", &token, Value::Null).await;
    assert_eq!(profile.body["data"]["email"], email, "{}", profile.body);
    assert_eq!(profile.body["data"]["tenant_id"], 1);
    assert_eq!(env.value::<i64>("select count(*) from trusted_devices").await, 1);
    assert_eq!(
        env.call("POST", "/auth/signup/verify", "", body(&code)).await.status,
        401,
        "spent"
    );

    // A taken address gets no mail and the same answer.
    env.sql("update signup_codes set created_at = now() - interval '2 minutes'")
        .await;
    assert_eq!(env.call("POST", "/auth/signup/request", "", ask).await.status, 200);
    assert!(inbox.lock().expect("inbox").is_empty());
}

#[tokio::test]
async fn five_wrong_codes_end_the_code() {
    let env = Env::new().await;
    env.sql(
        "insert into signup_codes (email, device_uid, code_hash, expires_at)
         values ('dev.by.raza+guess@gmail.com', 'test-device', 'unknown', now() + interval '5 minutes')",
    )
    .await;
    let body = json!({"email": "dev.by.raza+guess@gmail.com", "code": "123456", "full_name": "G"});
    for _ in 0..6 {
        assert_eq!(
            env.call("POST", "/auth/signup/verify", "", body.clone()).await.status,
            401
        );
    }
    assert_eq!(env.value::<i32>("select failures from signup_codes").await, 5);
}

#[tokio::test]
async fn the_form_checks_say_what_is_wrong() {
    let env = Env::new().await;
    env.user("taken", 1, &["member"]).await;
    for (email, valid) in [
        ("dev.by.raza+ok@gmail.com", true),
        ("not-an-address", false),
        ("x@mailinator.com", false),
        ("x@nowhere.invalid", false),
    ] {
        let res = env
            .call("POST", "/auth/validate/email", "", json!({"email": email}))
            .await;
        assert_eq!(res.body["data"]["valid"], valid, "{email}: {}", res.body);
    }
    let check = |field: &str, value: &str| json!({"field": field, "value": value});
    let res = env
        .call(
            "POST",
            "/auth/validate/duplicate",
            "",
            check("email", "DEV.BY.RAZA+taken@gmail.com"),
        )
        .await;
    assert_eq!(res.body["data"]["exists"], true, "{}", res.body);
    let res = env
        .call("POST", "/auth/validate/duplicate", "", check("phone", "+923001234567"))
        .await;
    assert_eq!(res.body["data"]["exists"], false, "{}", res.body);
    let res = env
        .call("POST", "/auth/validate/duplicate", "", check("password_hash", "x"))
        .await;
    assert_eq!(res.status, 400);
}
