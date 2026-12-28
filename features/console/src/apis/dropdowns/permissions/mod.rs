//! GET /admin/dropdowns/permissions: value and label pairs for pickers (admin only).
use axum::extract::State;
use fw_core::locale::language;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct Choice {
    value: i64,
    label: String,
}

async fn options(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("admin")).await?;
    let language = language(&req.query, &req.headers);
    let rows = sqlx::query_file_as!(
        Choice,
        "src/apis/dropdowns/permissions/query.sql",
        ctx.tenant_id,
        language
    )
    .fetch_all(&app.main)
    .await?;
    Ok(Reply::ok(&rows)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/dropdowns/permissions", options)
}
