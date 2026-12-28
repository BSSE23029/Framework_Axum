//! POST /admin/tenants: create a tenant and make the caller its admin. With a database per tenant,
//! `database_url` names an empty database, migrated once the tenant is saved.
use super::Tenant;
use crate::apis::rbac::tx;
use axum::extract::State;
use fw_core::{validators, App, Error, Incoming, Reply, Result, Route, Tenancy};
use sqlx::{Connection, PgConnection};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct New {
    #[validate(length(max = 100), custom(function = validators::not_blank))]
    name: String,
    parent_id: Option<i64>,
    database_url: Option<String>,
}

/// Migrating drops the foreign keys to `tenants` and `users`, so a database already in use (main,
/// another tenant's) must never be accepted. The URL stays out of the error: it carries a password.
async fn empty_database(url: &str) -> Result<()> {
    let refuse = || Error::BadRequest("database_url must reach an empty database".into());
    let mut db = PgConnection::connect(url).await.map_err(|_| refuse())?;
    let used = sqlx::query_file_scalar!("src/apis/rbac/tenants/create/used.sql")
        .fetch_one(&mut db)
        .await?;
    match used {
        true => Err(refuse()),
        false => Ok(()),
    }
}

async fn create(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, New, _) = tx::begin(&app, &req, "platform.admin").await?;
    let per_database = app.cfg.tenancy == Tenancy::PerDatabase;
    let postgres = input.database_url.as_deref().is_some_and(|u| u.starts_with("postgres"));
    if per_database != input.database_url.is_some() || (per_database && !postgres) {
        return Err(Error::BadRequest(
            "database_url is a postgres URL, needed only with a database per tenant".into(),
        ));
    }
    if let Some(url) = &input.database_url {
        empty_database(url).await?;
    }
    let row = sqlx::query_file_as!(
        Tenant,
        "src/apis/rbac/tenants/create/query.sql",
        input.name,
        input.parent_id,
        input.database_url,
        ctx.user_id
    )
    .fetch_one(&mut *tx)
    .await?;
    let reply = tx::finish(tx, &ctx, "tenant.create", row.id, &row).await?;
    if per_database {
        if let Err(e) = fw_core::migrate::run(&app).await {
            return Ok(reply.follow_up_failed(e));
        }
    }
    Ok(reply)
}

pub fn route() -> Route {
    Route::new("POST", "/admin/tenants", create)
}
