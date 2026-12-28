//! PUT /admin/permissions/{id}: rename or move to another group. Absent fields stay.
use super::{not_reserved, Permission};
use crate::apis::rbac::tx;
use axum::extract::State;
use fw_core::{validators, App, Error, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Change {
    id: i64,
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    name: Option<String>,
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    group_name: Option<String>,
}

async fn update(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Change, _) = tx::begin(&app, &req, "platform.admin").await?;
    let current = sqlx::query_file_scalar!("src/sql/permission_name.sql", input.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    if let Some(name) = input.name.as_ref().filter(|n| **n != current) {
        not_reserved(&current)?;
        not_reserved(name)?;
    }
    let row = sqlx::query_file_as!(
        Permission,
        "src/apis/rbac/permissions/update/query.sql",
        input.id,
        input.name,
        input.group_name
    )
    .fetch_one(&mut *tx)
    .await?;
    if row.name != current {
        sqlx::query_file!("src/sql/stale_permission.sql", row.id)
            .execute(&mut *tx)
            .await?;
    }
    tx::finish(tx, &ctx, "permission.update", row.id, &row).await
}

pub fn route() -> Route {
    Route::new("PUT", "/admin/permissions/{id}", update)
}
