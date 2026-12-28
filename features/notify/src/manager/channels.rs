//! Provider calls. Endpoints and keys come from config; a missing setting is an error, never a fake success.
use super::Message;
use fw_core::{config::var, App, Error, Result};
use serde_json::{json, Value};

fn setting(key: &'static str) -> Result<String> {
    var(key).ok_or(Error::NotImplemented(key))
}

pub async fn email(app: &App, to: &str, msg: &Message) -> Result<()> {
    let html = format!("<p>{}</p>", fw_templates::render::escape_html(&msg.body));
    fw_mail::send(app, to, &msg.title, &html).await
}

/// SMS is plain text, title and body in one, cut to two segments.
pub async fn sms(app: &App, phone: Option<&str>, msg: &Message) -> Result<()> {
    let text: String = format!("{}: {}", msg.title, msg.body).chars().take(320).collect();
    post_text(app, "NOTIFY_SMS_URL", "NOTIFY_SMS_KEY", phone, json!({ "text": text })).await
}

pub async fn whatsapp(app: &App, phone: Option<&str>, msg: &Message) -> Result<()> {
    let body = json!({
        "templateName": msg.template,
        "templateParams": msg.template_params,
        "text": format!("{}: {}", msg.title, msg.body),
    });
    post_text(app, "NOTIFY_WHATSAPP_URL", "NOTIFY_WHATSAPP_KEY", phone, body).await
}

/// The configured gateway takes `{ "to": ..., ... }` with a bearer key.
async fn post_text(
    app: &App,
    url_key: &'static str,
    key_key: &'static str,
    to: Option<&str>,
    mut body: Value,
) -> Result<()> {
    let url = setting(url_key)?;
    let key = setting(key_key)?;
    let to = to.ok_or_else(|| Error::BadRequest("user has no phone number".into()))?;
    body["to"] = to.into();
    app.http
        .post(url)
        .bearer_auth(key)
        .json(&body)
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}
