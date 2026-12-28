//! The shape of every write here: authorise, read the input, open a transaction on main; then audit and commit.
use fw_core::{authorise, Access, App, Ctx, Incoming, Reply, Result};
use serde::{de::DeserializeOwned, Serialize};
use validator::Validate;

pub type Tx = sqlx::Transaction<'static, sqlx::Postgres>;

pub async fn begin<I: DeserializeOwned + Validate>(
    app: &App,
    req: &Incoming,
    permission: &'static str,
) -> Result<(Ctx, I, Tx)> {
    let ctx = authorise(app, req, Access::Permission(permission)).await?;
    let input = req.input()?;
    Ok((ctx, input, app.main.begin().await?))
}

pub async fn finish<T: Serialize>(
    mut tx: Tx,
    ctx: &Ctx,
    action: &str,
    target: impl ToString,
    data: &T,
) -> Result<Reply> {
    fw_core::audit::record(&mut tx, ctx, action, &target.to_string()).await?;
    tx.commit().await?;
    Ok(Reply::ok(data)?.renewed(ctx))
}
