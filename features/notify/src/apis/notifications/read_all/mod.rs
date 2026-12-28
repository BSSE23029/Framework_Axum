use super::Count;
use fw_core::api;
use fw_core::list::ListInput;

api! {
    name: read_all, route: POST "/notifications/read-all", auth: session,
    input: ListInput, output: Count, sql: "src/apis/notifications/read_all/query.sql",
    params: [ctx.tenant_id, ctx.user_id], fetch: one,
}
