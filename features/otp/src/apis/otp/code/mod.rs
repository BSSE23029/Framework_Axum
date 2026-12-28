//! Issue, deliver and check codes (Node: OTPGeneration, otpVerif, otpAttempts).
use fw_core::{auth::digest, config, App, Ctx, Error, Result};
use fw_mail::Mail;
use fw_templates::render;
use std::collections::HashMap;

pub const COOLDOWN_SECS: f64 = 60.0;
pub const UNVERIFIED_PER_HOUR: i64 = 3;
pub const NEW_DEVICES_PER_DAY: i64 = 5;

pub fn invalid() -> Error {
    Error::Unauthorised("invalid_code")
}

fn ttl_secs() -> f64 {
    config::var("OTP_TTL_SECONDS")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| *v > 0.0)
        .unwrap_or(300.0)
}

fn max_attempts() -> i32 {
    config::var("OTP_MAX_ATTEMPTS")
        .and_then(|v| v.parse().ok())
        .filter(|v| *v > 0)
        .unwrap_or(5)
}

/// Keyed with the app secret, so a leaked row alone does not reveal the 6-digit code.
fn code_hash(app: &App, purpose: &str, user_id: i64, device_id: i64, code: &str) -> String {
    digest(&format!(
        "{}|{purpose}|{user_id}|{device_id}|{code}",
        app.cfg.jwt_secret
    ))
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Accounts span tenants and whoever writes a template can leak the code from it, so only the
/// default tenant's templates are used (Node has one global set), and only a platform admin edits them.
const TEMPLATE_TENANT: i64 = 1;

/// The published template for this purpose, rendered with `otp_code` and `email`. `None` when there is
/// none, it cannot be rendered or it would not show the code.
async fn templated(app: &App, user_id: i64, email: &str, name: &str, code: &str) -> Result<Option<Mail>> {
    let ctx = Ctx {
        user_id,
        tenant_id: TEMPLATE_TENANT,
        ..Ctx::default()
    };
    let pool = app.db(&ctx).await?;
    let Some(id) = sqlx::query_file_scalar!("src/sql/template_published.sql", TEMPLATE_TENANT, name)
        .fetch_optional(&pool)
        .await?
    else {
        return Ok(None);
    };
    let vars = HashMap::from([("otp_code".into(), code.into()), ("email".into(), email.into())]);
    let out = render::alone(&pool, TEMPLATE_TENANT, id, &vars).await?;
    // A reader of either part must get the code.
    let shown = out.html.contains(code) && (out.text.is_empty() || out.text.contains(code));
    Ok(shown.then(|| Mail {
        to: email.to_owned(),
        from_name: out.sender_name,
        subject: out.subject,
        html: out.html,
        text: out.text,
        // The subject may hold the code.
        log_as: Some(if name == "login_otp" {
            "template:login_otp"
        } else {
            "template:password_reset_otp"
        }),
        ..Mail::default()
    }))
}

async fn deliver(app: &App, user_id: i64, email: &str, purpose: &str, code: &str) -> Result<()> {
    let (name, subject) = if purpose == "login" {
        ("login_otp", "Your sign-in code")
    } else {
        ("password_reset_otp", "Your password reset code")
    };
    // A template must never stop a code from going out: any failure falls back to the built-in mail.
    match templated(app, user_id, email, name, code).await {
        Ok(Some(mail)) => {
            if fw_mail::send_mail(app, &mail).await.is_ok() {
                return Ok(());
            }
        }
        Ok(None) => {}
        Err(e) => tracing::warn!(template = name, error = %e, "OTP template not used"),
    }
    fw_mail::send(app, email, subject, &format!("<p>Your code is <b>{code}</b>.</p>")).await
}

/// Issues a code. Gated requests (unknown user, device cooldown, new-device or unverified limits)
/// return Ok without a code, so the response does not reveal which case applied.
pub async fn issue(app: &App, email: &str, device: &str, platform: &str, purpose: &str) -> Result<()> {
    let mut tx = app.main.begin().await?;
    let Some(user) = sqlx::query_file!("src/sql/user_lock.sql", email)
        .fetch_optional(&mut *tx)
        .await?
    else {
        return Ok(());
    };
    let device_id = match sqlx::query_file!("src/sql/device_find.sql", user.id, device)
        .fetch_optional(&mut *tx)
        .await?
    {
        Some(d) => d.id,
        None => {
            let new_devices = sqlx::query_file!("src/sql/new_device_count.sql", user.id)
                .fetch_one(&mut *tx)
                .await?;
            if new_devices.n >= NEW_DEVICES_PER_DAY {
                return Ok(());
            }
            sqlx::query_file!("src/sql/device_upsert.sql", user.id, device, platform)
                .fetch_one(&mut *tx)
                .await?
                .id
        }
    };
    if sqlx::query_file!("src/sql/device_recent_code.sql", device_id, COOLDOWN_SECS)
        .fetch_one(&mut *tx)
        .await?
        .hit
    {
        return Ok(());
    }
    let trusted = sqlx::query_file!("src/sql/device_trusted.sql", device_id)
        .fetch_one(&mut *tx)
        .await?
        .trusted;
    if !trusted {
        let unverified = sqlx::query_file!("src/sql/user_unverified_codes.sql", user.id)
            .fetch_one(&mut *tx)
            .await?;
        if unverified.n >= UNVERIFIED_PER_HOUR {
            return Ok(());
        }
    }
    let code = format!("{:06}", rand::random::<u32>() % 1_000_000);
    let hash = code_hash(app, purpose, user.id, device_id, &code);
    let row = sqlx::query_file!(
        "src/sql/code_insert.sql",
        user.id,
        device_id,
        purpose,
        hash,
        max_attempts(),
        ttl_secs()
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    if let Err(e) = deliver(app, user.id, email, purpose, &code).await {
        // A code that was not delivered must not hold the device cooldown or the user's hourly count.
        sqlx::query_file!("src/sql/code_discard.sql", row.id)
            .execute(&app.main)
            .await?;
        return Err(e);
    }
    Ok(())
}

/// Checks the newest live code for (user, device, purpose); a wrong code counts toward the attempt limit.
/// Returns (user_id, device_id) and marks the device trusted.
pub async fn check(app: &App, email: &str, device: &str, purpose: &str, code: &str) -> Result<(i64, i64)> {
    let user = sqlx::query_file!("src/sql/user_active.sql", email)
        .fetch_optional(&app.main)
        .await?
        .ok_or_else(invalid)?;
    let dev = sqlx::query_file!("src/sql/device_find.sql", user.id, device)
        .fetch_optional(&app.main)
        .await?
        .ok_or_else(invalid)?;
    let otp = sqlx::query_file!("src/sql/code_latest.sql", dev.id, purpose)
        .fetch_optional(&app.main)
        .await?
        .ok_or_else(invalid)?;
    let stored = match (otp.live, otp.code_hash) {
        (true, Some(h)) => h,
        _ => return Err(invalid()),
    };
    if !same(&code_hash(app, purpose, user.id, dev.id, code), &stored) {
        sqlx::query_file!("src/sql/code_fail.sql", otp.id)
            .execute(&app.main)
            .await?;
        return Err(invalid());
    }
    sqlx::query_file!("src/sql/code_consume.sql", otp.id)
        .fetch_optional(&app.main)
        .await?
        .ok_or_else(invalid)?;
    sqlx::query_file!("src/sql/device_trust.sql", dev.id)
        .execute(&app.main)
        .await?;
    Ok((user.id, dev.id))
}
