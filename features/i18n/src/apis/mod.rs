mod enums;
mod translations;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    let mut routes = translations::routes();
    routes.extend(enums::routes());
    routes
}
