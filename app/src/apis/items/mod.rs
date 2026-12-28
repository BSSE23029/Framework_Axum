//! The reference API set: one folder per API, its handler and its query together.
mod add;
mod delete;
mod get;
mod list;
mod update;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Item {
    id: i64,
    name: String,
    description: String,
    price_cents: i64,
    active: bool,
}

pub fn routes() -> Vec<Route> {
    vec![
        Route::new("GET", "/items", list::list),
        add::add_item(),
        get::get_item(),
        update::update_item(),
        delete::delete_item(),
    ]
}
