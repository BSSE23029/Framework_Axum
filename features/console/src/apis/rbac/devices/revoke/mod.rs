//! DELETE /admin/devices/{id}: end its sessions and forget that it was trusted.
use crate::apis::rbac::{guard, tx};
use axum::extract::State;
use fw_core::{App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, serde::Serialize, validator::Validate)]
struct One {
    id: i64,
}

async fn revoke(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, One, _) = tx::begin(&app, &req, "admin").await?;
    let owner = sqlx::query_file_scalar!("src/apis/rbac/devices/revoke/query.sql", input.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    guard::target(&app, &mut tx, &ctx, owner, true).await?;
    sqlx::query_file!("src/sql/revoke_device.sql", input.id, owner)
        .fetch_one(&mut *tx)
        .await?;
    tx::finish(tx, &ctx, "device.revoke", input.id, &input).await
}

pub fn route() -> Route {
    Route::new("DELETE", "/admin/devices/{id}", revoke)
}
