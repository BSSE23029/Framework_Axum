use crate::apis::credits::consume;
use axum::http::StatusCode;
use fw_core::{api, App, Ctx, Db, Error, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct Use {
    #[validate(length(min = 1, max = 100))]
    service: String,
}

#[derive(serde::Serialize)]
pub struct Used {
    subscription_id: i64,
    /// Uses left in this period; absent without a cap.
    remaining: Option<i64>,
}

/// Counts one use of a service of a live plan, within its cap and at its price in credits.
async fn handle(_: &App, ctx: &Ctx, db: &mut Db, input: Use) -> Result<Used> {
    consume::lock(ctx, db).await?;
    let plans = fw_core::sqlx::query_file!("src/apis/services/list/query.sql", ctx.tenant_id, ctx.user_id)
        .fetch_all(&mut *db)
        .await?;
    let offered: Vec<_> = plans.iter().filter(|s| s.service == input.service).collect();
    if offered.is_empty() {
        return Err(Error::Forbidden);
    }
    let open = offered.iter().find(|s| s.count_cap.is_none_or(|cap| s.used < cap));
    let service = open.ok_or_else(|| {
        let message = "this plan's limit is used up".into();
        Error::Custom(StatusCode::TOO_MANY_REQUESTS, "limit_reached", message)
    })?;
    if service.credits_per_use > 0 {
        consume::debit(ctx, db, service.credits_per_use).await?;
    }
    fw_core::sqlx::query_file!(
        "src/apis/services/consume/record.sql",
        ctx.tenant_id,
        ctx.user_id,
        service.subscription_id,
        input.service,
        service.credits_per_use
    )
    .execute(db)
    .await?;
    Ok(Used {
        subscription_id: service.subscription_id,
        remaining: service.count_cap.map(|cap| cap - service.used - 1),
    })
}

api! {
    name: use_service, route: POST "/payments/services/use", permission: "payments.services.use",
    input: Use, output: Used, transaction: handle,
}
