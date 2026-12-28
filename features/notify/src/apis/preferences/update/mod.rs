use super::Preference;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct PreferenceChange {
    #[validate(length(min = 1, max = 20))]
    channel: String,
    #[serde(default = "yes")]
    enabled: bool,
}

fn yes() -> bool {
    true
}

// The check constraint on the channel column rejects unknown channels as a bad request.
api! {
    name: update_preference, route: PUT "/notification-preferences/{channel}", auth: session,
    input: PreferenceChange, output: Preference, sql: "src/apis/preferences/update/query.sql",
    params: [ctx.tenant_id, ctx.user_id, input.channel, input.enabled], fetch: one,
}
