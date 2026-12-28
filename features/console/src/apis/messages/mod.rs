//! Message catalog: list and upsert.
pub mod list;
pub mod upsert;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![list::route(), upsert::route()]
}
