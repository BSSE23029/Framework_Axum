use super::Theme;
use fw_core::api;
use fw_core::list::ListInput;

api! {
    name: list_theme, route: GET "/template-themes", permission: "templates.read",
    input: ListInput, output: Theme, sql: "src/apis/themes/list/query.sql",
    params: [ctx.tenant_id], fetch: all,
}
