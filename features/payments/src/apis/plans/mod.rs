mod add;
mod list;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Plan {
    pub id: i64,
    pub name: String,
    pub price_cents: i64,
    pub currency: String,
    pub duration_days: i32,
    pub credits: i64,
    pub grants: Vec<String>,
}

pub fn routes() -> Vec<Route> {
    vec![list::list_plans(), add::add_plan()]
}
