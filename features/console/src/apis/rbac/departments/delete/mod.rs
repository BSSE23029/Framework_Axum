//! DELETE /admin/departments/{id}: refused while an assignment names it.
use crate::apis::rbac::tx;
use axum::extract::State;
use fw_core::{App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, serde::Serialize, validator::Validate)]
struct One {
    id: i64,
}

async fn delete(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, One, _) = tx::begin(&app, &req, "admin").await?;
    let done = sqlx::query_file!("src/apis/rbac/departments/delete/query.sql", ctx.tenant_id, input.id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    tx::finish(tx, &ctx, "department.delete", input.id, &input).await
}

pub fn route() -> Route {
    Route::new("DELETE", "/admin/departments/{id}", delete)
}
