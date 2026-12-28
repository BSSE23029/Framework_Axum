//! RBAC administration: users, roles, permissions and groups, departments, designations, assignments,
//! tenants, devices, sessions and activity. These tables live in the main database in every tenancy mode.
pub mod activity;
pub mod departments;
pub mod designations;
pub mod devices;
pub mod permission_groups;
pub mod permissions;
pub mod roles;
pub mod sessions;
pub mod tenants;
pub mod user_roles;
pub mod users;

pub(crate) mod guard;
pub(crate) mod tx;

use fw_core::Route;

/// A custom field on a role, department or designation (Node: SpecAttributes).
#[derive(serde::Deserialize, serde::Serialize)]
pub struct Attribute {
    pub label: String,
    pub value: serde_json::Value,
}

pub fn routes() -> Vec<Route> {
    let mut routes = Vec::new();
    routes.extend(users::routes());
    routes.extend(roles::routes());
    routes.extend(permissions::routes());
    routes.extend(permission_groups::routes());
    routes.extend(departments::routes());
    routes.extend(designations::routes());
    routes.extend(user_roles::routes());
    routes.extend(tenants::routes());
    routes.extend(devices::routes());
    routes.extend(sessions::routes());
    routes.extend(activity::routes());
    routes
}
