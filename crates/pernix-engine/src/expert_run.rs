//! Agent files of `expert ask` (expert-agents D3): `<data>/expert-run/<cs>.<ask pid>` holds the
//! instructions file of an agent that reads it after its start. The ask deletes the folder when
//! it is done; this sweep deletes what a crash or a gone ask left behind.

use std::collections::HashSet;
use std::path::Path;

use pernix_model::ConsultId;

/// Deletes each `<cs>.<pid>` folder of `<data>/expert-run` whose pid no longer runs and whose chat
/// notes no live terminal in `<data>/expert-chats`. A live terminal is one `listed` names. Other
/// names stay. No clock: the caller runs it on each good terminal list.
pub fn sweep(data: &Path, listed: &dyn Fn(&str) -> bool, running: &dyn Fn(u32) -> bool) {
    let live = live_chats(data, listed);
    let Ok(dir) = std::fs::read_dir(data.join("expert-run")) else {
        return;
    };
    for e in dir.flatten() {
        let name = e.file_name();
        let Some((cs, pid)) = name.to_str().and_then(|n| n.rsplit_once('.')) else {
            continue;
        };
        let (Ok(_), Ok(pid)) = (ConsultId::parse(cs), pid.parse::<u32>()) else {
            continue;
        };
        if !running(pid) && !live.contains(cs) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// The chats with a terminal `listed` names: `<cs> <it> <terminal> ...` lines of expert-chats.
fn live_chats(data: &Path, listed: &dyn Fn(&str) -> bool) -> HashSet<String> {
    let Ok(text) = std::fs::read_to_string(data.join("expert-chats")) else {
        return HashSet::new();
    };
    text.lines()
        .filter_map(|l| {
            let w: Vec<&str> = l.split(' ').collect();
            let (cs, terminal) = (*w.first()?, *w.get(2)?);
            listed(terminal).then(|| cs.to_owned())
        })
        .collect()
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
    fn names_of_another_shape_stay() {
        let data = Scratch::new("run-shape");
        run_dir(&data, "not-a-chat.42");
        run_dir(&data, &format!("{CS}.notapid"));
        sweep(&data, &|_| false, &|_| false);
        assert!(kept(&data, "not-a-chat.42"));
        assert!(kept(&data, &format!("{CS}.notapid")));
    }
}
