use crate::apis::NoInput;
use fw_core::api;

#[derive(serde::Serialize)]
pub struct Product {
    plan_id: i64,
    name: String,
    price_cents: i64,
    currency: String,
    recurring: Option<String>,
    stripe_product_id: Option<String>,
    stripe_price_id: Option<String>,
}

api! {
    name: list_products, route: GET "/payments/stripe/products", permission: "payments.plans.read",
    input: NoInput, output: Product, sql: "src/apis/stripe/products/query.sql",
    params: [ctx.tenant_id], fetch: all,
}
