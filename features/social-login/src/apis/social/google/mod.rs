use super::{finish, jwks, list, IdToken, Provider};
use axum::extract::State;
use fw_core::{App, Incoming, Reply, Result, Route};

async fn google(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let t: IdToken = req.input()?;
    let p = Provider {
        name: "google",
        jwks_url: jwks("GOOGLE_JWKS_URL", "https://www.googleapis.com/oauth2/v3/certs"),
        audience: list("GOOGLE_CLIENT_ID")?,
        issuers: vec!["https://accounts.google.com".into(), "accounts.google.com".into()],
    };
    finish(&app, &req, p, &t.id_token).await
}

pub fn route() -> Route {
    Route::new("POST", "/auth/social/google", google)
}
