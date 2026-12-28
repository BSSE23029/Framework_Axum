//! POST /auth/validate/email: would this address be accepted, and if not why.
use axum::extract::State;
use fw_core::{api_reply, App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Email {
    #[validate(length(min = 1, max = 320))]
    email: String,
}

async fn validate(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let input: Email = req.input()?;
    api_reply(fw_core::email::check(&app, &input.email).await)
}

pub fn route() -> Route {
    Route::new("POST", "/auth/validate/email", validate)
}
