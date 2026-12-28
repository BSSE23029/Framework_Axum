//! PUT /profile: name, phone and language. Absent fields stay.
use axum::extract::State;
use fw_core::{authorise, validators, Access, App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Change {
    #[validate(length(max = 200), custom(function = validators::not_blank))]
    full_name: Option<String>,
    #[validate(custom(function = validators::phone))]
    phone: Option<String>,
    #[validate(length(min = 2, max = 10))]
    language: Option<String>,
}

#[derive(serde::Serialize)]
struct Saved {
    phone: Option<String>,
    full_name: String,
    language: String,
}

async fn update(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Session).await?;
    let input: Change = req.input()?;
    let row = sqlx::query_file_as!(
        Saved,
        "src/apis/profile/update/query.sql",
        ctx.user_id,
        input.full_name,
        input.phone,
        input.language
    )
    .fetch_one(&app.main)
    .await?;
    Ok(Reply::ok(&row)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("PUT", "/profile", update)
}
