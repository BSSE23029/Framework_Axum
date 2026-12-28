//! Upgrade (dearer plan) takes effect once paid; downgrade takes effect at the next period.
use crate::apis::checkout::start::{pay, Start};
use crate::flow;
use crate::gateways::stripe::{id_of, Stripe};
use axum::extract::State;
use fw_core::{authorise, Access, App, Ctx, Error, Incoming, Reply, Result};
use reqwest::Method;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct Change {
    id: i64,
    #[validate(range(min = 1))]
    plan_id: i64,
    /// How an upgrade is paid, as for checkout. Ignored when Stripe bills the subscription.
    #[serde(default)]
    gateway: String,
    method_id: Option<i64>,
    #[serde(default)]
    txn_type: String,
}

pub async fn change(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.subscriptions.write")).await?;
    let input: Change = req.input()?;
    let db = app.db(&ctx).await?;
    let current = fw_core::sqlx::query_file!(
        "src/apis/subscriptions/change/current.sql",
        ctx.tenant_id,
        ctx.user_id,
        input.id
    )
    .fetch_optional(&db)
    .await?
    .ok_or(Error::NotFound)?;
    let target = fw_core::sqlx::query_file!("src/apis/subscriptions/change/target.sql", ctx.tenant_id, input.plan_id)
        .fetch_optional(&db)
        .await?
        .ok_or(Error::NotFound)?;
    if current.plan_id == input.plan_id || current.currency != target.currency {
        return Err(Error::BadRequest("choose another plan in the same currency".into()));
    }
    let upgrade = target.price_cents > current.price_cents;
    let billed = current.gateway_subscription_id.filter(|r| r.starts_with("sub_"));
    let reply = match billed {
        Some(subscription) => {
            let price = target.stripe_price_id.filter(|_| target.recurring.is_some());
            let price = price.ok_or(Error::BadRequest("plan is not sold as a subscription".into()))?;
            reprice(&app, &subscription, &price, upgrade).await?;
            let mut tx = db.begin().await?;
            if upgrade {
                let expires = fw_core::sqlx::query_file_scalar!(
                    "src/apis/subscriptions/change/switch.sql",
                    ctx.tenant_id,
                    input.id,
                    input.plan_id
                )
                .fetch_one(&mut *tx)
                .await?;
                flow::revoke_grants(&app, &mut tx, ctx.tenant_id, input.id).await?;
                flow::grant(
                    &app,
                    &mut tx,
                    ctx.tenant_id,
                    ctx.user_id,
                    input.id,
                    expires,
                    &target.grants,
                )
                .await?;
            } else {
                schedule(&ctx, &mut tx, input.id, input.plan_id).await?;
            }
            tx.commit().await?;
            done(upgrade, current.expires_at)?
        }
        None if upgrade => {
            let start = Start {
                plan_id: input.plan_id,
                gateway: input.gateway,
                method_id: input.method_id,
                txn_type: input.txn_type,
                ..Start::default()
            };
            pay(&app, &ctx, &start, Some(input.id)).await?
        }
        None if !current.auto_renew => {
            return Err(Error::BadRequest(
                "nothing renews this subscription: buy the other plan when it ends".into(),
            ))
        }
        None => {
            schedule(&ctx, &mut *db.acquire().await?, input.id, input.plan_id).await?;
            done(false, current.expires_at)?
        }
    };
    Ok(reply.renewed(&ctx))
}

fn done(upgrade: bool, period_end: chrono::DateTime<chrono::Utc>) -> Result<Reply> {
    let effective = if upgrade { chrono::Utc::now() } else { period_end };
    let change = if upgrade { "upgrade" } else { "downgrade" };
    Reply::ok(&serde_json::json!({ "change": change, "effective_at": effective }))
}

async fn schedule(ctx: &Ctx, db: &mut fw_core::Db, id: i64, plan_id: i64) -> Result<()> {
    fw_core::sqlx::query_file!("src/apis/subscriptions/change/schedule.sql", ctx.tenant_id, id, plan_id)
        .execute(db)
        .await?;
    Ok(())
}

/// Moves the Stripe subscription to another price; an upgrade is charged at once or not at all.
async fn reprice(app: &App, subscription: &str, price: &str, upgrade: bool) -> Result<()> {
    let stripe = Stripe::from_env()?;
    let path = format!("/v1/subscriptions/{subscription}");
    let found = stripe.call(&app.http, Method::GET, &path, &[], None).await?;
    let item = id_of(&found["items"]["data"][0])?;
    let mut form = vec![("items[0][id]", item.as_str()), ("items[0][price]", price)];
    if upgrade {
        form.push(("proration_behavior", "always_invoice"));
        form.push(("payment_behavior", "error_if_incomplete"));
    } else {
        form.push(("proration_behavior", "none"));
    }
    // No idempotency key: setting a price is repeatable, and a cached reply would hide A, B, A, B.
    stripe.call(&app.http, Method::POST, &path, &form, None).await?;
    Ok(())
}
