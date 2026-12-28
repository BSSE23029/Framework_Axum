//! Where files are kept. A feature crate adds a backend by implementing `Storage` and handing it to
//! `App::with_storage`; local disk is the default.
use crate::{config, Error, Result};
use async_trait::async_trait;
use std::path::PathBuf;

#[async_trait]
pub trait Storage: Send + Sync {
    /// Stored with each file, so it is read back from the backend that wrote it.
    fn name(&self) -> &'static str;
    async fn put(&self, key: &str, bytes: &[u8], content_type: &str) -> Result<()>;
    async fn get(&self, key: &str) -> Result<Vec<u8>>;
    async fn delete(&self, key: &str) -> Result<()>;
    async fn size(&self, key: &str) -> Result<i64>;
    /// A link the client uses directly, for backends that have them.
    fn presign(&self, _method: &str, _key: &str, _seconds: u32) -> Option<String> {
        None
    }
}

pub struct LocalStorage(PathBuf);

impl LocalStorage {
    /// `FILE_UPLOAD_DIR`, default `./Uploads`.
    pub fn from_env() -> Self {
        Self(config::var("FILE_UPLOAD_DIR").map_or_else(|| PathBuf::from("Uploads"), PathBuf::from))
    }

    /// Keys are relative paths without `..`; anything else is refused.
    fn path(&self, key: &str) -> Result<PathBuf> {
        let plain = std::path::Path::new(key)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        match plain && !key.is_empty() {
            true => Ok(self.0.join(key)),
            false => Err(Error::Forbidden),
        }
    }
}

fn io(e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::NotFound => Error::NotFound,
        _ => Error::Internal(e.to_string()),
    }
}

#[async_trait]
impl Storage for LocalStorage {
    fn name(&self) -> &'static str {
        "local"
    }

    async fn put(&self, key: &str, bytes: &[u8], _content_type: &str) -> Result<()> {
        let path = self.path(key)?;
        if let Some(dir) = path.parent() {
            tokio::fs::create_dir_all(dir).await.map_err(io)?;
        }
        tokio::fs::write(path, bytes).await.map_err(io)
    }

    async fn get(&self, key: &str) -> Result<Vec<u8>> {
        tokio::fs::read(self.path(key)?).await.map_err(io)
    }

    async fn delete(&self, key: &str) -> Result<()> {
        tokio::fs::remove_file(self.path(key)?).await.map_err(io)
    }

    async fn size(&self, key: &str) -> Result<i64> {
        let meta = tokio::fs::metadata(self.path(key)?).await.map_err(io)?;
        Ok(meta.len() as i64)
    }
}
