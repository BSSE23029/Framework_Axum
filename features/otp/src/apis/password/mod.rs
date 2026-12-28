//! Password resource: forgot (sends a reset code) and reset (checks it, sets the password).
mod forgot;
mod reset;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![forgot::route(), reset::route()]
}
