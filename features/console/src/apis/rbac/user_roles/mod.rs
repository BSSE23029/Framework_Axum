//! User-role links in the caller's tenant: the assignment carries department, designation and row scope.
pub mod assign;
pub mod list;
pub mod permissions;
pub mod revoke;
pub mod update;

use super::guard;
use fw_core::{Ctx, Db, Error, Result, Route};
use validator::ValidationError;

fn scope_name(value: &str) -> Result<(), ValidationError> {
    match ["own", "team", "department", "seniority", "tenant", "tree"].contains(&value) {
        true => Ok(()),
        false => Err(ValidationError::new("unknown scope")),
    }
}

#[derive(serde::Deserialize, validator::Validate)]
pub struct Assignment {
    pub role_id: i64,
    pub department_id: Option<i64>,
    pub designation_id: Option<i64>,
    #[validate(custom(function = scope_name))]
    pub scope: Option<String>,
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct UserRole {
    pub id: i64,
    pub user_id: i64,
    pub role_id: i64,
    pub tenant_id: i64,
    pub department_id: Option<i64>,
    pub designation_id: Option<i64>,
    pub scope: String,
    pub active: bool,
}

/// Only someone who sees the whole tenant tree may hand that view on; a narrow role hands on its own
/// scope or `own`.
pub(crate) fn may_scope(ctx: &Ctx, scope: Option<&str>) -> Result<()> {
    let wanted = scope.unwrap_or("tenant");
    let wider = match guard::narrow(ctx) {
        true => wanted != "own" && wanted != ctx.scope,
        false => wanted == "tree" && ctx.scope != "tree" && !ctx.can("platform.admin"),
    };
    match wider {
        true => Err(Error::Forbidden),
        false => Ok(()),
    }
}

/// Adds (or re-activates) a link in the caller's tenant. The caller has already been checked against the user.
pub(crate) async fn link(db: &mut Db, ctx: &Ctx, user_id: i64, a: &Assignment) -> Result<UserRole> {
    guard::role(db, ctx, a.role_id).await?;
    may_scope(ctx, a.scope.as_deref())?;
    sqlx::query_file_as!(
        UserRole,
        "src/apis/rbac/user_roles/assign/query.sql",
        user_id,
        a.role_id,
        ctx.tenant_id,
        a.department_id,
        a.designation_id,
        a.scope
    )
    .fetch_optional(db)
    .await?
    .ok_or(Error::NotFound)
}

pub fn routes() -> Vec<Route> {
    vec![
        list::route(),
        assign::route(),
        update::route(),
        revoke::route(),
        permissions::route(),
    ]
}
