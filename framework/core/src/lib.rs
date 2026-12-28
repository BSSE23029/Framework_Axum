//! Framework core: request context, access gate, errors, replies and the request layers.
pub mod access;
pub mod app;
pub mod audit;
pub mod auth;
pub mod config;
pub mod email;
pub mod error;
pub mod layers;
pub mod list;
pub mod locale;
pub mod migrate;
pub mod realtime;
pub mod redact;
pub mod request;
pub mod route;
pub mod rules;
pub mod schedule;
pub mod scope;
pub mod storage;
pub mod validators;

pub use access::{authorise, Access, Ctx};
pub use app::App;
pub use config::{Config, Tenancy};
pub use error::{Error, Result};
pub use fw_macros::api;
pub use request::Incoming;
pub use route::{api_reply, Reply, Route};
/// The connection handed to `api!` hooks and transaction handlers.
pub type Db = sqlx::PgConnection;
pub use {axum, sqlx};

/// Set on a request by a trusted outer adapter that already decrypted it; clients cannot set extensions.
#[derive(Clone, Copy)]
pub struct Decoded;
