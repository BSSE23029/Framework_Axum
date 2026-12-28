//! Background jobs: auto-renewal tick and ops alerts. Started once from `spawn`.
use std::time::Duration;

use fw_core::App;

pub mod alerts;
pub mod renewal;

pub fn routes() -> Vec<fw_core::Route> {
    Vec::new()
}

/// Starts the interval tasks and the startup and crash alert hooks.
pub fn spawn(app: App) {
    install_crash_alert(app.clone());

    let startup = app.clone();
    tokio::spawn(async move {
        let html = format!("<p>Server started at {}</p>", chrono::Utc::now().to_rfc3339());
        match alerts::alert(&startup, "startup", "Server started", &html).await {
            Ok(true) => tracing::info!("startup alert sent"),
            Ok(false) => {}
            Err(e) => tracing::warn!(error = %e, "startup alert not delivered"),
        }
    });

    fw_core::schedule::every(&app, "renewal", Duration::from_secs(60), |app| async move {
        renewal::tick(&app).await
    });
}

fn install_crash_alert(app: App) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let app = app.clone();
        let html = format!("<p>Panic: {}</p>", alerts::escape(&info.to_string()));
        handle.spawn(async move {
            let _ = alerts::alert(&app, "crash", "Server crashed", &html).await;
        });
    }));
}
