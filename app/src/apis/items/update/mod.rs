use super::Item;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct ItemChange {
    id: i64,
    #[validate(length(min = 1, max = 200))]
    name: String,
    #[serde(default)]
    description: String,
    #[validate(range(min = 0))]
    #[serde(default)]
    price_cents: i64,
    #[serde(default)]
    active: bool,
}

api! {
    name: update_item, route: PUT "/items/{id}", permission: "items.write",
    input: ItemChange, output: Item, sql: "src/apis/items/update/query.sql",
    params: [ctx.tenant_id, input.id, input.name, input.description, input.price_cents, input.active], fetch: optional, message: "item.updated",
}
