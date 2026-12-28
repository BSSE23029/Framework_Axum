//! Off unless both `COMPAT_PLATFORM_KEY` and `COMPAT_SECRET_KEY` are set. Keep it on a local machine:
//! the scheme is AES-ECB with shared keys. These keys never sign tokens.
pub mod cipher;
mod tables;
mod translate;

use fw_core::axum::body::{to_bytes, Body};
use fw_core::axum::extract::{Request, State};
use fw_core::axum::http::{header, request::Parts, HeaderValue, StatusCode, Uri};
use fw_core::axum::middleware::{from_fn_with_state, Next};
use fw_core::axum::response::{IntoResponse, Response};
use fw_core::axum::{Json, Router};
use fw_core::error::Detail;
use fw_core::{config::var, App, Decoded, Error, Result};
use serde_json::{json, Map, Value};
use std::sync::Arc;
use translate::Shape;

struct Legacy {
    app: App,
    platform: String,
    secret: String,
}

struct Call {
    shape: Shape,
    table: Option<&'static tables::Table>,
    /// Inner key, built from the token the request came with even if it is renewed.
    key: String,
}

fn text<'a>(parts: &'a Parts, name: &str) -> Option<&'a str> {
    parts.headers.get(name).and_then(|v| v.to_str().ok())
}

fn bad() -> Error {
    Error::BadRequest("could not read legacy request".into())
}

async fn open(legacy: &Legacy, req: Request) -> Result<std::result::Result<(Request, Call), Request>> {
    let (mut parts, body) = req.into_parts();
    let in_header = text(&parts, "encryptedrequest").map(str::to_owned);
    let is_json = text(&parts, "content-type").is_some_and(|t| t.starts_with("application/json"));
    if in_header.is_none() && (!is_json || text(&parts, "x-client-platform").is_none()) {
        return Ok(Err(Request::from_parts(parts, body)));
    }
    let raw = to_bytes(body, legacy.app.cfg.body_limit).await.map_err(|_| bad())?;
    let wrapped: Option<Value> = serde_json::from_slice(&raw).ok();
    let outer = in_header.or_else(|| wrapped?.get("encryptedRequest")?.as_str().map(str::to_owned));
    let Some(outer) = outer else {
        return Ok(Err(Request::from_parts(parts, Body::from(raw))));
    };
    let token = text(&parts, "accesstoken").map(str::to_owned);
    let key = format!("{}{}", token.as_deref().unwrap_or_default(), legacy.platform);
    let outer = cipher::open(&outer, &legacy.secret).ok_or_else(bad)?;
    let inner = cipher::open(outer["reqData"].as_str().ok_or_else(bad)?, &key).ok_or_else(bad)?;
    let mut fields: Map<String, Value> = inner.as_object().cloned().ok_or_else(bad)?;

    let acting = fields
        .remove("actionPerformerURDD")
        .filter(|v| !v.is_null())
        .map(|v| v.to_string().trim_matches('"').to_owned());
    fields.remove("userId");
    fields.remove("tenantId");
    let query = parts.uri.query().unwrap_or_default();
    let native = translate::request(parts.method.clone(), parts.uri.path(), query, fields);

    let device = text(&parts, "x-client-device-uuid").map(str::to_owned);
    let platform = text(&parts, "x-client-platform").map(str::to_owned);
    let bearer = token.map(|t| format!("Bearer {t}"));
    for (name, value) in [
        ("authorization", bearer),
        ("x-acting-role", acting),
        ("x-device-id", device),
        ("x-platform", platform),
    ] {
        if let Some(v) = value.and_then(|v| HeaderValue::from_str(&v).ok()) {
            parts.headers.insert(name, v);
        }
    }
    let uri = if native.query.is_empty() {
        native.path
    } else {
        format!("{}?{}", native.path, native.query)
    };
    parts.uri = uri.parse::<Uri>().map_err(|_| bad())?;
    parts.method = native.method;
    parts.headers.remove(header::CONTENT_LENGTH);
    // Login step bodies use the client's names; the native OTP API takes `email`, `otp` and device headers.
    if let Some(uid) = native.body.as_ref().and_then(|b| b["device_identifier"].as_str()) {
        parts
            .headers
            .insert("x-device-id", HeaderValue::from_str(uid).map_err(|_| bad())?);
    }
    let body = match native.body {
        Some(value) => {
            parts
                .headers
                .insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    parts.extensions.insert(Decoded);
    Ok(Ok((
        Request::from_parts(parts, body),
        Call {
            shape: native.shape,
            table: native.table,
            key,
        },
    )))
}

fn failure(status: StatusCode, message: &str) -> Response {
    let body = json!({ "success": false, "message": message, "error": { "message": message, "detail": message },
        "meta": { "message": message, "status": status.as_u16() } });
    (status, Json(body)).into_response()
}

async fn seal(legacy: &Legacy, call: Call, res: Response) -> Response {
    let (mut parts, body) = res.into_parts();
    let Ok(raw) = to_bytes(body, usize::MAX).await else {
        return failure(StatusCode::INTERNAL_SERVER_ERROR, "internal error");
    };
    let native: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    if !parts.status.is_success() {
        let message = native["error"]["message"].as_str().unwrap_or("request failed");
        let mut res = failure(parts.status, message);
        // The error log reads this further out.
        if let Some(detail) = parts.extensions.remove::<Detail>() {
            res.extensions_mut().insert(detail);
        }
        return res;
    }
    let mut data = native["data"].clone();
    // The client wants the whole profile with its tokens at login.
    if call.shape == Shape::Signed {
        if let Some(user_id) = data["user_id"].as_i64() {
            let found = sqlx::query_file_scalar!("src/apis/session/profile/query.sql", user_id)
                .fetch_one(&legacy.app.main)
                .await;
            match found {
                Ok(mut profile) => {
                    profile["access_token"] = data["access_token"].clone();
                    profile["refresh_token"] = data["refresh_token"].clone();
                    data = profile;
                }
                Err(e) => return Error::from(e).into_response(),
            }
        }
    }
    if let Some(token) = parts.headers.remove("x-new-access-token") {
        parts.headers.insert("x-new-accesstoken", token);
    }
    let message = native["message"].as_str().unwrap_or("Successful").to_owned();
    let payload = cipher::seal(&translate::data(call.shape, call.table, data), &call.key);
    let body = json!({ "success": true, "data": payload, "meta": { "message": message, "status": 200 } });
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(body.to_string()))
}

async fn layer(State(legacy): State<Arc<Legacy>>, req: Request, next: Next) -> Response {
    match open(&legacy, req).await {
        Ok(Ok((req, call))) => {
            let res = next.run(req).await;
            seal(&legacy, call, res).await
        }
        Ok(Err(native)) => next.run(native).await,
        Err(e) => failure(e.status(), &e.to_string()),
    }
}

pub fn wrap(router: Router, app: &App) -> Result<Router> {
    let (Some(platform), Some(secret)) = (var("COMPAT_PLATFORM_KEY"), var("COMPAT_SECRET_KEY")) else {
        return Ok(router);
    };
    if secret == app.cfg.jwt_secret || platform == app.cfg.jwt_secret {
        return Err(Error::Internal("compat keys must differ from JWT_SECRET".into()));
    }
    tracing::warn!("Node compatibility is ON: weak encryption, local use only");
    let legacy = Arc::new(Legacy {
        app: app.clone(),
        platform,
        secret,
    });
    Ok(Router::new()
        .fallback_service(router)
        .layer(from_fn_with_state(legacy, layer)))
}
