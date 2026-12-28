//! `ALLOWED_EMAIL_DOMAINS` closes the password doors: admin create, register and sign-up. Alone here: it is process-wide.
use fw_testkit::Env;
use serde_json::json;

#[tokio::test]
async fn only_listed_domains_get_accounts() {
    std::env::set_var("ALLOWED_EMAIL_DOMAINS", "example.org, gmail.com");
    let env = Env::new().await;
    let (_, admin) = env.user("admin-one", 1, &["admin"]).await;
    let outside = "someone@elsewhere.test";
    for (path, token, body) in [
        (
            "/admin/users",
            admin.as_str(),
            json!({"email": outside, "full_name": "x"}),
        ),
        (
            "/auth/register",
            "",
            json!({"email": outside, "password": "a-good-password"}),
        ),
        ("/auth/signup/request", "", json!({"email": outside})),
    ] {
        let res = env.call("POST", path, token, body).await;
        assert_eq!(res.status, 400, "{path}: {}", res.body);
    }
    let body = json!({"email": "dev.by.raza+listed@gmail.com", "full_name": "x"});
    assert_eq!(env.call("POST", "/admin/users", &admin, body).await.status, 200);
}
