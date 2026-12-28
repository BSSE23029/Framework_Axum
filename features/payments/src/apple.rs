//! Apple subscriptions: App Store Server API calls (ES256 JWT from the .p8 key) and JWS checks for
//! the signed transactions and notifications it returns.
use base64::{engine::general_purpose::STANDARD, engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::Utc;
use fw_core::{config, Error, Result};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use ring::signature;
use serde_json::Value;
use x509_parser::prelude::{FromDer, X509Certificate};
use x509_parser::time::ASN1Time;

/// Apple Root CA - G3, pinned: the x5c chain of every signed payload must end in this certificate.
const ROOT_G3: &[u8] = include_bytes!("../certs/AppleRootCA-G3.cer");

fn bad(e: impl std::fmt::Display) -> Error {
    Error::BadRequest(format!("apple payload rejected: {e}"))
}

fn bundle_id() -> Result<String> {
    crate::util::need("APPLE_BUNDLE_ID", "Apple subscriptions are not configured")
}

fn api_token() -> Result<String> {
    let what = "Apple subscriptions are not configured";
    #[derive(serde::Serialize)]
    struct Claims {
        iss: String,
        iat: i64,
        exp: i64,
        aud: &'static str,
        bid: String,
    }
    let mut header = Header::new(Algorithm::ES256);
    header.kid = Some(crate::util::need("APPLE_KEY_ID", what)?);
    let now = Utc::now().timestamp();
    let claims = Claims {
        iss: crate::util::need("APPLE_ISSUER_ID", what)?,
        iat: now,
        exp: now + 1800,
        aud: "appstoreconnect-v1",
        bid: bundle_id()?,
    };
    let key = EncodingKey::from_ec_pem(
        crate::util::need("APPLE_PRIVATE_KEY", what)?
            .replace("\\n", "\n")
            .as_bytes(),
    )
    .map_err(|e| Error::Internal(e.to_string()))?;
    jsonwebtoken::encode(&header, &claims, &key).map_err(|e| Error::Internal(e.to_string()))
}

/// The payload must name this app.
pub fn same_app(bundle: &Value) -> Result<()> {
    if bundle.as_str() != Some(bundle_id()?.as_str()) {
        return Err(Error::BadRequest("transaction does not belong to this app".into()));
    }
    Ok(())
}

/// Fetches one transaction from Apple and returns its verified claims.
pub async fn transaction(app: &fw_core::App, transaction_id: &str) -> Result<Value> {
    let base = config::var("APPLE_API_BASE").unwrap_or_else(|| "https://api.storekit.itunes.apple.com".into());
    let res = app
        .http
        .get(format!("{base}/inApps/v1/transactions/{transaction_id}"))
        .bearer_auth(api_token()?)
        .send()
        .await?;
    if !res.status().is_success() {
        return Err(Error::Upstream(format!("apple returned {}", res.status())));
    }
    let body: Value = res.json().await?;
    let jws = body["signedTransactionInfo"]
        .as_str()
        .ok_or_else(|| Error::Upstream("apple gave no transaction".into()))?;
    verify_jws(jws)
}

/// Verifies an Apple JWS: ES256 by the leaf key over a signed, in-date chain ending in the pinned root.
pub fn verify_jws(token: &str) -> Result<Value> {
    verify_against(token, ROOT_G3, Utc::now().timestamp())
}

/// Marker extensions Apple puts on App Store signing certificates; other certificates under the same
/// root must not be able to sign payments.
const LEAF_MARKER: &str = "1.2.840.113635.100.6.11.1";
const INTERMEDIATE_MARKER: &str = "1.2.840.113635.100.6.2.1";

fn marked(cert: &X509Certificate, oid: &str) -> bool {
    cert.extensions().iter().any(|e| e.oid.to_id_string() == oid)
}

fn signed_by(cert: &X509Certificate, issuer: &X509Certificate) -> bool {
    let key = issuer.public_key().subject_public_key.data.as_ref();
    let algorithm = match (cert.signature_algorithm.algorithm.to_id_string().as_str(), key.len()) {
        ("1.2.840.10045.4.3.2", 65) => &signature::ECDSA_P256_SHA256_ASN1,
        ("1.2.840.10045.4.3.3", 65) => &signature::ECDSA_P256_SHA384_ASN1,
        ("1.2.840.10045.4.3.2", 97) => &signature::ECDSA_P384_SHA256_ASN1,
        ("1.2.840.10045.4.3.3", 97) => &signature::ECDSA_P384_SHA384_ASN1,
        _ => return false,
    };
    cert.issuer().as_raw() == issuer.subject().as_raw()
        && signature::UnparsedPublicKey::new(algorithm, key)
            .verify(cert.tbs_certificate.as_ref(), cert.signature_value.data.as_ref())
            .is_ok()
}

fn verify_against(token: &str, pinned: &[u8], at: i64) -> Result<Value> {
    let header = jsonwebtoken::decode_header(token).map_err(bad)?;
    if header.alg != Algorithm::ES256 {
        return Err(bad("alg is not ES256"));
    }
    let chain = header.x5c.ok_or_else(|| bad("no x5c chain"))?;
    if chain.len() != 3 {
        return Err(bad("x5c chain must have leaf, intermediate and root"));
    }
    let certs: Vec<Vec<u8>> = chain
        .iter()
        .map(|c| STANDARD.decode(c))
        .collect::<std::result::Result<_, _>>()
        .map_err(bad)?;
    if certs[2] != pinned {
        return Err(bad("chain does not end in the pinned Apple root"));
    }
    let (_, leaf) = X509Certificate::from_der(&certs[0]).map_err(bad)?;
    let (_, inter) = X509Certificate::from_der(&certs[1]).map_err(bad)?;
    let (_, root) = X509Certificate::from_der(&certs[2]).map_err(bad)?;
    let at = ASN1Time::from_timestamp(at).map_err(bad)?;
    if ![&leaf, &inter, &root].iter().all(|c| c.validity().is_valid_at(at)) {
        return Err(bad("certificate is not in date"));
    }
    if !signed_by(&leaf, &inter) || !signed_by(&inter, &root) {
        return Err(bad("certificate chain is not signed by the pinned root"));
    }
    let is_ca = inter.basic_constraints().ok().flatten().is_some_and(|b| b.value.ca);
    if !is_ca || !marked(&inter, INTERMEDIATE_MARKER) || !marked(&leaf, LEAF_MARKER) {
        return Err(bad("certificates are not App Store signing certificates"));
    }
    let point = leaf.public_key().subject_public_key.data.as_ref();
    if point.len() != 65 || point[0] != 4 {
        return Err(bad("leaf key is not an uncompressed P-256 point"));
    }
    let key = DecodingKey::from_ec_components(
        &URL_SAFE_NO_PAD.encode(&point[1..33]),
        &URL_SAFE_NO_PAD.encode(&point[33..65]),
    )
    .map_err(bad)?;
    let mut validation = Validation::new(Algorithm::ES256);
    validation.validate_exp = false;
    validation.validate_aud = false;
    validation.required_spec_claims.clear();
    jsonwebtoken::decode::<Value>(token, &key, &validation)
        .map(|d| d.claims)
        .map_err(bad)
}

#[cfg(test)]
#[path = "apple_test.rs"]
mod tests;
