use super::Method;
use crate::gateways::stripe::Stripe;
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct MethodId {
    id: i64,
}

/// Deactivates the method; a saved Stripe card is detached first.
pub async fn remove(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.methods.write")).await?;
    let input: MethodId = req.input()?;
    let db = app.db(&ctx).await?;
    let found = fw_core::sqlx::query_file!("src/apis/methods/remove/find.sql", ctx.tenant_id, ctx.user_id, input.id)
        .fetch_optional(&db)
        .await?
        .ok_or(Error::NotFound)?;
    if let Some(card) = found.method_ref.filter(|_| found.gateway == "stripe") {
        let path = format!("/v1/payment_methods/{card}/detach");
        Stripe::from_env()?
            .call(&app.http, reqwest::Method::POST, &path, &[], None)
            .await?;
    }
    let removed = fw_core::sqlx::query_file_as!(
        Method,
        "src/apis/methods/remove/query.sql",
        ctx.tenant_id,
        ctx.user_id,
        input.id
    )
    .fetch_one(&db)
    .await?;
    Ok(Reply::ok(&removed)?.renewed(&ctx))
}
