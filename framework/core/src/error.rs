use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use sqlx::postgres::PgDatabaseError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Unauthorised(&'static str),
    #[error("permission denied")]
    Forbidden,
    #[error("not found")]
    NotFound,
    #[error("already exists")]
    Conflict,
    #[error("too many requests")]
    RateLimited,
    #[error("not implemented: {0}")]
    NotImplemented(&'static str),
    #[error("{0}")]
    Upstream(String),
    #[error("{0}")]
    Internal(String),
    /// Any other status, with its code and a message safe to show.
    #[error("{2}")]
    Custom(StatusCode, &'static str, String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::BadRequest(_) => "bad_request",
            Error::Unauthorised(reason) => reason,
            Error::Forbidden => "forbidden",
            Error::NotFound => "not_found",
            Error::Conflict => "conflict",
            Error::RateLimited => "rate_limited",
            Error::NotImplemented(_) => "not_implemented",
            Error::Upstream(_) => "upstream_failed",
            Error::Internal(_) => "internal",
            Error::Custom(_, code, _) => code,
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Error::BadRequest(_) => StatusCode::BAD_REQUEST,
            Error::Unauthorised(_) => StatusCode::UNAUTHORIZED,
            Error::Forbidden => StatusCode::FORBIDDEN,
            Error::NotFound => StatusCode::NOT_FOUND,
            Error::Conflict => StatusCode::CONFLICT,
            Error::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Error::NotImplemented(_) => StatusCode::NOT_IMPLEMENTED,
            Error::Upstream(_) => StatusCode::BAD_GATEWAY,
            Error::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Error::Custom(status, ..) => *status,
        }
    }
}

/// Internal detail travels to the log layer in an extension and never reaches the client.
#[derive(Clone)]
pub struct Detail(pub &'static str, pub String);

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let public = match &self {
            Error::Internal(_) => "internal error".to_owned(),
            Error::Upstream(_) => "upstream service failed".to_owned(),
            other => other.to_string(),
        };
        let body = serde_json::json!({ "ok": false, "error": { "code": self.code(), "message": public } });
        let mut res = (self.status(), axum::Json(body)).into_response();
        res.extensions_mut().insert(Detail(self.code(), self.to_string()));
        res
    }
}

/// Column names from Postgres' `Key (a, b)=(..)`; the values stay out of the message.
fn key_of(detail: Option<&str>) -> &str {
    detail
        .and_then(|d| d.split_once("Key (")?.1.split_once(")="))
        .map_or("value", |(columns, _)| columns)
}

/// What the caller got wrong, told from the constraint that refused it.
fn refused(e: &PgDatabaseError) -> Option<Error> {
    let bad = |message: String| Error::BadRequest(message);
    let conflict = |message: String| Error::Custom(StatusCode::CONFLICT, "conflict", message);
    let key = key_of(e.detail());
    Some(match e.code() {
        "23505" => conflict(format!("{key} already exists")),
        "23503" if e.detail().is_some_and(|d| d.contains("still referenced")) => {
            conflict(format!("{key} is still in use"))
        }
        "23503" => bad(format!("{key} does not refer to an existing record")),
        "23502" => bad(format!("{} is required", e.column().unwrap_or("value"))),
        "23514" => bad("value is not allowed".into()),
        "22001" => bad("value is too long".into()),
        // The rest of class 22: a value that does not fit its type.
        code if code.starts_with("22") => bad("invalid value".into()),
        _ => return None,
    })
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        let client = match &e {
            sqlx::Error::RowNotFound => Some(Error::NotFound),
            sqlx::Error::Database(d) => d.try_downcast_ref::<PgDatabaseError>().and_then(refused),
            _ => None,
        };
        client.unwrap_or_else(|| Error::Internal(e.to_string()))
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Internal(e.to_string())
    }
}
impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Error::Upstream(e.without_url().to_string())
    }
}
