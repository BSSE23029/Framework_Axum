use fw_core::{api, App, Ctx, Db, Error, Result};
use validator::Validate;

#[derive(serde::Deserialize, Validate)]
pub struct Consume {
    #[validate(range(min = 1))]
    amount: i64,
}

#[derive(serde::Serialize)]
pub struct Consumed {
    consumed: i64,
}

/// Holds every other debit of this user's credits back until the transaction ends.
pub async fn lock(ctx: &Ctx, db: &mut Db) -> Result<()> {
    fw_core::sqlx::query_file!("src/apis/credits/consume/lock.sql", ctx.tenant_id, ctx.user_id)
        .fetch_one(db)
        .await?;
    Ok(())
}

/// Debits credits only when the balance covers it.
pub async fn debit(ctx: &Ctx, db: &mut Db, amount: i64) -> Result<()> {
    let done = fw_core::sqlx::query_file!("src/apis/credits/consume/query.sql", ctx.tenant_id, ctx.user_id, amount)
        .execute(db)
        .await?;
    if done.rows_affected() == 0 {
        return Err(Error::BadRequest("insufficient credits".into()));
    }
    Ok(())
}

async fn handle(_: &App, ctx: &Ctx, db: &mut Db, input: Consume) -> Result<Consumed> {
    lock(ctx, db).await?;
    debit(ctx, db, input.amount).await?;
    Ok(Consumed { consumed: input.amount })
}

api! {
    name: consume, route: POST "/payments/credits/consume", permission: "payments.credits.use",
    input: Consume, output: Consumed, transaction: handle,
}
