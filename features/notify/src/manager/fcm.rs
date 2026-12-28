//! FCM HTTP v1. The access token is minted from the service account file named by
//! `NOTIFY_FCM_SERVICE_ACCOUNT` and reused until shortly before it expires.
use super::Message;
use fw_core::{config::var, App, Error, Result};
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";

#[derive(Deserialize)]
struct Account {
    project_id: String,
    client_email: String,
    private_key: String,
    token_uri: String,
}

#[derive(Deserialize)]
struct Minted {
    access_token: String,
    expires_in: u64,
}

/// Access token and when to replace it, per account. The lock is held while minting, so one request does it.
static CACHE: Mutex<Option<HashMap<String, (String, Instant)>>> = Mutex::const_new(None);

fn account() -> Result<Account> {
    let path = var("NOTIFY_FCM_SERVICE_ACCOUNT").ok_or(Error::NotImplemented("NOTIFY_FCM_SERVICE_ACCOUNT"))?;
    // Never echo the file: it holds a private key.
    let bad = |_| Error::Internal("the FCM service account file cannot be read".into());
    let text = std::fs::read_to_string(path).map_err(|e| bad(e.to_string()))?;
    serde_json::from_str(&text).map_err(|e| bad(e.to_string()))
}

/// `stale` is a token the provider has just refused.
async fn access_token(app: &App, account: &Account, stale: Option<&str>) -> Result<String> {
    let mut cache = CACHE.lock().await;
    let cache = cache.get_or_insert_with(HashMap::new);
    let key = format!("{} {}", account.client_email, account.token_uri);
    if let Some((token, until)) = cache.get(&key) {
        if Instant::now() < *until && stale != Some(token) {
            return Ok(token.clone());
        }
    }
    let now = chrono::Utc::now().timestamp();
    let claims = json!({
        "iss": account.client_email, "scope": SCOPE, "aud": account.token_uri,
        "iat": now, "exp": now + 3600,
    });
    let signed = EncodingKey::from_rsa_pem(account.private_key.as_bytes())
        .and_then(|k| encode(&Header::new(Algorithm::RS256), &claims, &k))
        .map_err(|_| Error::Internal("the FCM service account key is not usable".into()))?;
    let minted: Minted = app
        .http
        .post(&account.token_uri)
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
            ("assertion", &signed),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let until = Instant::now() + Duration::from_secs(minted.expires_in.saturating_sub(60));
    cache.insert(key, (minted.access_token.clone(), until));
    Ok(minted.access_token)
}

/// What happened to one device.
enum Sent {
    Yes,
    /// The app was removed or the token replaced.
    Gone,
    No(Error),
}

/// FCM data values must be strings.
fn strings(data: &Value) -> HashMap<String, String> {
    let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
    data.as_object()
        .map(|o| o.iter().map(|(k, v)| (k.clone(), text(v))).collect())
        .unwrap_or_default()
}

async fn post(app: &App, url: &str, access: &str, body: &Value) -> Result<reqwest::Response> {
    Ok(app.http.post(url).bearer_auth(access).json(body).send().await?)
}

async fn deliver(app: &App, url: &str, account: &Account, body: &Value) -> Result<Sent> {
    let mut access = access_token(app, account, None).await?;
    let mut res = post(app, url, &access, body).await?;
    if res.status() == reqwest::StatusCode::UNAUTHORIZED {
        access = access_token(app, account, Some(&access)).await?;
        res = post(app, url, &access, body).await?;
    }
    let Err(error) = res.error_for_status_ref().map(|_| ()) else {
        return Ok(Sent::Yes);
    };
    // Only `UNREGISTERED` drops a token: a bad payload is `INVALID_ARGUMENT` for every device.
    let reply: Value = res.json().await.unwrap_or_default();
    let gone = reply["error"]["details"]
        .as_array()
        .is_some_and(|d| d.iter().any(|d| d["errorCode"] == "UNREGISTERED"));
    Ok(if gone { Sent::Gone } else { Sent::No(error.into()) })
}

/// Succeeds when at least one device took the message. Dead tokens are removed.
pub async fn push(app: &App, tokens: &[String], msg: &Message) -> Result<()> {
    if tokens.is_empty() {
        return Err(Error::BadRequest("user has no push device".into()));
    }
    let account = account()?;
    let base = var("NOTIFY_FCM_BASE_URL").unwrap_or_else(|| "https://fcm.googleapis.com".into());
    let url = format!("{base}/v1/projects/{}/messages:send", account.project_id);
    let data = strings(&msg.data);
    let mut delivered = false;
    let mut failed = Error::BadRequest("user has no push device".into());
    for token in tokens {
        let body = json!({ "message": {
            "token": token,
            "notification": { "title": msg.title, "body": msg.body },
            "data": data,
            "android": { "priority": "high", "notification": { "sound": "default" } },
            "apns": { "payload": { "aps": { "sound": "default", "badge": 1, "content-available": 1 } } },
        }});
        match deliver(app, &url, &account, &body).await.unwrap_or_else(Sent::No) {
            Sent::Yes => delivered = true,
            Sent::Gone => {
                sqlx::query_file!("src/manager/drop_push_token.sql", token)
                    .execute(&app.main)
                    .await?;
            }
            Sent::No(e) => failed = e,
        }
    }
    if delivered {
        Ok(())
    } else {
        Err(failed)
    }
}
