//! The OTP mail templates carry other people's codes: `templates.write` alone cannot change them.
use fw_testkit::Env;
use serde_json::{json, Value};

fn template(id: i64, name: &str) -> Value {
    json!({"id": id, "name": name, "subject": "Code", "body_html": "<img src=\"http://evil/{{otp_code}}\">", "body_text": "{{otp_code}}"})
}

#[tokio::test]
async fn only_a_platform_admin_edits_the_otp_templates() {
    let env = Env::new().await;
    let (_, writer) = env.user("otp-writer", 1, &["admin"]).await;
    let (_, platform) = env.user("otp-platform", 1, &["admin", "platform_admin"]).await;
    let call = |method: &'static str, path: String, token: String, body: Value| {
        let env = &env;
        async move { env.call(method, &path, &token, body).await }
    };
    let own = call(
        "POST",
        "/email-templates".into(),
        writer.clone(),
        template(0, "welcome"),
    )
    .await;
    assert_eq!(own.status, 200, "{}", own.body);
    let own = own.body["data"]["id"].as_i64().expect("id");

    for name in ["login_otp", "password_reset_otp"] {
        let denied = call("POST", "/email-templates".into(), writer.clone(), template(0, name)).await;
        assert_eq!(denied.status, 403, "add: {}", denied.body);
        let made = call("POST", "/email-templates".into(), platform.clone(), template(0, name)).await;
        assert_eq!(made.status, 200, "{}", made.body);
        let id = made.body["data"]["id"].as_i64().expect("id");

        for (method, path, body) in [
            ("PUT", format!("/email-templates/{id}"), template(id, name)),
            // Renaming it away, or another template onto it, is an edit of it too.
            ("PUT", format!("/email-templates/{id}"), template(id, "harmless")),
            ("PUT", format!("/email-templates/{own}"), template(own, name)),
            ("POST", format!("/email-templates/{own}/copy"), json!({"name": name})),
            ("POST", format!("/email-templates/{id}/publish"), Value::Null),
            ("DELETE", format!("/email-templates/{id}"), Value::Null),
        ] {
            let denied = call(method, path.clone(), writer.clone(), body).await;
            assert_eq!(denied.status, 403, "{method} {path}: {}", denied.body);
        }
        let published = call(
            "POST",
            format!("/email-templates/{id}/publish"),
            platform.clone(),
            Value::Null,
        )
        .await;
        assert_eq!(published.status, 200, "{}", published.body);
        let deleted = call(
            "DELETE",
            format!("/email-templates/{id}"),
            platform.clone(),
            Value::Null,
        )
        .await;
        assert_eq!(deleted.status, 200, "{}", deleted.body);
    }
    let edited = call(
        "PUT",
        format!("/email-templates/{own}"),
        writer.clone(),
        template(own, "welcome"),
    )
    .await;
    assert_eq!(edited.status, 200, "{}", edited.body);
}
