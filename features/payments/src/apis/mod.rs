//! One folder per API: `<resource>/<operation>/{mod.rs, query.sql}`. Each resource's mod.rs holds its
//! shared types and routes(). Business queries run on `app.db(&ctx)`; auth tables live in main.
pub mod apple;
pub mod authorize_net;
pub mod checkout;
pub mod credits;
pub mod invoices;
pub mod methods;
pub mod plans;
pub mod services;
pub mod stripe;
pub mod subscriptions;
pub mod transactions;
pub mod webhooks;

use fw_core::Route;

/// Input for APIs that take no fields.
#[derive(serde::Deserialize, validator::Validate)]
pub struct NoInput {}

pub fn routes() -> Vec<Route> {
    let mut routes = Vec::new();
    routes.extend(plans::routes());
    routes.extend(subscriptions::routes());
    routes.extend(credits::routes());
    routes.extend(checkout::routes());
    routes.extend(invoices::routes());
    routes.extend(methods::routes());
    routes.extend(apple::routes());
    routes.extend(webhooks::routes());
    routes.extend(transactions::routes());
    routes.extend(services::routes());
    routes.extend(stripe::routes());
    routes.extend(authorize_net::routes());
    routes
}
