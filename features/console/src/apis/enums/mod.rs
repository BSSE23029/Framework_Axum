//! Enum types and their labels.
pub mod list;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![list::route()]
}
