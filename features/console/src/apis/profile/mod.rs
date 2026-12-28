//! The caller's own account: any signed-in user, never anybody else's rows.
mod attributes;
mod get;
mod password;
mod revoke_device;
mod revoke_session;
mod sessions;
mod update;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![
        get::route(),
        update::route(),
        password::route(),
        attributes::route(),
        sessions::route(),
        revoke_session::route(),
        revoke_device::route(),
    ]
}
