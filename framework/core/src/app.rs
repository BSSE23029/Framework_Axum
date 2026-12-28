use crate::email::{Dns, MailDomains};
use crate::locale::Translator;
use crate::realtime::Realtime;
use crate::storage::{LocalStorage, Storage};
use crate::{Config, Ctx, Result, Tenancy};
use sqlx::{postgres::PgPoolOptions, PgPool};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct App {
    pub cfg: Arc<Config>,
    pub main: PgPool,
    pub security: PgPool,
    pub http: reqwest::Client,
    pub storage: Arc<dyn Storage>,
    pub mail_domains: Arc<dyn MailDomains>,
    pub realtime: Realtime,
    pub translator: Option<Arc<dyn Translator>>,
    tenants: Arc<RwLock<HashMap<i64, PgPool>>>,
}

impl App {
    pub async fn connect(cfg: Config) -> Result<Self> {
        let pool = |url: String| async move { PgPoolOptions::new().max_connections(10).connect(&url).await };
        let main = pool(cfg.database_url.clone()).await?;
        let security = pool(cfg.security_database_url.clone()).await?;
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()?;
        Ok(Self {
            cfg: Arc::new(cfg),
            main,
            security,
            http,
            storage: Arc::new(LocalStorage::from_env()),
            mail_domains: Arc::new(Dns),
            realtime: Realtime::default(),
            translator: None,
            tenants: Arc::default(),
        })
    }

    pub fn with_storage(mut self, storage: Arc<dyn Storage>) -> Self {
        self.storage = storage;
        self
    }

    pub fn with_mail_domains(mut self, domains: Arc<dyn MailDomains>) -> Self {
        self.mail_domains = domains;
        self
    }

    pub fn with_translator(mut self, translator: Arc<dyn Translator>) -> Self {
        self.translator = Some(translator);
        self
    }

    /// Records a failure nobody is waiting for, in the log and in `crash_log`.
    pub async fn crash(&self, detail: &str) {
        tracing::error!(detail, "crash");
        let insert = sqlx::query("insert into crash_log (detail) values ($1)").bind(detail);
        if let Err(e) = insert.execute(&self.security).await {
            tracing::warn!(%e, "crash log failed");
        }
    }

    /// The pool an API's business query runs on. Auth tables always live in `main`.
    pub async fn db(&self, ctx: &Ctx) -> Result<PgPool> {
        if self.cfg.tenancy != Tenancy::PerDatabase || ctx.user_id == 0 {
            return Ok(self.main.clone());
        }
        if let Some(pool) = self.tenants.read().await.get(&ctx.tenant_id) {
            return Ok(pool.clone());
        }
        let url: Option<String> = sqlx::query_scalar("select database_url from tenants where id = $1")
            .bind(ctx.tenant_id)
            .fetch_one(&self.main)
            .await?;
        // A tenant without its own database must not fall through to the shared one.
        let url = url.ok_or_else(|| crate::Error::Internal("tenant has no database".into()))?;
        let pool = PgPoolOptions::new().max_connections(5).connect(&url).await?;
        self.tenants.write().await.insert(ctx.tenant_id, pool.clone());
        Ok(pool)
    }
}
