use super::Channel;
use fw_core::api;
use fw_core::list::ListInput;

api! {
    name: list_channel, route: GET "/template-channels", permission: "templates.read",
    input: ListInput, output: Channel, sql: "src/apis/channels/list/query.sql",
    params: [ctx.tenant_id], fetch: all,
}
