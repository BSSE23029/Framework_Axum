//! Row scoping: values from `ctx` that queries bind in their own WHERE clauses. Postgres holds no
//! permission logic. Tenants: `tenant_id = any(&ctx.tenant_ids)`. Owners: `created_by = any(users)`.
use crate::{App, Ctx, Result};

/// The user ids whose rows the caller may see under the acting role's `scope`: `own`, `team` (designations
/// below mine), `department`, `seniority` (less senior roles), `tenant` (default) or `tree`.
pub async fn users(app: &App, ctx: &Ctx) -> Result<Vec<i64>> {
    let rows = sqlx::query_file_scalar!(
        "src/sql/scope_users.sql",
        ctx.user_id,
        &ctx.tenant_ids,
        ctx.tenant_id,
        ctx.scope,
        ctx.department_id,
        ctx.designation_id,
        ctx.seniority
    )
    .fetch_all(&app.main)
    .await?;
    Ok(rows)
}
