use super::Count;
use fw_core::api;
use fw_core::list::ListInput;

api! {
    name: unread_count, route: GET "/notifications/unread-count", auth: session,
    input: ListInput, output: Count, sql: "src/apis/notifications/unread/query.sql",
    params: [ctx.tenant_id, ctx.user_id], fetch: one,
}
