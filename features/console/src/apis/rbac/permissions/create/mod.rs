//! POST /admin/permissions
use super::{not_reserved, Permission};
use crate::apis::rbac::tx;
use axum::extract::State;
use fw_core::{validators, App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct NewPermission {
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    name: String,
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    group_name: Option<String>,
}

async fn create(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, NewPermission, _) = tx::begin(&app, &req, "platform.admin").await?;
    not_reserved(&input.name)?;
    let row = sqlx::query_file_as!(
        Permission,
        "src/apis/rbac/permissions/create/query.sql",
        input.name,
        input.group_name
    )
    .fetch_one(&mut *tx)
    .await?;
    tx::finish(tx, &ctx, "permission.create", row.id, &row).await
}

pub fn route() -> Route {
    Route::new("POST", "/admin/permissions", create)
}
