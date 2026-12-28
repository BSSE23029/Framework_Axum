//! Enum labels with their translations, for dropdowns over enum columns (Node: /enum/translations).
mod translations;

use fw_core::Route;

pub fn routes() -> Vec<Route> {
    vec![Route::new("GET", "/enums/translations", translations::translations)]
}
