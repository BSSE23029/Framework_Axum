//! GET /admin/dev/permissions?user_id=: effective permission names for a user in the caller's tenant.
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct PermissionInput {
    user_id: i64,
}

async fn permissions(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("admin")).await?;
    let input: PermissionInput = req.input()?;
    let names: Vec<String> =
        sqlx::query_file_scalar!("src/apis/dev/permissions/query.sql", input.user_id, ctx.tenant_id)
            .fetch_all(&app.main)
            .await?;
    Ok(Reply::ok(&names)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/dev/permissions", permissions)
}
