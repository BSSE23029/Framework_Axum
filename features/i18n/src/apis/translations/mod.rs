//! One tenant's translations: list, save, delete and machine-translate what is missing.
mod delete;
mod list;
mod save;
mod translate_all;

use fw_core::Route;
use validator::Validate;

pub const PERMISSION: &str = "translations.write";

/// Which value is translated, into which language.
#[derive(serde::Deserialize, Validate)]
pub struct Target {
    #[validate(length(min = 1, max = 100))]
    entity: String,
    #[validate(length(min = 1, max = 200))]
    key: String,
    #[validate(length(min = 1, max = 100))]
    #[serde(default = "name")]
    field: String,
    #[validate(length(min = 2, max = 10))]
    language: String,
}

fn name() -> String {
    "name".into()
}

#[derive(serde::Serialize)]
pub struct Translation {
    entity: String,
    key: String,
    field: String,
    language: String,
    text: String,
}

pub fn routes() -> Vec<Route> {
    vec![
        Route::new("GET", "/translations", list::list),
        Route::new("PUT", "/translations", save::save),
        Route::new("DELETE", "/translations", delete::delete),
        Route::new("POST", "/translations/translate-all", translate_all::translate_all),
    ]
}
