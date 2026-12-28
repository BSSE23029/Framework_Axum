pub mod get;
pub mod refund;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Transaction {
    pub id: i64,
    pub reference: String,
    pub gateway: String,
    pub status: String,
    pub plan_id: i64,
    pub subscription_id: Option<i64>,
    pub amount_cents: i64,
    pub currency: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub fn routes() -> Vec<Route> {
    vec![
        Route::new("GET", "/payments/transactions/{id}", get::get_transaction),
        Route::new("POST", "/payments/transactions/{id}/refund", refund::refund),
    ]
}
