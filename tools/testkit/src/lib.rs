//! Test harness: scratch `fwtest_*` databases with every migration, the full router, and two tenants.
use axum::body::{to_bytes, Body};
use axum::extract::ConnectInfo;
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::Router;
use fw_core::{auth::start_session, App, Config, Route, Tenancy};
use serde_json::Value;
use sqlx::{Connection, PgConnection};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tower::ServiceExt;

pub const DEVICE: &str = "test-device";

/// The `DATABASE_URL` of `.env`; only used to create and drop the scratch databases.
fn server_url() -> String {
    std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        let env = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.env")).expect(".env");
        env.lines()
            .find_map(|l| l.strip_prefix("DATABASE_URL="))
            .expect("DATABASE_URL in .env")
            .to_owned()
    })
}

fn url_of(database: &str) -> String {
    let base = server_url();
    format!("{}/{database}", base.rsplit_once('/').expect("database url").0)
}

/// Scratch databases, dropped when the test ends, also after a failed assertion.
#[derive(Default)]
pub struct Scratch(Vec<String>);

impl Scratch {
    pub async fn create(&mut self, suffix: &str) -> String {
        // FWTEST_PREFIX keeps one checkout's scratch databases apart from another's.
        let prefix = std::env::var("FWTEST_PREFIX").unwrap_or_default();
        let name = format!("fwtest_{prefix}{}_{suffix}", uuid::Uuid::new_v4().simple());
        let mut admin = PgConnection::connect(&server_url()).await.expect("connect");
        sqlx::query(&format!("create database {name}"))
            .execute(&mut admin)
            .await
            .expect("create database");
        self.0.push(name.clone());
        url_of(&name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let names = std::mem::take(&mut self.0);
        let thread = std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().expect("runtime");
            rt.block_on(async {
                let mut admin = PgConnection::connect(&server_url()).await.expect("connect");
                for name in names {
                    let sql = format!("drop database if exists {name} with (force)");
                    let _ = sqlx::query(&sql).execute(&mut admin).await;
                }
            });
        });
        let _ = thread.join();
    }
}

/// No DNS in tests: every domain takes mail except `*.invalid`.
struct Domains;

#[async_trait::async_trait]
impl fw_core::email::MailDomains for Domains {
    async fn accepts_mail(&self, domain: &str) -> bool {
        !domain.ends_with(".invalid")
    }
}

pub struct Env {
    pub app: App,
    pub router: Router,
    pub scratch: Scratch,
}

pub struct Response {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

pub async fn config(scratch: &mut Scratch) -> Config {
    Config {
        bind: "127.0.0.1:0".into(),
        database_url: scratch.create("main").await,
        security_database_url: scratch.create("sec").await,
        jwt_secret: "test-secret-test-secret-test-secret".into(),
        tenancy: Tenancy::Shared,
        rate_per_minute: 100_000,
        body_limit: 1024 * 1024,
        cors_origins: Vec::new(),
        trusted_proxies: Vec::new(),
    }
}

impl Env {
    pub async fn new() -> Self {
        Self::with(|_| {}, Vec::new()).await
    }

    /// `change` edits the config before the app starts; `own` adds test routes.
    pub async fn with(change: impl FnOnce(&mut Config), own: Vec<Route>) -> Self {
        let mut scratch = Scratch::default();
        let mut cfg = config(&mut scratch).await;
        change(&mut cfg);
        let app = App::connect(cfg).await.expect("connect");
        let app = app.with_mail_domains(std::sync::Arc::new(Domains));
        fw_core::migrate::run(&app).await.expect("migrate");
        sqlx::query("insert into tenants (name) values ('second')")
            .execute(&app.main)
            .await
            .expect("second tenant");
        let router = fw_server::router(&app, own).expect("router");
        Self { app, router, scratch }
    }

    pub async fn sql(&self, sql: &str) {
        sqlx::raw_sql(sql).execute(&self.app.main).await.expect("sql");
    }

    pub async fn value<T>(&self, sql: &str) -> T
    where
        T: for<'r> sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres> + Send + Unpin,
    {
        sqlx::query_scalar(sql).fetch_one(&self.app.main).await.expect("value")
    }

    /// A user with these roles in one tenant, signed in on `DEVICE`. Returns (user id, token).
    pub async fn user(&self, name: &str, tenant: i64, roles: &[&str]) -> (i64, String) {
        let id: i64 = sqlx::query_scalar("insert into users (email) values ($1) returning id")
            .bind(format!("dev.by.raza+{name}@gmail.com"))
            .fetch_one(&self.app.main)
            .await
            .expect("user");
        for role in roles {
            sqlx::query(
                "insert into user_roles (user_id, role_id, tenant_id) select $1, id, $2 from roles where name = $3",
            )
            .bind(id)
            .bind(tenant)
            .bind(role)
            .execute(&self.app.main)
            .await
            .expect("role");
        }
        (id, self.token(id).await)
    }

    pub async fn token(&self, user_id: i64) -> String {
        let session = start_session(&self.app, user_id, DEVICE, "web").await.expect("session");
        session["access_token"].as_str().expect("token").to_owned()
    }

    pub async fn call(&self, method: &str, path: &str, token: &str, body: Value) -> Response {
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .header("x-device-id", DEVICE)
            .header("x-platform", "web");
        if !token.is_empty() {
            req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let body = if body.is_null() {
            Body::empty()
        } else {
            req = req.header(header::CONTENT_TYPE, "application/json");
            Body::from(body.to_string())
        };
        self.send(req.body(body).expect("request")).await
    }

    pub async fn send(&self, mut req: Request<Body>) -> Response {
        if req.extensions().get::<ConnectInfo<SocketAddr>>().is_none() {
            let peer: SocketAddr = "127.0.0.1:40000".parse().expect("peer");
            req.extensions_mut().insert(ConnectInfo(peer));
        }
        let res = self.router.clone().oneshot(req).await.expect("response");
        let (parts, body) = res.into_parts();
        let raw = to_bytes(body, usize::MAX).await.expect("body");
        let body =
            serde_json::from_slice(&raw).unwrap_or_else(|_| Value::from(String::from_utf8_lossy(&raw).into_owned()));
        Response {
            status: parts.status,
            headers: parts.headers,
            body,
        }
    }
}

impl Env {
    /// Gives a tenant its own migrated database (`TENANCY=database`).
    pub async fn tenant_database(&mut self, tenant: i64) {
        let url = self.scratch.create("tenant").await;
        sqlx::query("update tenants set database_url = $2 where id = $1")
            .bind(tenant)
            .bind(url)
            .execute(&self.app.main)
            .await
            .expect("tenant url");
        fw_core::migrate::run(&self.app).await.expect("migrate tenant");
    }
}

/// A local SMTP stand-in. (envelope recipients, message) per mail.
pub type Inbox = Arc<Mutex<Vec<(Vec<String>, String)>>>;

pub async fn smtp() -> (u16, Inbox) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let inbox = Inbox::default();
    let shared = inbox.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let inbox = shared.clone();
            tokio::spawn(async move {
                let (read, mut write) = stream.into_split();
                let mut lines = BufReader::new(read).lines();
                let (mut to, mut data) = (Vec::new(), None::<String>);
                write.write_all(b"220 stub\r\n").await.expect("write");
                while let Ok(Some(line)) = lines.next_line().await {
                    let reply: &[u8] = match &mut data {
                        Some(text) if line == "." => {
                            inbox
                                .lock()
                                .expect("lock")
                                .push((std::mem::take(&mut to), std::mem::take(text)));
                            data = None;
                            b"250 ok\r\n"
                        }
                        Some(text) => {
                            text.push_str(&line);
                            text.push('\n');
                            continue;
                        }
                        None if line.starts_with("DATA") => {
                            data = Some(String::new());
                            b"354 go\r\n"
                        }
                        None => {
                            if let Some(address) = line.strip_prefix("RCPT TO:<") {
                                to.push(address.trim_end_matches('>').to_owned());
                            }
                            b"250 ok\r\n"
                        }
                    };
                    write.write_all(reply).await.expect("write");
                }
            });
        }
    });
    (port, inbox)
}
