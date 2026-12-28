mod consume;
mod list;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Service {
    pub subscription_id: i64,
    pub plan_id: i64,
    pub service: String,
    pub count_cap: Option<i64>,
    pub credits_per_use: i64,
    pub used: i64,
}

pub fn routes() -> Vec<Route> {
    vec![list::list_services(), consume::use_service()]
}
