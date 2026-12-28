//! DELETE /attachments/{id}: removes the link; the file stays (DELETE /files/{id} removes it).
use crate::apis::files::AttachmentRef;
use fw_core::api;

#[derive(serde::Serialize)]
pub struct Removed {
    pub id: i64,
}

api! {
    name: delete_attachment, route: DELETE "/attachments/{id}", permission: "attachments.write",
    input: AttachmentRef, output: Removed, sql: "src/apis/attachments/delete/query.sql",
    params: [ctx.tenant_id, input.id], fetch: optional,
}
