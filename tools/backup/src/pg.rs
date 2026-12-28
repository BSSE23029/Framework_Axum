//! `pg_dump`, `pg_restore` input and `tar`, encrypted as they stream.
use crate::crypto;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use fw_core::config::var;

#[derive(Debug)]
struct Target {
    host: String,
    port: String,
    user: String,
    password: String,
    database: String,
}

fn percent_decode(text: &str) -> String {
    let (bytes, mut out, mut i) = (text.as_bytes(), Vec::new(), 0);
    while i < bytes.len() {
        let code = (bytes[i] == b'%')
            .then(|| text.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()))
            .flatten();
        out.push(code.unwrap_or(bytes[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Splits a postgres URL. The password goes to PGPASSWORD, never onto the argv.
fn parse_target(url: &str) -> Option<Target> {
    let rest = url
        .strip_prefix("postgres://")
        .or_else(|| url.strip_prefix("postgresql://"))?;
    let (userinfo, hostpart) = rest.rsplit_once('@')?;
    let (user, password) = userinfo.split_once(':').unwrap_or((userinfo, ""));
    let (hostport, db) = hostpart.split_once('/')?;
    let db = db.split('?').next().unwrap_or(db);
    let (host, port) = hostport.split_once(':').unwrap_or((hostport, "5432"));
    Some(Target {
        host: host.to_owned(),
        port: port.to_owned(),
        user: percent_decode(user),
        password: percent_decode(password),
        database: db.to_owned(),
    })
}

fn pg_dump(url: &str, args: &[&str]) -> Result<Command, String> {
    let t = parse_target(url).ok_or("not a postgres URL")?;
    let mut command = Command::new(var("PG_DUMP_BIN").unwrap_or_else(|| "pg_dump".into()));
    command
        .args(["-h", &t.host, "-p", &t.port, "-U", &t.user, "--no-owner"])
        .args(args)
        .args(["-d", &t.database])
        .env("PGPASSWORD", &t.password);
    Ok(command)
}

/// Encrypts what `command` prints. `ok` lists the exit codes that count as success.
fn stream(mut command: Command, ok: &[i32], sink: &mut impl Write, key: &[u8; 32]) -> Result<u64, String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{name} did not start: {e}"))?;
    let mut out = child.stdout.take().ok_or("no stdout")?;
    let written = crypto::encrypt(key, &mut out, sink).map_err(|e| e.to_string())?;
    let mut err = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.code().is_some_and(|c| ok.contains(&c)) {
        return Err(format!("{name} failed ({status}): {}", err.trim()));
    }
    Ok(written)
}

/// A custom-format dump, for `pg_restore`.
pub fn dump(url: &str, sink: &mut impl Write, key: &[u8; 32]) -> Result<u64, String> {
    stream(pg_dump(url, &["-Fc"])?, &[0], sink, key)
}

/// A tar of the folder's content. GNU tar exits 1 when a file changed while it was read.
pub fn archive(dir: &Path, sink: &mut impl Write, key: &[u8; 32]) -> Result<u64, String> {
    let mut command = Command::new("tar");
    command.arg("-cf").arg("-").arg("-C").arg(dir).arg(".");
    stream(command, &[0, 1], sink, key)
}

/// Writes the schema of one database as SQL.
pub fn export_schema(url: &str, out: &Path) -> Result<(), String> {
    let done = pg_dump(url, &["--schema-only", "--no-privileges"])?
        .arg("-f")
        .arg(out)
        .output()
        .map_err(|e| format!("pg_dump did not start: {e}"))?;
    match done.status.success() {
        true => Ok(()),
        false => Err(String::from_utf8_lossy(&done.stderr).trim().to_owned()),
    }
}
