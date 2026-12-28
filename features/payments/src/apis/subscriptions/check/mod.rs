use super::Entitlement;
use fw_core::api;
use validator::Validate;

/// The package is the permission a plan grants, e.g. `reports.premium`.
#[derive(serde::Deserialize, Validate)]
pub struct PackageName {
    #[serde(rename = "package")]
    #[validate(length(min = 1, max = 200))]
    name: String,
}

api! {
    name: check_package, route: GET "/payments/subscriptions/check/{package}", permission: "payments.subscriptions.read",
    input: PackageName, output: Entitlement, sql: "src/apis/subscriptions/check/query.sql",
    params: [ctx.tenant_id, ctx.user_id, input.name], fetch: one,
}
