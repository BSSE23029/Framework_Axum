//! Per-route platform rules, and one path serving several versions or steps (Node: PlatformCheck,
//! VersionCheck, `?step=`).
use crate::route::filter;
use crate::{App, Error, Route};
use axum::extract::Request;
use axum::middleware::{from_fn, Next};
use axum::response::IntoResponse;
use axum::routing::{on, MethodRouter};
use std::collections::BTreeMap;
use tower::ServiceExt;

impl Route {
    /// Limits a route to clients sending one of these `x-platform` values.
    pub fn only(mut self, platforms: &'static [&'static str]) -> Self {
        self.platforms = platforms;
        self.handler = self
            .handler
            .route_layer(from_fn(move |req: Request, next: Next| async move {
                let platform = req.headers().get("x-platform").and_then(|v| v.to_str().ok());
                if platform.is_some_and(|p| platforms.contains(&p)) {
                    next.run(req).await
                } else {
                    Error::Forbidden.into_response()
                }
            }));
        self
    }
}

fn query_value<T: std::str::FromStr>(query: Option<&str>, key: &str) -> Option<T> {
    let pairs: Vec<(String, String)> = serde_urlencoded::from_str(query.unwrap_or_default()).ok()?;
    pairs.into_iter().find(|(k, _)| k == key)?.1.parse().ok()
}

/// One registration per method and path. Where several routes share them, `?step=` (default 1) picks the
/// step and then the newest version not above `?version=` wins; without it, the newest.
pub(crate) fn combine(app: &App, routes: Vec<Route>) -> Vec<(&'static str, MethodRouter<App>)> {
    let mut groups: BTreeMap<(&'static str, &'static str), Vec<Route>> = BTreeMap::new();
    for r in routes {
        groups.entry((r.path, r.method)).or_default().push(r);
    }
    let mut out = Vec::new();
    for ((path, method), mut group) in groups {
        if group.len() == 1 && group[0].version.is_none() && group[0].step.is_none() {
            out.extend(group.pop().map(|r| (path, r.handler)));
            continue;
        }
        assert!(
            group.iter().all(|r| r.plain == group[0].plain),
            "{method} {path}: every version and step must agree on encryption"
        );
        let number = |r: &Route| (r.step.unwrap_or(1), r.version.unwrap_or(0.0));
        group.sort_by(|a, b| number(b).0.cmp(&number(a).0).then(number(b).1.total_cmp(&number(a).1)));
        assert!(
            group.windows(2).all(|w| number(&w[0]) != number(&w[1])),
            "{method} {path} is declared twice"
        );
        let choices: Vec<(u32, f32, MethodRouter)> = group
            .into_iter()
            .map(|r| {
                let (step, version) = number(&r);
                (step, version, r.handler.with_state(app.clone()))
            })
            .collect();
        let pick = move |req: Request| {
            let step = query_value(req.uri().query(), "step").unwrap_or(1_u32);
            let version = query_value(req.uri().query(), "version").unwrap_or(f32::MAX);
            let chosen = choices
                .iter()
                .find(|(s, v, _)| *s == step && *v <= version)
                .map(|(_, _, router)| router.clone());
            async move {
                match chosen {
                    Some(router) => router.oneshot(req).await.into_response(),
                    None => Error::NotFound.into_response(),
                }
            }
        };
        out.push((path, on(filter(method), pick)));
    }
    out
}
