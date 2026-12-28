//! POST /admin/user-roles: assign a role to a user in the caller's tenant (re-activates an existing link).
use super::{link, Assignment};
use crate::apis::rbac::{guard, tx};
use axum::extract::State;
use fw_core::{App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Assign {
    user_id: i64,
    #[serde(flatten)]
    #[validate(nested)]
    assignment: Assignment,
}

async fn assign(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Assign, _) = tx::begin(&app, &req, "admin").await?;
    guard::target(&app, &mut tx, &ctx, input.user_id, false).await?;
    let row = link(&mut tx, &ctx, input.user_id, &input.assignment).await?;
    sqlx::query_file!("src/sql/stale_users.sql", &[row.user_id])
        .execute(&mut *tx)
        .await?;
    tx::finish(tx, &ctx, "user_role.assign", row.id, &row).await
}

pub fn route() -> Route {
    Route::new("POST", "/admin/user-roles", assign)
}
