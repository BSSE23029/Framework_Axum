//! POST /auth/validate/duplicate: is this email or phone already taken.
use axum::extract::State;
use fw_core::{api_reply, App, Incoming, Reply, Result, Route};
use validator::{Validate, ValidationError};

fn field_name(value: &str) -> Result<(), ValidationError> {
    match value {
        "email" | "phone" => Ok(()),
        _ => Err(ValidationError::new("field is email or phone")),
    }
}

#[derive(serde::Deserialize, Validate)]
struct Check {
    #[validate(custom(function = field_name))]
    field: String,
    #[validate(length(min = 1, max = 320))]
    value: String,
}

async fn duplicate(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let input: Check = req.input()?;
    let exists = sqlx::query_file_scalar!("src/apis/validate/duplicate/query.sql", input.field, input.value)
        .fetch_one(&app.main)
        .await?;
    api_reply(serde_json::json!({ "exists": exists }))
}

pub fn route() -> Route {
    Route::new("POST", "/auth/validate/duplicate", duplicate)
}
