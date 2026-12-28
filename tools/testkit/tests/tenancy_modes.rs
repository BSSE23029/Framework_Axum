//! The same real routes with two tenants, in one shared database and in a database per tenant.
use axum::body::Body;
use axum::http::{header, Request};
use fw_core::Tenancy;
use fw_testkit::{Env, DEVICE};
use serde_json::{json, Value};

async fn upload(env: &Env, path: &str, content: &str) -> u16 {
    let body = format!(
        "--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\n\r\n{content}\r\n--b--\r\n"
    );
    let req = Request::post(path)
        .header("x-device-id", DEVICE)
        .header(header::CONTENT_TYPE, "multipart/form-data; boundary=b")
        .body(Body::from(body))
        .expect("request");
    env.send(req).await.status.as_u16()
}

/// Both tenants do the same things; neither sees or touches the other's rows.
async fn isolated(env: &Env) {
    let (one, first) = env.user("mode-one", 1, &["admin"]).await;
    let (two, second) = env.user("mode-two", 2, &["admin"]).await;
    let mut made = Vec::new();
    for (token, name, user) in [(&first, "alpha", one), (&second, "beta", two)] {
        let res = env.call("POST", "/template-themes", token, json!({"name": name})).await;
        assert_eq!(res.status, 200, "{}", res.body);
        let theme = res.body["data"]["id"].as_i64().expect("theme id");

        let send = json!({"user_id": user, "title": name, "channels": ["in_app"]});
        let res = env.call("POST", "/notifications/send", token, send).await;
        assert_eq!(res.body["data"][0]["ok"], true, "{}", res.body);

        let res = env
            .call("POST", "/files/upload-url", token, json!({"file_name": "a.txt"}))
            .await;
        assert_eq!(res.status, 200, "{}", res.body);
        let file = res.body["data"]["attachmentId"].as_i64().expect("file id");
        let url = res.body["data"]["uploadUrl"].as_str().expect("url").to_owned();
        assert_eq!(upload(env, &url, name).await, 200);
        made.push((theme, file));
    }

    for (token, name) in [(&first, "alpha"), (&second, "beta")] {
        let themes = env.call("GET", "/template-themes", token, Value::Null).await;
        let names: Vec<&str> = themes.body["data"]
            .as_array()
            .expect("themes")
            .iter()
            .filter_map(|t| t["name"].as_str())
            .filter(|n| ["alpha", "beta"].contains(n))
            .collect();
        assert_eq!(names, [name], "{}", themes.body);
        let inbox = env.call("GET", "/notifications", token, Value::Null).await;
        let titles: Vec<&Value> = inbox.body["data"]
            .as_array()
            .expect("inbox")
            .iter()
            .map(|n| &n["title"])
            .collect();
        assert_eq!(titles, [name], "{}", inbox.body);
    }

    // In separate databases the two tenants' ids collide, so a wrong pool would show here.
    for (i, (token, name)) in [(&first, "alpha"), (&second, "beta")].into_iter().enumerate() {
        let (theme, file) = made[i];
        let link = env
            .call("GET", &format!("/files/{file}/link"), token, Value::Null)
            .await;
        let url = link.body["data"]["url"].as_str().expect("url");
        let got = env.call("GET", url, "", Value::Null).await;
        assert_eq!(got.body, name, "{}", got.body);

        let (other_theme, other_file) = made[1 - i];
        if other_theme != theme {
            let path = format!("/template-themes/{other_theme}");
            let res = env.call("PUT", &path, token, json!({"name": "taken"})).await;
            assert_eq!(res.status, 404, "{}", res.body);
            let res = env.call("DELETE", &path, token, Value::Null).await;
            assert_eq!(res.status, 404, "{}", res.body);
        }
        if other_file != file {
            let path = format!("/files/{other_file}/link");
            let res = env.call("GET", &path, token, Value::Null).await;
            assert_eq!(res.status, 404, "{}", res.body);
        }
    }
}

fn files_in(dir: &std::path::Path) {
    std::env::set_var("FILE_UPLOAD_DIR", dir);
    std::env::set_var("FILE_TOKEN_KEY", "test-file-key");
}

/// One test, because the two modes share the process environment.
#[tokio::test]
async fn both_tenancy_modes_keep_tenants_apart() {
    let dir = std::env::temp_dir().join(format!("fw-modes-{}", uuid::Uuid::new_v4().simple()));
    files_in(&dir);

    let shared = Env::new().await;
    isolated(&shared).await;
    let themes: i64 = shared
        .value("select count(*) from template_themes where name in ('alpha', 'beta')")
        .await;
    assert_eq!(themes, 2);

    let mut split = Env::with(|c| c.tenancy = Tenancy::PerDatabase, Vec::new()).await;
    split.tenant_database(1).await;
    split.tenant_database(2).await;
    isolated(&split).await;
    let in_main: i64 = split
        .value(
            "select (select count(*) from template_themes where name in ('alpha', 'beta'))
                     + (select count(*) from notifications) + (select count(*) from attachments)",
        )
        .await;
    assert_eq!(in_main, 0, "tenant rows belong in the tenants' databases");

    // A tenant without its own database must not fall through to the shared one.
    split.sql("insert into tenants (name) values ('third')").await;
    let (_, third) = split.user("mode-three", 3, &["admin"]).await;
    let res = split.call("GET", "/template-themes", &third, Value::Null).await;
    assert_eq!(res.status, 500, "{}", res.body);
    let _ = std::fs::remove_dir_all(dir);
}
