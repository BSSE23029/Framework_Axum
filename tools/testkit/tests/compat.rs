//! A failure reaching a Node-era client is still recorded with its detail.
use fw_compat_node::cipher;
use fw_core::{sqlx, Error, Reply, Result, Route};
use fw_testkit::{smtp, Env, DEVICE};
use serde_json::{json, Value};
use std::time::Duration;

async fn fail() -> Result<Reply> {
    Err(Error::Internal("database on fire".into()))
}

#[tokio::test]
async fn a_failure_through_the_adapter_reaches_the_error_log() {
    keys();
    let env = Env::with(|_| {}, vec![Route::new("GET", "/t/fail", fail)]).await;
    let inner = cipher::seal(&json!({}), "platform-key");
    let outer = cipher::seal(&json!({ "reqData": inner }), "secret-key");
    let request = axum::http::Request::get("/t/fail")
        .header("encryptedrequest", outer)
        .body(axum::body::Body::empty())
        .expect("request");
    let res = env.send(request).await;
    assert_eq!(
        (res.status.as_u16(), &res.body["success"]),
        (500, &json!(false)),
        "{}",
        res.body
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    let detail: String = sqlx::query_scalar("select detail from error_log")
        .fetch_one(&env.app.security)
        .await
        .expect("error log");
    assert_eq!(detail, "database on fire");
}

/// Process-wide, the same for every test here.
fn keys() {
    std::env::set_var("COMPAT_PLATFORM_KEY", "platform-key");
    std::env::set_var("COMPAT_SECRET_KEY", "secret-key");
}

/// One call as the Flutter client makes it: fields sealed in the body, or in a header for GET.
/// Returns the status, the message and the opened `data`.
async fn client(env: &Env, method: &str, path: &str, token: &str, fields: Value) -> (u16, Value, Value) {
    let key = format!("{token}platform-key");
    let inner = cipher::seal(&fields, &key);
    let outer = cipher::seal(&json!({ "reqData": inner }), "secret-key");
    let mut req = axum::http::Request::builder()
        .method(method)
        .uri(path)
        .header("x-client-platform", "android")
        .header("x-client-device-uuid", DEVICE)
        .header("content-type", "application/json");
    if !token.is_empty() {
        req = req.header("accesstoken", token);
    }
    let body = if method == "GET" {
        req = req.header("encryptedrequest", outer);
        axum::body::Body::empty()
    } else {
        axum::body::Body::from(json!({ "encryptedRequest": outer }).to_string())
    };
    let res = env.send(req.body(body).expect("request")).await;
    let data = res.body["data"]
        .as_str()
        .and_then(|d| cipher::open(d, &key))
        .unwrap_or(Value::Null);
    (res.status.as_u16(), res.body["meta"]["message"].clone(), data)
}

#[tokio::test]
async fn the_node_urls_reach_the_native_tables() {
    keys();
    let env = Env::new().await;
    let (_, admin) = env.user("node-admin", 1, &["admin", "platform_admin"]).await;
    let (_, second) = env.user("node-second", 2, &["admin"]).await;
    let (_, member) = env.user("node-member", 1, &["member"]).await;
    let list = "/api/crud/departments?version=1.0&page_no=1&page_size=10&sort_by=id&sort_order=asc";

    for name in ["Physics", "Poetry"] {
        let form =
            json!({"departments_departmentName": name, "departments_employeeId": "", "actionPerformerURDD": null});
        let (status, _, data) = client(&env, "POST", "/api/crud/departments?version=1.0", &admin, form).await;
        assert_eq!(
            (status, &data["return"]["departments_departmentName"]),
            (200, &json!(name)),
            "{data}"
        );
    }
    let (_, _, data) = client(&env, "GET", list, &admin, json!({})).await;
    let rows = data["return"].as_array().expect("rows");
    assert_eq!((rows.len(), &rows[0]["table_count"]), (2, &json!(2)), "{data}");
    let id = rows[0]["id"].as_i64().expect("id");
    assert_eq!(rows[0]["departments_departmentId"], json!(id));

    let filtered = "/crud/departments?version=1.0&filter_columns_and=%5B%22departments_departmentName%22%5D&filter_values_and=%5B%22Poetry%22%5D";
    let (_, _, data) = client(&env, "GET", filtered, &admin, json!({})).await;
    assert_eq!(data["return"].as_array().map(Vec::len), Some(1), "{data}");

    // The edit carries its id in the body; view asks with `&id=`.
    let edit = json!({"id": id, "departments_departmentName": "Optics"});
    let (status, _, data) = client(&env, "PUT", "/crud/departments?version=1.0", &admin, edit).await;
    assert_eq!(status, 200, "{data}");
    let one = format!("/crud/departments?version=1.0&id={id}");
    let (_, _, data) = client(&env, "GET", &one, &admin, json!({})).await;
    assert_eq!(data["return"][0]["departments_departmentName"], "Optics", "{data}");
    assert_eq!(data["return"].as_array().map(Vec::len), Some(1));

    let choices = "/api/departments/dropdown?version=1.0";
    let (_, _, data) = client(&env, "GET", choices, &admin, json!({})).await;
    assert_eq!(data["return"][0]["label"], "Optics", "{data}");

    let (status, _, _) = client(&env, "GET", list, &member, json!({})).await;
    assert_eq!(status, 403);
    let (_, _, data) = client(&env, "GET", list, &second, json!({})).await;
    assert_eq!(data["return"], json!([]), "{data}");
    let gone = format!("/crud/departments?version=1.0/{id}");
    let (status, _, _) = client(&env, "DELETE", &gone, &second, json!({})).await;
    assert_eq!(status, 404);
    let (status, _, _) = client(&env, "DELETE", &gone, &admin, json!({})).await;
    assert_eq!(status, 200);

    let (status, _, data) = client(
        &env,
        "GET",
        "/crud/users?version=1.0&sort_by=users_firstName",
        &admin,
        json!({}),
    )
    .await;
    assert_eq!(status, 200, "{data}");
    assert!(data.to_string().contains("users_email"), "{data}");
    for table in ["roles", "permissions", "permission_groups", "designations"] {
        let path = format!("/crud/{table}?version=1.0&sort_by=id&sort_order=asc");
        let (status, message, data) = client(&env, "GET", &path, &admin, json!({})).await;
        assert_eq!(status, 200, "{table}: {message}");
        assert!(data["return"].is_array(), "{table}: {data}");
    }
}

#[tokio::test]
async fn the_node_login_answers_with_the_profile_the_menus_need() {
    keys();
    let (port, inbox) = smtp().await;
    for (key, value) in [
        ("SMTP_HOST", "127.0.0.1".to_owned()),
        ("SMTP_PORT", port.to_string()),
        ("SMTP_PLAIN", "1".to_owned()),
        ("EMAIL_USER", "dev.by.raza+sender@gmail.com".to_owned()),
    ] {
        std::env::set_var(key, value);
    }
    let env = Env::new().await;
    env.user("node-login", 1, &["admin"]).await;
    let email = "dev.by.raza+node-login@gmail.com";
    let step = |n: u8| format!("/api/login?version=1.0&step={n}");
    let ask = json!({"email": email, "device_identifier": DEVICE});
    let (status, _, data) = client(&env, "POST", &step(1), "", ask).await;
    assert_eq!(status, 200, "{data}");
    assert!(data["otpVerif"].as_str().expect("text").contains("Successfully"));
    let message = inbox.lock().expect("lock").last().expect("mail").1.clone();
    let code: String = message.split("<b>").nth(1).expect("code").chars().take(6).collect();
    let proof = json!({"email": email, "device_identifier": DEVICE, "otp": code});
    let (status, _, data) = client(&env, "POST", &step(2), "", proof).await;
    assert_eq!(status, 200, "{data}");
    let profile = &data["otpVerif"];
    let role = profile["user_roles_designations_departments"][0]["user_role_designation_department_id"]
        .as_i64()
        .expect("role");
    let names = profile["user_permissions"][role.to_string()].as_array().expect("names");
    assert!(names.contains(&json!("view_departments")), "{names:?}");
    assert!(profile["user_devices"][0]["user_device_id"].is_i64(), "{profile}");
    assert!(profile["access_token"].is_string() && profile["refresh_token"].is_string());
}
