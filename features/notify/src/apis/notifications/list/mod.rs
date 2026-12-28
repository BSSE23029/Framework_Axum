use super::Notification;
use fw_core::api;
use fw_core::list::ListInput;

api! {
    name: list_notifications, route: GET "/notifications", auth: session,
    input: ListInput, output: Notification, sql: "src/apis/notifications/list/query.sql",
    params: [ctx.tenant_id, ctx.user_id], fetch: all,
}
