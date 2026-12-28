//! POST /files/{id}/complete: confirms a direct upload and checks its size.
use super::{backend, find_own, mark, max_bytes, AttachmentRef};
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result};
use serde_json::json;

pub async fn handle(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("files.write")).await?;
    let r: AttachmentRef = req.input()?;
    let pool = app.db(&ctx).await?;
    let att = find_own(&pool, &ctx, r.id).await?;
    if att.storage == "local" || att.status != "pending" {
        return Err(Error::Conflict);
    }
    let size = backend(&app, &att.storage)?.size(&att.object_key).await?;
    if size > max_bytes() {
        mark(&pool, ctx.tenant_id, att.id, "rejected", size).await?;
        return Err(Error::BadRequest("file too large".into()));
    }
    mark(&pool, ctx.tenant_id, att.id, "uploaded", size).await?;
    Ok(Reply::ok(&json!({ "attachmentId": att.id, "sizeBytes": size }))?.renewed(&ctx))
}
