//! Project status.
pub mod status;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![status::route()]
}
