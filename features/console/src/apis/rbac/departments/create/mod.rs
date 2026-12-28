//! POST /admin/departments
use super::Department;
use crate::apis::rbac::{tx, Attribute};
use axum::extract::State;
use fw_core::{validators, App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct New {
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    name: String,
    #[serde(default)]
    attributes: Vec<Attribute>,
}

async fn create(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, New, _) = tx::begin(&app, &req, "admin").await?;
    let row = sqlx::query_file_as!(
        Department,
        "src/apis/rbac/departments/create/query.sql",
        ctx.tenant_id,
        input.name,
        serde_json::to_value(&input.attributes)?
    )
    .fetch_one(&mut *tx)
    .await?;
    tx::finish(tx, &ctx, "department.create", row.id, &row).await
}

pub fn route() -> Route {
    Route::new("POST", "/admin/departments", create)
}
