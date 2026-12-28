//! GET /admin/dev/server-log: the last lines this instance logged, kept in memory.
use crate::apis::dev::{DASHBOARD, VERSION};
use axum::extract::State;
use fw_core::{authorise, Access, App, Incoming, Reply, Result, Route};
use std::collections::VecDeque;
use std::sync::Mutex;

const LINES: usize = 500;

static KEPT: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// Hand to the log subscriber as a second writer; it writes one whole event per call.
pub struct Keep;

impl std::io::Write for Keep {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        kept.extend(String::from_utf8_lossy(buf).lines().map(str::to_owned));
        let extra = kept.len().saturating_sub(LINES);
        kept.drain(..extra);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

async fn server_log(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = authorise(&app, &req, Access::Permission("platform.admin")).await?;
    let lines: Vec<String> = KEPT.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect();
    Ok(Reply::ok(&lines)?.renewed(&ctx))
}

pub fn route() -> Route {
    Route::new("GET", "/admin/dev/server-log", server_log)
        .only(DASHBOARD)
        .version(VERSION)
}
