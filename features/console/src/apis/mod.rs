//! Admin console APIs: one folder per API under each resource.
pub mod dashboard;
pub mod db;
pub mod dev;
pub mod dropdowns;
pub mod enums;
pub mod health;
pub mod logs;
pub mod messages;
pub mod profile;
pub mod project;
pub mod rbac;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    let mut routes = vec![health::route()];
    routes.extend(project::routes());
    routes.extend(logs::routes());
    routes.extend(rbac::routes());
    routes.extend(profile::routes());
    routes.extend(dropdowns::routes());
    routes.extend(messages::routes());
    routes.extend(enums::routes());
    routes.extend(dashboard::routes());
    routes.extend(dev::routes());
    routes.extend(db::routes());
    routes
}
