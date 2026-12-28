//! GET /files/download?token=...: serves the file, or redirects to a fresh direct link.
use super::{backend, find};
use crate::token::{self, TokenQuery};
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Redirect, Response};
use fw_core::{App, Ctx, Error, Result};

const DIRECT_LINK_TTL: u32 = 300;

pub async fn handle(State(app): State<App>, Query(q): Query<TokenQuery>) -> Result<Response> {
    let claims = token::verify(&q.token, "dl")?;
    let ctx = Ctx {
        user_id: claims.uid,
        tenant_id: claims.tid,
        ..Ctx::default()
    };
    let att = find(&app.db(&ctx).await?, claims.tid, claims.att).await?;
    if att.status != "uploaded" {
        return Err(Error::NotFound);
    }
    let storage = backend(&app, &att.storage)?;
    if let Some(url) = storage.presign("GET", &att.object_key, DIRECT_LINK_TTL) {
        return Ok(Redirect::temporary(&url).into_response());
    }
    let bytes = storage.get(&att.object_key).await?;
    let inline = att.content_type.starts_with("image/")
        || att.content_type.starts_with("text/")
        || att.content_type == "application/pdf";
    let disposition = format!(
        "{}; filename=\"{}\"",
        if inline { "inline" } else { "attachment" },
        att.file_name
    );
    Ok((
        [
            (header::CONTENT_TYPE, att.content_type.clone()),
            (header::CONTENT_DISPOSITION, disposition),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
        ],
        bytes,
    )
        .into_response())
}
