//! Ops alerts (startup, crash, deploy) to OPS_ALERT_EMAILS, throttled per kind.
use fw_core::{config::var, App, Result};

const DEFAULT_THROTTLE_SECONDS: f64 = 300.0;

pub fn recipients() -> Vec<String> {
    var("OPS_ALERT_EMAILS")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_owned())
        .filter(|s| s.contains('@'))
        .collect()
}

/// Sends an alert unless alerts are disabled, there are no recipients, or the
/// same `kind` was sent inside the throttle window. Returns whether it was sent.
pub async fn alert(app: &App, kind: &'static str, subject: &str, html: &str) -> Result<bool> {
    if var("OPS_ALERT_ENABLED").is_some_and(|v| v.eq_ignore_ascii_case("false")) {
        return Ok(false);
    }
    let to = recipients();
    if to.is_empty() {
        return Ok(false);
    }
    let window = var("OPS_ALERT_THROTTLE_SECONDS")
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(DEFAULT_THROTTLE_SECONDS);
    if window > 0.0
        && sqlx::query_file_scalar!("src/sql/alert_recent.sql", kind, window)
            .fetch_one(&app.main)
            .await?
    {
        return Ok(false);
    }
    for address in &to {
        deliver(app, address, subject, html).await?;
    }
    sqlx::query_file!("src/sql/alert_record.sql", kind)
        .execute(&app.main)
        .await?;
    Ok(true)
}

async fn deliver(app: &App, to: &str, subject: &str, html: &str) -> Result<()> {
    fw_mail::send(app, to, subject, html).await
}

pub fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
