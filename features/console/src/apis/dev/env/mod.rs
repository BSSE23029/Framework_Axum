//! GET /admin/dev/env: which settings are set. Only the harmless ones show their value; every view is audited.
use crate::apis::dev::{DASHBOARD, VERSION};
use axum::extract::State;
use fw_core::{authorise, config::var, Access, App, Incoming, Reply, Result, Route};
use serde_json::json;

/// Safe to read back: nothing here can hold a password, key or token.
const SHOWN: &[&str] = &[
    "BACKUP_DIR",
    "BACKUP_INTERVAL_HOURS",
    "BACKUP_STORAGE",
    "BIND",
    "BODY_LIMIT",
    "CORS_ORIGINS",
    "DB_BACKUP_KEEP_MIN",
    "DB_BACKUP_RETENTION_DAYS",
    "FILE_MAX_BYTES",
    "FILE_STORAGE_PROVIDER",
    "FILE_UPLOAD_DIR",
    "MIGRATE",
    "OPS_ALERT_ENABLED",
    "OTP_MAX_ATTEMPTS",
    "OTP_TTL_SECONDS",
    "RATE_PER_MINUTE",
    "TENANCY",
    "TRUSTED_PROXIES",
];

/// Reported as set or not, never shown.
const HIDDEN: &[&str] = &[
    "APPLE_BUNDLE_ID",
    "APPLE_CLIENT_ID",
    "APPLE_ISSUER_ID",
    "APPLE_KEY_ID",
    "APPLE_PRIVATE_KEY",
    "AUTHORIZE_NET_LOGIN_ID",
    "AUTHORIZE_NET_SIGNATURE_KEY",
    "AUTHORIZE_NET_TRANSACTION_KEY",
    "BACKUP_KEY",
    "BACKUP_S3_BUCKET",
    "COMPAT_PLATFORM_KEY",
    "COMPAT_SECRET_KEY",
    "DATABASE_URL",
    "EMAIL_PASS",
    "EMAIL_USER",
    "ENC_PRIVATE_KEY",
    "FILE_TOKEN_KEY",
    "FIREBASE_PROJECT_ID",
    "GOOGLE_CLIENT_ID",
    "JAZZCASH_INTEGRITY_SALT",
    "JAZZCASH_MERCHANT_ID",
    "JAZZCASH_PASSWORD",
    "JWT_SECRET",
    "KUICKPAY_INSTITUTION_ID",
    "KUICKPAY_SECURED_KEY",
    "NOTIFY_FCM_ACCESS_TOKEN",
    "NOTIFY_FCM_PROJECT_ID",
    "NOTIFY_SMS_KEY",
    "NOTIFY_SMS_URL",
    "NOTIFY_WHATSAPP_KEY",
    "NOTIFY_WHATSAPP_URL",
    "OPS_ALERT_EMAILS",
    "S3_ACCESS_KEY",
    "S3_BUCKET",
    "S3_ENDPOINT",
    "S3_REGION",
    "S3_SECRET_ACCESS_KEY",
    "SECURITY_DATABASE_URL",
    "SMTP_HOST",
    "SMTP_PORT",
    "STRIPE_SECRET_KEY",
    "STRIPE_WEBHOOK_SECRET",
];

async fn env(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let mut db = app.main.acquire().await?;
    fw_core::audit::record(&mut db, &ctx, "env.view", &req.path).await?;
    let shown = SHOWN
        .iter()
        .map(|k| json!({ "key": k, "set": var(k).is_some(), "value": var(k) }));
    let hidden = HIDDEN.iter().map(|k| json!({ "key": k, "set": var(k).is_some() }));
    let out: Vec<_> = shown.chain(hidden).collect();
    Ok(Reply::ok(&out)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/dev/env", env)
        .only(DASHBOARD)
        .version(VERSION)
}
