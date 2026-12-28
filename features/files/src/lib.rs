//! Uploads (local disk, S3 or Azure Blob), expiring signed download links and record attachments.
mod apis;
mod azure;
pub mod s3;
mod token;

pub use apis::attachments::attach;
pub use apis::files::{max_bytes, read, save};

pub fn routes() -> Vec<fw_core::Route> {
    let mut routes = apis::files::routes();
    routes.extend(apis::attachments::routes());
    routes
}
