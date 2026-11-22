//! Peer live check (MT-PEER-1): classifies this test process on the real OS and prints the
//! walked chain. Run by hand from the terminal under test:
//! `cargo test -p pernix-api --test peer_live -- --ignored --exact peer_live_chain --nocapture`

use std::path::PathBuf;

use pernix_api::peer::{self, OrcaHint, ProcInfo};
use pernix_engine::verify::TermIndex;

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
        let env = os.orca_env(pid).map_or_else(
            |e| format!("err:{:?}", e.kind()),
            |v| v.is_some().to_string(),
        );
        println!("pid {pid} uid {uid} basename {base} orca_env {env}");
        p = os.parent(pid).ok().flatten();
    }
    let hint = OrcaHint {
        install_dir: dir.as_deref(),
        running: true,
    };
    let verdict = peer::classify(me_pid, me, &os, &hint, &TermIndex::default());
    println!("verdict: {verdict:?}");
}
