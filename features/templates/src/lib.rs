//! Email template store: themes, variables, channels, drafts and publish, preview and send.
pub mod apis;
mod guard;
pub mod render;
pub use guard::OTP_TEMPLATES;

pub fn routes() -> Vec<fw_core::Route> {
    apis::routes()
}
