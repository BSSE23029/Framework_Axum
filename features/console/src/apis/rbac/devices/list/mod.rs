//! GET /admin/devices: allowlisted, sortable and paginated listing (admin only).
use crate::common::admin_list;
use axum::extract::State;
use fw_core::list::ListSpec;
use fw_core::{App, Incoming, Reply, Result, Route};

const SPEC: ListSpec = ListSpec {
    base: include_str!("query.sql"),
    columns: &["id", "user_id", "device_uid", "platform", "created_at"],
};

async fn list(State(app): State<App>, req: Incoming) -> Result<Reply> {
    admin_list(&app, &req, &SPEC, &app.main).await
}

pub fn route() -> Route {
    Route::new("GET", "/admin/devices", list)
}
