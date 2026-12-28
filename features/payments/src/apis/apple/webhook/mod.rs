use crate::apple;
use crate::flow;
use axum::extract::State;
use chrono::{DateTime, TimeZone, Utc};
use fw_core::{App, Ctx, Error, Incoming, Reply, Result};
use serde_json::Value;

#[derive(serde::Deserialize)]
struct Envelope {
    #[serde(rename = "signedPayload")]
    signed_payload: String,
}

#[derive(serde::Deserialize)]
pub struct Link {
    tenant_id: i64,
    user_id: i64,
}

/// App Store Server Notifications V2. Both the notification and the transaction inside it are JWS-verified;
/// the notification UUID makes redelivery a no-op.
pub async fn notification(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let envelope: Envelope = serde_json::from_slice(&req.body).map_err(|e| Error::BadRequest(e.to_string()))?;
    let note = apple::verify_jws(&envelope.signed_payload)?;
    let uuid = str_field(&note, "notificationUUID")?;
    let kind = str_field(&note, "notificationType")?;
    let info_jws = note["data"]["signedTransactionInfo"]
        .as_str()
        .ok_or(Error::BadRequest("no transaction in notification".into()))?;
    let info = apple::verify_jws(info_jws)?;
    apple::same_app(&note["data"]["bundleId"])?;
    apple::same_app(&info["bundleId"])?;
    let original = str_field(&info, "originalTransactionId")?;
    let product = str_field(&info, "productId")?;
    let expires: Option<DateTime<Utc>> = info["expiresDate"]
        .as_i64()
        .and_then(|ms| Utc.timestamp_millis_opt(ms).single());
    let expires = expires.ok_or(Error::BadRequest("no expiry in transaction".into()))?;
    let status = apply(&app, &uuid, &kind, &original, &product, expires).await?;
    Reply::ok(&serde_json::json!({ "status": status }))
}

/// What a verified notification changes: the subscription and the permissions its plan unlocks.
pub async fn apply(
    app: &App,
    uuid: &str,
    kind: &str,
    original: &str,
    product: &str,
    expires: DateTime<Utc>,
) -> Result<&'static str> {
    let link = fw_core::sqlx::query_file_as!(Link, "src/apis/apple/webhook/link.sql", original)
        .fetch_optional(&app.main)
        .await?
        .ok_or(Error::NotFound)?;
    let ctx = Ctx {
        tenant_id: link.tenant_id,
        user_id: link.user_id,
        ..Ctx::default()
    };
    let db = app.db(&ctx).await?;
    let mut tx = db.begin().await?;
    if !flow::record_event(&mut tx, "apple", uuid).await? {
        tx.commit().await?;
        return Ok("duplicate");
    }
    let status = match kind {
        "SUBSCRIBED" | "DID_RENEW" | "OFFER_REDEEMED" => "active",
        "EXPIRED" | "REVOKE" | "REFUND" | "GRACE_PERIOD_EXPIRED" => "expired",
        _ => {
            tx.commit().await?;
            return Ok("ignored");
        }
    };
    let subscription = fw_core::sqlx::query_file!(
        "src/apis/apple/webhook/renew.sql",
        ctx.tenant_id,
        link.user_id,
        status,
        expires,
        original,
        product
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    if status == "active" {
        flow::grant(
            app,
            &mut tx,
            ctx.tenant_id,
            link.user_id,
            subscription.id,
            expires,
            &subscription.grants,
        )
        .await?;
        flow::activate_user(app, link.user_id).await?;
    } else {
        flow::revoke_grants(app, &mut tx, ctx.tenant_id, subscription.id).await?;
    }
    tx.commit().await?;
    Ok(status)
}

fn str_field(v: &Value, key: &str) -> Result<String> {
    v[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| Error::BadRequest(format!("missing {key}")))
}
