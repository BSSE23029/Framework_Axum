//! PUT /admin/roles/{id}: rename, re-rank or set attributes. Absent fields stay.
use super::not_built_in;
use crate::apis::rbac::{tx, Attribute};
use axum::extract::State;
use fw_core::{validators, App, Error, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Change {
    id: i64,
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    name: Option<String>,
    #[validate(range(min = 0))]
    seniority: Option<i32>,
    attributes: Option<Vec<Attribute>>,
}

#[derive(serde::Serialize)]
struct Role {
    id: i64,
    name: String,
    seniority: i32,
    attributes: serde_json::Value,
}

async fn update(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Change, _) = tx::begin(&app, &req, "platform.admin").await?;
    let current = sqlx::query_file_scalar!("src/sql/role_name.sql", input.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    if input.name.as_ref().is_some_and(|n| *n != current) {
        not_built_in(&current)?;
    }
    let attributes = input.attributes.map(serde_json::to_value).transpose()?;
    let role = sqlx::query_file_as!(
        Role,
        "src/apis/rbac/roles/update/query.sql",
        input.id,
        input.name,
        input.seniority,
        attributes
    )
    .fetch_one(&mut *tx)
    .await?;
    tx::finish(tx, &ctx, "role.update", role.id, &role).await
}

pub fn route() -> Route {
    Route::new("PUT", "/admin/roles/{id}", update)
}
