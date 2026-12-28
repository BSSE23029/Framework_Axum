use super::Template;
use fw_core::{api, App, Ctx, Db, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct TemplateChange {
    id: i64,
    #[validate(length(min = 1, max = 150))]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    channel_id: Option<i64>,
    #[serde(default)]
    theme_id: Option<i64>,
    #[serde(default)]
    subject: String,
    #[serde(default)]
    body_html: String,
    #[serde(default)]
    body_text: String,
    /// Shown as the sender's name; the address stays the configured one.
    #[serde(default)]
    #[validate(length(max = 150))]
    sender_name: String,
}

async fn guard(_: &App, ctx: &Ctx, db: &mut Db, input: &mut TemplateChange) -> Result<()> {
    crate::guard::allow(ctx, db, Some(input.id), Some(&input.name)).await
}

api! {
    name: update_template, route: PUT "/email-templates/{id}", permission: "templates.write", before: guard,
    input: TemplateChange, output: Template, sql: "src/apis/email_templates/update/query.sql",
    params: [ctx.tenant_id, input.id, input.name, input.description, input.channel_id, input.theme_id, input.subject, input.body_html, input.body_text, input.sender_name], fetch: optional,
}
