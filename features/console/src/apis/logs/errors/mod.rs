//! GET /admin/logs/errors: errors log, sortable by its allowlisted columns.
use crate::apis::logs::list;
use axum::extract::State;
use fw_core::list::ListSpec;
use fw_core::{App, Incoming, Reply, Result, Route};

const SPEC: ListSpec = ListSpec {
    base: include_str!("query.sql"),
    columns: &["id", "request_id", "code", "detail", "created_at"],
};

async fn handler(app: State<App>, req: Incoming) -> Result<Reply> {
    list(&SPEC, app, req).await
}

pub fn route() -> Route {
    Route::new("GET", "/admin/logs/errors", handler)
}
