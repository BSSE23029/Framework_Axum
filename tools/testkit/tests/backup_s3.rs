//! Backups to S3, against a local stand-in; old ones are deleted from the bucket.
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, Method, StatusCode, Uri};
use axum::Router;
use fw_backup::{crypto, run, Settings};
use fw_testkit::Env;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

type Bucket = Arc<Mutex<BTreeMap<String, Bytes>>>;

async fn bucket(
    State(objects): State<Bucket>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    let mut objects = objects.lock().expect("lock");
    let key = uri.path().to_owned();
    match method {
        // S3 refuses a single PUT without a length.
        Method::PUT if headers.get(header::CONTENT_LENGTH).is_none() => StatusCode::LENGTH_REQUIRED,
        Method::PUT => {
            objects.insert(key, body);
            StatusCode::OK
        }
        Method::DELETE => {
            objects.remove(&key);
            StatusCode::NO_CONTENT
        }
        _ => StatusCode::METHOD_NOT_ALLOWED,
    }
}

#[tokio::test]
async fn backups_reach_the_bucket_and_expire_there() {
    let objects = Bucket::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let endpoint = format!("http://{}", listener.local_addr().expect("addr"));
    let app = Router::new()
        .fallback(bucket)
        .layer(axum::extract::DefaultBodyLimit::disable())
        .with_state(objects.clone());
    tokio::spawn(async move { axum::serve(listener, app).await });

    let env = Env::new().await;
    let dir = std::env::temp_dir().join(format!("fw-s3-{}", uuid::Uuid::new_v4().simple()));
    for (key, value) in [
        ("BACKUP_KEY", "09".repeat(32).as_str()),
        ("BACKUP_STORAGE", "s3"),
        ("BACKUP_DIR", dir.to_str().expect("path")),
        ("FILE_UPLOAD_DIR", "/nonexistent-fw-uploads"),
        ("BACKUP_S3_BUCKET", "vault"),
        ("DB_BACKUP_KEEP_MIN", "1"),
        ("DB_BACKUP_RETENTION_DAYS", "1"),
        ("S3_ENDPOINT", endpoint.as_str()),
        ("S3_REGION", "test"),
        ("S3_ACCESS_KEY", "a"),
        ("S3_SECRET_ACCESS_KEY", "s"),
        ("S3_BUCKET", "files"),
    ] {
        std::env::set_var(key, value);
    }
    let urls = (
        env.app.cfg.database_url.clone(),
        env.app.cfg.security_database_url.clone(),
    );
    let s = Settings::from_env(urls.0, urls.1).expect("settings");

    let first = run(&env.app.main, &s).await.expect("run");
    assert!(
        first.iter().all(|o| o.result.is_ok()),
        "{:?}",
        first.iter().map(|o| &o.result).collect::<Vec<_>>()
    );
    let stored: Vec<(String, Bytes)> = objects.lock().expect("lock").clone().into_iter().collect();
    assert_eq!(stored.len(), 2, "main and security");
    for (key, body) in &stored {
        assert!(key.starts_with("/vault/backups/fw-"), "{key}");
        crypto::decrypt(&[9; 32], &mut body.as_ref(), &mut std::io::sink()).expect("a whole backup");
    }
    assert_eq!(
        std::fs::read_dir(&dir).expect("dir").count(),
        0,
        "nothing stays on disk"
    );

    env.sql("update backup_runs set created_at = now() - interval '3 days'")
        .await;
    run(&env.app.main, &s).await.expect("second run");
    let now: Vec<String> = objects.lock().expect("lock").keys().cloned().collect();
    assert_eq!(now.len(), 2, "the old pair is gone: {now:?}");
    assert!(stored.iter().all(|(key, _)| !now.contains(key)));
    let rows: i64 = env.value("select count(*) from backup_runs").await;
    assert_eq!(rows, 2);
    let _ = std::fs::remove_dir_all(dir);
}
