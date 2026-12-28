//! Sign-up that proves the address first: ask for a code, then create the account with it.
mod request;
mod verify;

use fw_core::{auth::digest, App, Route};

/// Keyed with the app secret, so a leaked row alone does not reveal the code.
fn code_hash(app: &App, email: &str, device: &str, code: &str) -> String {
    digest(&format!("{}|signup|{email}|{device}|{code}", app.cfg.jwt_secret))
}

pub fn routes() -> Vec<Route> {
    vec![request::route(), verify::route()]
}
