use super::Item;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct NewItem {
    #[validate(length(min = 1, max = 200))]
    name: String,
    #[serde(default)]
    description: String,
    #[validate(range(min = 0))]
    #[serde(default)]
    price_cents: i64,
}

api! {
    name: add_item, route: POST "/items", permission: "items.write",
    input: NewItem, output: Item, sql: "src/apis/items/add/query.sql",
    params: [ctx.tenant_id, input.name, input.description, input.price_cents], fetch: one, message: "item.created",
}
