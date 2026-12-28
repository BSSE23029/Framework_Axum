//! Applies `migrations/` at boot when `MIGRATE=1`, including every tenant database.
use crate::{App, Error, Result, Tenancy};
use sqlx::{postgres::PgPoolOptions, PgPool};

async fn apply(mut migrator: sqlx::migrate::Migrator, pool: &PgPool) -> Result<()> {
    migrator.set_ignore_missing(true);
    migrator
        .run(pool)
        .await
        .map_err(|e| Error::Internal(format!("migration failed: {e}")))
}

/// Tenants and users live in the main database only, so a tenant database cannot reference them.
async fn detach(pool: &PgPool) -> Result<()> {
    let drops: Vec<String> = sqlx::query_scalar(include_str!("sql/tenant_foreign_keys.sql"))
        .fetch_all(pool)
        .await?;
    for drop in drops {
        sqlx::query(&drop).execute(pool).await?;
    }
    Ok(())
}

pub async fn run(app: &App) -> Result<()> {
    apply(sqlx::migrate!("../../migrations/main"), &app.main).await?;
    apply(sqlx::migrate!("../../migrations/security"), &app.security).await?;
    if app.cfg.tenancy == Tenancy::PerDatabase {
        let urls: Vec<String> = sqlx::query_scalar("select database_url from tenants where database_url is not null")
            .fetch_all(&app.main)
            .await?;
        for url in urls {
            let pool = PgPoolOptions::new().max_connections(1).connect(&url).await?;
            apply(sqlx::migrate!("../../migrations/main"), &pool).await?;
            detach(&pool).await?;
        }
    }
    Ok(())
}

#[derive(serde::Serialize)]
pub struct Migration {
    pub version: i64,
    pub description: String,
    pub applied: bool,
    /// The file was edited after it ran.
    pub changed: bool,
}

#[derive(serde::Serialize)]
pub struct Database {
    pub database: String,
    pub migrations: Vec<Migration>,
}

async fn compare(migrator: sqlx::migrate::Migrator, pool: &PgPool, database: String) -> Result<Database> {
    let ran: Vec<(i64, Vec<u8>)> = sqlx::query_as("select version, checksum from _sqlx_migrations where success")
        .fetch_all(pool)
        .await?;
    let migrations = migrator
        .iter()
        .map(|m| {
            let found = ran.iter().find(|(v, _)| *v == m.version);
            Migration {
                version: m.version,
                description: m.description.to_string(),
                applied: found.is_some(),
                changed: found.is_some_and(|(_, sum)| sum.as_slice() != m.checksum.as_ref()),
            }
        })
        .collect();
    Ok(Database { database, migrations })
}

/// The shipped migrations against what each database has run.
pub async fn status(app: &App) -> Result<Vec<Database>> {
    let main = || sqlx::migrate!("../../migrations/main");
    let mut out = vec![
        compare(main(), &app.main, "main".into()).await?,
        compare(
            sqlx::migrate!("../../migrations/security"),
            &app.security,
            "security".into(),
        )
        .await?,
    ];
    if app.cfg.tenancy == Tenancy::PerDatabase {
        let tenants: Vec<(i64, String)> =
            sqlx::query_as("select id, database_url from tenants where database_url is not null order by id")
                .fetch_all(&app.main)
                .await?;
        for (id, url) in tenants {
            let pool = PgPoolOptions::new().max_connections(1).connect(&url).await?;
            out.push(compare(main(), &pool, format!("tenant-{id}")).await?);
        }
    }
    Ok(out)
}
