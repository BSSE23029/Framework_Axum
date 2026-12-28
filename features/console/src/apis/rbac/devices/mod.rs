//! Devices: admin list (no push tokens) and revoke.
pub mod list;
pub mod revoke;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![list::route(), revoke::route()]
}
