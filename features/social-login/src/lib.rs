//! Google, Firebase and Apple sign-in: verify the provider ID token, then find, link or create the user.
pub mod apis;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    apis::routes()
}
