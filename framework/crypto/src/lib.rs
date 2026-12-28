//! Payload encryption: per-request X25519, HKDF-SHA256, AES-256-GCM. Clients hold only the server's public key.
//!
//! Request headers: `x-enc-key` (client ephemeral public key), `x-enc-ts`, `x-enc-nonce`, all base64 except the
//! timestamp. The body is ciphertext; bodyless requests put encrypted query parameters in `x-enc-params`.
//! Keys: HKDF(shared, info "fw request" | "fw response"). Both directions authenticate `METHOD\npath\nts`.
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use fw_core::axum::body::{to_bytes, Body};
use fw_core::axum::extract::{Request, State};
use fw_core::axum::http::{header, HeaderValue, Method, Uri};
use fw_core::axum::middleware::{from_fn_with_state, Next};
use fw_core::axum::response::{IntoResponse, Response};
use fw_core::axum::Router;
use fw_core::{App, Decoded, Error, Result};
use hkdf::Hkdf;
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use x25519_dalek::{PublicKey, StaticSecret};

const WINDOW: i64 = 120;
struct Keys {
    secret: StaticSecret,
    seen: Mutex<HashMap<[u8; 32], i64>>,
    limit: usize,
    routes: Vec<Exposure>,
}

/// (method, path pattern, reached unencrypted)
pub type Exposure = (&'static str, &'static str, bool);

/// A route pattern matches its own path only; `{name}` stands for one segment.
fn matches(pattern: &str, path: &str) -> bool {
    let (mut want, mut got) = (pattern.split('/'), path.split('/'));
    loop {
        match (want.next(), got.next()) {
            (None, None) => return true,
            (Some(w), Some(g)) if w == g || (w.starts_with('{') && !g.is_empty()) => {}
            _ => return false,
        }
    }
}

/// Whether the route the router would pick (same method, fixed segments before `{}` ones) is plain.
fn is_plain(routes: &[Exposure], method: &Method, path: &str) -> bool {
    let method = if method == Method::HEAD { "GET" } else { method.as_str() };
    routes
        .iter()
        .filter(|(m, pattern, _)| *m == method && matches(pattern, path))
        .min_by_key(|(_, pattern, _)| pattern.split('/').map(|s| s.starts_with('{')).collect::<Vec<_>>())
        .is_some_and(|(.., plain)| *plain)
}

fn bad() -> Error {
    Error::BadRequest("could not read encrypted request".into())
}

fn cipher(shared: &[u8], info: &[u8]) -> Result<Aes256Gcm> {
    let mut key = [0u8; 32];
    Hkdf::<Sha256>::new(None, shared)
        .expand(info, &mut key)
        .map_err(|_| bad())?;
    Ok(Aes256Gcm::new(&key.into()))
}

struct Session {
    response: Aes256Gcm,
    aad: String,
}

async fn open(keys: &Keys, req: Request) -> Result<(Request, Session)> {
    let (mut parts, body) = req.into_parts();
    let header = |name: &str| parts.headers.get(name).and_then(|v| v.to_str().ok()).ok_or_else(bad);
    let public: [u8; 32] = B64
        .decode(header("x-enc-key")?)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or_else(bad)?;
    let nonce: [u8; 12] = B64
        .decode(header("x-enc-nonce")?)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or_else(bad)?;
    let ts: i64 = header("x-enc-ts")?.parse().map_err(|_| bad())?;
    let now = chrono::Utc::now().timestamp();
    if (now - ts).abs() > WINDOW {
        return Err(Error::BadRequest("stale request".into()));
    }
    let shared = keys.secret.diffie_hellman(&PublicKey::from(public));
    if !shared.was_contributory() {
        return Err(bad());
    }
    let aad = format!("{}\n{}\n{ts}", parts.method, parts.uri.path());
    let in_params = parts
        .headers
        .get("x-enc-params")
        .map(|v| B64.decode(v.as_bytes()))
        .transpose()
        .map_err(|_| bad())?;
    let raw = to_bytes(body, keys.limit).await.map_err(|_| bad())?;
    let sealed = in_params.as_deref().unwrap_or(&raw);
    let plain = cipher(shared.as_bytes(), b"fw request")?
        .decrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: sealed,
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| bad())?;
    // Recorded only after authentication, so junk cannot fill the replay cache.
    {
        let mut seen = keys.seen.lock().unwrap_or_else(|e| e.into_inner());
        seen.retain(|_, at| now - *at <= 2 * WINDOW);
        if seen.insert(public, now).is_some() {
            return Err(Error::BadRequest("repeated request".into()));
        }
    }
    let body = if in_params.is_some() {
        let query = String::from_utf8(plain).map_err(|_| bad())?;
        let uri = format!("{}?{query}", parts.uri.path());
        parts.uri = uri.parse::<Uri>().map_err(|_| bad())?;
        Body::empty()
    } else {
        parts
            .headers
            .insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
        parts.headers.remove(header::CONTENT_LENGTH);
        Body::from(plain)
    };
    let session = Session {
        response: cipher(shared.as_bytes(), b"fw response")?,
        aad,
    };
    Ok((Request::from_parts(parts, body), session))
}

async fn seal(session: Session, res: Response) -> Result<Response> {
    let (mut parts, body) = res.into_parts();
    let plain = to_bytes(body, usize::MAX)
        .await
        .map_err(|e| Error::Internal(e.to_string()))?;
    let nonce: [u8; 12] = rand::random();
    let sealed = session
        .response
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &plain,
                aad: session.aad.as_bytes(),
            },
        )
        .map_err(|_| Error::Internal("encryption failed".into()))?;
    let nonce = HeaderValue::from_str(&B64.encode(nonce)).map_err(|e| Error::Internal(e.to_string()))?;
    parts.headers.insert("x-enc-nonce", nonce);
    parts.headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    parts.headers.remove(header::CONTENT_LENGTH);
    Ok(Response::from_parts(parts, Body::from(sealed)))
}

async fn layer(State(keys): State<Arc<Keys>>, req: Request, next: Next) -> Response {
    let exempt = req.method() == Method::OPTIONS
        || req.extensions().get::<Decoded>().is_some()
        || is_plain(&keys.routes, req.method(), req.uri().path());
    if exempt {
        return next.run(req).await;
    }
    let (req, session) = match open(&keys, req).await {
        Ok(opened) => opened,
        Err(e) => return e.into_response(),
    };
    let res = next.run(req).await;
    seal(session, res).await.unwrap_or_else(IntoResponse::into_response)
}

/// `ENC_PRIVATE_KEY` is 64 hex characters. Only a debug build may run without it. `routes` says which
/// method and path patterns are reached unencrypted.
pub fn wrap(router: Router, app: &App, routes: Vec<Exposure>) -> Result<Router> {
    let Some(hex_key) = fw_core::config::var("ENC_PRIVATE_KEY") else {
        if cfg!(debug_assertions) {
            tracing::warn!("ENC_PRIVATE_KEY unset: payload encryption is OFF (debug build only)");
            return Ok(router);
        }
        return Err(Error::Internal("ENC_PRIVATE_KEY is not set".into()));
    };
    let bytes: [u8; 32] = hex::decode(hex_key)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| Error::Internal("ENC_PRIVATE_KEY must be 64 hex characters".into()))?;
    let secret = StaticSecret::from(bytes);
    tracing::info!(public_key = %B64.encode(PublicKey::from(&secret).as_bytes()), "payload encryption on");
    let keys = Arc::new(Keys {
        secret,
        seen: Mutex::default(),
        limit: app.cfg.body_limit,
        routes,
    });
    Ok(Router::new()
        .fallback_service(router)
        .layer(from_fn_with_state(keys, layer)))
}
