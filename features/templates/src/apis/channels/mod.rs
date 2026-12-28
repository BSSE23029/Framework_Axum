//! Send channels (email, sms, ...): each can be switched on or off and given its own theme.
mod list;
mod update;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Channel {
    pub id: i64,
    pub name: String,
    pub active: bool,
    pub theme_id: Option<i64>,
}

pub fn routes() -> Vec<Route> {
    vec![list::list_channel(), update::update_channel()]
}
