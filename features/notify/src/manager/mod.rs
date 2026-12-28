//! Fan-out: stores the in-app copy, then sends on each channel the user has enabled. Each channel reports its own result.
mod channels;
mod fcm;

use fw_core::axum::http::StatusCode;
use fw_core::{App, Error, Result};
use sqlx::PgPool;

pub const CHANNELS: [&str; 5] = ["in_app", "email", "push", "sms", "whatsapp"];

pub struct Message {
    pub title: String,
    pub body: String,
    pub data: serde_json::Value,
    /// Explicit channel list; `None` means every channel the user has enabled.
    pub channels: Option<Vec<String>>,
    /// WhatsApp template and its parameters, for messages the provider must pre-approve.
    pub template: Option<String>,
    pub template_params: serde_json::Value,
}

#[derive(serde::Serialize)]
pub struct Delivery {
    pub channel: String,
    pub ok: bool,
    /// Error code only; never the provider response or contact details.
    pub error: Option<String>,
}

/// Disabled channels are skipped even when named explicitly, so a user who muted SMS never gets SMS.
/// WhatsApp is the reverse: it is sent only to a user who has switched it on.
pub async fn notify(app: &App, db: &PgPool, tenant_id: i64, user_id: i64, msg: &Message) -> Result<Vec<Delivery>> {
    let prefs = sqlx::query_file!("src/manager/preferences.sql", tenant_id, user_id)
        .fetch_all(db)
        .await?;
    let opted_in = prefs.iter().any(|p| p.enabled && p.channel == "whatsapp");
    let muted: Vec<String> = prefs.into_iter().filter(|p| !p.enabled).map(|p| p.channel).collect();
    let contact = sqlx::query_file!("src/manager/contact.sql", user_id)
        .fetch_one(&app.main)
        .await?;
    let tokens = sqlx::query_file_scalar!("src/manager/push_tokens.sql", user_id)
        .fetch_all(&app.main)
        .await?;

    let wanted: Vec<&str> = match &msg.channels {
        Some(list) => list.iter().map(String::as_str).collect(),
        None => CHANNELS.to_vec(),
    };
    let mut out = Vec::new();
    for name in CHANNELS {
        if !wanted.contains(&name) || muted.iter().any(|m| m == name) {
            continue;
        }
        let sent = match name {
            "in_app" => store(db, tenant_id, user_id, msg).await,
            "email" => channels::email(app, &contact.email, msg).await,
            "push" => fcm::push(app, &tokens, msg).await,
            "sms" => channels::sms(app, contact.phone.as_deref(), msg).await,
            _ if !opted_in => Err(Error::Custom(
                StatusCode::FORBIDDEN,
                "not_opted_in",
                "the user has not switched WhatsApp on".into(),
            )),
            _ => channels::whatsapp(app, contact.phone.as_deref(), msg).await,
        };
        out.push(match sent {
            Ok(()) => Delivery {
                channel: name.into(),
                ok: true,
                error: None,
            },
            Err(e) => {
                tracing::warn!(channel = name, code = e.code(), "notification channel failed");
                Delivery {
                    channel: name.into(),
                    ok: false,
                    error: Some(e.code().into()),
                }
            }
        });
    }
    Ok(out)
}

async fn store(db: &PgPool, tenant_id: i64, user_id: i64, msg: &Message) -> Result<()> {
    let data = if msg.data.is_null() {
        serde_json::json!({})
    } else {
        msg.data.clone()
    };
    sqlx::query_file!(
        "src/manager/insert_notification.sql",
        tenant_id,
        user_id,
        msg.title,
        msg.body,
        data
    )
    .execute(db)
    .await?;
    Ok(())
}
