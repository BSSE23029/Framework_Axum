//! POST /admin/roles/{id}/permissions: grant one permission to a role, audited.
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct Grant {
    id: i64,
    permission_id: i64,
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct RoleGrant {
    role_id: i64,
    permission_id: i64,
}

async fn grant(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let input: Grant = req.input()?;
    let row = sqlx::query_file_as!(
        RoleGrant,
        "src/apis/rbac/roles/grant/query.sql",
        input.id,
        input.permission_id,
        ctx.user_id,
        ctx.tenant_id
    )
    .fetch_one(&app.main)
    .await?;
    Ok(Reply::ok(&row)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("POST", "/admin/roles/{id}/permissions", grant)
}
