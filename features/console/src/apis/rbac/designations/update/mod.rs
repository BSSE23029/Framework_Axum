//! PUT /admin/designations/{id}: `senior_id` is set as given (absent clears it); it may not form a loop.
use super::Designation;
use crate::apis::rbac::{tx, Attribute};
use axum::extract::State;
use fw_core::{validators, App, Error, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Change {
    id: i64,
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    name: String,
    senior_id: Option<i64>,
    attributes: Option<Vec<Attribute>>,
}

async fn update(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Change, _) = tx::begin(&app, &req, "admin").await?;
    let attributes = input.attributes.map(serde_json::to_value).transpose()?;
    let row = sqlx::query_file_as!(
        Designation,
        "src/apis/rbac/designations/update/query.sql",
        ctx.tenant_id,
        input.id,
        input.name,
        input.senior_id,
        attributes
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| Error::BadRequest("unknown designation, or the senior would form a loop".into()))?;
    tx::finish(tx, &ctx, "designation.update", row.id, &row).await
}

pub fn route() -> Route {
    Route::new("PUT", "/admin/designations/{id}", update)
}
