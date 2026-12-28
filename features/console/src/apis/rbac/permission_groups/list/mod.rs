//! GET /admin/permission-groups: allowlisted, sortable and paginated listing (admin only).
use crate::common::admin_list;
use axum::extract::State;
use fw_core::list::ListSpec;
use fw_core::{App, Incoming, Reply, Result, Route};

const SPEC: ListSpec = ListSpec {
    base: include_str!("query.sql"),
    columns: &["group_name", "permissions"],
};

async fn list(State(app): State<App>, req: Incoming) -> Result<Reply> {
    admin_list(&app, &req, &SPEC, &app.main).await
}

pub fn route() -> Route {
    Route::new("GET", "/admin/permission-groups", list)
}
