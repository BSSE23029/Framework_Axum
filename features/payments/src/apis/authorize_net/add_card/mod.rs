use crate::gateways::authorize_net::AuthorizeNet;
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct Card {
    #[validate(length(min = 1, max = 100))]
    label: String,
    /// Accept.js `opaqueData`; card numbers are not accepted.
    #[validate(length(min = 1, max = 128))]
    data_descriptor: String,
    #[validate(length(min = 1, max = 8192))]
    data_value: String,
}

pub async fn add(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.methods.write")).await?;
    let input: Card = req.input()?;
    let gateway = AuthorizeNet::from_env()?;
    let email = fw_core::sqlx::query_file_scalar!("src/flow/user_email.sql", ctx.user_id)
        .fetch_one(&app.main)
        .await?;
    // Authorize.net keeps one profile per merchantCustomerId, so each saved card gets its own.
    let customer = crate::util::new_reference(ctx.tenant_id);
    let (customer, profile) = gateway
        .create_profile(&app.http, &customer, &email, &input.data_descriptor, &input.data_value)
        .await?;
    let id = fw_core::sqlx::query_file_scalar!(
        "src/flow/save_card.sql",
        ctx.tenant_id,
        ctx.user_id,
        "authorize_net",
        input.label,
        customer,
        profile
    )
    .fetch_one(&app.db(&ctx).await?)
    .await?;
    Ok(Reply::ok(&serde_json::json!({ "method_id": id }))?.renewed(&ctx))
}
