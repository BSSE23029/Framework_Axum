mod balance;
pub mod consume;

use fw_core::Route;

#[derive(serde::Serialize)]
pub struct Balance {
    pub balance: i64,
}

pub fn routes() -> Vec<Route> {
    vec![balance::balance(), consume::consume()]
}
