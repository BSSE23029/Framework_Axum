use super::{finish, jwks, one, IdToken, Provider};
use axum::extract::State;
use fw_core::{App, Incoming, Reply, Result, Route};

async fn firebase(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let t: IdToken = req.input()?;
    let project = one("FIREBASE_PROJECT_ID")?;
    let p = Provider {
        name: "firebase",
        jwks_url: jwks(
            "FIREBASE_JWKS_URL",
            "https://www.googleapis.com/service_accounts/v1/jwk/securetoken@system.gserviceaccount.com",
        ),
        issuers: vec![format!("https://securetoken.google.com/{project}")],
        audience: vec![project],
    };
    finish(&app, &req, p, &t.id_token).await
}

pub fn route() -> Route {
    Route::new("POST", "/auth/social/firebase", firebase)
}
