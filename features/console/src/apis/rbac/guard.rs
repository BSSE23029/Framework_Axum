//! Who may act on whom (Node: seniorityScope). Holders of `platform.admin` pass, except on themselves.
use fw_core::{scope, App, Ctx, Db, Error, Result};

/// Whether the acting role sees less than its whole tenant.
pub fn narrow(ctx: &Ctx) -> bool {
    !ctx.can("platform.admin") && !matches!(ctx.scope.as_str(), "tenant" | "tree")
}

/// A narrow role (own, team, department, seniority) reaches only the users its scope covers.
pub async fn visible(app: &App, ctx: &Ctx, user_id: i64) -> Result<()> {
    match narrow(ctx) && !scope::users(app, ctx).await?.contains(&user_id) {
        true => Err(Error::Forbidden),
        false => Ok(()),
    }
}

/// 404 outside the tenant, 403 on yourself, someone more senior or outside your row scope. `exclusive` is for changes that reach
/// the whole account: it also refuses a user whom other tenants share.
pub async fn target(app: &App, db: &mut Db, ctx: &Ctx, user_id: i64, exclusive: bool) -> Result<()> {
    if user_id == ctx.user_id {
        return Err(Error::Forbidden);
    }
    let t = sqlx::query_file!("src/sql/target.sql", user_id, ctx.tenant_id)
        .fetch_one(db)
        .await?;
    if ctx.can("platform.admin") {
        return match t.exists {
            true => Ok(()),
            false => Err(Error::NotFound),
        };
    }
    if !t.member {
        return Err(Error::NotFound);
    }
    if t.seniority < ctx.seniority || t.platform || (exclusive && t.elsewhere) {
        return Err(Error::Forbidden);
    }
    visible(app, ctx, user_id).await
}

/// A role can be handed out only if it is not senior to the caller's and they hold everything in it.
pub async fn role(db: &mut Db, ctx: &Ctx, role_id: i64) -> Result<()> {
    let r = sqlx::query_file!("src/sql/role_rank.sql", role_id, &ctx.permissions)
        .fetch_optional(db)
        .await?
        .ok_or(Error::NotFound)?;
    if !ctx.can("platform.admin") && (r.seniority < ctx.seniority || r.unheld) {
        return Err(Error::Forbidden);
    }
    Ok(())
}
