//! Email one-time codes for login, password reset and sign-up, and the public sign-up form checks.
pub mod apis;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    apis::routes()
}
