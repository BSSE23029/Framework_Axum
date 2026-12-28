use super::Theme;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct ThemeChange {
    id: i64,
    #[validate(length(min = 1, max = 100))]
    name: String,
    #[validate(length(max = 20))]
    #[serde(default = "accent")]
    accent_color: String,
    #[serde(default)]
    header_html: String,
    #[serde(default)]
    footer_html: String,
}

fn accent() -> String {
    "#111111".into()
}

api! {
    name: update_theme, route: PUT "/template-themes/{id}", permission: "templates.write",
    input: ThemeChange, output: Theme, sql: "src/apis/themes/update/query.sql",
    params: [ctx.tenant_id, input.id, input.name, input.accent_color, input.header_html, input.footer_html], fetch: optional,
}
