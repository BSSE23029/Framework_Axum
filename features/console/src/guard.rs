//! Refuses free SQL that would read a table holding secrets, however the query spells it.
//! The planner names every relation it reads, so casts like `u::text` cannot slip past.
use crate::common::is_secret;
use fw_core::{Error, Result};
use serde_json::Value;
use sqlx::PgPool;
use std::collections::HashSet;

fn refuse() -> Error {
    Error::BadRequest("query reads protected data; use the table browser, which hides secret columns".into())
}

/// Catalog views and server functions can expose values without naming a user table.
fn uses_server_internals(sql: &str) -> bool {
    let sql = sql.to_ascii_lowercase();
    sql.contains("u&")
        || sql
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .any(|w| w.starts_with("pg_") || w.starts_with("lo_") || w.contains("xml") || w.starts_with("dblink"))
}

fn relations(node: &Value, found: &mut HashSet<String>) {
    match node {
        Value::Object(map) => {
            if let Some(name) = map.get("Relation Name").and_then(Value::as_str) {
                found.insert(name.to_owned());
            }
            map.values().for_each(|v| relations(v, found));
        }
        Value::Array(items) => items.iter().for_each(|v| relations(v, found)),
        _ => {}
    }
}

pub async fn check(db: &PgPool, sql: &str) -> Result<()> {
    if uses_server_internals(sql) {
        return Err(refuse());
    }
    let protected: HashSet<String> = sqlx::query_file!("src/sql/column_names.sql")
        .fetch_all(db)
        .await?
        .into_iter()
        .filter(|c| is_secret(&c.column))
        .map(|c| c.table)
        .collect();
    // Same wrapping as execution; EXPLAIN plans without running it, and the extended protocol takes one statement.
    let explain = format!(
        "explain (format json) select row_to_json(t) from ({}) t",
        sql.trim().trim_end_matches(';')
    );
    let plan: Value = sqlx::query_scalar(&explain)
        .fetch_one(db)
        .await
        .map_err(|_| Error::BadRequest("query could not be planned".into()))?;
    let mut read = HashSet::new();
    relations(&plan, &mut read);
    if read.iter().any(|t| protected.contains(t)) {
        return Err(refuse());
    }
    Ok(())
}
