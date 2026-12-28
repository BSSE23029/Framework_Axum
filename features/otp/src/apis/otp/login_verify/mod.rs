use crate::apis::otp::{code, device_of};
use axum::extract::State;
use fw_core::{api_reply, auth::start_session, App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Verify {
    #[validate(email)]
    email: String,
    #[validate(length(equal = 6))]
    code: String,
}

async fn verify(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let input: Verify = req.input()?;
    let (device, platform) = device_of(&req);
    let (user_id, _) = code::check(&app, &input.email, device, "login", &input.code).await?;
    api_reply(start_session(&app, user_id, device, platform).await?)
}

pub fn route() -> Route {
    Route::new("POST", "/auth/otp/login/verify", verify)
}
