//! F2 (R5.2): the same caller's second `pernix spec materialize` while its own first run holds
//! the DAG lease is refused busy before any Orca call; only the first creates tasks.

mod common;

use std::time::Duration;

use common::{
    SPEC_TASKS, env_ref, first_creates, fm_env, orca_calls, orca_cfg, pernix, run_pernix,
    spec_item, start_world,
};

#[test]
fn same_holder_materialize_race_one_writer() {
    let (d, fakes, orca, _) = start_world("spec-mat-self-race");
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    orca_cfg(&orca, &format!("sleep-ms 700\n{}", first_creates()));
    let env = fm_env(&d, Some(&orca));
    let home = d.scratch.root.join("home");
    let args = ["spec", "materialize", id.as_str()];
    let (data, f) = (d.data.clone(), fakes.clone());
    let (first, second) = std::thread::scope(|s| {
        let h = s.spawn(|| run_pernix(&data, &home, &f, &args, &env_ref(&env), b""));
        std::thread::sleep(Duration::from_millis(400));
        let o = pernix(&d, &fakes, &args, &env_ref(&env));
        (h.join().unwrap(), o)
    });
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    assert_eq!(second.status.code(), Some(10), "{second:?}");
    assert!(
        String::from_utf8_lossy(&second.stderr).contains("busy"),
        "{second:?}"
    );
    let creates = orca_calls(&orca)
        .iter()
        .filter(|c| c.contains("task-create"))
        .count();
    assert_eq!(creates, 3);
}
