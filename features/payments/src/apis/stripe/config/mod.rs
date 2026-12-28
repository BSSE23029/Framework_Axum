use crate::util::need;
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result};

/// The publishable key the browser needs; never the secret one.
pub async fn get(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.checkout")).await?;
    let key = need("STRIPE_PUBLISHABLE_KEY", "Stripe is not configured")?;
    Ok(Reply::ok(&serde_json::json!({ "publishable_key": key }))?.renewed(&ctx))
}
