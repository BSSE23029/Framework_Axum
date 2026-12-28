//! POST /attachments: links a file that is already uploaded.
use super::Link;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct NewLink {
    #[validate(length(min = 1, max = 63))]
    table_name: String,
    record_id: i64,
    attachment_id: i64,
}

api! {
    name: add_attachment, route: POST "/attachments", permission: "attachments.write",
    input: NewLink, output: Link, sql: "src/apis/attachments/add/query.sql",
    params: [ctx.tenant_id, input.table_name, input.record_id, input.attachment_id, ctx.user_id, ctx.can("files.any")],
    fetch: optional,
}
