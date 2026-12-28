use crate::apis::otp::{code, device_of, EmailInput};
use axum::extract::State;
use fw_core::{api_reply, App, Incoming, Reply, Result, Route};

async fn request(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let input: EmailInput = req.input()?;
    let (device, platform) = device_of(&req);
    code::issue(&app, &input.email, device, platform, "login").await?;
    api_reply(serde_json::json!({ "sent": true }))
}

pub fn route() -> Route {
    Route::new("POST", "/auth/otp/login/request", request)
}
