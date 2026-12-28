//! PUT /admin/messages: insert or update one catalog message (per code and language), audited.
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct MessageInput {
    #[validate(length(min = 1, max = 100))]
    code: String,
    #[validate(length(min = 2, max = 10))]
    #[serde(default = "english")]
    language: String,
    #[validate(length(min = 1, max = 2000))]
    body: String,
    #[validate(range(min = 0))]
    #[serde(default)]
    priority: i32,
}

fn english() -> String {
    "en".into()
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct Message {
    code: String,
    language: String,
    body: String,
    priority: i32,
}

async fn upsert(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let input: MessageInput = req.input()?;
    let row = sqlx::query_file_as!(
        Message,
        "src/apis/messages/upsert/query.sql",
        input.code,
        input.language,
        input.body,
        input.priority,
        ctx.user_id,
        ctx.tenant_id
    )
    .fetch_one(&app.main)
    .await?;
    Ok(Reply::ok(&row)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("PUT", "/admin/messages", upsert)
}
