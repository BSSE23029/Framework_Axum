use crate::gateways::stripe::Stripe;
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result};
use reqwest::Method;

/// Lets the browser save a card for later charges without this server seeing it.
pub async fn create(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.methods.write")).await?;
    let stripe = Stripe::from_env()?;
    let mut db = app.db(&ctx).await?.acquire().await?;
    let customer = super::customer(&app, &ctx, &mut db, &stripe).await?;
    let form = [("customer", customer.as_str()), ("usage", "off_session")];
    let intent = stripe
        .call(&app.http, Method::POST, "/v1/setup_intents", &form, None)
        .await?;
    let data = serde_json::json!({ "client_secret": intent["client_secret"], "customer_id": customer });
    Ok(Reply::ok(&data)?.renewed(&ctx))
}
