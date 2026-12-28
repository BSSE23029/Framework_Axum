//! Settlement: the one place a paid transaction becomes a subscription, invoice, credits and grants.
use crate::gateways::Outcome;
use chrono::{DateTime, Duration, Utc};
use fw_core::{App, Error, Result, Tenancy};

pub type Tx<'a> = sqlx::Transaction<'a, sqlx::Postgres>;

#[derive(Debug)]
pub struct Pending {
    pub id: i64,
    pub user_id: i64,
    pub plan_id: i64,
    pub amount_cents: i64,
    pub currency: String,
    pub gateway: String,
    pub gateway_ref: Option<String>,
    pub status: String,
    pub method_id: Option<i64>,
    pub subscription_id: Option<i64>,
    pub replaces_subscription_id: Option<i64>,
}

/// A transaction about to be asked of a gateway.
#[derive(Default)]
pub struct NewTransaction<'a> {
    pub tenant_id: i64,
    pub user_id: i64,
    pub plan_id: i64,
    pub reference: &'a str,
    pub gateway: &'a str,
    pub amount_cents: i64,
    pub currency: &'a str,
    pub method_id: Option<i64>,
    pub subscription_id: Option<i64>,
    pub replaces: Option<i64>,
    pub gateway_ref: Option<&'a str>,
}

/// Records the reference in the main database, where webhooks look it up, then the pending row.
/// None when the reference is already there.
pub async fn open(app: &App, conn: &mut fw_core::Db, t: &NewTransaction<'_>) -> Result<Option<i64>> {
    fw_core::sqlx::query_file!(
        "src/flow/payment_ref.sql",
        t.reference,
        t.tenant_id,
        t.user_id,
        t.gateway,
        t.gateway_ref
    )
    .execute(&app.main)
    .await?;
    let id = fw_core::sqlx::query_file_scalar!(
        "src/flow/open.sql",
        t.tenant_id,
        t.user_id,
        t.plan_id,
        t.reference,
        t.gateway,
        t.amount_cents,
        t.currency,
        t.method_id,
        t.subscription_id,
        t.replaces,
        t.gateway_ref
    )
    .fetch_optional(conn)
    .await?;
    Ok(id)
}

#[derive(Debug)]
pub struct PlanTerms {
    pub duration_days: i32,
    pub credits: i64,
    pub grants: Vec<String>,
}

#[derive(Debug, serde::Serialize)]
pub struct PlanPrice {
    pub id: i64,
    pub name: String,
    pub price_cents: i64,
    pub currency: String,
}

/// Returns false when this event was already recorded, so a retried webhook changes nothing.
pub async fn record_event(tx: &mut Tx<'_>, gateway: &str, event_id: &str) -> Result<bool> {
    let done = fw_core::sqlx::query_file!("src/flow/record_event.sql", gateway, event_id)
        .execute(&mut **tx)
        .await?;
    Ok(done.rows_affected() == 1)
}

/// Marks a transaction paid and creates or extends its subscription, with its invoice, credits and
/// grants. A failed row can still settle: a later attempt on the same order did take the money.
/// Returns the user id when it settled now, None when the row was unknown or already settled.
pub async fn settle(
    app: &App,
    tx: &mut Tx<'_>,
    tenant_id: i64,
    reference: &str,
    proof: &Outcome,
    expires: Option<DateTime<Utc>>,
) -> Result<Option<i64>> {
    let Some(p) = fw_core::sqlx::query_file_as!(Pending, "src/flow/pending.sql", tenant_id, reference)
        .fetch_optional(&mut **tx)
        .await?
    else {
        return Ok(None);
    };
    if p.status != "pending" && p.status != "failed" {
        return Ok(None);
    }
    if proof.amount_cents.is_some_and(|a| a != p.amount_cents) {
        return Err(Error::BadRequest("amount does not match the plan price".into()));
    }
    if proof
        .currency
        .as_ref()
        .is_some_and(|c| !c.eq_ignore_ascii_case(&p.currency))
    {
        return Err(Error::BadRequest("currency does not match the plan".into()));
    }
    let terms = fw_core::sqlx::query_file_as!(PlanTerms, "src/flow/plan.sql", tenant_id, p.plan_id)
        .fetch_one(&mut **tx)
        .await?;
    // Buying a plan that is still running extends it, so it cannot renew (and charge) twice.
    let managed = p.gateway_ref.as_deref().is_some_and(|r| r.starts_with("sub_"));
    let running = match p.subscription_id {
        None if !managed => {
            fw_core::sqlx::query_file_scalar!("src/flow/running.sql", tenant_id, p.user_id, p.plan_id, p.gateway)
                .fetch_optional(&mut **tx)
                .await?
        }
        _ => None,
    };
    let (sub, expires) = match p.subscription_id.or(running) {
        Some(sub) => {
            revoke_grants(app, tx, tenant_id, sub).await?;
            let until = fw_core::sqlx::query_file_scalar!(
                "src/flow/extend.sql",
                tenant_id,
                sub,
                p.plan_id,
                expires,
                terms.duration_days,
                p.method_id.filter(|_| running.is_some())
            )
            .fetch_one(&mut **tx)
            .await?;
            (sub, until)
        }
        None => {
            let until = expires.unwrap_or_else(|| Utc::now() + Duration::days(i64::from(terms.duration_days)));
            let sub = fw_core::sqlx::query_file_scalar!(
                "src/flow/subscription.sql",
                tenant_id,
                p.user_id,
                p.plan_id,
                until,
                p.gateway,
                p.gateway_ref,
                p.method_id,
                managed || p.method_id.is_some()
            )
            .fetch_one(&mut **tx)
            .await?;
            (sub, until)
        }
    };
    if let Some(old) = p.replaces_subscription_id {
        end_subscription(app, tx, tenant_id, old).await?;
    }
    receipt(tx, tenant_id, &p, Some(sub), proof).await?;
    if terms.credits > 0 {
        fw_core::sqlx::query_file!("src/flow/credits.sql", tenant_id, p.user_id, sub, terms.credits)
            .execute(&mut **tx)
            .await?;
    }
    grant(app, tx, tenant_id, p.user_id, sub, expires, &terms.grants).await?;
    Ok(Some(p.user_id))
}

/// Marks the row paid and issues its invoice.
pub async fn receipt(
    tx: &mut Tx<'_>,
    tenant_id: i64,
    p: &Pending,
    subscription_id: Option<i64>,
    proof: &Outcome,
) -> Result<()> {
    fw_core::sqlx::query_file!(
        "src/flow/paid.sql",
        tenant_id,
        p.id,
        subscription_id,
        proof.payment_id,
        proof.payment_type
    )
    .execute(&mut **tx)
    .await?;
    let number = format!("INV-{}", uuid::Uuid::new_v4().simple());
    fw_core::sqlx::query_file!(
        "src/flow/invoice.sql",
        tenant_id,
        p.user_id,
        p.id,
        number,
        p.amount_cents,
        p.currency
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Stops a subscription now and takes back what it unlocked.
pub async fn end_subscription(app: &App, tx: &mut Tx<'_>, tenant_id: i64, subscription_id: i64) -> Result<()> {
    fw_core::sqlx::query_file!("src/flow/end_subscription.sql", tenant_id, subscription_id)
        .execute(&mut **tx)
        .await?;
    revoke_grants(app, tx, tenant_id, subscription_id).await
}

/// Grants live where the access gate reads them: the main database. In one database that is this
/// transaction.
pub async fn grant(
    app: &App,
    tx: &mut Tx<'_>,
    tenant_id: i64,
    user_id: i64,
    subscription_id: i64,
    expires: DateTime<Utc>,
    permissions: &[String],
) -> Result<()> {
    let query = fw_core::sqlx::query_file!(
        "src/flow/grants.sql",
        tenant_id,
        user_id,
        subscription_id,
        expires,
        permissions
    );
    match app.cfg.tenancy {
        Tenancy::PerDatabase => query.execute(&app.main).await?,
        _ => query.execute(&mut **tx).await?,
    };
    Ok(())
}

/// Ends what a subscription unlocked (expiry, refund, revocation).
pub async fn revoke_grants(app: &App, tx: &mut Tx<'_>, tenant_id: i64, subscription_id: i64) -> Result<()> {
    let query = fw_core::sqlx::query_file!("src/flow/revoke_grants.sql", tenant_id, subscription_id);
    match app.cfg.tenancy {
        Tenancy::PerDatabase => query.execute(&app.main).await?,
        _ => query.execute(&mut **tx).await?,
    };
    Ok(())
}

pub async fn fail(tx: &mut Tx<'_>, tenant_id: i64, reference: &str) -> Result<()> {
    fw_core::sqlx::query_file!("src/flow/fail.sql", tenant_id, reference)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Activation lives in the main database (users.active), next to the auth tables.
pub async fn activate_user(app: &App, user_id: i64) -> Result<()> {
    fw_core::sqlx::query_file!("src/flow/activate_user.sql", user_id)
        .execute(&app.main)
        .await?;
    Ok(())
}
