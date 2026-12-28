//! Dropdowns: value and label pairs.
pub mod departments;
pub mod designations;
pub mod permission_groups;
pub mod permissions;
pub mod roles;
pub mod users;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![
        roles::route(),
        permissions::route(),
        permission_groups::route(),
        users::route(),
        departments::route(),
        designations::route(),
    ]
}
