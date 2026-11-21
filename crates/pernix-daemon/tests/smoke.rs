//! Builds the `support::Daemon` helper and talks to both listeners.

mod support;

use support::Daemon;

#[tokio::test(flavor = "current_thread")]
#[ignore = "pernix_api::start lands in task 10"]
async fn daemon_starts_and_answers_healthz() {
    let mut d = Daemon::new("smoke");
    d.start();
    let r = d.ui().get("/healthz").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["app"], "pernix");
    let r = d.cli().get("/healthz").await;
    assert_eq!(r.status, 200);
    d.stop();
}
