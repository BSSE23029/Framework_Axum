//! Attachments: files linked to a record of any table. Whether the caller may see that record is not
//! known here, so these APIs have their own permissions; a feature can call `attach` under its own.
pub mod add;
pub mod delete;
pub mod list;
pub mod upload;

use fw_core::{Ctx, Db, Error, Route};
use validator::Validate;

/// Checked before any file is stored; the table has the same rule.
fn table_name(name: &str) -> Result<(), validator::ValidationError> {
    match name
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        true => Ok(()),
        false => Err(validator::ValidationError::new("table_name")),
    }
}

/// The record files are linked to.
#[derive(serde::Deserialize, Validate)]
pub struct Record {
    #[validate(length(min = 1, max = 63), custom(function = table_name))]
    pub table_name: String,
    pub record_id: i64,
}

#[derive(serde::Serialize)]
pub struct Link {
    pub id: i64,
    pub table_name: String,
    pub record_id: i64,
    pub attachment_id: i64,
}

/// Links an uploaded file that is the caller's own, or any of the tenant's with `files.any`.
pub async fn attach(
    db: &mut Db,
    ctx: &Ctx,
    table_name: &str,
    record_id: i64,
    attachment_id: i64,
) -> fw_core::Result<Link> {
    sqlx::query_file_as!(
        Link,
        "src/apis/attachments/add/query.sql",
        ctx.tenant_id,
        table_name,
        record_id,
        attachment_id,
        ctx.user_id,
        ctx.can("files.any")
    )
    .fetch_optional(db)
    .await?
    .ok_or(Error::NotFound)
}

pub fn routes() -> Vec<Route> {
    vec![
        add::add_attachment(),
        upload::upload_attachments(),
        list::list_attachments(),
        delete::delete_attachment(),
    ]
}
