//! DELETE /admin/roles/{id}/permissions/{permission_id}: take one permission off a role.
use crate::apis::rbac::tx;
use axum::extract::State;
use fw_core::{App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, serde::Serialize, validator::Validate)]
struct Grant {
    id: i64,
    permission_id: i64,
}

async fn revoke(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Grant, _) = tx::begin(&app, &req, "platform.admin").await?;
    let done = sqlx::query_file!("src/apis/rbac/roles/revoke/query.sql", input.id, input.permission_id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    sqlx::query_file!("src/sql/stale_role.sql", input.id)
        .execute(&mut *tx)
        .await?;
    let target = format!("{}:{}", input.id, input.permission_id);
    tx::finish(tx, &ctx, "role.revoke", target, &input).await
}

pub fn route() -> Route {
    Route::new("DELETE", "/admin/roles/{id}/permissions/{permission_id}", revoke)
}
