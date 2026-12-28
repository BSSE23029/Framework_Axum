use crate::render;
use axum::extract::State;
use fw_core::{Access, App, Incoming, Reply, Result};
use std::collections::HashMap;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct PreviewInput {
    pub id: i64,
    #[serde(default)]
    pub variables: HashMap<String, String>,
}

/// Renders the draft with the given variables; anything missing falls back to the variable's test value.
pub async fn preview(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = fw_core::authorise(&app, &req, Access::Permission("templates.read")).await?;
    let input: PreviewInput = req.input()?;
    let out = render::load(&app.db(&ctx).await?, ctx.tenant_id, input.id, false, &input.variables).await?;
    Ok(Reply::ok(&out)?.renewed(&ctx))
}
