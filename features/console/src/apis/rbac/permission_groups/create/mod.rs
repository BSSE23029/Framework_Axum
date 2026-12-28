//! POST /admin/permission-groups: a new group holding these permissions.
use super::fill;
use crate::apis::rbac::tx;
use axum::extract::State;
use fw_core::{validators, App, Error, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, serde::Serialize, Validate)]
struct Group {
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    name: String,
    #[validate(length(min = 1))]
    permission_ids: Vec<i64>,
}

async fn create(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Group, _) = tx::begin(&app, &req, "platform.admin").await?;
    let taken = sqlx::query_file_scalar!("src/sql/group_exists.sql", input.name)
        .fetch_one(&mut *tx)
        .await?;
    if taken {
        return Err(Error::Conflict);
    }
    fill(&mut tx, &input.name, &input.permission_ids).await?;
    tx::finish(tx, &ctx, "permission_group.create", &input.name, &input).await
}

pub fn route() -> Route {
    Route::new("POST", "/admin/permission-groups", create)
}
