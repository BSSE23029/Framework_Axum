//! The user's in-app inbox, and the send endpoint that fans out through the manager.
mod list;
mod read;
mod read_all;
mod send;
mod unread;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Notification {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub data: serde_json::Value,
    pub read_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(serde::Serialize)]
pub struct Count {
    pub count: i64,
}

pub fn routes() -> Vec<Route> {
    vec![
        list::list_notifications(),
        unread::unread_count(),
        read::read_notification(),
        read_all::read_all(),
        Route::new("POST", "/notifications/send", send::send),
    ]
}
