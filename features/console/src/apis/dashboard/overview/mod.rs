//! GET /admin/dashboard: row estimates for every main-database table (admin only).
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct TableCount {
    table_name: String,
    row_estimate: i64,
}

async fn overview(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let rows = sqlx::query_file_as!(TableCount, "src/apis/dashboard/overview/query.sql")
        .fetch_all(&app.main)
        .await?;
    Ok(Reply::ok(&rows)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/dashboard", overview)
}
