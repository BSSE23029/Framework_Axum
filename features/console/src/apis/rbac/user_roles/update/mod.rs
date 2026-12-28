//! PUT /admin/user-roles/{id}: set the assignment's department, designation and scope (absent clears).
use super::{may_scope, scope_name, UserRole};
use crate::apis::rbac::{guard, tx};
use axum::extract::State;
use fw_core::{App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct Change {
    id: i64,
    department_id: Option<i64>,
    designation_id: Option<i64>,
    #[validate(custom(function = scope_name))]
    scope: String,
}

async fn update(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Change, _) = tx::begin(&app, &req, "admin").await?;
    let held = sqlx::query_file!("src/sql/assignment.sql", input.id, ctx.tenant_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    guard::target(&app, &mut tx, &ctx, held.user_id, false).await?;
    may_scope(&ctx, Some(&input.scope))?;
    let row = sqlx::query_file_as!(
        UserRole,
        "src/apis/rbac/user_roles/update/query.sql",
        input.id,
        input.department_id,
        input.designation_id,
        input.scope
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    sqlx::query_file!("src/sql/stale_users.sql", &[row.user_id])
        .execute(&mut *tx)
        .await?;
    tx::finish(tx, &ctx, "user_role.update", row.id, &row).await
}

pub fn route() -> Route {
    Route::new("PUT", "/admin/user-roles/{id}", update)
}
