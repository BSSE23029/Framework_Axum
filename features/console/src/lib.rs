//! Admin console: health, project status, security logs, RBAC administration, dropdowns, message catalog,
//! enum listing, dashboards, developer tools and a read-only database explorer. Everything except `/health` and the
//! caller's own `/profile` needs `admin` or `platform.admin`.
pub mod apis;
pub mod common;
mod guard;

pub fn routes() -> Vec<fw_core::Route> {
    apis::routes()
}
