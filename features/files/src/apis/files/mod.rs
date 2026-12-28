//! Files resource: upload (local or S3), completion, signed links and downloads.
pub mod complete;
pub mod delete;
pub mod download;
pub mod get;
pub mod link;
pub mod upload;
pub mod upload_url;

use crate::azure::Azure;
use crate::s3::S3;
use fw_core::storage::{LocalStorage, Storage};
use fw_core::{request::Upload, App, Ctx, Db, Error, Result, Route};
use sqlx::PgPool;
use std::sync::Arc;
use validator::Validate;

pub const UPLOAD_TTL: i64 = 3600;
pub const DOWNLOAD_TTL: i64 = 3600;

#[derive(serde::Deserialize, Validate)]
pub struct AttachmentRef {
    pub id: i64,
}

#[derive(sqlx::FromRow)]
pub struct Attachment {
    pub id: i64,
    pub storage: String,
    pub object_key: String,
    pub file_name: String,
    pub content_type: String,
    pub status: String,
    pub owner_id: Option<i64>,
}

/// FILE_MAX_BYTES, default 10 MiB.
pub fn max_bytes() -> i64 {
    fw_core::config::var("FILE_MAX_BYTES")
        .and_then(|v| v.parse().ok())
        .unwrap_or(10 * 1024 * 1024)
}

/// FILE_STORAGE_PROVIDER: "local" (default), "s3" or "azure".
pub fn storage_provider() -> Result<&'static str> {
    match fw_core::config::var("FILE_STORAGE_PROVIDER")
        .unwrap_or_default()
        .to_lowercase()
        .as_str()
    {
        "" | "local" => Ok("local"),
        "s3" => Ok("s3"),
        "azure" => Ok("azure"),
        _ => Err(Error::Internal(
            "FILE_STORAGE_PROVIDER must be local, s3 or azure".into(),
        )),
    }
}

/// Last path segment only, no control characters or quotes, max 255 bytes.
pub fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '"')
        .take(255)
        .collect();
    let clean = clean.trim().to_owned();
    if clean.is_empty() {
        "file".to_owned()
    } else {
        clean
    }
}

/// Lowercase ASCII alphanumeric extension, max 10 chars; "bin" when none.
pub fn extension(file_name: &str) -> String {
    let ext: String = file_name
        .rsplit_once('.')
        .map(|(_, e)| {
            e.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(10)
                .collect::<String>()
                .to_lowercase()
        })
        .unwrap_or_default();
    if ext.is_empty() {
        "bin".to_owned()
    } else {
        ext
    }
}

pub fn mime_for(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "txt" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

pub async fn find(pool: &PgPool, tenant_id: i64, id: i64) -> Result<Attachment> {
    sqlx::query_file_as!(Attachment, "src/apis/files/get/query.sql", tenant_id, id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound)
}

/// The attachment, if it is the caller's own or they hold `files.any`; otherwise it does not exist.
pub async fn find_own(pool: &PgPool, ctx: &Ctx, id: i64) -> Result<Attachment> {
    let att = find(pool, ctx.tenant_id, id).await?;
    if att.owner_id != Some(ctx.user_id) && !ctx.can("files.any") {
        return Err(Error::NotFound);
    }
    Ok(att)
}

pub async fn mark(pool: &PgPool, tenant_id: i64, id: i64, status: &str, size: i64) -> Result<()> {
    sqlx::query_file!("src/apis/files/upload/query.sql", id, tenant_id, status, size)
        .execute(pool)
        .await?;
    Ok(())
}

/// The backend a stored file was written to.
pub fn backend(app: &App, name: &str) -> Result<Arc<dyn Storage>> {
    if app.storage.name() == name {
        return Ok(app.storage.clone());
    }
    match name {
        "local" => Ok(Arc::new(LocalStorage::from_env())),
        "s3" => Ok(Arc::new(S3::from_env(app.http.clone())?)),
        "azure" => Ok(Arc::new(Azure::from_env(app.http.clone())?)),
        _ => Err(Error::Internal(format!("no storage called {name}"))),
    }
}

/// Where new files go: a plugged backend, else what `FILE_STORAGE_PROVIDER` says.
pub fn current(app: &App) -> Result<Arc<dyn Storage>> {
    match app.storage.name() {
        "local" => backend(app, storage_provider()?),
        _ => Ok(app.storage.clone()),
    }
}

/// A key for a new file. Cloud uploads land under a prefix so a bucket policy can tell them apart.
pub fn new_key(storage: &str, ext: &str) -> String {
    let uuid = uuid::Uuid::new_v4();
    match storage {
        "local" => format!("{uuid}.{ext}"),
        _ => format!("uploads/{uuid}.{ext}"),
    }
}

/// Stores a file of a multipart request as the caller's. The type comes from the extension, never
/// from the client. A failed upload leaves no row once `db`'s transaction rolls back.
pub async fn save(app: &App, ctx: &Ctx, db: &mut Db, file: &Upload) -> Result<i64> {
    if file.bytes.len() as i64 > max_bytes() {
        return Err(Error::BadRequest("file too large".into()));
    }
    let file_name = clean_name(&file.file_name);
    let ext = extension(&file_name);
    let storage = current(app)?;
    let key = new_key(storage.name(), &ext);
    let id = sqlx::query_file_scalar!(
        "src/apis/files/save/query.sql",
        ctx.tenant_id,
        storage.name(),
        key,
        file_name,
        mime_for(&ext),
        ctx.user_id,
        file.bytes.len() as i64
    )
    .fetch_one(db)
    .await?;
    storage.put(&key, &file.bytes, mime_for(&ext)).await?;
    Ok(id)
}

/// The bytes of an uploaded file the caller may see (see `find_own`).
pub async fn read(app: &App, pool: &PgPool, ctx: &Ctx, id: i64) -> Result<(Attachment, Vec<u8>)> {
    let att = find_own(pool, ctx, id).await?;
    if att.status != "uploaded" {
        return Err(Error::NotFound);
    }
    let bytes = backend(app, &att.storage)?.get(&att.object_key).await?;
    Ok((att, bytes))
}

pub fn routes() -> Vec<Route> {
    // Local uploads arrive as multipart; the body cap is the file limit plus form overhead.
    let body_limit = max_bytes() as usize + 64 * 1024;
    vec![
        Route::new("POST", "/files/upload-url", upload_url::handle),
        Route::new("POST", "/files/upload", upload::handle)
            .max_body(body_limit)
            .plain(),
        Route::new("POST", "/files/{id}/complete", complete::handle),
        Route::new("GET", "/files/{id}/link", link::handle),
        Route::new("GET", "/files/download", download::handle).plain(),
        delete::delete_file(),
    ]
}
