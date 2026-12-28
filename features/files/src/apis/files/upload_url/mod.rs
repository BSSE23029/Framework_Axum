//! POST /files/upload-url: reserves an attachment and returns where to upload it.
use super::{clean_name, current, extension, mime_for, new_key, UPLOAD_TTL};
use crate::token;
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result};
use serde_json::json;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct UploadRequest {
    #[validate(length(min = 1, max = 255))]
    file_name: String,
}

pub async fn handle(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("files.write")).await?;
    let input: UploadRequest = req.input()?;
    let file_name = clean_name(&input.file_name);
    let ext = extension(&file_name);
    let storage = current(&app)?;
    let key = new_key(storage.name(), &ext);
    let pool = app.db(&ctx).await?;
    let id: i64 = sqlx::query_file_scalar!(
        "src/apis/files/upload_url/query.sql",
        ctx.tenant_id,
        storage.name(),
        key,
        file_name,
        mime_for(&ext),
        ctx.user_id
    )
    .fetch_one(&pool)
    .await?;
    let (method, upload_url) = match storage.presign("PUT", &key, UPLOAD_TTL as u32) {
        Some(url) => ("PUT", url),
        None => {
            let token = token::sign("up", id, ctx.tenant_id, ctx.user_id, UPLOAD_TTL)?;
            ("POST", format!("/files/upload?token={token}"))
        }
    };
    Ok(
        Reply::ok(&json!({ "attachmentId": id, "method": method, "uploadUrl": upload_url, "expiresIn": UPLOAD_TTL }))?
            .renewed(&ctx),
    )
}
