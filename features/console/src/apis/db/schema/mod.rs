//! GET /admin/db/schema: every public table with its columns. Secret columns are dropped.
use crate::common::{is_secret, pool};
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(serde::Deserialize, validator::Validate, Default)]
struct SchemaInput {
    db: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Column {
    table_name: String,
    column_name: String,
    data_type: String,
    is_nullable: String,
}

async fn schema(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let input: SchemaInput = req.input()?;
    let db = pool(&app, input.db.as_deref())?;
    let rows = sqlx::query_file_as!(Column, "src/apis/db/schema/query.sql")
        .fetch_all(db)
        .await?;
    let mut tables: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for c in rows.into_iter().filter(|c| !is_secret(&c.column_name)) {
        tables.entry(c.table_name).or_default().push(json!({
            "name": c.column_name, "type": c.data_type, "nullable": c.is_nullable == "YES",
        }));
    }
    let out: Vec<Value> = tables
        .into_iter()
        .map(|(name, columns)| json!({ "name": name, "columns": columns }))
        .collect();
    Ok(Reply::ok(&out)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/db/schema", schema)
}
