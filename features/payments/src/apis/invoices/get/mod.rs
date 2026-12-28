use super::Invoice;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct InvoiceId {
    id: i64,
}

api! {
    name: get_invoice, route: GET "/payments/invoices/{id}", permission: "payments.invoices.read",
    input: InvoiceId, output: Invoice, sql: "src/apis/invoices/get/query.sql",
    params: [ctx.tenant_id, ctx.user_id, input.id], fetch: optional,
}
