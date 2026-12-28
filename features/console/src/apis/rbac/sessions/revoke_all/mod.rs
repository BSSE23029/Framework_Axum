//! DELETE /admin/users/{id}/sessions: sign the user out everywhere.
use crate::apis::rbac::{guard, tx};
use axum::extract::State;
use fw_core::{App, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, serde::Serialize, validator::Validate)]
struct One {
    id: i64,
}

async fn revoke(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, One, _) = tx::begin(&app, &req, "admin").await?;
    guard::target(&app, &mut tx, &ctx, input.id, true).await?;
    sqlx::query_file!("src/sql/end_sessions.sql", input.id)
        .execute(&mut *tx)
        .await?;
    tx::finish(tx, &ctx, "user.sign_out", input.id, &input).await
}

pub fn route() -> Route {
    Route::new("DELETE", "/admin/users/{id}/sessions", revoke)
}
