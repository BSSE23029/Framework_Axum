//! Permissions are shared by every tenant, so changing them needs `platform.admin`.
mod create;
mod delete;
mod list;
mod update;

use fw_core::{Error, Result, Route};

#[derive(serde::Serialize)]
pub struct Permission {
    id: i64,
    name: String,
    group_name: String,
}

/// The framework's own gates use these names.
fn not_reserved(name: &str) -> Result<()> {
    match name == "admin" || name.starts_with("platform.") {
        true => Err(Error::BadRequest(format!("{name} is reserved"))),
        false => Ok(()),
    }
}

pub fn routes() -> Vec<Route> {
    vec![list::route(), create::route(), update::route(), delete::route()]
}
