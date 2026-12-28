use axum::extract::State;
use fw_core::{authorise, locale::language, Access, App, Incoming, Reply, Result};
use serde_json::{json, Map, Value};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Wanted {
    lang: Option<String>,
    /// Comma-separated.
    langs: Option<String>,
}

/// `{ type: { label: { en: label, <language>: text } } }`; a label without a translation stands for itself.
pub async fn translations(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Session).await?;
    let input: Wanted = req.input()?;
    let mut languages: Vec<String> = [input.langs, input.lang]
        .into_iter()
        .flatten()
        .flat_map(|l| l.split(',').map(|l| l.trim().to_lowercase()).collect::<Vec<_>>())
        .filter(|l| !l.is_empty())
        .take(10)
        .collect();
    if languages.is_empty() {
        languages.extend(language(&req.query, &req.headers));
    }
    let rows = sqlx::query_file!("src/apis/enums/translations/query.sql", ctx.tenant_id, &languages)
        .fetch_all(&app.main)
        .await?;
    let mut types: Map<String, Value> = Map::new();
    for r in rows {
        let labels = types.entry(r.name).or_insert_with(|| json!({}));
        let texts = &mut labels[&r.label];
        if texts.is_null() {
            *texts = json!({ "en": r.label });
        }
        if let (Some(language), Some(text)) = (r.language, r.text) {
            texts[language] = text.into();
        }
    }
    Ok(Reply::ok(&types)?.renewed(&ctx))
}
