//! GET /admin/tenants: every tenant, without connection strings.
use super::Tenant;
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

async fn list(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let rows = sqlx::query_file_as!(Tenant, "src/apis/rbac/tenants/list/query.sql")
        .fetch_all(&app.main)
        .await?;
    Ok(Reply::ok(&rows)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/tenants", list)
}
