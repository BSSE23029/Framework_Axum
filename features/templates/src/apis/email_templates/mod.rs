//! Email templates: drafts, publish, copy, preview and send. Preview uses the draft; send uses the published version.
mod add;
mod copy;
mod delete;
mod get;
mod list;
mod preview;
mod publish;
mod send;
mod update;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Template {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub channel_id: Option<i64>,
    pub theme_id: Option<i64>,
    pub subject: String,
    pub body_html: String,
    pub body_text: String,
    pub sender_name: String,
    pub published_subject: Option<String>,
    pub published_html: Option<String>,
    pub published_text: Option<String>,
    pub published_at: Option<chrono::DateTime<chrono::Utc>>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

pub fn routes() -> Vec<Route> {
    vec![
        Route::new("GET", "/email-templates", list::list),
        add::add_template(),
        get::get_template(),
        update::update_template(),
        delete::delete_template(),
        copy::copy_template(),
        publish::publish_template(),
        Route::new("POST", "/email-templates/{id}/preview", preview::preview),
        Route::new("POST", "/email-templates/{id}/send", send::send),
    ]
}
