//! The whole server with every feature wired in. A project calls `run` with its own routes.
use axum::Router;
use fw_core::{App, Config, Route};
use std::net::SocketAddr;
use std::sync::Arc;

pub use fw_core;

pub type Outcome = Result<(), Box<dyn std::error::Error>>;

pub use fw_sockets::{Client, Delegate};

/// Every route and layer, without listening or background jobs; tests drive this directly.
pub fn router(app: &App, own: Vec<Route>) -> Result<Router, Box<dyn std::error::Error>> {
    router_with(app, own, Vec::new())
}

/// `router` plus the project's socket delegates, one per path.
pub fn router_with(
    app: &App,
    own: Vec<Route>,
    delegates: Vec<Arc<dyn Delegate>>,
) -> Result<Router, Box<dyn std::error::Error>> {
    let mut routes = fw_core::auth::routes();
    routes.extend(own);
    routes.extend(fw_otp::routes());
    routes.extend(fw_social_login::routes());
    routes.extend(fw_files::routes());
    routes.extend(fw_mail::routes());
    routes.extend(fw_templates::routes());
    routes.extend(fw_notify::routes());
    routes.extend(fw_payments::routes());
    routes.extend(fw_console::routes());
    routes.extend(fw_i18n::routes());
    routes.push(fw_console::apis::dev::routes::route(&routes));

    let exposure: Vec<_> = routes.iter().map(|r| (r.method, r.path, r.plain)).collect();
    let paths: Vec<_> = routes.iter().map(|r| r.path).collect();

    let router = fw_core::layers::router(app.clone(), routes);
    // Order matters: the Node adapter translates first, then native clients may use encryption.
    let router = fw_crypto::wrap(router, app, exposure)?;
    let router = fw_compat_node::wrap(router, app)?;
    // Outside both adapters: a socket authenticates in its own handshake.
    let router = fw_sockets::attach(app, router, &paths, delegates)?;
    Ok(fw_core::layers::guard(app.clone(), router))
}

/// `own` runs after the framework migrations (when `MIGRATE=1`), so a project can apply its own.
pub async fn run(app: App, own: Vec<Route>) -> Outcome {
    run_with(app, own, Vec::new()).await
}

pub async fn run_with(app: App, own: Vec<Route>, delegates: Vec<Arc<dyn Delegate>>) -> Outcome {
    let router = router_with(&app, own, delegates)?;
    fw_jobs::spawn(app.clone());
    fw_backup::schedule(&app)?;

    let listener = tokio::net::TcpListener::bind(&app.cfg.bind).await?;
    tracing::info!("listening on {}", app.cfg.bind);
    serve(listener, router, stop_signal()).await?;
    Ok(())
}

/// Serves until `stop` resolves, then finishes the requests already in flight.
pub async fn serve(
    listener: tokio::net::TcpListener,
    router: Router,
    stop: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(stop)
        .await
}

/// Ctrl-C, or SIGTERM from whatever runs the server.
async fn stop_signal() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(e) => {
                tracing::warn!(%e, "no SIGTERM handler");
                std::future::pending().await
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
    tracing::info!("stopping: finishing requests in flight");
}

/// Logging, config from the environment, database pools and framework migrations.
pub async fn connect() -> Result<App, Box<dyn std::error::Error>> {
    // stdout as before, and the last lines in memory for /admin/dev/server-log.
    use tracing_subscriber::fmt::writer::MakeWriterExt;
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(std::io::stdout.and(|| fw_console::apis::dev::server_log::Keep))
        .init();
    let app = App::connect(Config::from_env()?).await?;
    if fw_core::config::var("MIGRATE").is_some() {
        fw_core::migrate::run(&app).await?;
    }
    Ok(app)
}
