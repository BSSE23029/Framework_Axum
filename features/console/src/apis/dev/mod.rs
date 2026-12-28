//! Developer tools (read-only). The installation-wide ones are served to the web dashboard only.
pub mod env;
pub mod migrations;
pub mod permissions;
pub mod routes;
pub mod server_log;

use fw_core::Route;

/// The dashboard platform, and the version the installation-wide views start at.
pub(crate) const DASHBOARD: &[&str] = &["web"];
pub(crate) const VERSION: f32 = 1.0;

pub fn routes() -> Vec<Route> {
    vec![
        permissions::route(),
        env::route(),
        migrations::route(),
        server_log::route(),
    ]
}
