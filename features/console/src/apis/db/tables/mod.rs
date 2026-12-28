//! GET /admin/db/tables: allowlisted base tables of the public schema.
use super::{table_names, target_pool, Target};
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

async fn tables(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let target: Target = req.input()?;
    let names = table_names(target_pool(&app, &target)?).await?;
    Ok(Reply::ok(&names)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/db/tables", tables)
}
