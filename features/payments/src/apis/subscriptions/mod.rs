mod cancel;
mod change;
mod check;
mod list;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Subscription {
    pub id: i64,
    pub plan_id: i64,
    pub status: String,
    pub starts_at: chrono::DateTime<chrono::Utc>,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub auto_renew: bool,
}

#[derive(serde::Serialize)]
pub struct Entitlement {
    pub active: bool,
}

pub fn routes() -> Vec<Route> {
    vec![
        list::list_subscriptions(),
        fw_core::Route::new("POST", "/payments/subscriptions/{id}/cancel", cancel::cancel),
        fw_core::Route::new("POST", "/payments/subscriptions/{id}/change", change::change),
        check::check_package(),
    ]
}
