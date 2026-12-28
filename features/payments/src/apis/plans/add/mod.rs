use super::Plan;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct NewPlan {
    #[validate(length(min = 1, max = 200))]
    name: String,
    #[validate(range(min = 0))]
    price_cents: i64,
    #[validate(length(equal = 3))]
    currency: String,
    #[validate(range(min = 1, max = 3660))]
    duration_days: i32,
    #[validate(range(min = 0))]
    #[serde(default)]
    credits: i64,
    #[serde(default)]
    #[validate(custom(function = tenant_grants))]
    grants: Vec<String>,
    #[serde(default)]
    apple_product_id: Option<String>,
    /// `month` or `year` for a plan Stripe bills itself.
    #[serde(default)]
    recurring: Option<String>,
    /// Limits per period: `{"export": {"count_cap": 5, "credits_per_use": 1}}`.
    #[serde(default)]
    #[validate(custom(function = limits))]
    services: std::collections::BTreeMap<String, Limit>,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    count_cap: Option<u32>,
    #[serde(default)]
    credits_per_use: u32,
}

fn limits(services: &std::collections::BTreeMap<String, Limit>) -> Result<(), validator::ValidationError> {
    match services.keys().any(|k| k.is_empty() || k.len() > 100) {
        true => Err(validator::ValidationError::new("service names are 1 to 100 characters")),
        false => Ok(()),
    }
}

/// A plan is a tenant's product: it cannot sell rights over the installation.
fn tenant_grants(grants: &[String]) -> Result<(), validator::ValidationError> {
    match grants.iter().any(|g| g.starts_with("platform.")) {
        true => Err(validator::ValidationError::new("platform permissions cannot be sold")),
        false => Ok(()),
    }
}

api! {
    name: add_plan, route: POST "/payments/plans", permission: "payments.plans.write",
    input: NewPlan, output: Plan, sql: "src/apis/plans/add/query.sql",
    params: [ctx.tenant_id, input.name, input.price_cents, input.currency, input.duration_days,
        input.credits, input.grants.as_slice(), input.apple_product_id, input.recurring,
        fw_core::sqlx::types::Json(&input.services) as _], fetch: one,
}
