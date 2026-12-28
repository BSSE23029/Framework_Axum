//! POST /admin/roles: create a role and audit it in the same statement.
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct NewRole {
    #[validate(length(min = 1, max = 100))]
    name: String,
    #[validate(range(min = 0))]
    seniority: i32,
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct Role {
    id: i64,
    name: String,
    seniority: i32,
}

async fn create(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let input: NewRole = req.input()?;
    let row = sqlx::query_file_as!(
        Role,
        "src/apis/rbac/roles/create/query.sql",
        input.name,
        input.seniority,
        ctx.user_id,
        ctx.tenant_id
    )
    .fetch_one(&app.main)
    .await?;
    Ok(Reply::ok(&row)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("POST", "/admin/roles", create)
}
