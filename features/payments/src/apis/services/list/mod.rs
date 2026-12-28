use super::Service;
use crate::apis::NoInput;
use fw_core::api;

api! {
    name: list_services, route: GET "/payments/services", permission: "payments.subscriptions.read",
    input: NoInput, output: Service, sql: "src/apis/services/list/query.sql",
    params: [ctx.tenant_id, ctx.user_id], fetch: all,
}
