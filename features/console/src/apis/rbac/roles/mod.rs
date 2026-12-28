//! Roles are shared by every tenant, so changing them needs `platform.admin`.
pub mod create;
pub mod delete;
pub mod get;
pub mod grant;
pub mod list;
pub mod replace;
pub mod revoke;
pub mod update;

use fw_core::{Error, Result, Route};

/// Code refers to these by name.
const BUILT_IN: [&str; 3] = ["admin", "member", "platform_admin"];

pub(crate) fn not_built_in(name: &str) -> Result<()> {
    match BUILT_IN.contains(&name) {
        true => Err(Error::BadRequest(format!("{name} is a built-in role"))),
        false => Ok(()),
    }
}

pub fn routes() -> Vec<Route> {
    vec![
        list::route(),
        get::route(),
        create::route(),
        update::route(),
        delete::route(),
        grant::route(),
        revoke::route(),
        replace::route(),
    ]
}
