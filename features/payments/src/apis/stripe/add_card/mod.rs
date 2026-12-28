use crate::gateways::stripe::Stripe;
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result};
use reqwest::Method;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct Card {
    payment_method_id: String,
}

/// Saves a card the browser confirmed. It must belong, or be attachable, to the caller's customer.
pub async fn add(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.methods.write")).await?;
    let input: Card = req.input()?;
    super::valid_id(&input.payment_method_id, "pm_")?;
    let stripe = Stripe::from_env()?;
    let mut db = app.db(&ctx).await?.acquire().await?;
    let customer = super::customer(&app, &ctx, &mut db, &stripe).await?;
    let path = format!("/v1/payment_methods/{}", input.payment_method_id);
    let mut card = stripe.call(&app.http, Method::GET, &path, &[], None).await?;
    match card["customer"].as_str() {
        Some(owner) if owner != customer => return Err(Error::NotFound),
        Some(_) => {}
        None => {
            let form = [("customer", customer.as_str())];
            let attach = format!("{path}/attach");
            card = stripe.call(&app.http, Method::POST, &attach, &form, None).await?;
        }
    }
    let brand = card["card"]["brand"].as_str().unwrap_or("card");
    let label = format!("{brand} {}", card["card"]["last4"].as_str().unwrap_or_default());
    let found = fw_core::sqlx::query_file_scalar!(
        "src/flow/find_card.sql",
        ctx.tenant_id,
        ctx.user_id,
        "stripe",
        input.payment_method_id
    )
    .fetch_optional(&mut *db)
    .await?;
    let id = match found {
        Some(id) => id,
        None => {
            fw_core::sqlx::query_file_scalar!(
                "src/flow/save_card.sql",
                ctx.tenant_id,
                ctx.user_id,
                "stripe",
                label,
                customer,
                input.payment_method_id
            )
            .fetch_one(&mut *db)
            .await?
        }
    };
    Ok(Reply::ok(&serde_json::json!({ "method_id": id, "label": label }))?.renewed(&ctx))
}
