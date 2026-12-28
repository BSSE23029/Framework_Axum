//! Interval jobs: a failure or panic is logged to `crash_log` and the job runs again next time.
//! Every instance of the server runs its own schedule.
use crate::{App, Result};
use std::future::Future;
use std::time::Duration;
use tokio::task::JoinHandle;

pub fn every<F, Fut>(app: &App, name: &'static str, period: Duration, job: F) -> JoinHandle<()>
where
    F: Fn(App) -> Fut + Send + 'static,
    Fut: Future<Output = Result<()>> + Send + 'static,
{
    let app = app.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(period);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let failed = match tokio::spawn(job(app.clone())).await {
                Ok(Ok(())) => continue,
                Ok(Err(e)) => e.to_string(),
                Err(e) => e.to_string(),
            };
            app.crash(&format!("job {name}: {failed}")).await;
        }
    })
}
