//! Email resource: shared routes for the mail APIs.
pub mod send;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![Route::new("POST", "/email/send", send::handle)]
}
