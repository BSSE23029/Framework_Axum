pub mod start;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![Route::new("POST", "/payments/checkout", start::start)]
}
