//! POST /files/upload?token=...: multipart upload to local disk, authorised by the upload token.
use super::{backend, find, mark, max_bytes};
use crate::token::{self, TokenQuery};
use axum::extract::{Multipart, Query, State};
use fw_core::{App, Ctx, Error, Reply, Result};
use serde_json::json;

pub async fn handle(State(app): State<App>, Query(q): Query<TokenQuery>, mut multipart: Multipart) -> Result<Reply> {
    let claims = token::verify(&q.token, "up")?;
    let ctx = Ctx {
        user_id: claims.uid,
        tenant_id: claims.tid,
        ..Ctx::default()
    };
    let pool = app.db(&ctx).await?;
    let att = find(&pool, claims.tid, claims.att).await?;
    let storage = backend(&app, &att.storage)?;
    // Backends with direct links are uploaded to by the client, not through here.
    if att.status != "pending" || storage.presign("PUT", &att.object_key, 1).is_some() {
        return Err(Error::Conflict);
    }
    let field = multipart
        .next_field()
        .await
        .map_err(|e| Error::BadRequest(e.to_string()))?
        .ok_or_else(|| Error::BadRequest("missing file field".into()))?;
    let bytes = field.bytes().await.map_err(|e| Error::BadRequest(e.to_string()))?;
    if bytes.len() as i64 > max_bytes() {
        return Err(Error::BadRequest("file too large".into()));
    }
    storage.put(&att.object_key, &bytes, &att.content_type).await?;
    let size = bytes.len() as i64;
    mark(&pool, claims.tid, att.id, "uploaded", size).await?;
    Reply::ok(&json!({ "attachmentId": att.id, "sizeBytes": size }))
}
