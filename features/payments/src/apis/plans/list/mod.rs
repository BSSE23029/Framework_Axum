use super::Plan;
use crate::apis::NoInput;
use fw_core::api;

api! {
    name: list_plans, route: GET "/payments/plans", permission: "payments.plans.read",
    input: NoInput, output: Plan, sql: "src/apis/plans/list/query.sql",
    params: [ctx.tenant_id], fetch: all,
}
