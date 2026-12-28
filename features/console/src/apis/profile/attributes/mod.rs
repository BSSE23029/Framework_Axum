//! GET /profile/attributes: the custom attributes of the acting role, department and designation,
//! one per label; the more specific one wins (designation, then department, then role).
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

#[derive(serde::Serialize)]
struct Attribute {
    label: String,
    value: serde_json::Value,
}

async fn attributes(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Session).await?;
    let rows = sqlx::query_file_as!(Attribute, "src/apis/profile/attributes/query.sql", ctx.role_id)
        .fetch_all(&app.main)
        .await?;
    Ok(Reply::ok(&rows)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/profile/attributes", attributes)
}
