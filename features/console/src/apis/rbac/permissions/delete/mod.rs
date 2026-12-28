//! DELETE /admin/permissions/{id}: also leaves every role and assignment.
use super::not_reserved;
use crate::apis::rbac::tx;
use axum::extract::State;
use fw_core::{App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct One {
    id: i64,
}

async fn delete(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, One, _) = tx::begin(&app, &req, "platform.admin").await?;
    let name = sqlx::query_file_scalar!("src/sql/permission_name.sql", input.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    not_reserved(&name)?;
    sqlx::query_file!("src/sql/stale_permission.sql", input.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query_file!("src/apis/rbac/permissions/delete/query.sql", input.id)
        .execute(&mut *tx)
        .await?;
    let gone = serde_json::json!({ "id": input.id });
    tx::finish(tx, &ctx, "permission.delete", name, &gone).await
}

pub fn route() -> Route {
    Route::new("DELETE", "/admin/permissions/{id}", delete)
}
