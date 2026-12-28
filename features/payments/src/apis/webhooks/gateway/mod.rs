use crate::flow;
use crate::gateways::{self, Gateway, Outcome, Status};
use axum::extract::State;
use axum::response::{IntoResponse, Redirect, Response};
use fw_core::{config, App, Ctx, Error, Incoming, Reply, Result};

#[derive(serde::Deserialize)]
pub struct Link {
    tenant_id: i64,
    user_id: i64,
}

fn gateway_of(req: &Incoming) -> String {
    let found = req.params.iter().find(|(k, _)| k == "gateway");
    found.map(|(_, v)| v.clone()).unwrap_or_default()
}

/// Verifies, records the event once, then settles or fails the transaction. Returns and webhooks for
/// the same payment settle it only once.
async fn receive(app: &App, gateway: &dyn Gateway, outcome: Outcome) -> Result<&'static str> {
    if outcome.billing.is_some() {
        return super::billing::receive(app, outcome).await;
    }
    if outcome.status == Status::Pending {
        return Ok("ignored");
    }
    let link = fw_core::sqlx::query_file_as!(
        Link,
        "src/apis/webhooks/gateway/link.sql",
        outcome.reference,
        gateway.name()
    )
    .fetch_optional(&app.main)
    .await?
    .ok_or(Error::NotFound)?;
    let ctx = Ctx {
        tenant_id: link.tenant_id,
        user_id: link.user_id,
        ..Ctx::default()
    };
    let mut tx = app.db(&ctx).await?.begin().await?;
    if !flow::record_event(&mut tx, gateway.name(), &outcome.event_id).await? {
        return Ok("duplicate");
    }
    let status = if outcome.status == Status::Paid {
        if outcome.amount_cents.is_none() {
            return Err(Error::BadRequest("payment callback carries no amount".into()));
        }
        match flow::settle(app, &mut tx, ctx.tenant_id, &outcome.reference, &outcome, None).await? {
            Some(user) => {
                // Activation (main DB) runs before commit so a failure here is retried by the gateway.
                flow::activate_user(app, user).await?;
                "paid"
            }
            None => "already_processed",
        }
    } else {
        flow::fail(&mut tx, ctx.tenant_id, &outcome.reference).await?;
        "failed"
    };
    tx.commit().await?;
    Ok(status)
}

async fn status_of(app: &App, req: &Incoming) -> Result<&'static str> {
    let gateway = gateways::by_name(&gateway_of(req))?;
    let outcome = gateway.verify(req)?;
    receive(app, gateway.as_ref(), outcome).await
}

/// Server-to-server notification. JazzCash expects a bare three-digit code.
pub async fn webhook(State(app): State<App>, req: Incoming) -> Response {
    let result = status_of(&app, &req).await;
    if gateway_of(&req) == "jazzcash" {
        return match result {
            Ok(_) => "000".into_response(),
            Err(e) => (e.status(), "199").into_response(),
        };
    }
    result
        .and_then(|status| Reply::ok(&serde_json::json!({ "status": status })))
        .into_response()
}

/// The customer's browser coming back: always a redirect to the web app, never the reason.
pub async fn browser_return(State(app): State<App>, req: Incoming) -> Response {
    let name = gateway_of(&req);
    let page = match name.as_str() {
        // Their return carries nothing signed; the webhook decides.
        "stripe" | "authorize_net" => "pending",
        _ => match returned(&app, &req).await {
            Ok(Status::Paid) => "success",
            Ok(Status::Failed) => "failure",
            Ok(Status::Pending) => "pending",
            Err(e) => {
                tracing::warn!(%e, gateway = name, "return not verified");
                "error"
            }
        },
    };
    let base = config::var("FRONTEND_URL")
        .or_else(|| config::var("APP_URL"))
        .unwrap_or_default();
    let mut to = format!("{}/payment/{page}", base.trim_end_matches('/'));
    if gateways::KNOWN.contains(&name.as_str()) {
        to = format!("{to}?gateway={name}");
    }
    Redirect::to(&to).into_response()
}

async fn returned(app: &App, req: &Incoming) -> Result<Status> {
    let gateway = gateways::by_name(&gateway_of(req))?;
    let outcome = gateway.verify(req)?;
    let status = outcome.status;
    receive(app, gateway.as_ref(), outcome).await?;
    Ok(status)
}
