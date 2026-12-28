//! POST /admin/users: create a user in the caller's tenant; no `roles` means `member`. Without a password
//! they sign in by one-time code.
use crate::apis::rbac::{tx, user_roles, user_roles::Assignment, users::User};
use axum::extract::State;
use fw_core::{auth::hash_password, validators, App, Error, Incoming, Reply, Result, Route};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
struct NewUser {
    email: String,
    #[validate(length(max = 200), custom(function = validators::not_blank))]
    full_name: String,
    #[validate(custom(function = validators::phone))]
    phone: Option<String>,
    #[validate(length(min = 2, max = 10))]
    language: Option<String>,
    #[validate(length(min = 8, max = 128))]
    password: Option<String>,
    #[serde(default)]
    #[validate(nested)]
    roles: Vec<Assignment>,
}

async fn create(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, mut input, mut tx): (_, NewUser, _) = tx::begin(&app, &req, "admin").await?;
    fw_core::email::require(&app, &input.email).await?;
    let hash = input.password.as_deref().map(hash_password).transpose()?;
    let user = sqlx::query_file_as!(
        User,
        "src/apis/rbac/users/create/query.sql",
        input.email,
        input.full_name,
        input.phone,
        input.language,
        hash
    )
    .fetch_one(&mut *tx)
    .await?;
    if input.roles.is_empty() {
        let member = sqlx::query_file_scalar!("src/apis/rbac/users/create/member.sql")
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| Error::Internal("no member role".into()))?;
        input.roles.push(Assignment {
            role_id: member,
            department_id: None,
            designation_id: None,
            scope: None,
        });
    }
    for assignment in &input.roles {
        user_roles::link(&mut tx, &ctx, user.id, assignment).await?;
    }
    tx::finish(tx, &ctx, "user.create", user.id, &user).await
}

pub fn route() -> Route {
    Route::new("POST", "/admin/users", create)
}
