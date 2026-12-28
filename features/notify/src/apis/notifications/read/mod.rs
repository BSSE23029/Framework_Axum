use super::Notification;
use crate::apis::Id;
use fw_core::api;

api! {
    name: read_notification, route: POST "/notifications/{id}/read", auth: session,
    input: Id, output: Notification, sql: "src/apis/notifications/read/query.sql",
    params: [ctx.tenant_id, ctx.user_id, input.id], fetch: optional,
}
