//! OTP resource: shared code rules and the login request/verify operations.
pub mod code;
mod login_request;
mod login_verify;

use fw_core::{Incoming, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct EmailInput {
    #[validate(email)]
    pub email: String,
}

/// Device id and platform from headers, as core login reads them.
pub fn device_of(req: &Incoming) -> (&str, &str) {
    (
        req.header("x-device-id").unwrap_or("unknown"),
        req.header("x-platform").unwrap_or("unknown"),
    )
}

pub fn routes() -> Vec<Route> {
    vec![login_request::route(), login_verify::route()]
}
