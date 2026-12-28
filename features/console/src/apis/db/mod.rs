//! Read-only database explorer. Names come from information_schema allowlists and are quoted; free SQL runs read-only.
pub mod query;
pub mod rows;
pub mod schema;
pub mod structure;
pub mod tables;

use crate::common::{is_secret, pool, quote};
use fw_core::{App, Error, Result, Route};
use sqlx::PgPool;

#[derive(serde::Deserialize, validator::Validate, Default)]
pub struct Target {
    /// `main` (default) or `security`.
    pub db: Option<String>,
    pub table: Option<String>,
    #[validate(range(min = 1))]
    pub page: Option<i64>,
    #[validate(range(min = 1, max = 500))]
    pub page_size: Option<i64>,
    pub sort_by: Option<String>,
    pub sort_desc: Option<bool>,
}

/// Base tables in the public schema, read from information_schema.
pub async fn table_names(db: &PgPool) -> Result<Vec<String>> {
    let names: Vec<String> = sqlx::query_scalar(
        "select table_name::text from information_schema.tables where table_schema = 'public' and table_type = 'BASE TABLE' order by table_name",
    )
    .fetch_all(db)
    .await?;
    Ok(names)
}

/// Returns the table name only if it is on the allowlist.
pub async fn checked_table(db: &PgPool, name: Option<&str>) -> Result<String> {
    let name = name
        .filter(|n| !n.is_empty())
        .ok_or_else(|| Error::BadRequest("table is required".into()))?;
    table_names(db)
        .await?
        .into_iter()
        .find(|t| t == name)
        .ok_or(Error::NotFound)
}

/// Visible (non-secret) column names of a table, in ordinal order.
pub async fn visible_columns(db: &PgPool, table: &str) -> Result<Vec<String>> {
    let cols: Vec<String> = sqlx::query_scalar(
        "select column_name::text from information_schema.columns where table_schema = 'public' and table_name = $1 order by ordinal_position",
    )
    .bind(table)
    .fetch_all(db)
    .await?;
    Ok(cols.into_iter().filter(|c| !is_secret(c)).collect())
}

pub fn target_pool<'a>(app: &'a App, t: &Target) -> Result<&'a PgPool> {
    pool(app, t.db.as_deref())
}

pub fn routes() -> Vec<Route> {
    vec![
        tables::route(),
        schema::route(),
        structure::route(),
        rows::route(),
        query::route(),
    ]
}

/// Used by `rows`: quoted column list for SELECT, already allowlisted.
pub fn select_list(cols: &[String]) -> String {
    cols.iter().map(|c| quote(c)).collect::<Vec<_>>().join(", ")
}
