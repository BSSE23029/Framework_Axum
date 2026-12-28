//! GET /admin/logs/requests: requests log, sortable by its allowlisted columns.
use crate::apis::logs::list;
use axum::extract::State;
use fw_core::list::ListSpec;
use fw_core::{App, Incoming, Reply, Result, Route};

const SPEC: ListSpec = ListSpec {
    base: include_str!("query.sql"),
    columns: &[
        "id",
        "method",
        "path",
        "status",
        "duration_ms",
        "client_ip",
        "user_id",
        "tenant_id",
        "payload",
        "created_at",
    ],
};

async fn handler(app: State<App>, req: Incoming) -> Result<Reply> {
    list(&SPEC, app, req).await
}

pub fn route() -> Route {
    Route::new("GET", "/admin/logs/requests", handler)
}
