//! Refunds (JazzCash only, as in Node). The claim is committed before the gateway is called; an
//! unanswered call leaves it pending, which blocks any further refund of that payment.
use crate::apis::credits::consume;
use crate::flow;
use crate::gateways::jazzcash::{JazzCash, Refund};
use axum::extract::State;
use axum::http::StatusCode;
use fw_core::{authorise, Access, App, Ctx, Error, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct NewRefund {
    id: i64,
    /// Everything not yet refunded when absent.
    #[validate(range(min = 1))]
    amount_cents: Option<i64>,
    #[validate(length(max = 200))]
    reason: Option<String>,
}

struct Claim {
    refund_id: i64,
    transaction_id: i64,
    user_id: i64,
    plan_id: i64,
    subscription_id: Option<i64>,
    reference: String,
    payment_type: String,
    amount: i64,
    refunded_before: i64,
    paid: i64,
}

pub async fn refund(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.refunds.write")).await?;
    let input: NewRefund = req.input()?;
    let jazzcash = JazzCash::from_env();
    let claim = claim(&app, &ctx, &input).await?;
    let answer = match &jazzcash {
        Ok(j) => {
            j.refund(&app.http, &claim.reference, &claim.payment_type, claim.amount)
                .await
        }
        Err(e) => Err(Error::Internal(e.to_string())),
    };
    let status = match answer {
        Ok(Refund::Done) => finish(&app, &ctx, &claim, true).await?,
        Ok(Refund::Refused) => {
            finish(&app, &ctx, &claim, false).await?;
            return Err(Error::BadRequest("JazzCash refused the refund".into()));
        }
        // Refused before anything was sent.
        Err(e) => {
            finish(&app, &ctx, &claim, false).await?;
            return Err(e);
        }
        Ok(Refund::Unknown) => {
            return Err(Error::Custom(
                StatusCode::BAD_GATEWAY,
                "refund_unknown",
                "refund result unknown: check the JazzCash portal before doing anything else".into(),
            ))
        }
    };
    let data = serde_json::json!({ "status": status, "refunded_cents": claim.amount });
    Ok(Reply::ok(&data)?.renewed(&ctx))
}

async fn claim(app: &App, ctx: &Ctx, input: &NewRefund) -> Result<Claim> {
    let mut tx = app.db(ctx).await?.begin().await?;
    let t = fw_core::sqlx::query_file!("src/apis/transactions/refund/lock.sql", ctx.tenant_id, input.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    if t.status != "paid" && t.status != "partially_refunded" {
        return Err(Error::BadRequest(format!("a {} payment cannot be refunded", t.status)));
    }
    if t.gateway != "jazzcash" {
        return Err(Error::BadRequest("refunds are not supported for this gateway".into()));
    }
    let left = t.amount_cents - t.refunded;
    let amount = input.amount_cents.unwrap_or(left);
    if amount <= 0 || amount > left {
        return Err(Error::BadRequest(format!("refund must be between 1 and {left} cents")));
    }
    let refund_id = fw_core::sqlx::query_file_scalar!(
        "src/apis/transactions/refund/claim.sql",
        ctx.tenant_id,
        input.id,
        amount,
        input.reason,
        ctx.user_id
    )
    .fetch_one(&mut *tx)
    .await?;
    fw_core::sqlx::query_file!(
        "src/apis/transactions/refund/status.sql",
        ctx.tenant_id,
        input.id,
        "refund_pending"
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Claim {
        refund_id,
        transaction_id: input.id,
        user_id: t.user_id,
        plan_id: t.plan_id,
        subscription_id: t.subscription_id,
        reference: t.reference,
        payment_type: t.payment_type,
        amount,
        refunded_before: t.refunded,
        paid: t.amount_cents,
    })
}

/// Books the gateway's answer. A full refund takes back the plan's unused credits, and ends the
/// subscription unless another payment also covers it.
async fn finish(app: &App, ctx: &Ctx, c: &Claim, done: bool) -> Result<&'static str> {
    let full = done && c.refunded_before + c.amount == c.paid;
    let status = match (done, full, c.refunded_before) {
        (true, true, _) => "refunded",
        (false, _, 0) => "paid",
        _ => "partially_refunded",
    };
    let mut tx = app.db(ctx).await?.begin().await?;
    let outcome = if done { "succeeded" } else { "failed" };
    fw_core::sqlx::query_file!(
        "src/apis/transactions/refund/finish.sql",
        ctx.tenant_id,
        c.refund_id,
        outcome
    )
    .execute(&mut *tx)
    .await?;
    fw_core::sqlx::query_file!(
        "src/apis/transactions/refund/status.sql",
        ctx.tenant_id,
        c.transaction_id,
        status
    )
    .execute(&mut *tx)
    .await?;
    if full {
        let owner = Ctx {
            tenant_id: ctx.tenant_id,
            user_id: c.user_id,
            ..Ctx::default()
        };
        consume::lock(&owner, &mut tx).await?;
        fw_core::sqlx::query_file!(
            "src/apis/transactions/refund/revoke_credits.sql",
            ctx.tenant_id,
            c.user_id,
            c.subscription_id,
            c.plan_id
        )
        .execute(&mut *tx)
        .await?;
        if let Some(sub) = c.subscription_id {
            let other = fw_core::sqlx::query_file_scalar!(
                "src/apis/transactions/refund/paid_elsewhere.sql",
                ctx.tenant_id,
                sub,
                c.transaction_id
            )
            .fetch_one(&mut *tx)
            .await?;
            if other {
                shorten(app, &mut tx, &owner, sub, c.plan_id).await?;
            } else {
                flow::end_subscription(app, &mut tx, ctx.tenant_id, sub).await?;
            }
        }
    }
    tx.commit().await?;
    Ok(status)
}

/// Takes back the time the refunded payment added to a subscription other payments keep alive.
async fn shorten(app: &App, tx: &mut flow::Tx<'_>, owner: &Ctx, sub: i64, plan_id: i64) -> Result<()> {
    let left = fw_core::sqlx::query_file!(
        "src/apis/transactions/refund/shorten.sql",
        owner.tenant_id,
        sub,
        plan_id
    )
    .fetch_one(&mut **tx)
    .await?;
    flow::revoke_grants(app, tx, owner.tenant_id, sub).await?;
    flow::grant(
        app,
        tx,
        owner.tenant_id,
        owner.user_id,
        sub,
        left.expires_at,
        &left.grants,
    )
    .await
}
