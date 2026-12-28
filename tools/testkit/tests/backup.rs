//! Backups of main, security, tenant databases and uploaded files, restored to prove them; schedule
//! and schema export.
use fw_backup::{crypto, pg, run, run_if_due, Settings};
use fw_core::Tenancy;
use fw_testkit::Env;
use std::path::{Path, PathBuf};
use std::process::Command;

const KEY: [u8; 32] = [9; 32];

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("fw-backup-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(dir.join("uploads")).expect("temp");
        Self(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn settings(env: &Env, temp: &Temp) -> Settings {
    Settings {
        key: KEY,
        dir: temp.0.join("backups"),
        database_url: env.app.cfg.database_url.clone(),
        security_url: env.app.cfg.security_database_url.clone(),
        files_dir: temp.0.join("uploads"),
        s3: None,
        retention_days: 1,
        keep_min: 1,
    }
}

fn decrypt(from: &Path, to: &Path) {
    let mut src = std::fs::File::open(from).expect("backup");
    let mut dst = std::fs::File::create(to).expect("plain");
    crypto::decrypt(&KEY, &mut src, &mut dst).expect("decrypt");
}

fn succeed(command: &mut Command) {
    let out = command.output().expect("start");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[tokio::test]
async fn every_database_and_the_uploads_can_be_restored() {
    let mut env = Env::with(|c| c.tenancy = Tenancy::PerDatabase, Vec::new()).await;
    env.tenant_database(2).await;
    let temp = Temp::new();
    std::fs::write(temp.0.join("uploads/photo.txt"), "picture").expect("upload");
    let url: String = env.value("select database_url from tenants where id = 2").await;
    let tenant = fw_core::sqlx::PgPool::connect(&url).await.expect("tenant");
    fw_core::sqlx::query("insert into items (tenant_id, name) values (2, 'kept')")
        .execute(&tenant)
        .await
        .expect("item");
    tenant.close().await;

    let s = settings(&env, &temp);
    let outcomes = run(&env.app.main, &s).await.expect("run");
    let targets: Vec<&str> = outcomes.iter().map(|o| o.target.as_str()).collect();
    assert_eq!(targets, ["main", "security", "tenant-2", "files"]);
    let file = |target: &str| {
        let found = outcomes.iter().find(|o| o.target == target).expect("target");
        s.dir.join(&found.result.as_ref().expect("backed up").0)
    };

    let dump = temp.0.join("tenant.dump");
    decrypt(&file("tenant-2"), &dump);
    let restored = env.scratch.create("restore").await;
    succeed(
        Command::new("pg_restore")
            .args(["--no-owner", "-d", &restored])
            .arg(&dump),
    );
    let db = fw_core::sqlx::PgPool::connect(&restored).await.expect("restored");
    let name: String = fw_core::sqlx::query_scalar("select name from items")
        .fetch_one(&db)
        .await
        .expect("item");
    assert_eq!(name, "kept");
    db.close().await;

    let tar = temp.0.join("files.tar");
    decrypt(&file("files"), &tar);
    let out = temp.0.join("unpacked");
    std::fs::create_dir(&out).expect("dir");
    succeed(Command::new("tar").arg("-xf").arg(&tar).arg("-C").arg(&out));
    assert_eq!(std::fs::read_to_string(out.join("photo.txt")).expect("file"), "picture");

    let rows: i64 = env.value("select count(*) from backup_runs where status = 'ok'").await;
    assert_eq!(rows, 4);
}

#[tokio::test]
async fn the_schedule_runs_only_when_due_and_reports_failures() {
    let env = Env::new().await;
    let temp = Temp::new();
    let s = settings(&env, &temp);
    let count = || env.value::<i64>("select count(*) from backup_runs");

    let mut other = env.app.main.acquire().await.expect("connection").detach();
    fw_core::sqlx::query("select pg_advisory_lock(804213377)")
        .execute(&mut other)
        .await
        .expect("lock");
    assert!(
        run(&env.app.main, &s).await.expect("run").is_empty(),
        "another run holds the lock"
    );
    drop(other);
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    run_if_due(&env.app, &s, 24).await.expect("first run");
    let first = count().await;
    assert_eq!(first, 3, "main, security and the empty upload folder");
    run_if_due(&env.app, &s, 24).await.expect("not due");
    assert_eq!(count().await, first);
    env.sql("update backup_runs set created_at = now() - interval '2 days'")
        .await;
    env.sql("update tenants set database_url = 'postgres://fw@127.0.0.1:1/none' where id = 2")
        .await;
    let error = run_if_due(&env.app, &s, 24)
        .await
        .expect_err("a tenant cannot be dumped");
    assert!(
        error.to_string().contains("tenant-2") || format!("{error:?}").contains("tenant-2"),
        "{error:?}"
    );
    let failed: i64 = env
        .value("select count(*) from backup_runs where target = 'tenant-2' and status = 'failed'")
        .await;
    assert_eq!(failed, 1);
    let left = std::fs::read_dir(&s.dir)
        .expect("dir")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains("tenant-2"))
        .count();
    assert_eq!(left, 0, "a failed dump leaves no file");
}

#[tokio::test]
async fn the_schema_is_exported_without_data() {
    let env = Env::new().await;
    env.sql("insert into items (tenant_id, name) values (1, 'private-row')")
        .await;
    let temp = Temp::new();
    let out = temp.0.join("main.sql");
    pg::export_schema(&env.app.cfg.database_url, &out).expect("export");
    let sql = std::fs::read_to_string(out).expect("sql");
    assert!(sql.contains("CREATE TABLE public.items"), "{sql}");
    assert!(!sql.contains("private-row"));
}
