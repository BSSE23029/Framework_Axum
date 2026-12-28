//! Who did what: one row in `admin_audit`, written in the same transaction as the change.
use crate::{Ctx, Db, Result};

/// `api!` calls this for `audit: "action"`; transaction handlers may call it themselves.
pub async fn record(db: &mut Db, ctx: &Ctx, action: &str, target: &str) -> Result<()> {
    sqlx::query_file!("src/sql/audit.sql", ctx.user_id, ctx.tenant_id, action, target)
        .execute(db)
        .await?;
    Ok(())
}
