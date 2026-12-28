//! User activity: admin list.
pub mod list;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![list::route()]
}
