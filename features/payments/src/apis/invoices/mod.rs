mod get;
mod list;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Invoice {
    pub id: i64,
    pub number: String,
    pub amount_cents: i64,
    pub currency: String,
    pub issued_at: chrono::DateTime<chrono::Utc>,
}

pub fn routes() -> Vec<Route> {
    vec![list::list_invoices(), get::get_invoice()]
}
