//! GET /admin/logs/requests/{id}: one API call with the errors it raised.
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct RequestId {
    id: uuid::Uuid,
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct Call {
    id: String,
    method: String,
    path: String,
    status: Option<i32>,
    duration_ms: Option<i64>,
    client_ip: Option<String>,
    user_id: Option<i64>,
    tenant_id: Option<i64>,
    payload: Option<serde_json::Value>,
    created_at: chrono::DateTime<chrono::Utc>,
    errors: serde_json::Value,
}

async fn request(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let input: RequestId = req.input()?;
    // Runtime-checked: the build database holds the main schema only.
    let call: Call = sqlx::query_as(include_str!("query.sql"))
        .bind(input.id.to_string())
        .fetch_optional(&app.security)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(Reply::ok(&call)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/logs/requests/{id}", request)
}
