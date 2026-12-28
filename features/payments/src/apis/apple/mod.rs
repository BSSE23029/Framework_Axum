mod verify;
mod webhook;

pub use webhook::apply;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![
        Route::new("POST", "/payments/apple/verify", verify::verify_purchase),
        Route::new("POST", "/payments/apple/webhook", webhook::notification).plain(),
    ]
}
