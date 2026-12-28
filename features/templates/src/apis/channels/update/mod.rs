use super::Channel;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct ChannelChange {
    id: i64,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    theme_id: Option<i64>,
}

api! {
    name: update_channel, route: PUT "/template-channels/{id}", permission: "templates.write",
    input: ChannelChange, output: Channel, sql: "src/apis/channels/update/query.sql",
    params: [ctx.tenant_id, input.id, input.active, input.theme_id], fetch: optional,
}
