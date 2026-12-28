//! Short-lived HMAC tokens for upload and download links. Key: FILE_TOKEN_KEY.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use fw_core::{config::var, Error, Result};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

#[derive(Serialize, Deserialize)]
pub struct Claims {
    pub att: i64,
    pub tid: i64,
    pub uid: i64,
    pub op: String,
    pub exp: i64,
}

#[derive(Deserialize)]
pub struct TokenQuery {
    pub token: String,
}

fn key() -> Result<Vec<u8>> {
    var("FILE_TOKEN_KEY")
        .map(String::into_bytes)
        .ok_or(Error::NotImplemented("FILE_TOKEN_KEY"))
}

fn mac(key: &[u8]) -> Result<Hmac<Sha256>> {
    Hmac::<Sha256>::new_from_slice(key).map_err(|e| Error::Internal(e.to_string()))
}

/// `base64url(claims).base64url(hmac)`, valid for `ttl` seconds.
pub fn sign(op: &str, att: i64, tid: i64, uid: i64, ttl: i64) -> Result<String> {
    let claims = Claims {
        att,
        tid,
        uid,
        op: op.to_owned(),
        exp: chrono::Utc::now().timestamp() + ttl,
    };
    let body = B64.encode(serde_json::to_vec(&claims).map_err(|e| Error::Internal(e.to_string()))?);
    let mut m = mac(&key()?)?;
    m.update(body.as_bytes());
    Ok(format!("{body}.{}", B64.encode(m.finalize().into_bytes())))
}

pub fn verify(token: &str, op: &str) -> Result<Claims> {
    let invalid = || Error::Unauthorised("invalid_file_token");
    let (body, sig) = token.split_once('.').ok_or_else(invalid)?;
    let sig = B64.decode(sig).map_err(|_| invalid())?;
    let mut m = mac(&key()?)?;
    m.update(body.as_bytes());
    m.verify_slice(&sig).map_err(|_| invalid())?;
    let claims: Claims = serde_json::from_slice(&B64.decode(body).map_err(|_| invalid())?).map_err(|_| invalid())?;
    if claims.op != op {
        return Err(invalid());
    }
    if claims.exp < chrono::Utc::now().timestamp() {
        return Err(Error::Unauthorised("file_token_expired"));
    }
    Ok(claims)
}
