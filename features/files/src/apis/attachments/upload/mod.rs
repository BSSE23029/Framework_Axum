//! POST /attachments/upload: multipart; stores each file and links it to the record.
use super::{attach, Link, Record};
use crate::apis::files::{max_bytes, save};
use fw_core::{api, App, Ctx, Db, Error, Result};

const MAX_FILES: usize = 5;

api! {
    name: upload_attachments, route: POST "/attachments/upload", permission: ["files.write", "attachments.write"],
    input: Record, output: Vec<Link>, transaction: store,
    files: true, max_body: MAX_FILES * max_bytes() as usize + 64 * 1024,
}

async fn store(app: &App, ctx: &Ctx, db: &mut Db, record: Record) -> Result<Vec<Link>> {
    if ctx.files.is_empty() || ctx.files.len() > MAX_FILES {
        return Err(Error::BadRequest(format!("send 1 to {MAX_FILES} files")));
    }
    // All sizes first, so a refused file does not leave the ones before it in storage.
    if ctx.files.iter().any(|f| f.bytes.len() as i64 > max_bytes()) {
        return Err(Error::BadRequest("file too large".into()));
    }
    let mut links = Vec::new();
    for file in ctx.files.iter() {
        let id = save(app, ctx, db, file).await?;
        links.push(attach(db, ctx, &record.table_name, record.record_id, id).await?);
    }
    Ok(links)
}
