//! GET /health: the only public console route. It does a real round trip to both databases.
use axum::extract::State;
use fw_core::{App, Reply, Result, Route};
use serde_json::json;

async fn health(State(app): State<App>) -> Result<Reply> {
    sqlx::query("select 1").execute(&app.main).await?;
    sqlx::query("select 1").execute(&app.security).await?;
    Reply::ok(&json!({ "status": "ok", "databases": { "main": "ok", "security": "ok" } }))
}

pub fn route() -> Route {
    Route::new("GET", "/health", health).plain()
}
