//! Mail against a local SMTP stand-in: cc/bcc, sender name, attachments and OTP templates.
use fw_testkit::{smtp, Env};
use serde_json::{json, Value};

fn address(name: &str) -> String {
    format!("dev.by.raza+{name}@gmail.com")
}

/// One test: the settings are process-wide.
#[tokio::test]
async fn mail_carries_copies_files_sender_names_and_otp_templates() {
    let (port, inbox) = smtp().await;
    let dir = std::env::temp_dir().join(format!("fw-mail-{}", uuid::Uuid::new_v4()));
    for (key, value) in [
        ("SMTP_HOST", "127.0.0.1".to_owned()),
        ("SMTP_PORT", port.to_string()),
        ("SMTP_PLAIN", "1".to_owned()),
        ("EMAIL_USER", address("sender")),
        ("EMAIL_PASS", String::new()),
        ("EMAIL_FROM", format!("Framework <{}>", address("from"))),
        ("FILE_TOKEN_KEY", "test-file-key".to_owned()),
        ("FILE_UPLOAD_DIR", dir.display().to_string()),
    ] {
        std::env::set_var(key, value);
    }
    let env = Env::new().await;
    let (_, admin) = env.user("mail-admin", 1, &["admin", "platform_admin"]).await;
    let (_, second) = env.user("mail-second", 2, &["admin", "platform_admin"]).await;
    let (_, member) = env.user("mail-member", 1, &["member"]).await;
    let last = || inbox.lock().expect("lock").last().cloned().expect("mail");

    let made = env
        .call("POST", "/files/upload-url", &admin, json!({"file_name": "note.txt"}))
        .await;
    let request = axum::http::Request::post(made.body["data"]["uploadUrl"].as_str().expect("url"))
        .header("content-type", "multipart/form-data; boundary=x")
        .body(axum::body::Body::from(
            "--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"note.txt\"\r\n\r\nattached words\r\n--x--\r\n",
        ))
        .expect("request");
    assert_eq!(env.send(request).await.status, 200);
    let file = made.body["data"]["attachmentId"].as_i64().expect("id");

    let mail = json!({
        "email": address("to"), "cc": [address("cc")], "bcc": [address("bcc")],
        "sender_name": "Support\r\nX-Injected: \"yes\"", "subject": "Hi", "body": "<p>Body</p>",
        "attachment_ids": [file],
    });
    let sent = env.call("POST", "/email/send", &admin, mail.clone()).await;
    assert_eq!(sent.status, 200, "{}", sent.body);
    let (to, message) = last();
    assert_eq!(to, [address("to"), address("cc"), address("bcc")]);
    assert!(
        message.contains(&address("cc")) && !message.contains(&address("bcc")),
        "{message}"
    );
    let from = message.lines().find(|l| l.starts_with("From:")).expect("from");
    // The name, line break and quotes removed, goes out as one encoded word.
    assert!(
        from.contains("U3VwcG9ydFgtSW5qZWN0ZWQ6IHllcw==") && from.contains(&address("from")),
        "{from}"
    );
    assert!(!message.lines().any(|l| l.starts_with("X-Injected")), "{message}");
    assert!(
        message.contains("filename=\"note.txt\"") && message.contains("attached words"),
        "{message}"
    );
    let logged: i64 = sqlx::query_scalar("select count(*) from email_log where status = 'sent' and subject = 'Hi'")
        .fetch_one(&env.app.security)
        .await
        .expect("log");
    assert_eq!(logged, 3);

    // Another tenant cannot attach this file; a member cannot send at all.
    let count = inbox.lock().expect("lock").len();
    assert_eq!(env.call("POST", "/email/send", &second, mail.clone()).await.status, 404);
    assert_eq!(env.call("POST", "/email/send", &member, mail).await.status, 403);
    assert_eq!(inbox.lock().expect("lock").len(), count);

    // A template is sent under its own sender name.
    let template = |name: &str, sender: &str, subject: &str, html: &str| json!({"name": name, "sender_name": sender, "subject": subject, "body_html": html, "body_text": "plain {{otp_code}}"});
    let publish = |token: String, body: Value| {
        let env = &env;
        async move {
            let made = env.call("POST", "/email-templates", &token, body).await;
            assert_eq!(made.status, 200, "{}", made.body);
            let id = made.body["data"]["id"].as_i64().expect("id");
            let done = env
                .call("POST", &format!("/email-templates/{id}/publish"), &token, Value::Null)
                .await;
            assert_eq!(done.status, 200, "{}", done.body);
            id
        }
    };
    let id = publish(
        admin.clone(),
        template("welcome", "Onboarding", "Welcome", "<p>Hello</p>"),
    )
    .await;
    let sent = env
        .call(
            "POST",
            &format!("/email-templates/{id}/send"),
            &admin,
            json!({"to": address("new")}),
        )
        .await;
    assert_eq!(sent.status, 200, "{}", sent.body);
    assert!(
        last()
            .1
            .lines()
            .any(|l| l.starts_with("From:") && l.contains("Onboarding")),
        "{}",
        last().1
    );

    // Editing the draft does not change what is sent.
    let draft = template("welcome", "Draft", "Welcome", "<p>Hello</p>");
    let saved = env.call("PUT", &format!("/email-templates/{id}"), &admin, draft).await;
    assert_eq!(saved.status, 200, "{}", saved.body);
    env.call(
        "POST",
        &format!("/email-templates/{id}/send"),
        &admin,
        json!({"to": address("again")}),
    )
    .await;
    assert!(
        last()
            .1
            .lines()
            .any(|l| l.starts_with("From:") && l.contains("Onboarding")),
        "{}",
        last().1
    );

    // OTP mail: another tenant's template is ignored, the built-in mail goes out.
    publish(
        second.clone(),
        template("login_otp", "Thief", "x", "<img src=\"http://evil/{{otp_code}}\">"),
    )
    .await;
    let request_code = |name: &'static str| {
        let env = &env;
        async move {
            env.user(name, 1, &["member"]).await;
            let res = env
                .call("POST", "/auth/otp/login/request", "", json!({"email": address(name)}))
                .await;
            assert_eq!(res.status, 200, "{}", res.body);
        }
    };
    request_code("otp-plain").await;
    assert!(
        last().1.contains("Your sign-in code") && !last().1.contains("evil"),
        "{}",
        last().1
    );

    // The default tenant's published template is used, and its subject is not logged.
    publish(
        admin.clone(),
        template("login_otp", "Sign in", "Code {{otp_code}}", "<p>Use {{otp_code}}</p>"),
    )
    .await;
    request_code("otp-template").await;
    let (to, message) = last();
    assert_eq!(to, [address("otp-template")]);
    assert!(message.contains("Use ") && message.contains("Sign in"), "{message}");
    let subjects: Vec<String> = sqlx::query_scalar("select subject from email_log where recipient = $1")
        .bind(address("otp-template"))
        .fetch_all(&env.app.security)
        .await
        .expect("log");
    assert_eq!(subjects, ["template:login_otp"]);

    // A template that would not show the code is passed over.
    env.sql("update email_templates set published_html = '<p>no code</p>' where name = 'login_otp' and tenant_id = 1")
        .await;
    request_code("otp-broken").await;
    assert!(last().1.contains("Your code is"), "{}", last().1);
    env.sql("update email_templates set published_html = '{{otp_code}}', published_text = 'no code' where name = 'login_otp' and tenant_id = 1")
        .await;
    request_code("otp-textless").await;
    assert!(last().1.contains("Your code is"), "{}", last().1);
    std::fs::remove_dir_all(dir).expect("cleanup");
}
