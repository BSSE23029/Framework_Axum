//! Designations of the caller's tenant; `senior_id` is who each reports to.
mod create;
mod delete;
mod list;
mod update;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Designation {
    id: i64,
    name: String,
    senior_id: Option<i64>,
    attributes: serde_json::Value,
}

pub fn routes() -> Vec<Route> {
    vec![list::route(), create::route(), update::route(), delete::route()]
}
