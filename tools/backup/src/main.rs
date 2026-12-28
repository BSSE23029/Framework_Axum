//! fw-backup run | fw-backup decrypt <in> <out> | fw-backup schema <out_dir>
//! Env: DATABASE_URL, SECURITY_DATABASE_URL and, except for `schema`, the settings of `Settings::from_env`.
use std::path::Path;

use fw_backup::{crypto, pg, Settings};
use fw_core::config::var;

fn need(key: &str) -> Result<String, String> {
    var(key).ok_or_else(|| format!("{key} is not set"))
}

async fn run() -> Result<(), String> {
    let settings =
        Settings::from_env(need("DATABASE_URL")?, need("SECURITY_DATABASE_URL")?).map_err(|e| e.to_string())?;
    let pool = sqlx::PgPool::connect(&settings.database_url)
        .await
        .map_err(|e| e.to_string())?;
    let outcomes = fw_backup::run(&pool, &settings).await.map_err(|e| e.to_string())?;
    if outcomes.is_empty() {
        println!("another backup run is in progress");
    }
    let mut failed = false;
    for o in outcomes {
        match o.result {
            Ok((object, bytes)) => println!("{}: wrote {object} ({bytes} bytes)", o.target),
            Err(e) => {
                failed = true;
                eprintln!("{}: backup failed: {e}", o.target);
            }
        }
    }
    match failed {
        true => Err("one or more backups failed".into()),
        false => Ok(()),
    }
}

fn decrypt(input: &str, output: &str) -> Result<(), String> {
    let key = crypto::parse_key(&need("BACKUP_KEY")?).map_err(|e| e.to_string())?;
    let mut src = std::io::BufReader::new(std::fs::File::open(input).map_err(|e| e.to_string())?);
    let mut dst = std::fs::File::create(output).map_err(|e| e.to_string())?;
    if let Err(e) = crypto::decrypt(&key, &mut src, &mut dst) {
        let _ = std::fs::remove_file(output);
        return Err(e.to_string());
    }
    Ok(())
}

/// `main.sql` and `security.sql` in `dir`.
fn schema(dir: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for (name, env) in [("main", "DATABASE_URL"), ("security", "SECURITY_DATABASE_URL")] {
        let out = Path::new(dir).join(format!("{name}.sql"));
        pg::export_schema(&need(env)?, &out)?;
        println!("wrote {}", out.display());
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        Some("run") => run().await,
        Some("decrypt") if args.len() == 4 => decrypt(&args[2], &args[3]),
        Some("schema") if args.len() == 3 => schema(&args[2]),
        _ => Err("usage: fw-backup run | decrypt <in> <out> | schema <out_dir>".into()),
    };
    if let Err(e) = result {
        eprintln!("fw-backup: {e}");
        std::process::exit(1);
    }
}
