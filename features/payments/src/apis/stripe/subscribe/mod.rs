use crate::gateways::stripe::{id_of, Stripe};
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result};
use reqwest::Method;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct Subscribe {
    plan_id: i64,
    method_id: i64,
}

/// Starts a subscription Stripe bills itself. Nothing is granted here: `invoice.paid` does that.
/// A claim row per user and plan is its idempotency key, so a retry cannot create a second one.
pub async fn subscribe(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.checkout")).await?;
    let input: Subscribe = req.input()?;
    let stripe = Stripe::from_env()?;
    let db = app.db(&ctx).await?;
    let price = fw_core::sqlx::query_file_scalar!("src/apis/stripe/subscribe/plan.sql", ctx.tenant_id, input.plan_id)
        .fetch_optional(&db)
        .await?
        .ok_or(Error::NotFound)?;
    let card = fw_core::sqlx::query_file!(
        "src/apis/stripe/subscribe/card.sql",
        ctx.tenant_id,
        ctx.user_id,
        input.method_id
    )
    .fetch_optional(&db)
    .await?
    .ok_or(Error::NotFound)?;
    let claim = fw_core::sqlx::query_file!(
        "src/apis/stripe/subscribe/claim.sql",
        ctx.tenant_id,
        ctx.user_id,
        input.plan_id
    )
    .fetch_one(&app.main)
    .await?;
    if claim.gateway_ref.is_some() {
        return Err(Error::Conflict);
    }
    let form = [
        ("customer", card.customer.as_str()),
        ("items[0][price]", price.as_str()),
        ("default_payment_method", card.card.as_str()),
    ];
    let key = format!("subscribe:{}:{}", ctx.tenant_id, claim.id);
    let created = stripe
        .call(&app.http, Method::POST, "/v1/subscriptions", &form, Some(&key))
        .await;
    // A refusal frees the claim; after a lost answer it stays, and a retry reuses the key.
    if matches!(created, Err(Error::BadRequest(_))) {
        fw_core::sqlx::query_file!("src/apis/stripe/subscribe/release.sql", claim.id)
            .execute(&app.main)
            .await?;
    }
    let created = created?;
    let id = id_of(&created)?;
    fw_core::sqlx::query_file!("src/apis/stripe/subscribe/link.sql", claim.id, id)
        .execute(&app.main)
        .await?;
    let data = serde_json::json!({ "subscription": id, "status": created["status"] });
    Ok(Reply::ok(&data)?.renewed(&ctx))
}
