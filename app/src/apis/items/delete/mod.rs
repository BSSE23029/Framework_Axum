use super::Item;
use fw_core::api;
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct ItemId {
    id: i64,
}

api! {
    name: delete_item, route: DELETE "/items/{id}", permission: "items.write",
    input: ItemId, output: Item, sql: "src/apis/items/delete/query.sql",
    params: [ctx.tenant_id, input.id], fetch: optional, message: "item.deleted",
}
