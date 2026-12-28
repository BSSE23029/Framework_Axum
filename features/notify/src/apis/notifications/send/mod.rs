use crate::manager::{self, Message, CHANNELS};
use axum::extract::State;
use fw_core::{Access, App, Error, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct SendInput {
    pub user_id: i64,
    #[validate(length(min = 1, max = 200))]
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub data: serde_json::Value,
    #[serde(default)]
    pub channels: Option<Vec<String>>,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub template_params: serde_json::Value,
}

/// Fans out one notification and returns a per-channel result.
pub async fn send(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = fw_core::authorise(&app, &req, Access::Permission("notify.send")).await?;
    let input: SendInput = req.input()?;
    if let Some(list) = &input.channels {
        if list.iter().any(|c| !CHANNELS.contains(&c.as_str())) {
            return Err(Error::BadRequest("unknown channel".into()));
        }
    }
    let msg = Message {
        title: input.title,
        body: input.body,
        data: input.data,
        channels: input.channels,
        template: input.template,
        template_params: input.template_params,
    };
    let member =
        fw_core::sqlx::query_file_scalar!("src/apis/notifications/send/member.sql", input.user_id, ctx.tenant_id)
            .fetch_one(&app.main)
            .await?;
    if !member {
        return Err(Error::NotFound);
    }
    let db = app.db(&ctx).await?;
    let deliveries = manager::notify(&app, &db, ctx.tenant_id, input.user_id, &msg).await?;
    Ok(Reply::ok(&deliveries)?.renewed(&ctx))
}
