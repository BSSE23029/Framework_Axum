use super::Template;
use crate::apis::Id;
use fw_core::api;

api! {
    name: get_template, route: GET "/email-templates/{id}", permission: "templates.read",
    input: Id, output: Template, sql: "src/apis/email_templates/get/query.sql",
    params: [ctx.tenant_id, input.id], fetch: optional,
}
