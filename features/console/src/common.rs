//! Shared admin helpers: secret-column rules, pool choice and the read-only SQL runner.
pub use fw_core::redact::is_secret;
use fw_core::{App, Error, Result};
use serde_json::Value;
use sqlx::PgPool;

const STATEMENT_TIMEOUT_MS: u32 = 5_000;
const ROW_LIMIT: u32 = 1_000;

/// Drops secret keys from every JSON object in the rows.
pub fn redact(rows: &mut [Value]) {
    for row in rows {
        if let Value::Object(map) = row {
            map.retain(|k, _| !is_secret(k));
        }
    }
}

/// `main` (default) or `security`. Anything else is rejected.
pub fn pool<'a>(app: &'a App, which: Option<&str>) -> Result<&'a PgPool> {
    match which.unwrap_or("main") {
        "main" => Ok(&app.main),
        "security" => Ok(&app.security),
        _ => Err(Error::BadRequest("db must be main or security".into())),
    }
}

/// Quotes an identifier. Only call it on names already checked against an information_schema allowlist.
pub fn quote(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

/// Runs a single SELECT in a READ ONLY transaction with a statement timeout and returns each row as JSON.
/// The statement is wrapped as a subquery and sent on the extended protocol, so stacked statements are refused.
pub async fn read_only(db: &PgPool, sql: &str) -> Result<Vec<Value>> {
    let mut tx = db.begin().await?;
    sqlx::query("set transaction read only").execute(&mut *tx).await?;
    sqlx::query(&format!("set local statement_timeout = {STATEMENT_TIMEOUT_MS}"))
        .execute(&mut *tx)
        .await?;
    let wrapped = format!(
        "select row_to_json(t) from ({}) t limit {ROW_LIMIT}",
        sql.trim().trim_end_matches(';')
    );
    let rows: Vec<(Value,)> = sqlx::query_as(&wrapped).fetch_all(&mut *tx).await?;
    tx.rollback().await?;
    let mut rows: Vec<Value> = rows.into_iter().map(|r| r.0).collect();
    redact(&mut rows);
    Ok(rows)
}

/// Admin list over an allowlisted ListSpec. `$1` in the spec is the caller's tenant.
pub async fn admin_list(
    app: &App,
    req: &fw_core::Incoming,
    spec: &fw_core::list::ListSpec,
    db: &PgPool,
) -> Result<fw_core::Reply> {
    let ctx = fw_core::authorise(app, req, fw_core::Access::Permission("admin")).await?;
    let input: fw_core::list::ListInput = req.input()?;
    let page = spec.run(db, ctx.tenant_id, &input).await?;
    Ok(fw_core::Reply::ok(&page)?.renewed(&ctx))
}
