mod billing;
mod gateway;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![
        Route::new("POST", "/payments/webhook/{gateway}", gateway::webhook).plain(),
        Route::new("GET", "/payments/return/{gateway}", gateway::browser_return).plain(),
        Route::new("POST", "/payments/return/{gateway}", gateway::browser_return).plain(),
    ]
}
