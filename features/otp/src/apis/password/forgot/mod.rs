use crate::apis::otp::{code, device_of, EmailInput};
use axum::extract::State;
use fw_core::{api_reply, App, Incoming, Reply, Result, Route};

async fn forgot(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let input: EmailInput = req.input()?;
    let (device, platform) = device_of(&req);
    code::issue(&app, &input.email, device, platform, "password_reset").await?;
    api_reply(serde_json::json!({ "sent": true }))
}

pub fn route() -> Route {
    Route::new("POST", "/auth/password/forgot", forgot)
}
