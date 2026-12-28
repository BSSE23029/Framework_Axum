//! DELETE /admin/sessions/{id}
use crate::apis::rbac::{guard, tx};
use axum::extract::State;
use fw_core::{App, Error, Incoming, Reply, Result, Route};
use uuid::Uuid;

#[derive(serde::Deserialize, serde::Serialize, validator::Validate)]
struct One {
    id: Uuid,
}

async fn revoke(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, One, _) = tx::begin(&app, &req, "admin").await?;
    let owner = sqlx::query_file_scalar!("src/apis/rbac/sessions/revoke/owner.sql", input.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    guard::target(&app, &mut tx, &ctx, owner, true).await?;
    sqlx::query_file!("src/apis/rbac/sessions/revoke/query.sql", input.id)
        .execute(&mut *tx)
        .await?;
    tx::finish(tx, &ctx, "session.revoke", input.id, &input).await
}

pub fn route() -> Route {
    Route::new("DELETE", "/admin/sessions/{id}", revoke)
}
