use super::Invoice;
use crate::apis::NoInput;
use fw_core::api;

api! {
    name: list_invoices, route: GET "/payments/invoices", permission: "payments.invoices.read",
    input: NoInput, output: Invoice, sql: "src/apis/invoices/list/query.sql",
    params: [ctx.tenant_id, ctx.user_id], fetch: all,
}
