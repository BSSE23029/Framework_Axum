//! Translations of record values and enum labels. They live in `main`, beside the lookup tables they name.
mod apis;

pub fn routes() -> Vec<fw_core::Route> {
    apis::routes()
}
