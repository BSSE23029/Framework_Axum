//! DELETE /profile/devices/{id}: end its sessions and forget that it was trusted.
use axum::extract::State;
use fw_core::{authorise, Access, App, Error, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, serde::Serialize, validator::Validate)]
struct One {
    id: i64,
}

async fn revoke(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Session).await?;
    let input: One = req.input()?;
    sqlx::query_file!("src/sql/revoke_device.sql", input.id, ctx.user_id)
        .fetch_optional(&app.main)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(Reply::ok(&input)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("DELETE", "/profile/devices/{id}", revoke)
}
