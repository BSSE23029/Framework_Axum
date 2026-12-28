use super::Variable;
use crate::apis::Id;
use fw_core::api;

api! {
    name: delete_variable, route: DELETE "/template-variables/{id}", permission: "templates.write",
    input: Id, output: Variable, sql: "src/apis/variables/delete/query.sql",
    params: [ctx.tenant_id, input.id], fetch: optional,
}
