//! GET /profile: the account, the acting role and what it may do.
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

#[derive(serde::Serialize)]
struct Profile {
    id: i64,
    email: String,
    phone: Option<String>,
    full_name: String,
    language: String,
    tenant_id: i64,
    user_role_id: i64,
    scope: String,
    permissions: Vec<String>,
}

async fn get(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Session).await?;
    let user = sqlx::query_file!("src/apis/profile/get/query.sql", ctx.user_id)
        .fetch_one(&app.main)
        .await?;
    let profile = Profile {
        id: ctx.user_id,
        email: user.email,
        phone: user.phone,
        full_name: user.full_name,
        language: user.language,
        tenant_id: ctx.tenant_id,
        user_role_id: ctx.role_id,
        scope: ctx.scope.clone(),
        permissions: ctx.permissions.clone(),
    };
    Ok(Reply::ok(&profile)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/profile", get)
}
