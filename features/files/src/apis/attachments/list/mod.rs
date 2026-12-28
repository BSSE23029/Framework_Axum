//! GET /attachments?table_name=..&record_id=..: the files of a record, each with a download link.
use super::Record;
use crate::apis::files::DOWNLOAD_TTL;
use crate::token;
use fw_core::{api, App, Ctx, Db, Result};

#[derive(serde::Serialize)]
pub struct Listed {
    pub id: i64,
    pub attachment_id: i64,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: Option<i64>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub url: Option<String>,
}

api! {
    name: list_attachments, route: GET "/attachments", permission: "attachments.read",
    input: Record, output: Listed, sql: "src/apis/attachments/list/query.sql",
    params: [ctx.tenant_id, input.table_name, input.record_id], fetch: all,
    after: sign_links,
}

async fn sign_links(_: &App, ctx: &Ctx, _: &mut Db, files: &mut Vec<Listed>) -> Result<()> {
    for file in files {
        let token = token::sign("dl", file.attachment_id, ctx.tenant_id, ctx.user_id, DOWNLOAD_TTL)?;
        file.url = Some(format!("/files/download?token={token}"));
    }
    Ok(())
}
