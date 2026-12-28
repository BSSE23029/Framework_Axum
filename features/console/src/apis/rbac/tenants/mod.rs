//! Tenants of the installation: `platform.admin` only.
mod create;
mod list;
mod update;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Tenant {
    id: i64,
    name: String,
    parent_id: Option<i64>,
}

pub fn routes() -> Vec<Route> {
    vec![list::route(), create::route(), update::route()]
}
