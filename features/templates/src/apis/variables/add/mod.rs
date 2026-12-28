use super::Variable;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct NewVariable {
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
    name: add_variable, route: POST "/template-variables", permission: "templates.write",
    input: NewVariable, output: Variable, sql: "src/apis/variables/add/query.sql",
    params: [ctx.tenant_id, input.name, input.kind, input.test_value], fetch: one,
}
