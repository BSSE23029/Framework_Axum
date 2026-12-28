//! Ending other people's sessions.
mod revoke;
mod revoke_all;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![revoke::route(), revoke_all::route()]
}
