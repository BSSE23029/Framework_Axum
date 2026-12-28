use axum::extract::State;
use fw_core::list::{ListInput, ListSpec};
use fw_core::{Access, App, Incoming, Reply, Result};

const ITEMS: ListSpec = ListSpec {
    base: include_str!("query.sql"),
    columns: &["id", "name", "description", "price_cents", "active"],
};

pub async fn list(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = fw_core::authorise(&app, &req, Access::Permission("items.read")).await?;
    let input: ListInput = req.input()?;
    let page = ITEMS.run(&app.db(&ctx).await?, ctx.tenant_id, &input).await?;
    Ok(Reply::ok(&page)?.renewed(&ctx))
}
