//! GET /profile/sessions: where the caller is signed in.
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

#[derive(serde::Serialize)]
struct Session {
    id: uuid::Uuid,
    device_id: i64,
    device_uid: String,
    platform: String,
    created_at: chrono::DateTime<chrono::Utc>,
    current: bool,
}

async fn sessions(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Session).await?;
    let rows = sqlx::query_file_as!(
        Session,
        "src/apis/profile/sessions/query.sql",
        ctx.user_id,
        ctx.session_id
    )
    .fetch_all(&app.main)
    .await?;
    Ok(Reply::ok(&rows)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/profile/sessions", sessions)
}
