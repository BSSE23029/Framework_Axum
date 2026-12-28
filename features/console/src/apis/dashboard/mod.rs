//! Dashboards.
pub mod overview;
pub mod user;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![overview::route(), user::route()]
}
