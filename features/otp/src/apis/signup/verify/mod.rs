//! POST /auth/signup/verify: the right code creates a member of `default`, signed in on a trusted device.
//! Five wrong codes end the code.
use super::code_hash;
use crate::apis::otp::{code, device_of};
use axum::extract::State;
use fw_core::{api_reply, auth, validators, App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Verify {
    #[validate(email)]
    email: String,
    #[validate(length(equal = 6))]
    code: String,
    #[validate(length(max = 200), custom(function = validators::not_blank))]
    full_name: String,
    #[validate(length(min = 8, max = 128))]
    password: Option<String>,
}

async fn verify(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let input: Verify = req.input()?;
    fw_core::email::require(&app, &input.email).await?;
    let email = input.email.to_lowercase();
    let (device, platform) = device_of(&req);
    let hash = input.password.as_deref().map(auth::hash_password).transpose()?;
    let given = code_hash(&app, &email, device, &input.code);
    let row = sqlx::query_file!(
        "src/apis/signup/verify/query.sql",
        email,
        device,
        given,
        input.full_name,
        hash
    )
    .fetch_one(&app.main)
    .await?;
    let Some(user_id) = row.user_id else {
        return Err(code::invalid());
    };
    let session = auth::start_session(&app, user_id, device, platform).await?;
    sqlx::query_file!("src/apis/signup/verify/trust.sql", user_id, device)
        .execute(&app.main)
        .await?;
    api_reply(session)
}

pub fn route() -> Route {
    Route::new("POST", "/auth/signup/verify", verify)
}
