//! Smoke host for `web/e2e-daemon` (embed-web C12): the production `pernix_api::start` with the
//! real embedded web table over scratch state, fake Orca, one repo and one seeded One-Off item.
//! CLI peers classify `Human` through the test `outside_peer` seam, so the real `pernix open`
//! can mint. Prints one JSON line `{"ui","data","item"}`, then runs until stdin closes or 15 min.

#[path = "../tests/support/mod.rs"]
mod support;

use std::io::Read;
use std::time::Duration;

use support::{Daemon, outside_peer, world};

const HARD_STOP: Duration = Duration::from_secs(15 * 60);

fn main() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let mut d = Daemon::new("web-host");
    d.web = &pernix_api::web::EMBEDDED;
    d.procs = Some(outside_peer());
    world::one_repo(&d, "alice", &[]);
    let session = world::seed_session(&d);
    let ui = d.start().ui_addr;
    let item = rt.block_on(world::create(
        &world::human(&d, &session),
        "web-host",
        "one-off",
        "Smoke item",
    ));
    let line = serde_json::json!({
        "ui": format!("http://{ui}"),
        "data": d.data.to_str().expect("utf-8 data dir"),
        "item": item,
    });
    println!("{line}");

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        let _ = tx.send(());
    });
    // Keep the runtime alive meanwhile: the support client's connection tasks live on it.
    rt.block_on(async {
        let _ = tokio::task::spawn_blocking(move || rx.recv_timeout(HARD_STOP)).await;
    });
    d.stop();
}
