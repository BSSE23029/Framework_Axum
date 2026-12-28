//! Password login, tokens and sessions.
use crate::{api_reply, App, Error, Incoming, Reply, Result, Route};
use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::extract::State;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use validator::Validate;

const TOKEN_SECONDS: i64 = 30 * 24 * 3600;
const RENEW_AFTER: i64 = 24 * 3600;

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Claims {
    pub sub: i64,
    pub sid: Uuid,
    pub iat: i64,
    pub exp: i64,
}

pub fn sign(app: &App, sub: i64, sid: Uuid) -> Result<String> {
    let iat = chrono::Utc::now().timestamp();
    let claims = Claims {
        sub,
        sid,
        iat,
        exp: iat + TOKEN_SECONDS,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(app.cfg.jwt_secret.as_bytes()),
    )
    .map_err(|e| Error::Internal(e.to_string()))
}

pub fn verify(app: &App, token: &str) -> Result<Claims> {
    decode(
        token,
        &DecodingKey::from_secret(app.cfg.jwt_secret.as_bytes()),
        &Validation::default(),
    )
    .map(|d| d.claims)
    .map_err(|_| Error::Unauthorised("invalid_token"))
}

pub fn wants_renewal(c: &Claims) -> bool {
    chrono::Utc::now().timestamp() - c.iat > RENEW_AFTER
}

pub fn hash_password(password: &str) -> Result<String> {
    Argon2::default()
        .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
        .map(|h| h.to_string())
        .map_err(|e| Error::Internal(e.to_string()))
}

pub fn password_matches(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
}

/// SHA-256 of a high-entropy secret (refresh tokens); not for passwords.
pub fn digest(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}

/// Opens a session for an already-verified user; OTP and social login end here too.
pub async fn start_session(app: &App, user_id: i64, device_uid: &str, platform: &str) -> Result<serde_json::Value> {
    let sid = Uuid::new_v4();
    let refresh = hex::encode(rand::random::<[u8; 32]>());
    sqlx::query_file!(
        "src/sql/start_session.sql",
        user_id,
        device_uid,
        platform,
        sid,
        digest(&refresh)
    )
    .fetch_one(&app.main)
    .await?;
    Ok(serde_json::json!({ "access_token": sign(app, user_id, sid)?, "refresh_token": refresh, "user_id": user_id }))
}

#[derive(serde::Deserialize, Validate)]
pub struct Credentials {
    #[validate(email)]
    pub email: String,
    #[validate(length(min = 8, max = 128))]
    pub password: String,
    #[serde(default)]
    pub full_name: String,
}

async fn register(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let c: Credentials = req.input()?;
    crate::email::require(&app, &c.email).await?;
    let hash = hash_password(&c.password)?;
    let row = sqlx::query_file!("src/sql/register.sql", c.email, c.full_name, hash)
        .fetch_one(&app.main)
        .await?;
    api_reply(serde_json::json!({ "user_id": row.id }))
}

async fn login(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let c: Credentials = req.input()?;
    let attempts = sqlx::query_file_scalar!("src/sql/login_attempt.sql", c.email)
        .fetch_one(&app.main)
        .await?;
    if attempts > 5 {
        return Err(Error::RateLimited);
    }
    let user = sqlx::query_file!("src/sql/login_user.sql", c.email)
        .fetch_optional(&app.main)
        .await?;
    let found = user.filter(|u| {
        u.password_hash
            .as_deref()
            .is_some_and(|h| password_matches(&c.password, h))
    });
    let user = found.ok_or(Error::Unauthorised("bad_credentials"))?;
    sqlx::query_file!("src/sql/login_succeeded.sql", c.email)
        .execute(&app.main)
        .await?;
    let device = req.header("x-device-id").unwrap_or("unknown");
    let platform = req.header("x-platform").unwrap_or("unknown");
    api_reply(start_session(&app, user.id, device, platform).await?)
}

#[derive(serde::Deserialize, Validate)]
struct Refresh {
    #[validate(length(equal = 64))]
    refresh_token: String,
}

async fn refresh(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let input: Refresh = req.input()?;
    let next = hex::encode(rand::random::<[u8; 32]>());
    let row = sqlx::query_file!(
        "src/sql/refresh_session.sql",
        digest(&input.refresh_token),
        digest(&next)
    )
    .fetch_optional(&app.main)
    .await?
    .ok_or(Error::Unauthorised("invalid_session"))?;
    api_reply(serde_json::json!({ "access_token": sign(&app, row.user_id, row.id)?, "refresh_token": next }))
}

async fn logout(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = crate::authorise(&app, &req, crate::Access::Session).await?;
    sqlx::query_file!("src/sql/logout.sql", ctx.session_id)
        .execute(&app.main)
        .await?;
    api_reply(serde_json::json!({}))
}

pub fn routes() -> Vec<Route> {
    vec![
        Route::new("POST", "/auth/register", register),
        Route::new("POST", "/auth/login", login),
        Route::new("POST", "/auth/refresh", refresh),
        Route::new("POST", "/auth/logout", logout),
    ]
}
