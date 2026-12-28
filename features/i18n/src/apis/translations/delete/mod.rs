use super::{Target, Translation, PERMISSION};
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result};

pub async fn delete(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission(PERMISSION)).await?;
    let t: Target = req.input()?;
    let row = sqlx::query_file_as!(
        Translation,
        "src/apis/translations/delete/query.sql",
        ctx.tenant_id,
        t.entity,
        t.key,
        t.field,
        t.language.to_lowercase()
    )
    .fetch_optional(&app.main)
    .await?
    .ok_or(Error::NotFound)?;
    Ok(Reply::ok(&row)?.renewed(&ctx))
}
