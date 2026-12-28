//! Departments of the caller's tenant.
mod create;
mod delete;
mod list;
mod update;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Department {
    id: i64,
    name: String,
    attributes: serde_json::Value,
}

pub fn routes() -> Vec<Route> {
    vec![list::route(), create::route(), update::route(), delete::route()]
}
