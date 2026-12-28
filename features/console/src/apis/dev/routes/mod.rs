//! GET /admin/dev/routes: the API documentation, listed from the routes the server actually mounted.
use crate::apis::dev::{DASHBOARD, VERSION};
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};
use serde_json::{json, Value};
use std::sync::Arc;

fn describe(route: &Route) -> Value {
    let auth = route.access.map(|a| match a {
        Access::Public => json!("public"),
        Access::Session => json!("session"),
        Access::Permission(p) => json!([p]),
        Access::All(all) => json!(all),
    });
    json!({
        "method": route.method,
        "path": route.path,
        "auth": auth,
        "encrypted": !route.plain,
        "platforms": route.platforms,
        "version": route.version,
        "step": route.step,
    })
}

fn mount(listing: Arc<Vec<Value>>) -> Route {
    let list = move |State(app): State<App>, req: Incoming| {
        let listing = listing.clone();
        async move {
            let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
            Result::<Reply>::Ok(Reply::ok(&*listing)?.renewed(&ctx))
        }
    };
    Route::new("GET", "/admin/dev/routes", list)
        .only(DASHBOARD)
        .version(VERSION)
}

/// The listing of `routes`, itself included, as a route of its own.
pub fn route(routes: &[Route]) -> Route {
    let mut listing: Vec<Value> = routes.iter().map(describe).collect();
    listing.push(describe(&mount(Arc::default())));
    listing.sort_by_key(|r| (r["path"].to_string(), r["method"].to_string()));
    mount(Arc::new(listing))
}
