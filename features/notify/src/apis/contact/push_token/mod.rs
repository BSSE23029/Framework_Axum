use axum::extract::State;
use fw_core::{Access, App, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct Token {
    /// The FCM registration token of this device; absent or `null` stops pushes to it.
    #[validate(length(min = 1, max = 4096))]
    pub push_token: Option<String>,
}

/// The device is the session's own, never one named by the client.
pub async fn update(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = fw_core::authorise(&app, &req, Access::Session).await?;
    let input: Token = req.input()?;
    fw_core::sqlx::query_file!(
        "src/apis/contact/push_token/query.sql",
        ctx.session_id,
        input.push_token
    )
    .execute(&app.main)
    .await?;
    Ok(Reply::ok(&serde_json::json!({ "registered": input.push_token.is_some() }))?.renewed(&ctx))
}
