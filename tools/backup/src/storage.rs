//! Local storage and retention, and backup file names.
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

pub struct LocalStore {
    pub dir: PathBuf,
}

impl LocalStore {
    pub fn new(dir: impl Into<PathBuf>) -> std::io::Result<Self> {
        let dir = dir.into();
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn path_for(&self, key: &str) -> PathBuf {
        self.dir.join(key)
    }

    /// Deletes backups of `target` older than `retention_days`, always keeping the newest `keep_min`.
    pub fn prune(&self, target: &str, retention_days: u64, keep_min: usize) -> std::io::Result<usize> {
        if retention_days == 0 {
            return Ok(0);
        }
        let prefix = format!("fw-{target}-");
        let mut files: Vec<(SystemTime, PathBuf)> = Vec::new();
        for entry in std::fs::read_dir(&self.dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(&prefix) && name.ends_with(".fwbk") {
                files.push((entry.metadata()?.modified()?, entry.path()));
            }
        }
        files.sort_by(|a, b| b.0.cmp(&a.0));
        let cutoff = SystemTime::now() - Duration::from_secs(retention_days * 86_400);
        let mut removed = 0;
        for (modified, path) in files.iter().skip(keep_min) {
            if *modified < cutoff {
                std::fs::remove_file(path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

pub fn file_name(target: &str, when: &str) -> String {
    format!("fw-{target}-{when}.fwbk")
}
