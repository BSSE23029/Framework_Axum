use crate::apple;
use crate::flow::{self, PlanPrice};
use axum::extract::State;
use chrono::{DateTime, TimeZone, Utc};
use fw_core::{authorise, Access, App, Ctx, Error, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct Verify {
    #[validate(length(min = 1, max = 64))]
    transaction_id: String,
}

/// Client sends the StoreKit transaction id; we fetch and verify it from Apple, never trust the client's claims.
pub async fn verify_purchase(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.checkout")).await?;
    let input: Verify = req.input()?;
    let info = apple::transaction(&app, &input.transaction_id).await?;
    apple::same_app(&info["bundleId"])?;
    if info["transactionId"].as_str() != Some(input.transaction_id.as_str()) {
        return Err(Error::BadRequest("transaction does not belong to this app".into()));
    }
    let original = info["originalTransactionId"].as_str().unwrap_or_default().to_owned();
    let product = info["productId"].as_str().unwrap_or_default().to_owned();
    let expires = info["expiresDate"]
        .as_i64()
        .and_then(|ms| Utc.timestamp_millis_opt(ms).single());
    record(&app, &ctx, &input.transaction_id, &original, &product, expires).await
}

async fn record(
    app: &App,
    ctx: &Ctx,
    transaction_id: &str,
    original: &str,
    product: &str,
    expires: Option<DateTime<Utc>>,
) -> Result<Reply> {
    let db = app.db(ctx).await?;
    let plan = fw_core::sqlx::query_file_as!(PlanPrice, "src/apis/apple/verify/plan.sql", ctx.tenant_id, product)
        .fetch_optional(&db)
        .await?
        .ok_or(Error::NotFound)?;
    // Apple's transaction id is the idempotency key: re-verifying the same purchase changes nothing.
    let reference = format!("{}a{}", ctx.tenant_id, transaction_id);
    fw_core::sqlx::query_file!(
        "src/flow/payment_ref.sql",
        reference,
        ctx.tenant_id,
        ctx.user_id,
        "apple",
        original
    )
    .execute(&app.main)
    .await?;
    let mut tx = db.begin().await?;
    let inserted = fw_core::sqlx::query_file_scalar!(
        "src/apis/apple/verify/transaction.sql",
        ctx.tenant_id,
        ctx.user_id,
        plan.id,
        reference,
        original,
        plan.price_cents,
        plan.currency
    )
    .fetch_optional(&mut *tx)
    .await?;
    if inserted.is_none() {
        tx.commit().await?;
        return Reply::ok(&serde_json::json!({ "status": "already_recorded" }));
    }
    let settled = flow::settle(app, &mut tx, ctx.tenant_id, &reference, &Default::default(), expires).await?;
    if let Some(user) = settled {
        flow::activate_user(app, user).await?;
    }
    tx.commit().await?;
    Ok(Reply::ok(&serde_json::json!({ "status": "active" }))?.renewed(ctx))
}
