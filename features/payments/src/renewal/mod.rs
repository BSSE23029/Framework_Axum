//! Auto-renewal. Charges saved authorize.net cards once their period is over (Stripe bills its own
//! subscriptions; JazzCash and KuickPay cannot charge without the customer) and expires what is two
//! days past due.
use crate::flow::{self, NewTransaction};
use crate::gateways::{authorize_net::AuthorizeNet, authorize_net::Charge, Outcome};
use chrono::{DateTime, Utc};
use fw_core::{App, Ctx, Result, Tenancy};

struct Due {
    id: i64,
    tenant_id: i64,
    user_id: i64,
    expires_at: DateTime<Utc>,
    plan_id: i64,
    price_cents: i64,
    currency: String,
    method_id: i64,
    customer: String,
    card: String,
}

/// One pass over every database. `charge` false only expires.
pub async fn tick(app: &App, charge: bool) -> Result<()> {
    let tenants = match app.cfg.tenancy {
        Tenancy::PerDatabase => {
            fw_core::sqlx::query_file_scalar!("src/renewal/tenants.sql")
                .fetch_all(&app.main)
                .await?
        }
        _ => vec![0],
    };
    for tenant_id in tenants {
        let ctx = Ctx {
            tenant_id,
            user_id: 1,
            ..Ctx::default()
        };
        if let Err(e) = database(app, &ctx, charge).await {
            app.crash(&format!("renewal of tenant {tenant_id}: {e}")).await;
        }
    }
    Ok(())
}

async fn database(app: &App, ctx: &Ctx, charge: bool) -> Result<()> {
    let db = app.db(ctx).await?;
    if charge {
        let due = fw_core::sqlx::query_file_as!(Due, "src/renewal/due.sql")
            .fetch_all(&db)
            .await?;
        for due in due {
            if let Err(e) = renew(app, &due).await {
                app.crash(&format!("renewal of subscription {}: {e}", due.id)).await;
            }
        }
    }
    let mut tx = db.begin().await?;
    let ended = fw_core::sqlx::query_file!("src/renewal/expire.sql")
        .fetch_all(&mut *tx)
        .await?;
    for row in ended {
        flow::revoke_grants(app, &mut tx, row.tenant_id, row.id).await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn renew(app: &App, due: &Due) -> Result<()> {
    let ctx = Ctx {
        tenant_id: due.tenant_id,
        user_id: due.user_id,
        ..Ctx::default()
    };
    let db = app.db(&ctx).await?;
    let gateway = AuthorizeNet::from_env()?;
    let reference = crate::util::new_reference(due.tenant_id);
    let mut tx = db.begin().await?;
    let claimed = fw_core::sqlx::query_file!(
        "src/renewal/claim.sql",
        due.tenant_id,
        due.id,
        due.expires_at,
        reference
    )
    .fetch_optional(&mut *tx)
    .await?;
    if claimed.is_none() {
        return Ok(());
    }
    let row = NewTransaction {
        tenant_id: due.tenant_id,
        user_id: due.user_id,
        plan_id: due.plan_id,
        reference: &reference,
        gateway: "authorize_net",
        amount_cents: due.price_cents,
        currency: &due.currency,
        method_id: Some(due.method_id),
        subscription_id: Some(due.id),
        ..NewTransaction::default()
    };
    flow::open(app, &mut tx, &row).await?;
    tx.commit().await?;

    let answer = if due.price_cents == 0 {
        Charge::Paid(String::new())
    } else {
        let card = (due.customer.as_str(), due.card.as_str());
        gateway.charge(&app.http, card, due.price_cents, &reference).await
    };
    let mut tx = db.begin().await?;
    let state = match answer {
        Charge::Paid(id) => {
            let proof = Outcome {
                payment_id: Some(id).filter(|id| !id.is_empty()),
                ..Outcome::default()
            };
            flow::settle(app, &mut tx, due.tenant_id, &reference, &proof, None).await?;
            "paid"
        }
        Charge::Declined => {
            flow::fail(&mut tx, due.tenant_id, &reference).await?;
            "failed"
        }
        // Left as 'charging': never charged again; the gateway's webhook settles it.
        Charge::Unknown => return Ok(()),
    };
    fw_core::sqlx::query_file!("src/renewal/finish.sql", due.id, due.expires_at, state)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
