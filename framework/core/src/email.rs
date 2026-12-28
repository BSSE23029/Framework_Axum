//! Which addresses may have an account: format, the allowlist, throwaway domains and an MX lookup.
use crate::{config, App, Error, Result};
use async_trait::async_trait;
use hickory_resolver::{error::ResolveErrorKind, proto::op::ResponseCode, TokioAsyncResolver};
use std::time::Duration;
use validator::ValidateEmail;

/// Common throwaway providers; `BLOCKED_EMAIL_DOMAINS` adds more.
const DISPOSABLE: &[&str] = &[
    "10minutemail.com",
    "guerrillamail.com",
    "mailinator.com",
    "sharklasers.com",
    "temp-mail.org",
    "tempmail.com",
    "trashmail.com",
    "yopmail.com",
];

/// Whether a domain can receive mail. `App::with_mail_domains` replaces the DNS lookup, as tests do.
#[async_trait]
pub trait MailDomains: Send + Sync {
    async fn accepts_mail(&self, domain: &str) -> bool;
}

/// MX, else address records. A DNS failure lets the address through: an outage must not stop sign-ups.
pub struct Dns;

#[async_trait]
impl MailDomains for Dns {
    async fn accepts_mail(&self, domain: &str) -> bool {
        let Ok(resolver) = TokioAsyncResolver::tokio_from_system_conf() else {
            return true;
        };
        let name = format!("{}.", domain.trim_end_matches('.'));
        let lookup = async {
            match resolver.mx_lookup(name.as_str()).await {
                // A single "." exchange is the domain saying it takes no mail.
                Ok(mx) => mx.iter().any(|r| !r.exchange().is_root()),
                Err(e) => match e.kind() {
                    ResolveErrorKind::NoRecordsFound { response_code, .. } => {
                        *response_code != ResponseCode::NXDomain && resolver.lookup_ip(name.as_str()).await.is_ok()
                    }
                    _ => true,
                },
            }
        };
        tokio::time::timeout(Duration::from_millis(1500), lookup)
            .await
            .unwrap_or(true)
    }
}

#[derive(serde::Serialize)]
pub struct Report {
    pub valid: bool,
    pub format_valid: bool,
    pub allowed: bool,
    pub disposable: bool,
    pub domain_accepts_mail: bool,
    pub reason: Option<&'static str>,
}

fn domain_of(email: &str) -> String {
    email.rsplit_once('@').map_or("", |(_, d)| d).to_ascii_lowercase()
}

fn listed(key: &str, domain: &str) -> bool {
    config::var(key).is_some_and(|v| v.split(',').any(|d| d.trim().eq_ignore_ascii_case(domain)))
}

/// `ALLOWED_EMAIL_DOMAINS` (comma separated); empty allows every domain.
pub fn allowed(email: &str) -> bool {
    config::var("ALLOWED_EMAIL_DOMAINS").is_none() || listed("ALLOWED_EMAIL_DOMAINS", &domain_of(email))
}

pub async fn check(app: &App, email: &str) -> Report {
    let domain = domain_of(email);
    let format_valid = email.validate_email();
    let allowed = allowed(email);
    let disposable = DISPOSABLE.contains(&domain.as_str()) || listed("BLOCKED_EMAIL_DOMAINS", &domain);
    // Only a plausible address is worth a lookup.
    let domain_accepts_mail = format_valid && allowed && !disposable && app.mail_domains.accepts_mail(&domain).await;
    let reason = match () {
        () if !format_valid => Some("not an email address"),
        () if !allowed => Some("email domain is not allowed"),
        () if disposable => Some("disposable email addresses are not accepted"),
        () if !domain_accepts_mail => Some("email domain does not accept mail"),
        () => None,
    };
    Report {
        valid: reason.is_none(),
        format_valid,
        allowed,
        disposable,
        domain_accepts_mail,
        reason,
    }
}

/// For APIs that store an address: a 400 saying why it is refused.
pub async fn require(app: &App, email: &str) -> Result<()> {
    match check(app, email).await.reason {
        Some(reason) => Err(Error::BadRequest(reason.into())),
        None => Ok(()),
    }
}
