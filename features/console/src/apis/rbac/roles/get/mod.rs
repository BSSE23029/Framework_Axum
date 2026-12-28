//! GET /admin/roles/{id}: one role with its permissions and attributes.
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct One {
    id: i64,
}

#[derive(serde::Serialize)]
struct Role {
    id: i64,
    name: String,
    seniority: i32,
    attributes: serde_json::Value,
    permissions: Vec<String>,
}

async fn get(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("admin")).await?;
    let input: One = req.input()?;
    let role = sqlx::query_file_as!(Role, "src/apis/rbac/roles/get/query.sql", input.id)
        .fetch_optional(&app.main)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(Reply::ok(&role)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/roles/{id}", get)
}
