use super::{finish, jwks, list, IdToken, Provider};
use axum::extract::State;
use fw_core::{App, Incoming, Reply, Result, Route};

async fn apple(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let t: IdToken = req.input()?;
    let audience = list("APPLE_CLIENT_ID").or_else(|_| list("APPLE_BUNDLE_ID"))?;
    let p = Provider {
        name: "apple",
        jwks_url: jwks("APPLE_JWKS_URL", "https://appleid.apple.com/auth/keys"),
        audience,
        issuers: vec!["https://appleid.apple.com".into()],
    };
    finish(&app, &req, p, &t.id_token).await
}

pub fn route() -> Route {
    Route::new("POST", "/auth/social/apple", apple)
}
