//! Subscription auto-renewal tick, every minute. Node ships with its cron switched off, so cards are
//! charged only with `AUTO_RENEWAL=1`; expiring overdue subscriptions always runs.
use fw_core::{config::var, App, Result};

pub async fn tick(app: &App) -> Result<()> {
    fw_payments::renewal::tick(app, var("AUTO_RENEWAL").is_some_and(|v| v == "1")).await
}
