//! GET /admin/dropdowns/designations: value and label pairs in the caller's tenant (admin only).
use super::roles::Choice;
use axum::extract::State;
use fw_core::locale::language;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

async fn options(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("admin")).await?;
    let language = language(&req.query, &req.headers);
    let rows = sqlx::query_file_as!(
        Choice,
        "src/apis/dropdowns/designations/query.sql",
        ctx.tenant_id,
        language
    )
    .fetch_all(&app.main)
    .await?;
    Ok(Reply::ok(&rows)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/dropdowns/designations", options)
}
