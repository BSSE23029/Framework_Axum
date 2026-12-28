use super::Subscription;
use crate::apis::NoInput;
use fw_core::api;

api! {
    name: list_subscriptions, route: GET "/payments/subscriptions", permission: "payments.subscriptions.read",
    input: NoInput, output: Subscription, sql: "src/apis/subscriptions/list/query.sql",
    params: [ctx.tenant_id, ctx.user_id], fetch: all,
}
