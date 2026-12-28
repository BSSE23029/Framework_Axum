//! Per-channel on/off switches for the signed-in user.
mod list;
mod update;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Preference {
    pub channel: String,
    pub enabled: bool,
}

pub fn routes() -> Vec<Route> {
    vec![list::list_preferences(), update::update_preference()]
}
