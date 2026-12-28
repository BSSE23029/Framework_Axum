//! POST /admin/designations
use super::Designation;
use crate::apis::rbac::{tx, Attribute};
use axum::extract::State;
use fw_core::{validators, App, Error, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct New {
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    name: String,
    senior_id: Option<i64>,
    #[serde(default)]
    attributes: Vec<Attribute>,
}

async fn create(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, New, _) = tx::begin(&app, &req, "admin").await?;
    let row = sqlx::query_file_as!(
        Designation,
        "src/apis/rbac/designations/create/query.sql",
        ctx.tenant_id,
        input.name,
        input.senior_id,
        serde_json::to_value(&input.attributes)?
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| Error::BadRequest("unknown senior designation".into()))?;
    tx::finish(tx, &ctx, "designation.create", row.id, &row).await
}

pub fn route() -> Route {
    Route::new("POST", "/admin/designations", create)
}
