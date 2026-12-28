//! Notifications: in-app store, per-user preferences, and fan-out to email, push (FCM v1), SMS and WhatsApp.
pub mod apis;
pub mod manager;

pub fn routes() -> Vec<fw_core::Route> {
    apis::routes()
}
