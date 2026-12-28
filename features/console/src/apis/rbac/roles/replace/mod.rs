//! PUT /admin/roles/{id}/permissions: the role holds exactly these permissions and groups.
use crate::apis::rbac::tx;
use axum::extract::State;
use fw_core::{App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct Set {
    id: i64,
    #[serde(default)]
    permission_ids: Vec<i64>,
    #[serde(default)]
    groups: Vec<String>,
}

async fn replace(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Set, _) = tx::begin(&app, &req, "platform.admin").await?;
    let name = sqlx::query_file_scalar!("src/sql/role_name.sql", input.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    if name == "platform_admin" {
        return Err(Error::BadRequest(
            "platform_admin is changed one permission at a time".into(),
        ));
    }
    let ids = sqlx::query_file_scalar!(
        "src/apis/rbac/roles/replace/wanted.sql",
        &input.permission_ids,
        &input.groups
    )
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query_file!("src/apis/rbac/roles/replace/remove.sql", input.id, &ids)
        .execute(&mut *tx)
        .await?;
    sqlx::query_file!("src/apis/rbac/roles/replace/add.sql", input.id, &ids)
        .execute(&mut *tx)
        .await?;
    sqlx::query_file!("src/sql/stale_role.sql", input.id)
        .execute(&mut *tx)
        .await?;
    let set = serde_json::json!({ "role_id": input.id, "permission_ids": ids });
    tx::finish(tx, &ctx, "role.permissions", input.id, &set).await
}

pub fn route() -> Route {
    Route::new("PUT", "/admin/roles/{id}/permissions", replace)
}
