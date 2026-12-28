//! GET /admin/dev/migrations: what each database has run of the migrations this build ships.
use crate::apis::dev::{DASHBOARD, VERSION};
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

async fn migrations(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let out = fw_core::migrate::status(&app).await?;
    Ok(Reply::ok(&out)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/dev/migrations", migrations)
        .only(DASHBOARD)
        .version(VERSION)
}
