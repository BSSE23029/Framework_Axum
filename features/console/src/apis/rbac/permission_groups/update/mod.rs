//! PUT /admin/permission-groups/{group}: rename it and/or set exactly which permissions it holds.
use super::{fill, DEFAULT};
use crate::apis::rbac::tx;
use axum::extract::State;
use fw_core::{validators, App, Error, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Change {
    group: String,
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    name: Option<String>,
    #[validate(length(min = 1))]
    permission_ids: Option<Vec<i64>>,
}

async fn update(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Change, _) = tx::begin(&app, &req, "platform.admin").await?;
    if input.group == DEFAULT {
        return Err(Error::BadRequest("the default group cannot be changed".into()));
    }
    let exists = sqlx::query_file_scalar!("src/sql/group_exists.sql", input.group)
        .fetch_one(&mut *tx)
        .await?;
    if !exists {
        return Err(Error::NotFound);
    }
    let name = input.name.unwrap_or_else(|| input.group.clone());
    if name != input.group {
        let taken = sqlx::query_file_scalar!("src/sql/group_exists.sql", name)
            .fetch_one(&mut *tx)
            .await?;
        if taken {
            return Err(Error::Conflict);
        }
        sqlx::query_file!("src/apis/rbac/permission_groups/update/query.sql", input.group, name)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(ids) = &input.permission_ids {
        sqlx::query_file!("src/apis/rbac/permission_groups/update/query.sql", name, DEFAULT)
            .execute(&mut *tx)
            .await?;
        fill(&mut tx, &name, ids).await?;
    }
    let changed = serde_json::json!({ "name": name });
    tx::finish(tx, &ctx, "permission_group.update", input.group, &changed).await
}

pub fn route() -> Route {
    Route::new("PUT", "/admin/permission-groups/{group}", update)
}
