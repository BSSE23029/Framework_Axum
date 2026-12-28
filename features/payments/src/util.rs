//! Signing, comparison, config and reference helpers shared by the gateways and APIs.
use fw_core::{config, Error, Incoming, Result};
use hmac::{Hmac, Mac};
use sha2::{Sha256, Sha512};
use std::collections::BTreeMap;

pub fn hmac_sha256_hex(key: &[u8], msg: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("hmac accepts any key length");
    mac.update(msg);
    hex::encode(mac.finalize().into_bytes())
}

pub fn hmac_sha512_hex(key: &[u8], msg: &[u8]) -> String {
    let mut mac = Hmac::<Sha512>::new_from_slice(key).expect("hmac accepts any key length");
    mac.update(msg);
    hex::encode(mac.finalize().into_bytes())
}

/// Constant-time string equality for signatures and OTP hashes.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Reads a required gateway or service setting; a missing one is NotImplemented, never a fake success.
pub fn need(key: &str, what: &'static str) -> Result<String> {
    config::var(key).ok_or_else(|| {
        tracing::warn!(key, "payment setting missing");
        Error::NotImplemented(what)
    })
}

/// Form-encoded fields from the body, or the query string when there is no body (browser returns).
pub fn form_fields(req: &Incoming) -> Result<BTreeMap<String, String>> {
    let raw = if req.body.is_empty() {
        req.query.as_str()
    } else {
        std::str::from_utf8(&req.body).map_err(|_| Error::BadRequest("body is not utf-8".into()))?
    };
    serde_urlencoded::from_str(raw).map_err(|e| Error::BadRequest(e.to_string()))
}

/// Alphanumeric, so every gateway accepts it: `<tenant><12 random hex>`.
pub fn new_reference(tenant_id: i64) -> String {
    format!("{tenant_id}{:012x}", rand::random::<u64>() & 0xffff_ffff_ffff)
}

pub fn return_url(gateway: &str) -> Result<String> {
    let base = need("PAYMENTS_RETURN_BASE", "payment return URL is not configured")?;
    Ok(format!("{}/payments/return/{gateway}", base.trim_end_matches('/')))
}

/// Amount in major units as the gateways expect it, e.g. 1234 -> "12.34".
pub fn decimal(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}
