use super::Template;
use fw_core::{api, App, Ctx, Db, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct CopyTemplate {
    id: i64,
    #[validate(length(min = 1, max = 150))]
    name: String,
}

async fn guard(_: &App, ctx: &Ctx, db: &mut Db, input: &mut CopyTemplate) -> Result<()> {
    crate::guard::allow(ctx, db, None, Some(&input.name)).await
}

api! {
    name: copy_template, route: POST "/email-templates/{id}/copy", permission: "templates.write", before: guard,
    input: CopyTemplate, output: Template, sql: "src/apis/email_templates/copy/query.sql",
    params: [ctx.tenant_id, input.id, input.name], fetch: optional,
}
