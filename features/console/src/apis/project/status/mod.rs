//! GET /admin/project/status: headline counts from the main database (admin only).
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

#[derive(serde::Serialize)]
pub struct Status {
    tenants: i64,
    users: i64,
    active_users: i64,
    roles: i64,
    permissions: i64,
    live_sessions: i64,
}

async fn status(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let out = sqlx::query_file_as!(Status, "src/apis/project/status/query.sql")
        .fetch_one(&app.main)
        .await?;
    Ok(Reply::ok(&out)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/project/status", status)
}
