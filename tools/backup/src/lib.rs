//! Encrypted backups of every database (main, security, each tenant's) and the local upload folder,
//! kept on disk or in S3. `schedule` runs them inside the server; `fw-backup` runs them by hand.
pub mod crypto;
pub mod pg;
pub mod storage;

use std::path::{Path, PathBuf};
use std::time::Duration;

use fw_core::storage::Storage;
use fw_core::{config::var, App, Error, Result};
use fw_files::s3::S3;
use sqlx::PgPool;
use storage::LocalStore;

/// Held while a run is in progress, so two instances never dump at the same time.
const RUN_LOCK: i64 = 804_213_377;

#[derive(Clone)]
pub struct Settings {
    pub key: [u8; 32],
    /// Where backups are written; with `s3` set, only until the upload is done.
    pub dir: PathBuf,
    pub database_url: String,
    pub security_url: String,
    /// The local upload folder; skipped when it does not exist.
    pub files_dir: PathBuf,
    pub s3: Option<S3>,
    pub retention_days: u64,
    pub keep_min: usize,
}

impl Settings {
    /// BACKUP_KEY, BACKUP_DIR, BACKUP_STORAGE=local|s3 (S3_* and optional BACKUP_S3_BUCKET),
    /// FILE_UPLOAD_DIR, DB_BACKUP_RETENTION_DAYS (14), DB_BACKUP_KEEP_MIN (3).
    pub fn from_env(database_url: String, security_url: String) -> Result<Self> {
        let wrong = |m: &str| Error::Internal(m.to_owned());
        let key = var("BACKUP_KEY").ok_or_else(|| wrong("BACKUP_KEY is not set"))?;
        let key = crypto::parse_key(&key).map_err(|e| wrong(&e.to_string()))?;
        let s3 = match var("BACKUP_STORAGE").as_deref() {
            None | Some("local") => None,
            Some("s3") => Some(S3::from_env(reqwest::Client::new())?.in_bucket(var("BACKUP_S3_BUCKET"))),
            Some(_) => return Err(wrong("BACKUP_STORAGE is local or s3")),
        };
        let number = |k: &str, default| var(k).and_then(|v| v.parse().ok()).unwrap_or(default);
        Ok(Self {
            key,
            dir: var("BACKUP_DIR").unwrap_or_else(|| "./backups".into()).into(),
            database_url,
            security_url,
            files_dir: var("FILE_UPLOAD_DIR").unwrap_or_else(|| "Uploads".into()).into(),
            s3,
            retention_days: number("DB_BACKUP_RETENTION_DAYS", 14),
            keep_min: number("DB_BACKUP_KEEP_MIN", 3) as usize,
        })
    }
}

#[derive(Clone)]
enum Source {
    Database(String),
    Folder(PathBuf),
}

pub struct Outcome {
    pub target: String,
    /// The stored object's name and size, or why there is none.
    pub result: std::result::Result<(String, u64), String>,
}

async fn targets(main: &PgPool, s: &Settings) -> Result<Vec<(String, Source)>> {
    let mut targets = vec![
        ("main".to_owned(), Source::Database(s.database_url.clone())),
        ("security".to_owned(), Source::Database(s.security_url.clone())),
    ];
    let tenants = sqlx::query_file!("src/sql/tenant_databases.sql")
        .fetch_all(main)
        .await?;
    targets.extend(
        tenants
            .into_iter()
            .map(|t| (format!("tenant-{}", t.id), Source::Database(t.database_url))),
    );
    if s.files_dir.is_dir() {
        targets.push(("files".to_owned(), Source::Folder(s.files_dir.clone())));
    }
    Ok(targets)
}

/// Writes one encrypted backup file; a failed one is removed.
async fn produce(source: Source, path: PathBuf, key: [u8; 32]) -> std::result::Result<u64, String> {
    let work = move || {
        let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        let written = match &source {
            Source::Database(url) => pg::dump(url, &mut file, &key),
            Source::Folder(dir) => pg::archive(dir, &mut file, &key),
        };
        written.inspect_err(|_| {
            let _ = std::fs::remove_file(&path);
        })
    };
    tokio::task::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// Streams a finished file to S3 and removes the local copy, whatever the outcome.
async fn upload(s3: &S3, path: &Path, object: &str, bytes: u64) -> std::result::Result<(), String> {
    let sent = async {
        let url = s3.presign("PUT", object, 3600).ok_or("no upload link")?;
        let file = tokio::fs::File::open(path).await.map_err(|e| e.to_string())?;
        let response = reqwest::Client::new()
            .put(url)
            .header(reqwest::header::CONTENT_LENGTH, bytes)
            .body(reqwest::Body::from(file))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        match response.status() {
            s if s.is_success() => Ok(()),
            s => Err(format!("storage returned {s}")),
        }
    }
    .await;
    let _ = tokio::fs::remove_file(path).await;
    sent
}

async fn prune(main: &PgPool, s: &Settings, store: &LocalStore, target: &str) -> std::result::Result<(), String> {
    let Some(s3) = &s.s3 else {
        store
            .prune(target, s.retention_days, s.keep_min)
            .map_err(|e| e.to_string())?;
        return Ok(());
    };
    if s.retention_days == 0 {
        return Ok(());
    }
    // The run table says what is in the bucket, so no bucket listing is needed.
    let old = sqlx::query_file!(
        "src/sql/backup_run_expired.sql",
        target,
        s.retention_days as i32,
        s.keep_min as i64
    )
    .fetch_all(main)
    .await
    .map_err(|e| e.to_string())?;
    for run in old {
        match s3.delete(&run.object_key).await {
            Ok(()) | Err(Error::NotFound) => {}
            Err(e) => return Err(e.to_string()),
        }
        sqlx::query_file!("src/sql/backup_run_delete.sql", run.id)
            .execute(main)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Backs up every target and records each in `backup_runs`. Empty when another run holds the lock.
pub async fn run(main: &PgPool, s: &Settings) -> Result<Vec<Outcome>> {
    // Detached, so dropping the connection releases the lock however the run ends.
    let mut lock = main.acquire().await?.detach();
    let free: bool = sqlx::query_scalar("select pg_try_advisory_lock($1)")
        .bind(RUN_LOCK)
        .fetch_one(&mut lock)
        .await?;
    if !free {
        return Ok(Vec::new());
    }
    let store = LocalStore::new(&s.dir).map_err(|e| Error::Internal(e.to_string()))?;
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ").to_string();
    let kind = if s.s3.is_some() { "s3" } else { "local" };
    let mut outcomes = Vec::new();
    for (target, source) in targets(main, s).await? {
        let name = storage::file_name(&target, &stamp);
        let path = store.path_for(&name);
        let object = if s.s3.is_some() {
            format!("backups/{name}")
        } else {
            name
        };
        let mut result = produce(source, path.clone(), s.key).await;
        if let (Some(s3), Ok(bytes)) = (&s.s3, &result) {
            result = upload(s3, &path, &object, *bytes).await.map(|()| *bytes);
        }
        let (status, bytes, error) = match &result {
            Ok(b) => ("ok", *b as i64, None),
            Err(e) => ("failed", 0, Some(e.clone())),
        };
        sqlx::query_file!(
            "src/sql/backup_run_insert.sql",
            target,
            kind,
            object,
            status,
            bytes,
            error
        )
        .execute(main)
        .await?;
        // Old backups are only dropped once there is a new one.
        if result.is_ok() {
            if let Err(e) = prune(main, s, &store, &target).await {
                tracing::warn!(target, %e, "backup retention failed");
            }
        }
        outcomes.push(Outcome {
            target,
            result: result.map(|b| (object, b)),
        });
    }
    Ok(outcomes)
}

/// Runs a backup when the last good one is older than `hours`, so restarts do not add runs.
pub async fn run_if_due(app: &App, s: &Settings, hours: i32) -> Result<()> {
    let recent = sqlx::query_file_scalar!("src/sql/backup_recent.sql", hours)
        .fetch_one(&app.main)
        .await?;
    if recent {
        return Ok(());
    }
    let failed: Vec<String> = run(&app.main, s)
        .await?
        .into_iter()
        .filter_map(|o| o.result.err().map(|e| format!("{}: {e}", o.target)))
        .collect();
    if failed.is_empty() {
        return Ok(());
    }
    let detail = failed.join("; ");
    let html = format!("<p>Backup failed: {}</p>", fw_jobs::alerts::escape(&detail));
    if let Err(e) = fw_jobs::alerts::alert(app, "backup", "Database backup FAILED", &html).await {
        tracing::warn!(%e, "backup alert not delivered");
    }
    Err(Error::Internal(detail))
}

/// Schedules backups every `BACKUP_INTERVAL_HOURS`; unset or 0 means none.
pub fn schedule(app: &App) -> Result<()> {
    let Some(hours) = var("BACKUP_INTERVAL_HOURS").filter(|h| h != "0") else {
        return Ok(());
    };
    let hours: i32 = hours
        .parse()
        .ok()
        .filter(|h| *h > 0)
        .ok_or_else(|| Error::Internal("BACKUP_INTERVAL_HOURS is a number of hours".into()))?;
    let settings = Settings::from_env(app.cfg.database_url.clone(), app.cfg.security_database_url.clone())?;
    fw_core::schedule::every(app, "backup", Duration::from_secs(600), move |app| {
        let settings = settings.clone();
        async move { run_if_due(&app, &settings, hours).await }
    });
    Ok(())
}
