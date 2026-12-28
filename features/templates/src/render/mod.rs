//! Renders a template: variables, theme wrapper and HTML escaping. Values are always escaped in HTML.
use fw_core::{Error, Result};
use sqlx::PgPool;
use std::collections::HashMap;

#[derive(serde::Serialize)]
pub struct Rendered {
    pub subject: String,
    pub sender_name: String,
    pub html: String,
    pub text: String,
}

/// Loads a template (`published` picks the sent version, otherwise the draft) and renders it.
pub async fn load(
    db: &PgPool,
    tenant_id: i64,
    id: i64,
    published: bool,
    given: &HashMap<String, String>,
) -> Result<Rendered> {
    let src = sqlx::query_file!("src/render/source.sql", tenant_id, id)
        .fetch_optional(db)
        .await?
        .ok_or(Error::NotFound)?;
    if src.channel_active == Some(false) {
        return Err(Error::BadRequest("the template's channel is inactive".into()));
    }
    let (sender, subject, body, text) = if published {
        match (src.published_subject, src.published_html, src.published_text) {
            (Some(s), Some(h), Some(t)) => (src.published_sender_name.unwrap_or_default(), s, h, t),
            _ => return Err(Error::BadRequest("template is not published".into())),
        }
    } else {
        (src.sender_name, src.subject, src.body_html, src.body_text)
    };

    // Test values are the fallback; request values win.
    let mut vars: HashMap<String, String> = sqlx::query_file!("src/render/variables.sql", tenant_id)
        .fetch_all(db)
        .await?
        .into_iter()
        .map(|r| (r.name, r.test_value))
        .collect();
    vars.extend(given.iter().map(|(k, v)| (k.clone(), v.clone())));

    let theme = match src.theme_id {
        Some(theme_id) => {
            sqlx::query_file!("src/render/theme.sql", tenant_id, theme_id)
                .fetch_optional(db)
                .await?
        }
        None => None,
    };
    let html = match theme {
        Some(t) => {
            let accent = if valid_color(&t.accent_color) {
                t.accent_color.as_str()
            } else {
                "#111111"
            };
            format!(
                r#"<div style="border-top:4px solid {accent};font-family:Helvetica,Arial,sans-serif;padding:16px">{}{}{}</div>"#,
                fill(&t.header_html, &vars, true),
                fill(&body, &vars, true),
                fill(&t.footer_html, &vars, true)
            )
        }
        None => fill(&body, &vars, true),
    };
    Ok(Rendered {
        subject: fill(&subject, &vars, false),
        sender_name: fill(&sender, &vars, false),
        html,
        text: fill(&text, &vars, false),
    })
}

/// The published template with the given values only: no theme and no stored test values, so nothing
/// outside the template row can change what goes out. For mails that carry secrets.
pub async fn alone(db: &PgPool, tenant_id: i64, id: i64, given: &HashMap<String, String>) -> Result<Rendered> {
    let src = sqlx::query_file!("src/render/source.sql", tenant_id, id)
        .fetch_optional(db)
        .await?
        .ok_or(Error::NotFound)?;
    let (Some(subject), Some(html), Some(text)) = (src.published_subject, src.published_html, src.published_text)
    else {
        return Err(Error::BadRequest("template is not published".into()));
    };
    Ok(Rendered {
        subject: fill(&subject, given, false),
        sender_name: fill(&src.published_sender_name.unwrap_or_default(), given, false),
        html: fill(&html, given, true),
        text: fill(&text, given, false),
    })
}

/// Replaces `{{name}}` tokens. Unknown names render as empty text.
pub fn fill(text: &str, vars: &HashMap<String, String>, escape: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        let value = vars.get(after[..end].trim()).map(String::as_str).unwrap_or("");
        if escape {
            out.push_str(&escape_html(value));
        } else {
            out.push_str(value);
        }
        rest = &after[end + 2..];
    }
    // Keeps any unclosed `{{` text as written.
    out.push_str(rest);
    out
}

pub fn escape_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            c => out.push(c),
        }
    }
    out
}

fn valid_color(c: &str) -> bool {
    c.strip_prefix('#')
        .is_some_and(|h| (3..=6).contains(&h.len()) && h.chars().all(|ch| ch.is_ascii_hexdigit()))
}
