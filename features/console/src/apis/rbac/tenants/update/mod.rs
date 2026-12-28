//! PUT /admin/tenants/{id}: rename or re-parent. `default` keeps its name (sign-up joins it).
use super::Tenant;
use crate::apis::rbac::tx;
use axum::extract::State;
use fw_core::{validators, App, Error, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Change {
    id: i64,
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    name: String,
    parent_id: Option<i64>,
}

async fn update(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Change, _) = tx::begin(&app, &req, "platform.admin").await?;
    let row = sqlx::query_file_as!(
        Tenant,
        "src/apis/rbac/tenants/update/query.sql",
        input.id,
        input.name,
        input.parent_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| Error::BadRequest("unknown tenant, renaming default, or the parent would form a loop".into()))?;
    tx::finish(tx, &ctx, "tenant.update", row.id, &row).await
}

pub fn route() -> Route {
    Route::new("PUT", "/admin/tenants/{id}", update)
}
