//! Template variables: named placeholders `{{name}}` with a test value used by preview and as fallback.
mod add;
mod delete;
mod list;
mod update;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Variable {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub test_value: String,
}

pub fn routes() -> Vec<Route> {
    vec![
        list::list_variable(),
        add::add_variable(),
        update::update_variable(),
        delete::delete_variable(),
    ]
}
