use super::Item;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct ItemId {
    id: i64,
}

api! {
    name: get_item, route: GET "/items/{id}", permission: "items.read",
    input: ItemId, output: Item, sql: "src/apis/items/get/query.sql",
    params: [ctx.tenant_id, input.id], fetch: optional,
}
