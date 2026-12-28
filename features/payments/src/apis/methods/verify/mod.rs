use crate::util::{hmac_sha256_hex, same};
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct Verify {
    id: i64,
    #[validate(length(equal = 6))]
    code: String,
}

#[derive(serde::Deserialize)]
pub struct Otp {
    id: i64,
    code_hash: String,
    attempts: i32,
}

const MAX_ATTEMPTS: i32 = 5;

pub async fn verify_method(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.methods.write")).await?;
    let input: Verify = req.input()?;
    let db = app.db(&ctx).await?;
    let otp = fw_core::sqlx::query_file_as!(
        Otp,
        "src/apis/methods/verify/otp.sql",
        ctx.tenant_id,
        ctx.user_id,
        input.id
    )
    .fetch_optional(&db)
    .await?
    .ok_or(Error::NotFound)?;
    if otp.attempts >= MAX_ATTEMPTS {
        return Err(Error::RateLimited);
    }
    let hash = hmac_sha256_hex(
        app.cfg.jwt_secret.as_bytes(),
        format!("{}:{}", input.id, input.code).as_bytes(),
    );
    if !same(&hash, &otp.code_hash) {
        fw_core::sqlx::query_file!("src/apis/methods/verify/attempt.sql", otp.id)
            .execute(&db)
            .await?;
        return Err(Error::BadRequest("invalid code".into()));
    }
    let mut tx = db.begin().await?;
    fw_core::sqlx::query_file!("src/apis/methods/verify/consume.sql", otp.id)
        .execute(&mut *tx)
        .await?;
    fw_core::sqlx::query_file!(
        "src/apis/methods/verify/verify.sql",
        ctx.tenant_id,
        ctx.user_id,
        input.id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Reply::ok(&serde_json::json!({ "method_id": input.id, "verified": true }))?.renewed(&ctx))
}
