//! Events of subscriptions Stripe bills by itself: each paid invoice becomes one transaction and
//! carries the subscription to the end of the period Stripe charged for.
use crate::flow::{self, NewTransaction, Pending};
use crate::gateways::{Billing, Outcome};
use chrono::{DateTime, Utc};
use fw_core::{App, Ctx, Error, Result};

/// Stripe charges a renewal about an hour after its period starts.
const LEEWAY: i64 = 3 * 3600;

struct Link {
    tenant_id: i64,
    user_id: i64,
    plan_id: i64,
}

pub async fn receive(app: &App, outcome: Outcome) -> Result<&'static str> {
    let Some(billing) = &outcome.billing else {
        return Ok("ignored");
    };
    let reference = match billing {
        Billing::Invoice { subscription, .. } | Billing::Ended { subscription } => subscription,
    };
    // Unknown subscriptions answer 404, so Stripe retries one that raced the API storing its id.
    let link = fw_core::sqlx::query_file_as!(Link, "src/apis/webhooks/billing/link.sql", reference)
        .fetch_optional(&app.main)
        .await?
        .ok_or(Error::NotFound)?;
    let ctx = Ctx {
        tenant_id: link.tenant_id,
        user_id: link.user_id,
        ..Ctx::default()
    };
    let mut tx = app.db(&ctx).await?.begin().await?;
    if !flow::record_event(&mut tx, "stripe", &outcome.event_id).await? {
        return Ok("duplicate");
    }
    let status = match *billing {
        Billing::Ended { .. } => {
            fw_core::sqlx::query_file!("src/apis/webhooks/billing/ended.sql", ctx.tenant_id, reference)
                .execute(&mut *tx)
                .await?;
            fw_core::sqlx::query_file!("src/apis/webhooks/billing/end_link.sql", reference)
                .execute(&app.main)
                .await?;
            "ended"
        }
        // Access simply runs out at the period end already granted.
        Billing::Invoice { paid: false, .. } => "failed",
        Billing::Invoice {
            ref invoice,
            period_end,
            first_or_cycle,
            ref price,
            ..
        } => {
            let amount = outcome
                .amount_cents
                .ok_or(Error::BadRequest("invoice has no amount".into()))?;
            let current =
                fw_core::sqlx::query_file!("src/apis/webhooks/billing/subscription.sql", ctx.tenant_id, reference)
                    .fetch_optional(&mut *tx)
                    .await?;
            let billed = fw_core::sqlx::query_file_scalar!(
                "src/apis/webhooks/billing/by_price.sql",
                ctx.tenant_id,
                price.as_deref().filter(|_| first_or_cycle)
            )
            .fetch_optional(&mut *tx)
            .await?;
            let plan_id = billed.unwrap_or_else(|| current.as_ref().map_or(link.plan_id, |s| s.plan_id));
            let plan = fw_core::sqlx::query_file!("src/apis/webhooks/billing/price.sql", ctx.tenant_id, plan_id)
                .fetch_one(&mut *tx)
                .await?;
            let currency = outcome.currency.clone().unwrap_or_default();
            if first_or_cycle && (amount != plan.price_cents || currency != plan.currency) {
                return Err(Error::BadRequest("invoice does not match the plan price".into()));
            }
            let row = NewTransaction {
                tenant_id: ctx.tenant_id,
                user_id: link.user_id,
                plan_id,
                reference: invoice,
                gateway: "stripe",
                amount_cents: amount,
                currency: &currency,
                subscription_id: current.as_ref().map(|s| s.id),
                gateway_ref: Some(reference),
                ..NewTransaction::default()
            };
            match flow::open(app, &mut tx, &row).await? {
                None => "already_processed",
                Some(_) if first_or_cycle => {
                    let until = DateTime::<Utc>::from_timestamp(period_end + LEEWAY, 0)
                        .ok_or(Error::BadRequest("bad period end".into()))?;
                    flow::settle(app, &mut tx, ctx.tenant_id, invoice, &outcome, Some(until)).await?;
                    flow::activate_user(app, link.user_id).await?;
                    "paid"
                }
                // A proration invoice is money received; the period does not move.
                Some(id) => {
                    let paid = Pending {
                        id,
                        user_id: link.user_id,
                        plan_id,
                        amount_cents: amount,
                        currency,
                        gateway: "stripe".into(),
                        gateway_ref: None,
                        status: "pending".into(),
                        method_id: None,
                        subscription_id: None,
                        replaces_subscription_id: None,
                    };
                    let subscription = current.map(|s| s.id);
                    flow::receipt(&mut tx, ctx.tenant_id, &paid, subscription, &outcome).await?;
                    "paid"
                }
            }
        }
    };
    tx.commit().await?;
    Ok(status)
}
