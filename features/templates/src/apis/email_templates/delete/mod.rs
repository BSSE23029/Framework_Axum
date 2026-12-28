use super::Template;
use crate::apis::Id;
use fw_core::{api, App, Ctx, Db, Result};

async fn guard(_: &App, ctx: &Ctx, db: &mut Db, input: &mut Id) -> Result<()> {
    crate::guard::allow(ctx, db, Some(input.id), None).await
}

api! {
    name: delete_template, route: DELETE "/email-templates/{id}", permission: "templates.write", before: guard,
    input: Id, output: Template, sql: "src/apis/email_templates/delete/query.sql",
    params: [ctx.tenant_id, input.id], fetch: optional,
}
