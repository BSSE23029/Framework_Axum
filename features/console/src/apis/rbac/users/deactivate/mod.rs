//! DELETE /admin/users/{id}: deactivate. A user other tenants share only loses this tenant's assignments;
//! otherwise (or for `platform.admin`) the account is switched off and every session ends.
use crate::apis::rbac::{guard, tx};
use axum::extract::State;
use fw_core::{App, Incoming, Reply, Result, Route};

#[derive(serde::Deserialize, validator::Validate)]
struct One {
    id: i64,
}

#[derive(serde::Serialize)]
struct Deactivated {
    id: i64,
    /// False when only this tenant's assignments were removed.
    account: bool,
}

async fn deactivate(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let (ctx, input, mut tx): (_, One, _) = tx::begin(&app, &req, "admin").await?;
    guard::target(&app, &mut tx, &ctx, input.id, false).await?;
    let account = sqlx::query_file_scalar!(
        "src/apis/rbac/users/deactivate/query.sql",
        input.id,
        ctx.tenant_id,
        ctx.can("platform.admin")
    )
    .fetch_one(&mut *tx)
    .await?;
    if account {
        sqlx::query_file!("src/sql/end_sessions.sql", input.id)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query_file!("src/sql/stale_users.sql", &[input.id])
            .execute(&mut *tx)
            .await?;
    }
    let done = Deactivated { id: input.id, account };
    tx::finish(tx, &ctx, "user.deactivate", input.id, &done).await
}

pub fn route() -> Route {
    Route::new("DELETE", "/admin/users/{id}", deactivate)
}
