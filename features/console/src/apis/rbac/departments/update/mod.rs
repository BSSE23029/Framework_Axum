//! PUT /admin/departments/{id}: absent fields stay.
use super::Department;
use crate::apis::rbac::{tx, Attribute};
use axum::extract::State;
use fw_core::{validators, App, Error, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Change {
    id: i64,
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    name: Option<String>,
    attributes: Option<Vec<Attribute>>,
}

async fn update(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Change, _) = tx::begin(&app, &req, "admin").await?;
    let attributes = input.attributes.map(serde_json::to_value).transpose()?;
    let row = sqlx::query_file_as!(
        Department,
        "src/apis/rbac/departments/update/query.sql",
        ctx.tenant_id,
        input.id,
        input.name,
        attributes
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    tx::finish(tx, &ctx, "department.update", row.id, &row).await
}

pub fn route() -> Route {
    Route::new("PUT", "/admin/departments/{id}", update)
}
