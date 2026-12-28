//! GET /admin/dashboard/user?user_id=: one user's active roles in the caller's tenant, device count and 24h activity.
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct UserInput {
    user_id: i64,
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct UserDashboard {
    id: i64,
    email: String,
    active: bool,
    roles: Vec<String>,
    activity_24h: i64,
    devices: i64,
}

async fn user(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("admin")).await?;
    let input: UserInput = req.input()?;
    let row = sqlx::query_file_as!(
        UserDashboard,
        "src/apis/dashboard/user/query.sql",
        input.user_id,
        ctx.tenant_id
    )
    .fetch_optional(&app.main)
    .await?
    .ok_or(Error::NotFound)?;
    Ok(Reply::ok(&row)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/dashboard/user", user)
}
