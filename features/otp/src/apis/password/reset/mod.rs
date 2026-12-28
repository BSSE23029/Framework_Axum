use crate::apis::otp::{code, device_of};
use axum::extract::State;
use fw_core::{api_reply, auth::hash_password, App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Reset {
    #[validate(email)]
    email: String,
    #[validate(length(equal = 6))]
    code: String,
    #[validate(length(min = 8, max = 128))]
    new_password: String,
}

async fn reset(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let input: Reset = req.input()?;
    let (device, _) = device_of(&req);
    let (user_id, _) = code::check(&app, &input.email, device, "password_reset", &input.code).await?;
    let hash = hash_password(&input.new_password)?;
    sqlx::query_file!("src/apis/password/reset/query.sql", user_id, hash)
        .execute(&app.main)
        .await?;
    api_reply(serde_json::json!({ "reset": true }))
}

pub fn route() -> Route {
    Route::new("POST", "/auth/password/reset", reset)
}
