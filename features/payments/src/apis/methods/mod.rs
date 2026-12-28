mod add;
mod list;
mod remove;
mod verify;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Method {
    pub id: i64,
    pub gateway: String,
    pub label: String,
    pub verified: bool,
    pub is_default: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub fn routes() -> Vec<Route> {
    vec![
        list::list_methods(),
        Route::new("POST", "/payments/methods", add::add_method),
        Route::new("POST", "/payments/methods/{id}/verify", verify::verify_method),
        Route::new("DELETE", "/payments/methods/{id}", remove::remove),
    ]
}
