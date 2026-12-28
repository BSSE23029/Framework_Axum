//! POST /email/send: Node Custom/Email sendEmail, plus cc, bcc, a sender name and uploaded files.
use crate::{send_mail, File, Mail};
use axum::extract::State;
use fw_core::{Access, App, Ctx, Error, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct SendEmail {
    #[serde(alias = "toEmail")]
    #[validate(email)]
    email: String,
    #[validate(length(min = 1, max = 200))]
    subject: String,
    #[serde(alias = "message", default)]
    body: String,
    #[serde(default)]
    #[validate(length(max = 20))]
    cc: Vec<String>,
    #[serde(default)]
    #[validate(length(max = 20))]
    bcc: Vec<String>,
    #[serde(default)]
    #[validate(length(max = 150))]
    sender_name: String,
    /// Ids from /files/upload-url; the caller's own, or any of the tenant's with `files.any`.
    #[serde(default)]
    #[validate(length(max = 10))]
    attachment_ids: Vec<i64>,
}

/// The files together may not exceed FILE_MAX_BYTES.
async fn files(app: &App, ctx: &Ctx, ids: &[i64]) -> Result<Vec<File>> {
    let pool = app.db(ctx).await?;
    let (mut files, mut total) = (Vec::new(), 0);
    for id in ids {
        let (att, bytes) = fw_files::read(app, &pool, ctx, *id).await?;
        total += bytes.len() as i64;
        if total > fw_files::max_bytes() {
            return Err(Error::BadRequest("attachments too large".into()));
        }
        files.push(File {
            name: att.file_name,
            content_type: att.content_type,
            bytes,
        });
    }
    Ok(files)
}

/// Node: POST Custom/Email sendEmail. Needs `email.send`.
pub async fn handle(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = fw_core::authorise(&app, &req, Access::Permission("email.send")).await?;
    let input: SendEmail = req.input()?;
    let mail = Mail {
        files: files(&app, &ctx, &input.attachment_ids).await?,
        to: input.email,
        cc: input.cc,
        bcc: input.bcc,
        from_name: input.sender_name,
        subject: input.subject,
        html: input.body,
        ..Mail::default()
    };
    send_mail(&app, &mail).await?;
    Ok(Reply::ok(&serde_json::json!({ "email": mail.to, "subject": mail.subject }))?.renewed(&ctx))
}
