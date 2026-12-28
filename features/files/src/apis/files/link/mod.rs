//! GET /files/{id}/link: a download link that expires after DOWNLOAD_TTL.
use super::{find_own, AttachmentRef, DOWNLOAD_TTL};
use crate::token;
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result};
use serde_json::json;

pub async fn handle(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Session).await?;
    let r: AttachmentRef = req.input()?;
    let pool = app.db(&ctx).await?;
    let att = find_own(&pool, &ctx, r.id).await?;
    if att.status != "uploaded" {
        return Err(Error::NotFound);
    }
    let token = token::sign("dl", att.id, ctx.tenant_id, ctx.user_id, DOWNLOAD_TTL)?;
    Ok(
        Reply::ok(&json!({ "url": format!("/files/download?token={token}"), "expiresIn": DOWNLOAD_TTL }))?
            .renewed(&ctx),
    )
}
