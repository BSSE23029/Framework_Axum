use super::Method;
use crate::apis::NoInput;
use fw_core::api;

api! {
    name: list_methods, route: GET "/payments/methods", permission: "payments.methods.read",
    input: NoInput, output: Method, sql: "src/apis/methods/list/query.sql",
    params: [ctx.tenant_id, ctx.user_id], fetch: all,
}
