//! PUT /profile/password: needs the current password when there is one; ends every other session.
use axum::extract::State;
use fw_core::auth::{hash_password, password_matches};
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Change {
    #[validate(length(max = 128))]
    current_password: Option<String>,
    #[validate(length(min = 8, max = 128))]
    new_password: String,
}

async fn change(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Session).await?;
    let input: Change = req.input()?;
    let current = sqlx::query_file_scalar!("src/apis/profile/password/current.sql", ctx.user_id)
        .fetch_one(&app.main)
        .await?;
    if let Some(hash) = current {
        let given = input.current_password.as_deref().unwrap_or_default();
        if !password_matches(given, &hash) {
            return Err(Error::Forbidden);
        }
    }
    let hash = hash_password(&input.new_password)?;
    sqlx::query_file!("src/apis/profile/password/query.sql", ctx.user_id, hash, ctx.session_id)
        .execute(&app.main)
        .await?;
    Ok(Reply::ok(&serde_json::json!({ "changed": true }))?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("PUT", "/profile/password", change)
}
