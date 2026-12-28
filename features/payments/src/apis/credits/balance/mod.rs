use super::Balance;
use crate::apis::NoInput;
use fw_core::api;

api! {
    name: balance, route: GET "/payments/credits", permission: "payments.credits.read",
    input: NoInput, output: Balance, sql: "src/apis/credits/balance/query.sql",
    params: [ctx.tenant_id, ctx.user_id], fetch: one,
}
