use super::Variable;
use fw_core::api;
use fw_core::list::ListInput;

api! {
    name: list_variable, route: GET "/template-variables", permission: "templates.read",
    input: ListInput, output: Variable, sql: "src/apis/variables/list/query.sql",
    params: [ctx.tenant_id], fetch: all,
}
