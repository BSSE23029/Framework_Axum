//! DELETE /files/{id}: removes an unlinked file, the row first and the stored object after commit.
use super::{backend, AttachmentRef};
use fw_core::{api, App, Ctx, Error, Result};

#[derive(serde::Serialize)]
pub struct Deleted {
    pub id: i64,
    #[serde(skip)]
    pub storage: String,
    #[serde(skip)]
    pub object_key: String,
}

api! {
    name: delete_file, route: DELETE "/files/{id}", permission: "files.write",
    input: AttachmentRef, output: Deleted, sql: "src/apis/files/delete/query.sql",
    params: [ctx.tenant_id, input.id, ctx.user_id, ctx.can("files.any")], fetch: optional,
    committed: remove_object,
}

async fn remove_object(app: &App, _: &Ctx, file: &Deleted) -> Result<()> {
    match backend(app, &file.storage)?.delete(&file.object_key).await {
        // Never uploaded.
        Err(Error::NotFound) => Ok(()),
        other => other,
    }
}
