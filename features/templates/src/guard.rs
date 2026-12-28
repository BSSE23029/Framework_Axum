//! The OTP mails carry the live codes of users in every tenant, so only a platform admin edits them.
use fw_core::{Ctx, Db, Error, Result};

pub const OTP_TEMPLATES: [&str; 2] = ["login_otp", "password_reset_otp"];

/// `id` is the template being changed, `name` the name a write gives it.
pub async fn allow(ctx: &Ctx, db: &mut Db, id: Option<i64>, name: Option<&str>) -> Result<()> {
    let current = match id {
        Some(id) => {
            sqlx::query_file_scalar!("src/guard.sql", ctx.tenant_id, id)
                .fetch_optional(db)
                .await?
        }
        None => None,
    };
    let guarded = [current.as_deref(), name]
        .into_iter()
        .flatten()
        .any(|n| OTP_TEMPLATES.contains(&n));
    if guarded && !ctx.can("platform.admin") {
        return Err(Error::Forbidden);
    }
    Ok(())
}
