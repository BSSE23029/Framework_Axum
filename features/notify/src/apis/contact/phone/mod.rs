use axum::extract::State;
use fw_core::{Access, App, Error, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct Phone {
    /// International form, such as `+923001234567`; absent or `null` removes it.
    pub phone: Option<String>,
}

fn international(phone: &str) -> bool {
    phone
        .strip_prefix('+')
        .is_some_and(|d| (8..=15).contains(&d.len()) && !d.starts_with('0') && d.bytes().all(|b| b.is_ascii_digit()))
}

/// The caller's own number. That they hold it is not checked.
pub async fn update(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = fw_core::authorise(&app, &req, Access::Session).await?;
    let input: Phone = req.input()?;
    if input.phone.as_deref().is_some_and(|p| !international(p)) {
        return Err(Error::BadRequest("phone must look like +923001234567".into()));
    }
    fw_core::sqlx::query_file!("src/apis/contact/phone/query.sql", ctx.user_id, input.phone)
        .execute(&app.main)
        .await?;
    Ok(Reply::ok(&input.phone)?.renewed(&ctx))
}
