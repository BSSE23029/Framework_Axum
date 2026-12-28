//! `router` assembles the routes; `guard` wraps the finished server (also `/ws` and whatever decrypts)
//! in the rate limit, request, error, security and crash logs, security headers and CORS.
use crate::request::Trace;
use crate::{error::Detail, App, Error, Route};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderName, HeaderValue, Method};
use axum::middleware::{from_fn_with_state, Next};
use axum::response::{IntoResponse, Response};
use axum::Router;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::set_header::SetResponseHeaderLayer;

struct Guard {
    app: App,
    /// Requests per client in the current minute.
    seen: Mutex<HashMap<String, (Instant, u32)>>,
    /// When each (kind, client) was last written to the security log.
    reported: Mutex<HashMap<(&'static str, String), Instant>>,
}

/// The connecting address, or, behind a trusted proxy, the last hop of `x-forwarded-for` that is not one.
fn client_ip(trusted: &[IpAddr], req: &Request) -> String {
    let Some(peer) = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip()) else {
        return String::new();
    };
    if !trusted.contains(&peer) {
        return peer.to_string();
    }
    req.headers()
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .filter_map(|hop| hop.trim().parse::<IpAddr>().ok())
        .rev()
        .find(|hop| !trusted.contains(hop))
        .unwrap_or(peer)
        .to_string()
}

impl Guard {
    /// At most one row per kind and client a minute, so a flood cannot fill the table.
    fn security_event(&self, kind: &'static str, ip: &str, detail: &str) {
        {
            let mut reported = self.reported.lock().unwrap_or_else(|e| e.into_inner());
            if reported.len() > 10_000 {
                reported.retain(|_, at| at.elapsed().as_secs() < 60);
            }
            let key = (kind, ip.to_owned());
            if reported.get(&key).is_some_and(|at| at.elapsed().as_secs() < 60) {
                return;
            }
            reported.insert(key, Instant::now());
        }
        let (pool, ip, detail) = (self.app.security.clone(), ip.to_owned(), detail.to_owned());
        tokio::spawn(async move {
            let q = sqlx::query("insert into security_log (kind, client_ip, detail) values ($1, $2, $3)");
            if let Err(e) = q.bind(kind).bind(ip).bind(detail).execute(&pool).await {
                tracing::warn!(%e, "security log failed");
            }
        });
    }
}

async fn limit(State(guard): State<Arc<Guard>>, req: Request, next: Next) -> Response {
    let ip = client_ip(&guard.app.cfg.trusted_proxies, &req);
    let over = {
        let mut map = guard.seen.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() > 10_000 {
            map.retain(|_, (start, _)| start.elapsed().as_secs() < 60);
        }
        let entry = map.entry(ip.clone()).or_insert((Instant::now(), 0));
        if entry.0.elapsed().as_secs() >= 60 {
            *entry = (Instant::now(), 0);
        }
        entry.1 += 1;
        entry.1 > guard.app.cfg.rate_per_minute
    };
    if over {
        guard.security_event("rate_limited", &ip, req.uri().path());
        return Error::RateLimited.into_response();
    }
    next.run(req).await
}

async fn log(State(guard): State<Arc<Guard>>, mut req: Request, next: Next) -> Response {
    let (id, started) = (uuid::Uuid::new_v4(), Instant::now());
    let ip = client_ip(&guard.app.cfg.trusted_proxies, &req);
    let (method, path) = (req.method().to_string(), req.uri().path().to_owned());
    let trace = Trace::default();
    req.extensions_mut().insert(trace.clone());
    let res = next.run(req).await;
    let status = res.status().as_u16() as i32;
    if status == 401 {
        guard.security_event("unauthorised", &ip, &path);
    }
    let detail = res.extensions().get::<Detail>().cloned().filter(|_| status >= 500);
    let ms = started.elapsed().as_millis() as i64;
    let seen = trace.seen();
    let pool = guard.app.security.clone();
    tokio::spawn(async move {
        let q = sqlx::query(
            "insert into request_log (id, method, path, status, duration_ms, client_ip, user_id, tenant_id, payload)
             values ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        );
        if let Err(e) = q
            .bind(id)
            .bind(method)
            .bind(path)
            .bind(status)
            .bind(ms)
            .bind(ip)
            .bind(seen.user_id)
            .bind(seen.tenant_id)
            .bind(seen.payload)
            .execute(&pool)
            .await
        {
            tracing::warn!(%e, "request log failed");
        }
        if let Some(Detail(code, text)) = detail {
            let q = sqlx::query("insert into error_log (request_id, code, detail) values ($1, $2, $3)");
            if let Err(e) = q.bind(id).bind(code).bind(text).execute(&pool).await {
                tracing::warn!(%e, "error log failed");
            }
        }
    });
    res
}

pub fn router(app: App, routes: Vec<Route>) -> Router {
    let mut router = Router::new();
    for (path, handler) in crate::rules::combine(&app, routes) {
        router = router.route(path, handler);
    }
    router
        .layer(DefaultBodyLimit::max(app.cfg.body_limit))
        .layer(from_fn_with_state(app.clone(), crate::locale::translate))
        .with_state(app)
}

/// Serve with `into_make_service_with_connect_info::<SocketAddr>()` so limits are per client.
pub fn guard(app: App, router: Router) -> Router {
    let origins: Vec<HeaderValue> = app.cfg.cors_origins.iter().filter_map(|o| o.parse().ok()).collect();
    let exposed = ["x-new-access-token", "x-needs-refresh", "x-new-accesstoken"].map(HeaderName::from_static);
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE])
        .allow_headers(tower_http::cors::Any)
        .expose_headers(exposed);
    let fixed = |name, value| SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value));
    let crashes = app.clone();
    let panics = CatchPanicLayer::custom(move |panic: Box<dyn std::any::Any + Send>| {
        let text = panic
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let (app, detail) = (crashes.clone(), format!("handler panicked: {text}"));
        tokio::spawn(async move { app.crash(&detail).await });
        Error::Internal("handler panicked".into()).into_response()
    });
    let guard = Arc::new(Guard {
        app,
        seen: Mutex::default(),
        reported: Mutex::default(),
    });
    router
        .layer(panics)
        .layer(from_fn_with_state(guard.clone(), limit))
        .layer(from_fn_with_state(guard, log))
        .layer(fixed(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(fixed(header::X_FRAME_OPTIONS, "DENY"))
        .layer(fixed(header::CACHE_CONTROL, "no-store"))
        .layer(fixed(
            header::STRICT_TRANSPORT_SECURITY,
            "max-age=31536000; includeSubDomains",
        ))
        .layer(fixed(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; frame-ancestors 'none'",
        ))
        .layer(cors)
}
