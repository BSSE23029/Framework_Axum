//! POST /admin/db/query: free SQL, one SELECT, READ ONLY transaction, statement timeout, protected tables refused.
use crate::common::{pool, read_only};
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct SqlInput {
    db: Option<String>,
    #[validate(length(min = 1, max = 10_000))]
    sql: String,
}

async fn run(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let input: SqlInput = req.input()?;
    let db = pool(&app, input.db.as_deref())?;
    crate::guard::check(db, &input.sql).await?;
    let rows = read_only(db, &input.sql).await?;
    Ok(Reply::ok(&rows)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("POST", "/admin/db/query", run)
}
