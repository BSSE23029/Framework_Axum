use fw_core::{schedule, sqlx, Error};
use fw_testkit::Env;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[tokio::test]
async fn a_failing_or_panicking_job_is_recorded_and_runs_again() {
    let env = Env::new().await;
    let runs = Arc::new(AtomicU32::new(0));
    let counter = runs.clone();
    let job = schedule::every(&env.app, "t", Duration::from_millis(30), move |_| {
        let run = counter.fetch_add(1, Ordering::SeqCst);
        async move {
            assert!(run != 0, "boom");
            Err(Error::BadRequest("no".into()))
        }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    job.abort();
    assert!(runs.load(Ordering::SeqCst) >= 3, "it keeps running");
    let rows: i64 = sqlx::query_scalar("select count(*) from crash_log where detail like 'job t:%'")
        .fetch_one(&env.app.security)
        .await
        .expect("crash log");
    assert!(rows >= 2, "{rows}");
}
