mod add_card;
mod config;
mod products;
mod setup_intent;
mod subscribe;
mod sync;

use crate::gateways::stripe::{id_of, Stripe};
use fw_core::{App, Ctx, Db, Error, Result};
use reqwest::Method;

struct Customer {
    customer_ref: String,
}

/// The one Stripe customer of this user in this tenant; a client can never name another.
async fn customer(app: &App, ctx: &Ctx, db: &mut Db, stripe: &Stripe) -> Result<String> {
    let found = fw_core::sqlx::query_file_as!(Customer, "src/apis/stripe/customer.sql", ctx.tenant_id, ctx.user_id)
        .fetch_optional(&mut *db)
        .await?;
    if let Some(c) = found {
        return Ok(c.customer_ref);
    }
    let email = fw_core::sqlx::query_file_scalar!("src/flow/user_email.sql", ctx.user_id)
        .fetch_one(&app.main)
        .await?;
    let (tenant, user) = (ctx.tenant_id.to_string(), ctx.user_id.to_string());
    let form = [
        ("email", email.as_str()),
        ("metadata[tenant_id]", tenant.as_str()),
        ("metadata[user_id]", user.as_str()),
    ];
    let key = format!("customer:{tenant}:{user}");
    let created = stripe
        .call(&app.http, Method::POST, "/v1/customers", &form, Some(&key))
        .await?;
    let id = id_of(&created)?;
    fw_core::sqlx::query_file!("src/apis/stripe/add_customer.sql", ctx.tenant_id, ctx.user_id, id)
        .execute(db)
        .await?;
    Ok(id)
}

/// Ids go into request paths, so only Stripe's alphabet is let through.
fn valid_id(id: &str, prefix: &str) -> Result<()> {
    let ok = id.starts_with(prefix) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    match ok && id.len() <= 200 {
        true => Ok(()),
        false => Err(Error::BadRequest(format!("not a {prefix} id"))),
    }
}

pub fn routes() -> Vec<fw_core::Route> {
    use fw_core::Route;
    vec![
        Route::new("GET", "/payments/stripe/config", config::get),
        Route::new("POST", "/payments/stripe/setup-intents", setup_intent::create),
        Route::new("POST", "/payments/stripe/cards", add_card::add),
        Route::new("POST", "/payments/stripe/subscriptions", subscribe::subscribe),
        products::list_products(),
        Route::new("POST", "/payments/stripe/plans/{id}/sync", sync::sync),
    ]
}
