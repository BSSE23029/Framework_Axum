use super::{Translation, PERMISSION};
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Wanted {
    entity: Option<String>,
    language: Option<String>,
}

pub async fn list(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission(PERMISSION)).await?;
    let input: Wanted = req.input()?;
    let rows = sqlx::query_file_as!(
        Translation,
        "src/apis/translations/list/query.sql",
        ctx.tenant_id,
        input.entity,
        input.language
    )
    .fetch_all(&app.main)
    .await?;
    Ok(Reply::ok(&rows)?.renewed(&ctx))
}
