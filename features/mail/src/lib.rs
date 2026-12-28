//! Outgoing mail over SMTP (lettre). `send_mail` is the one path out; `send` is its short form.
//! Every attempt is logged to `security.email_log` with recipient, subject and status only.
use fw_core::{config::var, App, Error, Result};
use lettre::{
    message::{header::ContentType, Attachment, Mailbox, MultiPart, SinglePart},
    transport::smtp::authentication::Credentials,
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
};

mod apis;
pub use apis::email::routes;

#[derive(Default)]
pub struct Mail {
    pub to: String,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    /// Who the mail is shown to be from; empty keeps the configured name. The address never changes.
    pub from_name: String,
    pub subject: String,
    pub html: String,
    /// Plain-text version; empty sends HTML only.
    pub text: String,
    pub files: Vec<File>,
    /// Logged instead of the subject, for mail whose subject could carry a secret.
    pub log_as: Option<&'static str>,
}

pub struct File {
    pub name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Sends one HTML mail.
pub async fn send(app: &App, to: &str, subject: &str, html: &str) -> Result<()> {
    let mail = Mail {
        to: to.to_owned(),
        subject: subject.to_owned(),
        html: html.to_owned(),
        ..Mail::default()
    };
    send_mail(app, &mail).await
}

/// Config: SMTP_HOST, SMTP_PORT (default 587), EMAIL_USER, EMAIL_PASS, EMAIL_FROM ("Name <address>",
/// default EMAIL_USER). SMTP_PLAIN=1 skips TLS and auth, for a local catcher such as mailpit.
pub async fn send_mail(app: &App, mail: &Mail) -> Result<()> {
    let outcome = deliver(mail).await;
    let status = match &outcome {
        Ok(()) => "sent",
        Err(Error::NotImplemented(_)) => "not_configured",
        Err(_) => "failed",
    };
    let subject = mail.log_as.unwrap_or(&mail.subject);
    let recipients: Vec<&String> = std::iter::once(&mail.to).chain(&mail.cc).chain(&mail.bcc).collect();
    if let Err(e) = sqlx::query("insert into email_log (recipient, subject, status) select unnest($1::text[]), $2, $3")
        .bind(&recipients)
        .bind(subject)
        .bind(status)
        .execute(&app.security)
        .await
    {
        tracing::error!(error = %e, "email_log insert failed");
    }
    match &outcome {
        Ok(()) => tracing::info!(to = mail.to, subject, status, "mail sent"),
        Err(e) => tracing::warn!(to = mail.to, subject, status, error = %e, "mail not sent"),
    }
    outcome
}

fn address(value: &str) -> Result<Mailbox> {
    value
        .parse()
        .map_err(|_| Error::BadRequest("invalid recipient address".into()))
}

fn sender(user: &str, from_name: &str) -> Result<Mailbox> {
    let mut from: Mailbox = var("EMAIL_FROM")
        .unwrap_or_else(|| user.to_owned())
        .parse()
        .map_err(|_| Error::Internal("EMAIL_FROM or EMAIL_USER is not an address".into()))?;
    // No line breaks or quotes, so a name cannot add or break mail headers.
    let name: String = from_name.chars().filter(|c| !c.is_control() && *c != '"').collect();
    if !name.trim().is_empty() {
        from.name = Some(name.trim().to_owned());
    }
    Ok(from)
}

fn message(user: &str, mail: &Mail) -> Result<Message> {
    let mut builder = Message::builder()
        .from(sender(user, &mail.from_name)?)
        .to(address(&mail.to)?)
        .subject(&mail.subject);
    for cc in &mail.cc {
        builder = builder.cc(address(cc)?);
    }
    for bcc in &mail.bcc {
        builder = builder.bcc(address(bcc)?);
    }
    let both = || MultiPart::alternative_plain_html(mail.text.clone(), mail.html.clone());
    let message = if mail.files.is_empty() {
        match mail.text.is_empty() {
            true => builder.header(ContentType::TEXT_HTML).body(mail.html.clone()),
            false => builder.multipart(both()),
        }
    } else {
        let mut parts = match mail.text.is_empty() {
            true => MultiPart::mixed().singlepart(SinglePart::html(mail.html.clone())),
            false => MultiPart::mixed().multipart(both()),
        };
        for file in &mail.files {
            let content_type = ContentType::parse(&file.content_type)
                .map_err(|_| Error::Internal(format!("bad content type {}", file.content_type)))?;
            parts = parts.singlepart(Attachment::new(file.name.clone()).body(file.bytes.clone(), content_type));
        }
        builder.multipart(parts)
    };
    message.map_err(|e| Error::BadRequest(e.to_string()))
}

async fn deliver(mail: &Mail) -> Result<()> {
    let host = var("SMTP_HOST").ok_or(Error::NotImplemented("SMTP_HOST"))?;
    let port: u16 = match var("SMTP_PORT") {
        Some(p) => p
            .parse()
            .map_err(|_| Error::Internal("SMTP_PORT must be a number".into()))?,
        None => 587,
    };
    let user = var("EMAIL_USER").ok_or(Error::NotImplemented("EMAIL_USER"))?;
    let email = message(&user, mail)?;

    let plain = var("SMTP_PLAIN").as_deref() == Some("1");
    let mut builder = if plain {
        AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&host)
    } else {
        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host)
            .map_err(|e| Error::Upstream(format!("smtp relay: {e}")))?
    };
    builder = builder.port(port);
    if let Some(pass) = var("EMAIL_PASS") {
        builder = builder.credentials(Credentials::new(user, pass));
    }
    builder
        .build()
        .send(email)
        .await
        .map(|_| ())
        .map_err(|e| Error::Upstream(format!("smtp send: {e}")))
}
