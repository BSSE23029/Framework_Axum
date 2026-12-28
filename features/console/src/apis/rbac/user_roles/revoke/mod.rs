//! DELETE /admin/user-roles/{id}: deactivate a user-role link in the caller's tenant (soft revoke, audited).
use super::UserRole;
use crate::apis::rbac::{guard, tx};
use axum::extract::State;
use fw_core::{App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct Revoke {
    id: i64,
}

async fn revoke(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Revoke, _) = tx::begin(&app, &req, "admin").await?;
    let held = sqlx::query_file!("src/sql/assignment.sql", input.id, ctx.tenant_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    guard::target(&app, &mut tx, &ctx, held.user_id, false).await?;
    let row = sqlx::query_file_as!(UserRole, "src/apis/rbac/user_roles/revoke/query.sql", input.id)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query_file!("src/sql/stale_users.sql", &[row.user_id])
        .execute(&mut *tx)
        .await?;
    tx::finish(tx, &ctx, "user_role.revoke", row.id, &row).await
}

pub fn route() -> Route {
    Route::new("DELETE", "/admin/user-roles/{id}", revoke)
}
