use super::Variable;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct VariableChange {
    id: i64,
    #[validate(length(min = 1, max = 100))]
    name: String,
    #[validate(length(min = 1, max = 50))]
    #[serde(default = "text")]
    kind: String,
    #[validate(length(max = 2000))]
    #[serde(default)]
    test_value: String,
}

fn text() -> String {
    "text".into()
}

api! {
    name: update_variable, route: PUT "/template-variables/{id}", permission: "templates.write",
    input: VariableChange, output: Variable, sql: "src/apis/variables/update/query.sql",
    params: [ctx.tenant_id, input.id, input.name, input.kind, input.test_value], fetch: optional,
}
