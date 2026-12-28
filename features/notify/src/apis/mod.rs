//! One folder per resource; each resource folder holds its shared types, routes and one folder per operation.
pub mod contact;
pub mod notifications;
pub mod preferences;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    let mut all = notifications::routes();
    all.extend(preferences::routes());
    all.extend(contact::routes());
    all
}

#[derive(serde::Deserialize, validator::Validate)]
pub struct Id {
    pub id: i64,
}
