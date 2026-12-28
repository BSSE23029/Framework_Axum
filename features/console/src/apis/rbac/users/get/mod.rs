//! GET /admin/users/{id}: one user of the caller's tenant with their assignments there.
use crate::apis::rbac::{guard, tx, user_roles::UserRole, users::User};
use axum::extract::State;
use fw_core::{App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct One {
    id: i64,
}

#[derive(serde::Serialize)]
struct Detail {
    #[serde(flatten)]
    user: User,
    roles: Vec<UserRole>,
}

async fn get(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, One, _) = tx::begin(&app, &req, "admin").await?;
    let user = sqlx::query_file_as!(User, "src/apis/rbac/users/get/query.sql", input.id, ctx.tenant_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    if input.id != ctx.user_id {
        guard::visible(&app, &ctx, input.id).await?;
    }
    let roles = sqlx::query_file_as!(UserRole, "src/apis/rbac/users/get/roles.sql", input.id, ctx.tenant_id)
        .fetch_all(&mut *tx)
        .await?;
    Ok(Reply::ok(&Detail { user, roles })?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/users/{id}", get)
}
