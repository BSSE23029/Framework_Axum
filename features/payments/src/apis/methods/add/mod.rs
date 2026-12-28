use crate::gateways::KNOWN;
use crate::util::hmac_sha256_hex;
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result};
use rand::Rng;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct NewMethod {
    #[validate(length(min = 1, max = 32))]
    gateway: String,
    #[validate(length(min = 1, max = 100))]
    label: String,
}

/// Stores an unverified method and emails a 6-digit code. The code is stored only as an HMAC.
pub async fn add_method(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.methods.write")).await?;
    let input: NewMethod = req.input()?;
    if !KNOWN.contains(&input.gateway.as_str()) {
        return Err(Error::BadRequest("unknown gateway".into()));
    }
    let db = app.db(&ctx).await?;
    let id: i64 = fw_core::sqlx::query_file_scalar!(
        "src/apis/methods/add/method.sql",
        ctx.tenant_id,
        ctx.user_id,
        input.gateway,
        input.label
    )
    .fetch_one(&db)
    .await?;
    let code = format!("{:06}", rand::thread_rng().gen_range(0..1_000_000u32));
    let hash = hmac_sha256_hex(app.cfg.jwt_secret.as_bytes(), format!("{id}:{code}").as_bytes());
    fw_core::sqlx::query_file!("src/apis/methods/add/otp.sql", id, hash)
        .execute(&db)
        .await?;
    let email = fw_core::sqlx::query_file_scalar!("src/flow/user_email.sql", ctx.user_id)
        .fetch_one(&app.main)
        .await?;
    fw_mail::send(
        &app,
        &email,
        "Payment method verification code",
        &format!("<p>Your code is <b>{code}</b>. It expires in 10 minutes.</p>"),
    )
    .await?;
    Ok(Reply::ok(&serde_json::json!({ "method_id": id, "expires_in": 600 }))?.renewed(&ctx))
}
