//! PUT /admin/users/{id}: change or reactivate a user. Absent fields stay. The account is global, so a
//! user shared with another tenant needs `platform.admin`.
use crate::apis::rbac::{guard, tx, users::User};
use axum::extract::State;
use fw_core::{validators, App, Error, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct Change {
    id: i64,
    email: Option<String>,
    #[validate(length(max = 200), custom(function = validators::not_blank))]
    full_name: Option<String>,
    #[validate(custom(function = validators::phone))]
    phone: Option<String>,
    #[validate(length(min = 2, max = 10))]
    language: Option<String>,
    active: Option<bool>,
}

async fn update(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, Change, _) = tx::begin(&app, &req, "admin").await?;
    guard::target(&app, &mut tx, &ctx, input.id, true).await?;
    if let Some(email) = &input.email {
        fw_core::email::require(&app, email).await?;
    }
    let user = sqlx::query_file_as!(
        User,
        "src/apis/rbac/users/update/query.sql",
        input.id,
        input.email,
        input.full_name,
        input.phone,
        input.language,
        input.active
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    if !user.active {
        sqlx::query_file!("src/sql/end_sessions.sql", user.id)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query_file!("src/sql/stale_users.sql", &[user.id])
            .execute(&mut *tx)
            .await?;
    }
    tx::finish(tx, &ctx, "user.update", user.id, &user).await
}

pub fn route() -> Route {
    Route::new("PUT", "/admin/users/{id}", update)
}
