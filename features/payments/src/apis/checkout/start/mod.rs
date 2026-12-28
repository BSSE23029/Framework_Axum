use crate::flow::{self, NewTransaction, PlanPrice};
use crate::gateways::{self, authorize_net::AuthorizeNet, authorize_net::Charge, Outcome, Payment};
use crate::util;
use axum::extract::State;
use axum::http::StatusCode;
use fw_core::{authorise, Access, App, Ctx, Error, Incoming, Reply, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate, Default)]
pub struct Start {
    #[validate(range(min = 1))]
    pub plan_id: i64,
    /// Not needed for a free plan.
    #[validate(length(max = 32))]
    #[serde(default)]
    pub gateway: String,
    /// Charge this saved card now instead of opening a hosted page (authorize_net).
    pub method_id: Option<i64>,
    #[serde(default)]
    pub txn_type: String,
    #[validate(length(max = 20))]
    #[serde(default)]
    pub phone: String,
}

pub struct Method {
    customer_ref: String,
    method_ref: String,
}

/// Starts a payment. The price comes from the plan row; the client never sends an amount.
pub async fn start(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("payments.checkout")).await?;
    let input: Start = req.input()?;
    Ok(pay(&app, &ctx, &input, None).await?.renewed(&ctx))
}

/// `replaces` is the subscription an upgrade ends once this payment settles.
pub async fn pay(app: &App, ctx: &Ctx, input: &Start, replaces: Option<i64>) -> Result<Reply> {
    let db = app.db(ctx).await?;
    let plan = fw_core::sqlx::query_file_as!(
        PlanPrice,
        "src/apis/checkout/start/plan.sql",
        ctx.tenant_id,
        input.plan_id
    )
    .fetch_optional(&db)
    .await?
    .ok_or(Error::NotFound)?;
    let reference = util::new_reference(ctx.tenant_id);
    let mut row = NewTransaction {
        tenant_id: ctx.tenant_id,
        user_id: ctx.user_id,
        plan_id: plan.id,
        reference: &reference,
        gateway: "free",
        amount_cents: plan.price_cents,
        currency: &plan.currency,
        replaces,
        ..NewTransaction::default()
    };

    if plan.price_cents == 0 {
        let mut tx = db.begin().await?;
        fw_core::sqlx::query_file!(
            "src/apis/checkout/start/claim_free.sql",
            ctx.tenant_id,
            ctx.user_id,
            plan.id
        )
        .execute(&mut *tx)
        .await?;
        flow::open(app, &mut tx, &row).await?;
        flow::settle(app, &mut tx, ctx.tenant_id, &reference, &Outcome::default(), None).await?;
        flow::activate_user(app, ctx.user_id).await?;
        tx.commit().await?;
        return Reply::ok(&serde_json::json!({ "status": "paid", "reference": reference }));
    }
    if !gateways::KNOWN.contains(&input.gateway.as_str()) {
        return Err(Error::BadRequest("unknown gateway".into()));
    }
    row.gateway = &input.gateway;

    if let Some(method_id) = input.method_id {
        if input.gateway != "authorize_net" || plan.currency != "USD" {
            return Err(Error::BadRequest("saved cards charge USD through authorize_net".into()));
        }
        let gateway = AuthorizeNet::from_env()?;
        let method = fw_core::sqlx::query_file_as!(
            Method,
            "src/apis/checkout/start/method.sql",
            ctx.tenant_id,
            ctx.user_id,
            method_id,
            input.gateway
        )
        .fetch_optional(&db)
        .await?
        .ok_or(Error::NotFound)?;
        // A retry after a lost reply must not charge a plan that already renews by itself.
        let renewing = fw_core::sqlx::query_file_scalar!(
            "src/apis/checkout/start/renewing.sql",
            ctx.tenant_id,
            ctx.user_id,
            plan.id
        )
        .fetch_one(&db)
        .await?;
        if renewing {
            return Err(Error::Conflict);
        }
        row.method_id = Some(method_id);
        // Committed before the charge: a second request meets the pending row and is refused.
        flow::open(app, &mut *db.acquire().await?, &row).await?;
        let card = (method.customer_ref.as_str(), method.method_ref.as_str());
        let answer = gateway.charge(&app.http, card, plan.price_cents, &reference).await;
        return charged(app, ctx, &reference, answer).await;
    }

    let gateway = gateways::by_name(&input.gateway)?;
    let email = fw_core::sqlx::query_file_scalar!("src/flow/user_email.sql", ctx.user_id)
        .fetch_one(&app.main)
        .await?;
    let id = flow::open(app, &mut *db.acquire().await?, &row)
        .await?
        .ok_or(Error::Conflict)?;
    let payment = Payment {
        reference: reference.clone(),
        amount_cents: plan.price_cents,
        currency: plan.currency.clone(),
        description: plan.name.clone(),
        email,
        phone: input.phone.clone(),
        return_url: util::return_url(gateway.name())?,
        txn_type: input.txn_type.clone(),
    };
    let checkout = gateway.checkout(&app.http, &payment).await?;
    if let Some(gateway_ref) = &checkout.gateway_ref {
        fw_core::sqlx::query_file!(
            "src/apis/checkout/start/gateway_ref.sql",
            gateway_ref,
            ctx.tenant_id,
            id
        )
        .execute(&db)
        .await?;
    }
    Reply::ok(&checkout)
}

/// Books the answer to a saved-card charge. Unknown stays pending for the webhook; nothing retries it.
async fn charged(app: &App, ctx: &Ctx, reference: &str, answer: Charge) -> Result<Reply> {
    let mut tx = app.db(ctx).await?.begin().await?;
    let status = match answer {
        Charge::Paid(id) => {
            let proof = Outcome {
                payment_id: Some(id),
                ..Outcome::default()
            };
            flow::settle(app, &mut tx, ctx.tenant_id, reference, &proof, None).await?;
            flow::activate_user(app, ctx.user_id).await?;
            "paid"
        }
        Charge::Declined => {
            flow::fail(&mut tx, ctx.tenant_id, reference).await?;
            "failed"
        }
        Charge::Unknown => "pending",
    };
    tx.commit().await?;
    let reply = Reply::ok(&serde_json::json!({ "status": status, "reference": reference }))?;
    Ok(match status {
        "pending" => reply.status(StatusCode::ACCEPTED),
        _ => reply,
    })
}
