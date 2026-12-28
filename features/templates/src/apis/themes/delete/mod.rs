use super::Theme;
use crate::apis::Id;
use fw_core::api;

api! {
    name: delete_theme, route: DELETE "/template-themes/{id}", permission: "templates.write",
    input: Id, output: Theme, sql: "src/apis/themes/delete/query.sql",
    params: [ctx.tenant_id, input.id], fetch: optional,
}
