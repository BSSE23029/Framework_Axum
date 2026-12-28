//! Security-database log listings (admin only). Each log has its own folder with an allowlisted ListSpec.
pub mod crash;
pub mod email;
pub mod errors;
pub mod request;
pub mod requests;
pub mod security;

use axum::extract::State;
use fw_core::list::{ListInput, ListSpec};
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};

/// Shared handler body: platform-admin gate, allowlisted list over `app.security`.
pub async fn list(spec: &ListSpec, State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let input: ListInput = req.input()?;
    let page = spec.run(&app.security, 0, &input).await?;
    Ok(Reply::ok(&page)?.renewed(&ctx))
}

pub fn routes() -> Vec<Route> {
    vec![
        requests::route(),
        request::route(),
        errors::route(),
        security::route(),
        email::route(),
        crash::route(),
    ]
}
