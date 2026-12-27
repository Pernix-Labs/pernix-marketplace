//! Agent files of `expert ask` (expert-agents D3): `<data>/expert-run/<cs>.<ask pid>` holds the
//! instructions file of an agent that reads it after its start. The ask deletes the folder when
//! it is done; this sweep deletes what a crash or a gone ask left behind.

use std::collections::HashSet;
use std::io;
use std::path::Path;

use pernix_model::expert_run::{CHATS_FILE, Opened, RUN_DIR, parse_run_name};

/// Deletes each `<cs>.<pid>` folder of `<data>/expert-run` whose pid no longer runs and whose chat
/// notes no live terminal in `<data>/expert-chats`. A live terminal is one `listed` names. Other
/// names stay. No clock: the caller runs it on each good terminal list. `expert-chats` is read
/// only when a folder has a dead pid, and an unreadable one deletes nothing.
pub fn sweep(data: &Path, listed: &dyn Fn(&str) -> bool, running: &dyn Fn(u32) -> bool) {
    let Ok(dir) = std::fs::read_dir(data.join(RUN_DIR)) else {
        return;
    };
    let dead: Vec<_> = dir
        .flatten()
        .filter_map(|e| {
            let name = e.file_name();
            let (cs, pid) = parse_run_name(name.to_str()?)?;
            (!running(pid)).then(|| (cs.to_owned(), e.path()))
        })
        .collect();
    if dead.is_empty() {
        return;
    }
    let Some(live) = live_chats(data, listed) else {
        return;
    };
    for (cs, path) in dead {
        if !live.contains(&cs) {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// The chats with a terminal `listed` names; empty when expert-chats is missing, None when it
/// can't be read.
fn live_chats(data: &Path, listed: &dyn Fn(&str) -> bool) -> Option<HashSet<String>> {
    let text = match std::fs::read_to_string(data.join(CHATS_FILE)) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Some(HashSet::new()),
        Err(_) => return None,
    };
    Some(
        text.lines()
            .filter_map(Opened::parse)
            .filter(|o| listed(o.terminal))
            .map(|o| o.cs.to_owned())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::Scratch;

    /// Makes `<data>/expert-run/<name>` with a file in it.
    fn run_dir(data: &Path, name: &str) {
        let d = data.join("expert-run").join(name);
        std::fs::create_dir_all(&d).expect("run dir");
        std::fs::write(d.join("pernix-expert.md"), "x").expect("run file");
    }

    fn kept(data: &Path, name: &str) -> bool {
        data.join("expert-run").join(name).is_dir()
    }

    const CS: &str = "cs_3f9a12bc04";

    #[test]
    fn dead_pid_without_terminal_is_deleted() {
        let data = Scratch::new("run-dead");
        run_dir(&data, &format!("{CS}.42"));
        sweep(&data, &|_| false, &|_| false);
        assert!(!kept(&data, &format!("{CS}.42")));
    }

    #[test]
    fn live_pid_and_live_terminal_are_kept() {
        let data = Scratch::new("run-live");
        run_dir(&data, &format!("{CS}.42"));
        run_dir(&data, "cs_0000000001.7");
        std::fs::write(
            data.join("expert-chats"),
            format!("{CS} it_5e6c8e4d04 term_a asker 1 42\ncs_0000000001 it_5e6c8e4d04 term_b asker 1 7\n"),
        )
        .expect("chats");
        // term_a is listed, so its chat is live; term_b is gone, its folder goes with its dead pid.
        sweep(&data, &|t| t == "term_a", &|pid| pid == 42);
        assert!(kept(&data, &format!("{CS}.42")), "live pid is kept");
        assert!(!kept(&data, "cs_0000000001.7"), "dead terminal, dead pid");
        // A dead pid whose chat still has a live terminal stays.
        sweep(&data, &|t| t == "term_a", &|_| false);
        assert!(kept(&data, &format!("{CS}.42")), "live terminal is kept");
    }

    #[test]
    fn unreadable_chats_file_deletes_nothing() {
        let data = Scratch::new("run-unreadable");
        run_dir(&data, &format!("{CS}.42"));
        // A folder in place of the file: it exists and can't be read.
        std::fs::create_dir(data.join("expert-chats")).expect("chats dir");
        sweep(&data, &|_| false, &|_| false);
        assert!(kept(&data, &format!("{CS}.42")));
    }
}
