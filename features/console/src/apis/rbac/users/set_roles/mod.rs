//! PUT /admin/users/{id}/roles: the user's assignments in this tenant become exactly this list.
use crate::apis::rbac::{guard, tx, user_roles, user_roles::Assignment};
use axum::extract::State;
use fw_core::{App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Roles {
    id: i64,
    #[validate(nested)]
    roles: Vec<Assignment>,
}

async fn set(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Roles, _) = tx::begin(&app, &req, "admin").await?;
    guard::target(&app, &mut tx, &ctx, input.id, false).await?;
    let keep: Vec<i64> = input.roles.iter().map(|a| a.role_id).collect();
    sqlx::query_file!(
        "src/apis/rbac/users/set_roles/query.sql",
        input.id,
        ctx.tenant_id,
        &keep
    )
    .execute(&mut *tx)
    .await?;
    let mut links = Vec::new();
    for assignment in &input.roles {
        links.push(user_roles::link(&mut tx, &ctx, input.id, assignment).await?);
    }
    sqlx::query_file!("src/sql/stale_users.sql", &[input.id])
        .execute(&mut *tx)
        .await?;
    tx::finish(tx, &ctx, "user.roles", input.id, &links).await
}

pub fn route() -> Route {
    Route::new("PUT", "/admin/users/{id}/roles", set)
}
