//! Social resource: shared ID-token verification and sign-in; one folder per provider.
mod apple;
mod firebase;
mod google;

use fw_core::{api_reply, auth::start_session, config, App, Error, Incoming, Reply, Result, Route};
use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct IdToken {
    #[validate(length(min = 1, max = 8192))]
    pub id_token: String,
}

#[derive(serde::Deserialize)]
pub struct Claims {
    pub sub: String,
    pub email: Option<String>,
    #[serde(default)]
    pub email_verified: serde_json::Value,
    pub name: Option<String>,
}

/// What one provider needs to verify its tokens; values come from config so tests can point at fakes.
pub struct Provider {
    pub name: &'static str,
    pub jwks_url: String,
    pub audience: Vec<String>,
    pub issuers: Vec<String>,
}

pub fn routes() -> Vec<Route> {
    vec![google::route(), firebase::route(), apple::route()]
}

fn invalid() -> Error {
    Error::Unauthorised("invalid_token")
}

fn upstream(e: reqwest::Error) -> Error {
    Error::Upstream(e.to_string())
}

/// Missing config is NotImplemented, never a silent pass.
fn one(key: &'static str) -> Result<String> {
    config::var(key).ok_or(Error::NotImplemented(key))
}

/// Comma-separated list from config (client ids may be several).
fn list(key: &'static str) -> Result<Vec<String>> {
    let v: Vec<String> = config::var(key)
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if v.is_empty() {
        Err(Error::NotImplemented(key))
    } else {
        Ok(v)
    }
}

fn jwks(key: &str, default: &str) -> String {
    config::var(key).unwrap_or_else(|| default.to_owned())
}

fn device_of(req: &Incoming) -> (&str, &str) {
    (
        req.header("x-device-id").unwrap_or("unknown"),
        req.header("x-platform").unwrap_or("unknown"),
    )
}

/// RS256 signature against the provider's JWKS (matched by kid), then issuer, audience and expiry.
async fn verify(app: &App, p: &Provider, token: &str) -> Result<Claims> {
    let kid = decode_header(token).ok().and_then(|h| h.kid).ok_or_else(invalid)?;
    let jwks: JwkSet = app
        .http
        .get(&p.jwks_url)
        .send()
        .await
        .map_err(upstream)?
        .error_for_status()
        .map_err(upstream)?
        .json()
        .await
        .map_err(upstream)?;
    let key = DecodingKey::from_jwk(jwks.find(&kid).ok_or_else(invalid)?).map_err(|_| invalid())?;
    let mut v = Validation::new(Algorithm::RS256);
    v.set_audience(&p.audience);
    v.set_issuer(&p.issuers);
    let claims: Claims = decode(token, &key, &v).map_err(|_| invalid())?.claims;
    if claims.sub.is_empty() {
        return Err(invalid());
    }
    Ok(claims)
}

fn is_true(v: &serde_json::Value) -> bool {
    v.as_bool() == Some(true) || v.as_str() == Some("true")
}

/// Verifies the token, then the sign-in path shared by all providers.
async fn finish(app: &App, req: &Incoming, p: Provider, token: &str) -> Result<Reply> {
    let claims = verify(app, &p, token).await?;
    let (device, platform) = device_of(req);
    sign_in(app, p.name, claims, device, platform).await
}

/// Known identity: sign in. Else a verified email links to the existing user; an unverified match is a
/// Conflict (no takeover); no match creates a social-only user (no password).
async fn sign_in(app: &App, provider: &str, c: Claims, device: &str, platform: &str) -> Result<Reply> {
    let email = c.email.as_ref().map(|e| e.trim().to_lowercase());
    let verified = email.is_some() && is_true(&c.email_verified);
    let mut tx = app.main.begin().await?;
    let found = sqlx::query_file!("src/sql/identity_find.sql", provider, c.sub.clone())
        .fetch_optional(&mut *tx)
        .await?;
    let user_id = match found {
        Some(row) if !row.active => return Err(Error::Forbidden),
        Some(row) => row.user_id,
        None => {
            let by_email = match &email {
                Some(e) => {
                    sqlx::query_file!("src/sql/user_by_email.sql", e)
                        .fetch_optional(&mut *tx)
                        .await?
                }
                None => None,
            };
            let id = match by_email {
                Some(u) if !u.active => return Err(Error::Forbidden),
                Some(u) if verified => u.id,
                Some(_) => return Err(Error::Conflict),
                None => {
                    let e = email
                        .clone()
                        .ok_or_else(|| Error::BadRequest("email is required".into()))?;
                    if !fw_core::email::allowed(&e) {
                        return Err(Error::Forbidden);
                    }
                    let name = c.name.clone().unwrap_or_default();
                    sqlx::query_file!("src/sql/user_create.sql", e, name)
                        .fetch_one(&mut *tx)
                        .await?
                        .id
                }
            };
            sqlx::query_file!("src/sql/identity_insert.sql", provider, c.sub.clone(), id, email)
                .execute(&mut *tx)
                .await?;
            id
        }
    };
    tx.commit().await?;
    api_reply(start_session(app, user_id, device, platform).await?)
}
