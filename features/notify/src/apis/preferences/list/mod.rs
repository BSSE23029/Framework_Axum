use super::Preference;
use fw_core::api;
use fw_core::list::ListInput;

api! {
    name: list_preferences, route: GET "/notification-preferences", auth: session,
    input: ListInput, output: Preference, sql: "src/apis/preferences/list/query.sql",
    params: [ctx.tenant_id, ctx.user_id], fetch: all,
}
