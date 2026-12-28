use super::{Target, Translation, PERMISSION};
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Saved {
    #[serde(flatten)]
    #[validate(nested)]
    target: Target,
    #[validate(length(min = 1, max = 2000))]
    text: String,
}

pub async fn save(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission(PERMISSION)).await?;
    let Saved { target: t, text } = req.input()?;
    let row = sqlx::query_file_as!(
        Translation,
        "src/apis/translations/save/query.sql",
        ctx.tenant_id,
        t.entity,
        t.key,
        t.field,
        t.language.to_lowercase(),
        text
    )
    .fetch_one(&app.main)
    .await?;
    Ok(Reply::ok(&row)?.renewed(&ctx))
}
