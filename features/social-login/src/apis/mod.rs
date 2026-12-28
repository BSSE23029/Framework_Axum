pub mod social;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    social::routes()
}
