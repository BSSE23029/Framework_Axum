//! GET /admin/db/rows?table=&page=&page_size=&sort_by=&sort_desc=: one page of an allowlisted table.
//! The table, sort column and select list are checked against information_schema and quoted; paging is integer-only.
use super::{checked_table, select_list, target_pool, visible_columns, Target};
use crate::common::{quote, read_only};
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result, Route};

async fn rows(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let target: Target = req.input()?;
    let db = target_pool(&app, &target)?;
    let table = checked_table(db, target.table.as_deref()).await?;
    let cols = visible_columns(db, &table).await?;
    let sort = match target.sort_by.as_deref() {
        Some(c) => cols
            .iter()
            .find(|v| v.as_str() == c)
            .ok_or_else(|| Error::BadRequest(format!("unknown column {c}")))?
            .clone(),
        None => cols.first().cloned().ok_or(Error::NotFound)?,
    };
    let direction = if target.sort_desc.unwrap_or(false) {
        "desc"
    } else {
        "asc"
    };
    let size = target.page_size.unwrap_or(100);
    let offset = (target.page.unwrap_or(1) - 1).saturating_mul(size);
    let sql = format!(
        "select {} from public.{} order by {} {direction} limit {size} offset {offset}",
        select_list(&cols),
        quote(&table),
        quote(&sort),
    );
    let out = read_only(db, &sql).await?;
    Ok(Reply::ok(&out)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/db/rows", rows)
}
