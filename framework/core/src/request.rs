//! One extractor for headers plus input merged from path, query string and JSON body.
use crate::{Error, Result};
use axum::body::Bytes;
use axum::extract::{FromRequest, FromRequestParts, Multipart, RawPathParams, Request};
use axum::http::{header::CONTENT_TYPE, HeaderMap, Method};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::sync::{Arc, Mutex};
use validator::Validate;

/// What the request log learns from further in: who called and with what (redacted).
#[derive(Clone, Default)]
pub struct Trace(Arc<Mutex<Seen>>);

#[derive(Clone, Default)]
pub struct Seen {
    pub user_id: Option<i64>,
    pub tenant_id: Option<i64>,
    pub payload: Option<Value>,
}

impl Trace {
    fn with(&self, change: impl FnOnce(&mut Seen)) {
        change(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()));
    }
    pub fn seen(&self) -> Seen {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub(crate) fn identify(&self, user_id: i64, tenant_id: Option<i64>) {
        self.with(|s| (s.user_id, s.tenant_id) = (Some(user_id), tenant_id));
    }
}

/// Larger bodies are noted by size only.
const LOGGED_BYTES: usize = 8 * 1024;

fn loggable(body: &[u8], query: &str) -> Option<Value> {
    let mut value = if body.len() > LOGGED_BYTES || query.len() > LOGGED_BYTES {
        serde_json::json!({ "bytes": body.len().max(query.len()) })
    } else if body.is_empty() {
        let pairs: Map<String, Value> = serde_urlencoded::from_str::<Vec<(String, String)>>(query)
            .ok()?
            .into_iter()
            .map(|(k, v)| (k, v.into()))
            .collect();
        (!pairs.is_empty()).then_some(Value::Object(pairs))?
    } else {
        serde_json::from_slice(body).ok()?
    };
    crate::redact::payload(&mut value);
    Some(value)
}

/// One file of a multipart request.
pub struct Upload {
    pub field: String,
    pub file_name: String,
    pub content_type: String,
    pub bytes: Bytes,
}

impl std::fmt::Debug for Upload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Upload({}, {} bytes)", self.file_name, self.bytes.len())
    }
}

/// The text fields and the files of a `multipart/form-data` body.
async fn multipart(req: Request) -> Result<(Vec<(String, String)>, Vec<Upload>)> {
    let bad = |e: &dyn std::fmt::Display| Error::BadRequest(e.to_string());
    let mut parts = Multipart::from_request(req, &()).await.map_err(|e| bad(&e))?;
    let (mut fields, mut files) = (Vec::new(), Vec::new());
    while let Some(part) = parts.next_field().await.map_err(|e| bad(&e))? {
        let field = part.name().unwrap_or_default().to_owned();
        match part.file_name().map(str::to_owned) {
            Some(file_name) => {
                let content_type = part.content_type().unwrap_or("application/octet-stream").to_owned();
                let bytes = part.bytes().await.map_err(|e| bad(&e))?;
                files.push(Upload {
                    field,
                    file_name,
                    content_type,
                    bytes,
                });
            }
            None => fields.push((field, part.text().await.map_err(|e| bad(&e))?)),
        }
    }
    Ok((fields, files))
}

pub struct Incoming {
    pub trace: Trace,
    pub method: Method,
    pub path: String,
    pub headers: HeaderMap,
    pub params: Vec<(String, String)>,
    pub query: String,
    /// Empty for a multipart request, which fills `form` and `files`.
    pub body: Bytes,
    pub form: Vec<(String, String)>,
    pub files: Arc<Vec<Upload>>,
}

impl Incoming {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }

    pub fn input<T: DeserializeOwned + Validate>(&self) -> Result<T> {
        let bad = |e: &dyn std::fmt::Display| Error::BadRequest(e.to_string());
        let value: T = if self.body.is_empty() {
            // urlencoded lets numeric and boolean fields parse from strings.
            let mut all: Vec<(String, String)> = serde_urlencoded::from_str(&self.query).map_err(|e| bad(&e))?;
            all.retain(|(k, _)| !self.form.iter().any(|(f, _)| f == k));
            all.extend(self.form.iter().cloned());
            all.retain(|(k, _)| !self.params.iter().any(|(p, _)| p == k));
            all.extend(self.params.iter().cloned());
            let joined = serde_urlencoded::to_string(&all).map_err(|e| bad(&e))?;
            serde_urlencoded::from_str(&joined).map_err(|e| bad(&e))?
        } else {
            let mut map: Map<String, Value> = serde_json::from_slice(&self.body).map_err(|e| bad(&e))?;
            for (k, v) in &self.params {
                let v = v
                    .parse::<i64>()
                    .map(Value::from)
                    .unwrap_or_else(|_| Value::from(v.clone()));
                map.insert(k.clone(), v);
            }
            serde_json::from_value(Value::Object(map)).map_err(|e| bad(&e))?
        };
        value.validate().map_err(|e| bad(&e))?;
        Ok(value)
    }
}

impl<S: Send + Sync> FromRequest<S> for Incoming {
    type Rejection = Error;

    async fn from_request(req: Request, state: &S) -> Result<Self> {
        let (mut parts, body) = req.into_parts();
        let params = RawPathParams::from_request_parts(&mut parts, state)
            .await
            .map(|p| p.iter().map(|(k, v)| (k.to_owned(), v.to_owned())).collect())
            .unwrap_or_default();
        let method = parts.method.clone();
        let path = parts.uri.path().to_owned();
        let query = parts.uri.query().unwrap_or_default().to_owned();
        let headers = parts.headers.clone();
        let trace = parts.extensions.get::<Trace>().cloned();
        // These end up in the database and in the logs.
        for name in ["x-device-id", "x-platform"] {
            let ok = |v: &str| (1..=128).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_graphic());
            if headers.get(name).is_some_and(|v| !v.to_str().is_ok_and(ok)) {
                return Err(Error::BadRequest(format!("{name} is not a valid value")));
            }
        }
        // The extensions carry the route's body limit, so the copy read as multipart keeps it.
        let extensions = parts.extensions.clone();
        let mut body = Bytes::from_request(Request::from_parts(parts, body), state)
            .await
            .map_err(|_| Error::BadRequest("body too large or unreadable".into()))?;
        let (mut form, mut files) = (Vec::new(), Vec::new());
        let content_type = headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok());
        if content_type.is_some_and(|v| v.starts_with("multipart/form-data")) {
            let mut copy = Request::new(axum::body::Body::from(std::mem::take(&mut body)));
            *copy.headers_mut() = headers.clone();
            *copy.extensions_mut() = extensions;
            (form, files) = multipart(copy).await?;
        }
        let trace = trace.unwrap_or_default();
        let mut payload = loggable(&body, &query);
        if !form.is_empty() || !files.is_empty() {
            let mut seen: Map<String, Value> = form.iter().map(|(k, v)| (k.clone(), v.clone().into())).collect();
            let names: Vec<&str> = files.iter().map(|f| f.file_name.as_str()).collect();
            seen.insert("files".into(), names.into());
            let mut seen = Value::Object(seen);
            crate::redact::payload(&mut seen);
            payload = Some(seen);
        }
        trace.with(|s| s.payload = payload);
        Ok(Self {
            trace,
            method,
            path,
            headers,
            params,
            query,
            body,
            form,
            files: Arc::new(files),
        })
    }
}
