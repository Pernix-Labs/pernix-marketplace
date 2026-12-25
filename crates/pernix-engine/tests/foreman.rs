//! Foreman right from a real reader pass over the fake Orca (R4.6, item it_9c1c88ca3a).

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::path::Path;
use std::time::Duration;

use pernix_engine::orca::Published;
use pernix_orca::fake::FakeRuntime;
use pernix_orca::{CliEnv, Reader, Sections, Timeouts};
use testutil::Scratch;

const COORD: &str = "term_00000000-0000-4000-8000-0000000000c1";
const FOREMAN: &str = "term_00000000-0000-4000-8000-0000000000f1";

/// Orca 1.4.321: a running coordinator's dispatch is `retained`, never `active`, and 100 newer
/// dispatches push it out of the recent page. It is row 101: the coordinator is still no foreman.
#[test]
fn coordinator_with_open_dispatch_past_the_recent_page_is_no_foreman() {
    let s = Scratch::new();
    let fx = s.root.join("fixtures");
    std::fs::create_dir_all(&fx).unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/orca/1.4.259");
    for f in std::fs::read_dir(&src).unwrap() {
        let f = f.unwrap();
        if f.file_type().unwrap().is_file() {
            std::fs::copy(f.path(), fx.join(f.file_name())).unwrap();
        }
    }
    let run = |id: &str, h: &str| format!(r#"{{"id":"{id}","coordinator_handle":"{h}"}}"#);
    let runs = [run("run_c1", COORD), run("run_f1", FOREMAN)].join(",");
    let write = |name: &str, body: String| std::fs::write(fx.join(name), body).unwrap();
    write(
        "orchestration.runList.json",
        format!(r#"{{"runs":[{runs}],"nextCursor":null}}"#),
    );
    let page = |rows: Vec<String>, more: bool| {
        let cursor = if more { r#""r-1""# } else { "null" };
        format!(
            r#"{{"workers":[{}],"page":{{"hasMore":{more},"nextCursor":{cursor}}}}}"#,
            rows.join(",")
        )
    };
    write("orchestration.workerList.json", page(Vec::new(), false));
    let settled = (0..100)
        .map(|i| {
            format!(
                r#"{{"dispatchId":"ctx_{i:012x}","agentTerminalHandle":"term_00000000-0000-4000-8000-{i:012x}","dispatchStatus":"succeeded","workerState":"succeeded","terminalState":"released"}}"#
            )
        })
        .collect();
    write("orchestration.workerList.recent.json", page(settled, true));
    let open = format!(
        r#"{{"dispatchId":"ctx_c0000000c001","agentTerminalHandle":"{COORD}","dispatchStatus":"dispatched","workerState":"ready","terminalState":"retained"}}"#
    );
    write(
        "orchestration.workerList.retained.json",
        page(vec![open], false),
    );

    let fake = FakeRuntime::start(&fx);
    let secs = Duration::from_secs(2);
    let mut reader = Reader::new(pernix_orca::Config {
        user_data_dir: Some(fake.user_data_dir().to_owned()),
        orca_cli: Some(fake.user_data_dir().join("no-orca")),
        cli_env: CliEnv::default(),
        timeouts: Timeouts {
            socket: secs,
            worker_list: secs,
            cli: secs,
        },
    });
    let mut now = 1_000;
    let read = |r: &Reader| {
        let s = r.snapshot();
        s.workers.read_at.is_some() && s.runs.read_at.is_some()
    };
    while !read(&reader) && now < 100_000 {
        reader.tick(now);
        now += 1_000;
    }
    let p = Published::of(&reader, Sections::ALL, None, now);
    assert!(!p.terms.is_foreman(COORD), "open dispatch on row 101");
    assert!(p.terms.is_foreman(FOREMAN), "the foreman keeps his right");
}
