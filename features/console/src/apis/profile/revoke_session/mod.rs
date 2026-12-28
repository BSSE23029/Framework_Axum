//! DELETE /profile/sessions/{id}
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result, Route};
use uuid::Uuid;

#[derive(serde::Deserialize, serde::Serialize, validator::Validate)]
struct One {
    id: Uuid,
}

async fn revoke(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Session).await?;
    let input: One = req.input()?;
    let done = sqlx::query_file!("src/apis/profile/revoke_session/query.sql", input.id, ctx.user_id)
        .execute(&app.main)
        .await?;
    if done.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(Reply::ok(&input)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("DELETE", "/profile/sessions/{id}", revoke)
}
