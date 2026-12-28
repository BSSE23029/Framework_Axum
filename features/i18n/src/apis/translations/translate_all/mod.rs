use super::PERMISSION;
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result};
use validator::Validate;

/// Per call; `remaining` says to call again.
const BATCH: i64 = 100;

#[derive(serde::Deserialize, Validate)]
struct Wanted {
    #[validate(length(min = 2, max = 10))]
    language: String,
}

/// Translates the lookup names and enum labels that have no text yet. Only these: user data is never
/// sent to a translation provider.
pub async fn translate_all(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission(PERMISSION)).await?;
    let input: Wanted = req.input()?;
    let language = input.language.to_lowercase();
    let Some(translator) = app.translator.clone() else {
        return Err(Error::NotImplemented("no translation provider is configured"));
    };
    let missing = sqlx::query_file!(
        "src/apis/translations/translate_all/query.sql",
        ctx.tenant_id,
        language,
        BATCH
    )
    .fetch_all(&app.main)
    .await?;
    let texts: Vec<String> = missing.iter().map(|m| m.text.clone()).collect();
    let translated = match texts.is_empty() {
        true => Vec::new(),
        false => translator.translate(&texts, &language).await?,
    };
    if translated.len() != texts.len() {
        return Err(Error::Upstream("the translation provider answered short".into()));
    }
    let entities: Vec<String> = missing.iter().map(|m| m.entity.clone()).collect();
    let keys: Vec<String> = missing.iter().map(|m| m.key.clone()).collect();
    sqlx::query_file!(
        "src/apis/translations/translate_all/insert.sql",
        ctx.tenant_id,
        language,
        &entities,
        &keys,
        &translated
    )
    .execute(&app.main)
    .await?;
    let total = missing.first().map_or(0, |m| m.total);
    let done = serde_json::json!({ "translated": translated.len(), "remaining": total - translated.len() as i64 });
    Ok(Reply::ok(&done)?.renewed(&ctx))
}
