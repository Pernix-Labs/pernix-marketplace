//! Peer live check (MT-PEER-1): classifies this test process on the real OS and prints the
//! walked chain. Run by hand from the terminal under test:
//! `cargo test -p pernix-api --test peer_live -- --ignored --exact peer_live_chain --nocapture`

use std::path::PathBuf;

use pernix_api::peer::{self, OrcaHint, ProcInfo};

#[test]
#[ignore = "manual: verdict depends on the terminal it runs in"]
fn peer_live_chain() {
    #[allow(
        clippy::default_constructed_unit_structs,
        reason = "a unit struct except on Windows"
    )]
    let os = peer::Os::default();
    let me_pid = std::process::id();
    let me = os.uid(me_pid).expect("own uid");
    let known = peer::known_dirs(|k| std::env::var_os(k));
    let path = std::env::var_os("PATH");
    let dir: Option<PathBuf> = peer::install_dir(None, None, path.as_deref(), &known);
    println!(
        "install dir: {}",
        dir.as_deref()
            .map_or_else(|| "none".into(), |d| d.display().to_string())
    );
    let mut p = Some(me_pid);
    for _ in 0..peer::MAX_HOPS {
        let Some(pid) = p.filter(|&q| q > 1) else {
            break;
        };
        let uid = os
            .uid(pid)
            .map_or_else(|e| format!("err:{:?}", e.kind()), |u| u.to_string());
        let base = os
            .image(pid)
            .map_or_else(|e| format!("err:{:?}", e.kind()), |i| i.basename.into());
        let env = match os.exec_env(pid) {
            Err(e) => format!("err:{:?}", e.kind()),
            Ok(None) => "hidden".into(),
            Ok(Some(e)) => {
                let handle = e.handle.map(|h| format!(" handle={h}")).unwrap_or_default();
                let launch = if e.launch { " launch" } else { "" };
                format!("readable{handle}{launch}")
            }
        };
        println!("pid {pid} uid {uid} basename {base} exec_env {env}");
        p = os.parent(pid).ok().flatten();
    }
    let hint = OrcaHint {
        install_dir: dir.as_deref(),
        running: true,
        agent_ids: &[],
    };
    let verdict = peer::classify(me_pid, me, &os, &hint);
    println!("verdict: {verdict:?}");
}
