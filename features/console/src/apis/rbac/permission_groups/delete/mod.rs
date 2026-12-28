//! DELETE /admin/permission-groups/{group}: its permissions move to `general`.
use super::DEFAULT;
use crate::apis::rbac::tx;
use axum::extract::State;
use fw_core::{App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct One {
    group: String,
}

async fn delete(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, One, _) = tx::begin(&app, &req, "platform.admin").await?;
    if input.group == DEFAULT {
        return Err(Error::BadRequest("the default group cannot be deleted".into()));
    }
    let moved = sqlx::query_file!("src/apis/rbac/permission_groups/update/query.sql", input.group, DEFAULT)
        .execute(&mut *tx)
        .await?;
    if moved.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    let gone = serde_json::json!({ "name": input.group });
    tx::finish(tx, &ctx, "permission_group.delete", input.group, &gone).await
}

pub fn route() -> Route {
    Route::new("DELETE", "/admin/permission-groups/{group}", delete)
}
