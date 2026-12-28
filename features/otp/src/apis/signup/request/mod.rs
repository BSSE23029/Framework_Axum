//! POST /auth/signup/request: mail a code. A taken address, or too many requests (one a minute, three
//! unused an hour), gets the same answer and no mail.
use super::code_hash;
use crate::apis::otp::{device_of, EmailInput};
use axum::extract::State;
use fw_core::{api_reply, App, Incoming, Reply, Result, Route};

async fn request(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let input: EmailInput = req.input()?;
    fw_core::email::require(&app, &input.email).await?;
    let email = input.email.to_lowercase();
    let (device, _) = device_of(&req);
    let code = format!("{:06}", rand::random::<u32>() % 1_000_000);
    let hash = code_hash(&app, &email, device, &code);
    let mut tx = app.main.begin().await?;
    sqlx::query_file!("src/apis/signup/request/lock.sql", email)
        .execute(&mut *tx)
        .await?;
    let row = sqlx::query_file!("src/apis/signup/request/query.sql", email, device, hash)
        .fetch_optional(&mut *tx)
        .await?;
    tx.commit().await?;
    if let Some(row) = row {
        let body = format!("<p>Your code is <b>{code}</b>.</p>");
        if let Err(e) = fw_mail::send(&app, &email, "Your sign-up code", &body).await {
            // An undelivered code must not hold the limits.
            sqlx::query_file!("src/apis/signup/request/discard.sql", row.id)
                .execute(&app.main)
                .await?;
            return Err(e);
        }
    }
    api_reply(serde_json::json!({ "sent": true }))
}

pub fn route() -> Route {
    Route::new("POST", "/auth/signup/request", request)
}
