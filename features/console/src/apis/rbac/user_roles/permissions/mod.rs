//! POST /admin/user-roles/{id}/permissions: add or take away permissions on one assignment (Node:
//! assign/permissions). Callers can only move permissions they hold.
use crate::apis::rbac::{guard, tx};
use axum::extract::State;
use fw_core::{App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct Change {
    id: i64,
    #[serde(default)]
    assign: Vec<i64>,
    #[serde(default)]
    revoke: Vec<i64>,
}

#[derive(serde::Serialize)]
struct Changed {
    assigned: Vec<i64>,
    revoked: Vec<i64>,
    /// Permissions the caller does not hold, left as they were.
    skipped: Vec<i64>,
}

async fn change(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Change, _) = tx::begin(&app, &req, "admin").await?;
    if input.assign.is_empty() && input.revoke.is_empty() {
        return Err(Error::BadRequest("assign or revoke something".into()));
    }
    let held = sqlx::query_file!("src/sql/assignment.sql", input.id, ctx.tenant_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    guard::target(&app, &mut tx, &ctx, held.user_id, false).await?;
    let wanted: Vec<i64> = input.assign.iter().chain(&input.revoke).copied().collect();
    let allowed = sqlx::query_file_scalar!(
        "src/apis/rbac/user_roles/permissions/held.sql",
        &wanted,
        &ctx.permissions,
        ctx.can("platform.admin")
    )
    .fetch_all(&mut *tx)
    .await?;
    let (assigned, mut skipped): (Vec<i64>, Vec<i64>) = input.assign.iter().partition(|p| allowed.contains(p));
    let (revoked, kept): (Vec<i64>, Vec<i64>) = input.revoke.iter().partition(|p| allowed.contains(p));
    skipped.extend(kept);
    if assigned.is_empty() && revoked.is_empty() {
        return Err(Error::Forbidden);
    }
    for (ids, grant) in [(&assigned, true), (&revoked, false)] {
        sqlx::query_file!("src/apis/rbac/user_roles/permissions/query.sql", input.id, ids, grant)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query_file!("src/sql/stale_users.sql", &[held.user_id])
        .execute(&mut *tx)
        .await?;
    let changed = Changed {
        assigned,
        revoked,
        skipped,
    };
    tx::finish(tx, &ctx, "user_role.permissions", input.id, &changed).await
}

pub fn route() -> Route {
    Route::new("POST", "/admin/user-roles/{id}/permissions", change)
}
