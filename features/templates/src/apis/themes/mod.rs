//! Email themes: accent colour plus header and footer wrapped around rendered templates.
mod add;
mod delete;
mod list;
mod update;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Theme {
    pub id: i64,
    pub name: String,
    pub accent_color: String,
    pub header_html: String,
    pub footer_html: String,
}

pub fn routes() -> Vec<Route> {
    vec![
        list::list_theme(),
        add::add_theme(),
        update::update_theme(),
        delete::delete_theme(),
    ]
}
