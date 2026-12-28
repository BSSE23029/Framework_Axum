//! Payments: plans, subscriptions, credits, invoices, payment methods (OTP) and gateways.
//! Gateways sit behind one trait (`gateways::Gateway`); every webhook verifies its signature,
//! is recorded in `webhook_events` once, and amounts always come from the plan row.
pub mod apis;
pub mod apple;
pub mod flow;
pub mod gateways;
pub mod renewal;
pub mod util;

pub fn routes() -> Vec<fw_core::Route> {
    apis::routes()
}
