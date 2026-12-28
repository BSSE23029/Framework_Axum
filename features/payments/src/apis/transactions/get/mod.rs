use super::Transaction;
use crate::flow;
use crate::gateways::{jazzcash::JazzCash, Status};
use axum::extract::State;
use chrono::{Duration, Utc};
use fw_core::{authorise, Access, App, Ctx, Error, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct TransactionId {
    id: i64,
}

/// The caller's own payment. A pending JazzCash one is asked about, at most once a minute.
pub async fn get_transaction(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.invoices.read")).await?;
    let input: TransactionId = req.input()?;
    let mut row = find(&app, &ctx, input.id).await?;
    if row.status == "pending" && row.gateway == "jazzcash" {
        match inquire(&app, &ctx, input.id).await {
            Ok(true) => row = find(&app, &ctx, input.id).await?,
            Ok(false) => {}
            Err(e) => tracing::warn!(%e, "jazzcash inquiry failed"),
        }
    }
    Ok(Reply::ok(&row)?.renewed(&ctx))
}

async fn find(app: &App, ctx: &Ctx, id: i64) -> Result<Transaction> {
    fw_core::sqlx::query_file_as!(
        Transaction,
        "src/apis/transactions/get/query.sql",
        ctx.tenant_id,
        ctx.user_id,
        id
    )
    .fetch_optional(&app.db(ctx).await?)
    .await?
    .ok_or(Error::NotFound)
}

/// True when the answer settled or failed the row.
async fn inquire(app: &App, ctx: &Ctx, id: i64) -> Result<bool> {
    let jazzcash = JazzCash::from_env()?;
    let db = app.db(ctx).await?;
    let Some(claim) = fw_core::sqlx::query_file!("src/apis/transactions/get/claim.sql", ctx.tenant_id, id)
        .fetch_optional(&db)
        .await?
    else {
        return Ok(false);
    };
    let outcome = jazzcash.inquire(&app.http, &claim.reference).await?;
    let mut tx = db.begin().await?;
    match outcome.status {
        Status::Paid => {
            if let Some(user) = flow::settle(app, &mut tx, ctx.tenant_id, &claim.reference, &outcome, None).await? {
                flow::activate_user(app, user).await?;
            }
        }
        // Past the longest expiry (a 72h voucher) it can no longer be paid.
        Status::Pending if Utc::now() - claim.created_at < Duration::hours(73) => return Ok(false),
        _ => flow::fail(&mut tx, ctx.tenant_id, &claim.reference).await?,
    }
    tx.commit().await?;
    Ok(true)
}
