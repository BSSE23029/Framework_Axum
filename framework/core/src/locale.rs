//! The `messages` table in the caller's language: error texts by code, and the success message an API names.
use crate::{error::Detail, App};
use async_trait::async_trait;
use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap};
use axum::middleware::Next;
use axum::response::Response;

/// The success message a reply asked for.
#[derive(Clone, Copy)]
pub struct Message(pub &'static str);

/// Machine translation for `translate-all`. None is wired in; `App::with_translator` plugs one in.
#[async_trait]
pub trait Translator: Send + Sync {
    /// One translation per text, in the same order.
    async fn translate(&self, texts: &[String], language: &str) -> crate::Result<Vec<String>>;
}

/// `?language_code=` (Node's parameter), else the first `Accept-Language` tag; only the primary subtag.
pub fn language(query: &str, headers: &HeaderMap) -> Option<String> {
    let asked = query.split('&').find_map(|pair| pair.strip_prefix("language_code="));
    let header = || headers.get(header::ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok());
    let tag = asked.filter(|v| !v.is_empty()).or_else(header)?;
    let primary = tag.split([',', '-', ';']).next()?.trim().to_lowercase();
    (!primary.is_empty()).then_some(primary)
}

pub async fn translate(State(app): State<App>, req: Request, next: Next) -> Response {
    let language = language(req.uri().query().unwrap_or_default(), req.headers());
    let res = next.run(req).await;
    let error = res.extensions().get::<Detail>().map(|d| d.0);
    let success = res.extensions().get::<Message>().map(|m| m.0);
    // An error without a language keeps its built-in text.
    let Some(code) = success.or(error.filter(|_| language.is_some())) else {
        return res;
    };
    let found = sqlx::query_file_scalar!("src/sql/message.sql", code, language.as_deref().unwrap_or("en"))
        .fetch_optional(&app.main)
        .await;
    let Ok(Some(message)) = found else {
        return res;
    };
    let (mut parts, body) = res.into_parts();
    let body = if success.is_some() {
        let Ok(raw) = to_bytes(body, usize::MAX).await else {
            return Response::from_parts(parts, Body::empty());
        };
        match serde_json::from_slice::<serde_json::Value>(&raw) {
            Ok(mut value) => {
                value["message"] = message.into();
                value.to_string().into()
            }
            Err(_) => Body::from(raw),
        }
    } else {
        Body::from(serde_json::json!({ "ok": false, "error": { "code": code, "message": message } }).to_string())
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, body)
}
