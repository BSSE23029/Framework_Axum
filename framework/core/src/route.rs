use crate::{Access, App, Ctx, Error, Result};
use axum::extract::DefaultBodyLimit;
use axum::handler::Handler;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{on, MethodFilter, MethodRouter};

pub struct Route {
    pub method: &'static str,
    pub path: &'static str,
    pub handler: MethodRouter<App>,
    /// Called without payload encryption (by browsers, probes or third parties).
    pub plain: bool,
    /// Served when `?version=` is at least this; routes sharing a method and path differ by it.
    pub version: Option<f32>,
    /// Served when `?step=` is this (multistep APIs).
    pub step: Option<u32>,
    /// The only `x-platform` values served; empty means any.
    pub platforms: &'static [&'static str],
    /// What `api!` checks, for the route listing; `None` when the handler checks it itself.
    pub access: Option<Access>,
}

pub(crate) fn filter(method: &str) -> MethodFilter {
    match method {
        "GET" => MethodFilter::GET,
        "POST" => MethodFilter::POST,
        "PUT" => MethodFilter::PUT,
        "PATCH" => MethodFilter::PATCH,
        "DELETE" => MethodFilter::DELETE,
        other => panic!("unsupported method {other}"),
    }
}

impl Route {
    pub fn new<H: Handler<T, App>, T: 'static>(method: &'static str, path: &'static str, handler: H) -> Self {
        Self {
            method,
            path,
            handler: on(filter(method), handler),
            plain: false,
            version: None,
            step: None,
            platforms: &[],
            access: None,
        }
    }

    pub fn access(mut self, access: Access) -> Self {
        self.access = Some(access);
        self
    }

    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    pub fn version(mut self, version: f32) -> Self {
        self.version = Some(version);
        self
    }

    pub fn step(mut self, step: u32) -> Self {
        self.step = Some(step);
        self
    }

    /// Replaces the server-wide body limit, for APIs that take files or must stay small.
    pub fn max_body(mut self, bytes: usize) -> Self {
        self.handler = self.handler.layer(DefaultBodyLimit::max(bytes));
        self
    }
}

/// `{ ok, data }`, plus the renewed token header and any after-commit warning.
pub struct Reply {
    pub body: serde_json::Value,
    status: StatusCode,
    token: Option<String>,
    needs_refresh: bool,
    message: Option<&'static str>,
}

impl Reply {
    pub fn ok<T: serde::Serialize>(data: &T) -> Result<Self> {
        let body = serde_json::json!({ "ok": true, "data": serde_json::to_value(data)? });
        Ok(Self {
            body,
            status: StatusCode::OK,
            token: None,
            needs_refresh: false,
            message: None,
        })
    }
    /// Answers with this `messages` code's text in the caller's language, as `message`.
    pub fn message(mut self, code: &'static str) -> Self {
        self.message = Some(code);
        self
    }
    /// A success other than 200, such as 201 or 202.
    pub fn status(mut self, status: StatusCode) -> Self {
        self.status = status;
        self
    }
    pub fn renewed(mut self, ctx: &Ctx) -> Self {
        self.token = ctx.renewed_token.clone();
        self.needs_refresh = ctx.needs_refresh;
        self
    }
    pub fn follow_up_failed(mut self, error: Error) -> Self {
        tracing::error!(%error, "committed hook failed");
        self.body["warning"] = "saved, but a follow-up step failed".into();
        self
    }
}

pub fn api_reply<T: serde::Serialize>(data: T) -> Result<Reply> {
    Reply::ok(&data)
}

impl IntoResponse for Reply {
    fn into_response(self) -> Response {
        let mut res = (self.status, axum::Json(self.body)).into_response();
        if let Some(v) = self.token.and_then(|t| HeaderValue::from_str(&t).ok()) {
            res.headers_mut().insert("x-new-access-token", v);
        }
        if self.needs_refresh {
            res.headers_mut()
                .insert("x-needs-refresh", HeaderValue::from_static("1"));
        }
        if let Some(code) = self.message {
            res.extensions_mut().insert(crate::locale::Message(code));
        }
        res
    }
}
