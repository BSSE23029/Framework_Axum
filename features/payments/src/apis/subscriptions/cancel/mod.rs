use super::Subscription;
use crate::gateways::stripe::Stripe;
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result};
use reqwest::Method;
use validator::Validate;

/// Path id, merged into the input by the framework.
#[derive(serde::Deserialize, Validate)]
pub struct SubscriptionId {
    id: i64,
}

/// Stops auto-renewal (at Stripe too when it bills); access stays until `expires_at`.
pub async fn cancel(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.subscriptions.write")).await?;
    let input: SubscriptionId = req.input()?;
    let db = app.db(&ctx).await?;
    let billed = fw_core::sqlx::query_file_scalar!(
        "src/apis/subscriptions/cancel/find.sql",
        ctx.tenant_id,
        ctx.user_id,
        input.id
    )
    .fetch_optional(&db)
    .await?
    .ok_or(Error::NotFound)?;
    if let Some(subscription) = billed.filter(|r| r.starts_with("sub_")) {
        let path = format!("/v1/subscriptions/{subscription}");
        let form = [("cancel_at_period_end", "true")];
        Stripe::from_env()?
            .call(&app.http, Method::POST, &path, &form, None)
            .await?;
    }
    let cancelled = fw_core::sqlx::query_file_as!(
        Subscription,
        "src/apis/subscriptions/cancel/query.sql",
        ctx.tenant_id,
        ctx.user_id,
        input.id
    )
    .fetch_one(&db)
    .await?;
    Ok(Reply::ok(&cancelled)?.renewed(&ctx))
}
