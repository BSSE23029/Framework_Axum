//! Users of the caller's tenant: list, read, create, change, deactivate and set their roles.
mod create;
mod deactivate;
mod get;
mod list;
mod set_roles;
mod update;

use fw_core::Route;

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub phone: Option<String>,
    pub full_name: String,
    pub language: String,
    pub active: bool,
}

pub fn routes() -> Vec<Route> {
    vec![
        list::route(),
        get::route(),
        create::route(),
        update::route(),
        deactivate::route(),
        set_roles::route(),
    ]
}
