use crate::gateways::stripe::{id_of, Stripe};
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result};
use reqwest::Method;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct Sync {
    id: i64,
    /// Make a new product and price even when the plan already has them.
    #[serde(default)]
    force: bool,
}

/// Creates the plan's Stripe product and price (recurring when the plan is).
pub async fn sync(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.plans.write")).await?;
    let input: Sync = req.input()?;
    let db = app.db(&ctx).await?;
    let plan = fw_core::sqlx::query_file!("src/apis/stripe/sync/plan.sql", ctx.tenant_id, input.id)
        .fetch_optional(&db)
        .await?
        .ok_or(Error::NotFound)?;
    let (product, price) = match (plan.stripe_product_id, plan.stripe_price_id) {
        (Some(product), Some(price)) if !input.force => (product, price),
        _ => {
            let stripe = Stripe::from_env()?;
            let nonce = if input.force {
                uuid::Uuid::new_v4().to_string()
            } else {
                String::new()
            };
            let base = format!("plan:{}:{}:{}:{nonce}", ctx.tenant_id, input.id, plan.price_cents);
            let id = input.id.to_string();
            let form = [("name", plan.name.as_str()), ("metadata[plan_id]", id.as_str())];
            let created = stripe
                .call(&app.http, Method::POST, "/v1/products", &form, Some(&base))
                .await?;
            let product = id_of(&created)?;
            let amount = plan.price_cents.to_string();
            let currency = plan.currency.to_lowercase();
            let mut form = vec![
                ("product", product.as_str()),
                ("unit_amount", amount.as_str()),
                ("currency", currency.as_str()),
            ];
            if let Some(interval) = &plan.recurring {
                form.push(("recurring[interval]", interval.as_str()));
            }
            let key = format!("{base}:price");
            let created = stripe
                .call(&app.http, Method::POST, "/v1/prices", &form, Some(&key))
                .await?;
            let price = id_of(&created)?;
            fw_core::sqlx::query_file!("src/apis/stripe/sync/save.sql", ctx.tenant_id, input.id, product, price)
                .execute(&db)
                .await?;
            (product, price)
        }
    };
    let data = serde_json::json!({ "plan_id": input.id, "product_id": product, "price_id": price });
    Ok(Reply::ok(&data)?.renewed(&ctx))
}
