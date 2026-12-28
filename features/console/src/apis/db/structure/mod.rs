//! GET /admin/db/structure?table=: columns of one allowlisted table, secret columns hidden.
use super::{checked_table, target_pool, Target};
use crate::common::is_secret;
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result, Route};
use serde_json::{json, Value};

async fn structure(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let target: Target = req.input()?;
    let db = target_pool(&app, &target)?;
    let table = checked_table(db, target.table.as_deref()).await?;
    let cols: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
        "select column_name::text, data_type::text, is_nullable::text, column_default::text from information_schema.columns where table_schema = 'public' and table_name = $1 order by ordinal_position",
    )
    .bind(&table)
    .fetch_all(db)
    .await?;
    if cols.is_empty() {
        return Err(Error::NotFound);
    }
    let out: Vec<Value> = cols
        .into_iter()
        .filter(|c| !is_secret(&c.0))
        .map(|(name, data_type, nullable, default)| {
            json!({ "name": name, "type": data_type, "nullable": nullable == "YES", "default": default })
        })
        .collect();
    Ok(Reply::ok(&json!({ "table": table, "columns": out }))?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/db/structure", structure)
}
