//! Runs fw-crud on sample tables, then compiles its output into a scratch crate and runs that crate's
//! test (`check/api.rs`) against the APIs it generated.
use sqlx::{Connection, PgConnection};
use std::path::{Path, PathBuf};
use std::process::Command;

fn server_url(root: &Path) -> String {
    let env = std::fs::read_to_string(root.join(".env")).expect(".env");
    env.lines()
        .find_map(|l| l.strip_prefix("DATABASE_URL="))
        .expect("DATABASE_URL")
        .to_owned()
}

async fn admin(url: &str, sql: &str) {
    let mut db = PgConnection::connect(url).await.expect("connect");
    sqlx::query(sql).execute(&mut db).await.expect("sql");
}

fn manifest(root: &Path) -> String {
    let at = |p: &str| root.join(p).display().to_string();
    format!(
        "[package]\nname = \"crud_check\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n\n\
[lib]\npath = \"src/api.rs\"\n\n[dependencies]\n\
fw-core = {{ path = \"{}\" }}\nfw-testkit = {{ path = \"{}\" }}\n\
axum = \"0.8\"\nserde = {{ version = \"1\", features = [\"derive\"] }}\nserde_json = \"1\"\n\
sqlx = {{ version = \"0.8\", features = [\"runtime-tokio\", \"postgres\", \"macros\", \"chrono\", \"uuid\", \"json\"] }}\n\
chrono = {{ version = \"0.4\", features = [\"serde\"] }}\nuuid = {{ version = \"1\", features = [\"serde\"] }}\n\
tokio = {{ version = \"1\", features = [\"full\"] }}\nvalidator = {{ version = \"0.20\", features = [\"derive\"] }}\n",
        at("framework/core"),
        at("tools/testkit"),
    )
}

#[tokio::test]
async fn generated_code_compiles_and_serves() {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = here.ancestors().nth(2).expect("workspace").to_owned();
    let server = server_url(&root);
    let name = format!("fwtest_ops_crud_{}", uuid::Uuid::new_v4().simple());
    let url = format!("{}/{name}", server.rsplit_once('/').expect("url").0);
    admin(&server, &format!("create database {name}")).await;

    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("crud_check");
    let _ = std::fs::remove_dir_all(out.join("src"));
    std::fs::create_dir_all(out.join("src")).expect("crate");
    std::fs::write(out.join("Cargo.toml"), manifest(&root)).expect("manifest");
    std::fs::copy(root.join("Cargo.lock"), out.join("Cargo.lock")).expect("lock");
    std::fs::write(out.join(".env"), format!("DATABASE_URL={url}\n")).expect("env");
    for file in ["api.rs", "schema.sql"] {
        std::fs::copy(here.join("tests/check").join(file), out.join("src").join(file)).expect("check");
    }

    // The build database: framework tables, then the sample ones.
    let mut db = PgConnection::connect(&url).await.expect("connect");
    sqlx::migrate::Migrator::new(root.join("migrations/main"))
        .await
        .expect("migrations")
        .run(&mut db)
        .await
        .expect("migrate");
    let schema = include_str!("check/schema.sql");
    sqlx::raw_sql(schema).execute(&mut db).await.expect("schema");

    let generate = |args: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_fw-crud"))
            .args(args)
            .arg("--database-url")
            .arg(&url)
            .output()
            .expect("fw-crud");
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    };
    let src = out.join("src").display().to_string();
    generate(&["categories", &src]);
    generate(&["orders", &src, "--group", "order_lines"]);

    let done = Command::new(env!("CARGO"))
        .args(["test", "--quiet", "--lib"])
        .current_dir(&out)
        .env("CARGO_TARGET_DIR", out.join("target"))
        // The crates under test are checked against the database made here, not whatever .env names.
        .env("DATABASE_URL", &url)
        .env_remove("__CARGO_DEFAULT_LIB_METADATA")
        .output()
        .expect("cargo");
    drop(db);
    admin(&server, &format!("drop database {name} with (force)")).await;
    let log = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    assert!(done.status.success(), "{}\n{}", log(&done.stdout), log(&done.stderr));
}
