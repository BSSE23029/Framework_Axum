use crate::render;
use axum::extract::State;
use fw_core::{Access, App, Incoming, Reply, Result};
use std::collections::HashMap;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct SendInput {
    pub id: i64,
    #[validate(length(min = 3, max = 320))]
    pub to: String,
    #[serde(default)]
    pub variables: HashMap<String, String>,
}

/// Sends the published version. Only published templates can be sent.
pub async fn send(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = fw_core::authorise(&app, &req, Access::Permission("templates.send")).await?;
    let input: SendInput = req.input()?;
    let out = render::load(&app.db(&ctx).await?, ctx.tenant_id, input.id, true, &input.variables).await?;
    let mail = fw_mail::Mail {
        to: input.to,
        from_name: out.sender_name,
        subject: out.subject,
        html: out.html,
        text: out.text,
        ..Default::default()
    };
    fw_mail::send_mail(&app, &mail).await?;
    Ok(Reply::ok(&serde_json::json!({ "sent": true }))?.renewed(&ctx))
}
