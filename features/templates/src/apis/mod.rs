//! One folder per resource; each resource folder holds its shared types, routes and one folder per operation.
pub mod channels;
pub mod email_templates;
pub mod themes;
pub mod variables;

use fw_core::Route;

#[derive(serde::Deserialize, validator::Validate)]
pub struct Id {
    pub id: i64,
}

pub fn routes() -> Vec<Route> {
    let mut all = themes::routes();
    all.extend(variables::routes());
    all.extend(channels::routes());
    all.extend(email_templates::routes());
    all
}
