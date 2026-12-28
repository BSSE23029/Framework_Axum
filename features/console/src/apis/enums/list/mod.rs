//! GET /admin/enums: every database enum type with its labels in declaration order (admin only).
//! Translated labels are not ported: no translation provider is configured in this framework.
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct EnumType {
    name: String,
    labels: Vec<String>,
}

async fn list(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let rows = sqlx::query_file_as!(EnumType, "src/apis/enums/list/query.sql")
        .fetch_all(&app.main)
        .await?;
    Ok(Reply::ok(&rows)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/enums", list)
}
