//! R12.1-R12.8: `pernix worker dispose | sweep | rm-worktree` against the in-repo `fake-orca`
//! (`PERNIX_TEST_ORCA`, fake build) and scratch git repos. Cleared env, scratch `HOME`, `PATH`
//! holding only a link to `git`, no daemon.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

const D1: &str = "ctx_000000000001";
const D2: &str = "ctx_000000000002";
const T1: &str = "term_00000000-0000-4000-8000-000000000001";
const T2: &str = "term_00000000-0000-4000-8000-000000000002";
const T3: &str = "term_00000000-0000-4000-8000-000000000003";
const T5: &str = "term_00000000-0000-4000-8000-000000000005";
const T9: &str = "term_00000000-0000-4000-8000-000000000009";
const WT: &str = "/scratch/wt/one";

static NEXT: AtomicU32 = AtomicU32::new(0);

struct W {
    root: PathBuf,
    home: PathBuf,
    data: PathBuf,
    bin: PathBuf,
    /// The fake `orca`; its cfg, log and fixture copies sit beside it.
    orca: PathBuf,
    /// cwd of every `pernix` run.
    cwd: PathBuf,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn built(name: &str) -> PathBuf {
    let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .unwrap()
        .ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect("fake-orca not built: cargo build -p pernix-orca --features fake --bin fake-orca")
}

/// The real `git` from the test's own `PATH`.
#[cfg(unix)]
fn real_git() -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join("git"))
        .find(|p| p.is_file())
        .expect("git on PATH")
}

fn world(tag: &str) -> W {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("pnx-wd-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (home, bin, odir) = (root.join("home"), root.join("bin"), root.join("orca"));
    let orca = odir.join(format!("orca{}", std::env::consts::EXE_SUFFIX));
    // The guard owns `root` before the steps below, which can panic.
    let w = W {
        data: root.join("data"),
        cwd: root.clone(),
        root,
        home,
        bin,
        orca,
    };
    for d in [&w.home, &w.bin, &odir] {
        std::fs::create_dir_all(d).unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(real_git(), w.bin.join("git")).unwrap();
    // hard link, not copy: a parallel test's fork inheriting the copy's write fd makes exec fail with ETXTBSY
    std::fs::hard_link(built("fake-orca"), &w.orca)
        .or_else(|_| std::fs::copy(built("fake-orca"), &w.orca).map(drop))
        .unwrap();
    w
}

/// A committed `fixtures/dag` file as text.
fn fx(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pernix-orca/tests/fixtures/dag")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

impl W {
    fn odir(&self) -> &Path {
        self.orca.parent().unwrap()
    }

    /// Writes a fixture variant beside the fake; returns its file name.
    fn put(&self, name: &str, text: &str) -> String {
        std::fs::write(self.odir().join(name), text).unwrap();
        name.to_owned()
    }

    /// Replaces the fake's rules and clears its log and call counters.
    fn rules(&self, lines: &[String]) {
        let d = self.odir();
        let _ = std::fs::remove_file(d.join("fake-orca.log"));
        let _ = std::fs::remove_file(d.join("fake-orca.seq"));
        std::fs::write(d.join("fake-orca.cfg"), lines.join("\n") + "\n").unwrap();
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.odir().join("fake-orca.log")).unwrap_or_default()
    }

    /// `pernix --data-dir <data> <args>`: cleared env, `PATH` = git only, fake `orca` injected.
    fn pernix(&self, args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_pernix"))
            .arg("--data-dir")
            .arg(&self.data)
            .args(args)
            .current_dir(&self.cwd)
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", &self.bin)
            .env("PERNIX_TEST_ORCA", &self.orca)
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }
}

fn rule(argv: &str, fixture: &str) -> String {
    format!("{argv}\t{fixture}\t0")
}
fn show(d: &str) -> String {
    format!("orchestration worker-show --dispatch {d} --json --full")
}
fn release(d: &str) -> String {
    format!("orchestration worker-release --dispatch {d} --json --full")
}
fn close(h: &str) -> String {
    format!("terminal close --terminal {h} --json")
}
const TL: &str = "terminal list --limit 500 --json";

/// Both `worker-list` pages (`run`: scoped keys) answered by `page1` / `worker-list-2.json`.
fn list(run: Option<&str>, page1: &str) -> Vec<String> {
    let r = run.map(|r| format!(" --run {r}")).unwrap_or_default();
    vec![
        rule(
            &format!("orchestration worker-list{r} --limit 100 --json --full"),
            page1,
        ),
        rule(
            &format!("orchestration worker-list{r} --limit 100 --cursor cur_0001 --json --full"),
            "worker-list-2.json",
        ),
    ]
}

/// Committed fixtures copied beside the fake.
fn stock(w: &W) {
    for f in [
        "worker-show-settled.json",
        "worker-show-dispatched.json",
        "worker-show-created-worktree.json",
        "worker-list.json",
        "worker-list-2.json",
        "worker-release.json",
        "terminal-list-live.json",
        "terminal-list-closed.json",
        "terminal-close.json",
        "worktree-rm.json",
    ] {
        w.put(f, &fx(f));
    }
}

/// D1 settled on T1 (show fixture `show1`), D2 dispatched on T2; T1 closes on the first close.
fn dispose_rules(show1: &str, page1: &str) -> Vec<String> {
    let mut r = vec![
        rule(&show(D1), show1),
        rule(&show(D2), "worker-show-dispatched.json"),
        rule(&release(D1), "worker-release.json"),
        rule(&close(T1), "terminal-close.json"),
        format!("seq {TL}\tterminal-list-live.json,terminal-list-closed.json\t0"),
    ];
    r.extend(list(None, page1));
    r
}

fn pos(log: &str, what: &str) -> usize {
    log.find(what)
        .unwrap_or_else(|| panic!("{what:?} not in log:\n{log}"))
}

#[test]
fn dispose_one_closes_terminal() {
    let w = world("one");
    stock(&w);
    w.rules(&dispose_rules(
        "worker-show-settled.json",
        "worker-list.json",
    ));
    let (code, out, err) = w.pernix(&["worker", "dispose", D1], &[]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains(&format!("{D1}  {T1}  closed")), "{out}");
    assert!(
        out.contains(&format!(
            "  {D1}  archive: transcript:archived  read: orca orchestration worker-read --dispatch {D1}"
        )),
        "{out}"
    );
    assert!(
        !out.contains("worktree still alive"),
        "reused worktree: {out}"
    );
    let log = w.log();
    assert!(
        pos(&log, &release(D1)) < pos(&log, &close(T1)),
        "release first:\n{log}"
    );

    // Dry run: nothing released or closed.
    w.rules(&dispose_rules(
        "worker-show-settled.json",
        "worker-list.json",
    ));
    let (code, out, _) = w.pernix(&["worker", "dispose", D1, "--dry-run"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&format!("{D1}  {T1}  would close")), "{out}");
    let log = w.log();
    assert!(
        !log.contains("worker-release") && !log.contains("terminal close"),
        "{log}"
    );

    // Already gone: no close.
    let mut r = dispose_rules("worker-show-settled.json", "worker-list.json");
    r.push(rule(TL, "terminal-list-closed.json"));
    r.retain(|l| !l.starts_with("seq "));
    w.rules(&r);
    let (code, out, _) = w.pernix(&["worker", "dispose", D1], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!("{D1}  {T1}  gone  released=released")),
        "{out}"
    );
    assert!(!w.log().contains("terminal close"));
}

#[test]
fn refuses_own_and_live() {
    let w = world("refuse");
    stock(&w);
    // Own terminal: exit 3, nothing closed.
    w.rules(&dispose_rules(
        "worker-show-settled.json",
        "worker-list.json",
    ));
    let (code, out, _) = w.pernix(&["worker", "dispose", D1], &[("ORCA_TERMINAL_HANDLE", T1)]);
    assert_eq!(code, 3, "{out}");
    assert!(
        out.contains(&format!("{D1}  {T1}  REFUSED: coordinator's own terminal")),
        "{out}"
    );
    assert!(!w.log().contains("terminal close"));

    // A changed coordinator: its environment names T9, but its pane is T1's row. Exit 3, nothing
    // closed.
    let mut list: serde_json::Value = serde_json::from_str(&fx("terminal-list-live.json")).unwrap();
    for r in list["result"]["terminals"].as_array_mut().unwrap() {
        if r["handle"] == T1 {
            r["tabId"] = "tab-1".into();
            r["leafId"] = "leaf-1".into();
        }
    }
    let panes = w.put("terminal-list-panes.json", &list.to_string());
    let mut r = dispose_rules("worker-show-settled.json", "worker-list.json");
    for l in &mut r {
        *l = l.replace("terminal-list-live.json", &panes);
    }
    w.rules(&r);
    let env = [
        ("ORCA_TERMINAL_HANDLE", T9),
        ("ORCA_PANE_KEY", "tab-1:leaf-1"),
    ];
    let (code, out, _) = w.pernix(&["worker", "dispose", D1], &env);
    assert_eq!(code, 3, "{out}");
    assert!(
        out.contains(&format!("{D1}  {T1}  REFUSED: coordinator's own terminal")),
        "{out}"
    );
    assert!(!w.log().contains("terminal close"));

    // An unsettled dispatch also holds T1: exit 4, nothing closed.
    let shared = w.put("list-shared.json", &fx("worker-list.json").replace(T2, T1));
    w.rules(&dispose_rules("worker-show-settled.json", &shared));
    let (code, out, _) = w.pernix(&["worker", "dispose", D1], &[]);
    assert_eq!(code, 4, "{out}");
    assert!(
        out.contains(&format!(
            "REFUSED: live dispatch on this terminal: {D2}(dispatched)"
        )),
        "{out}"
    );
    assert!(!w.log().contains("terminal close"));

    // The dispatch itself never settles: exit 4 after the wait, nothing released.
    w.rules(&dispose_rules(
        "worker-show-settled.json",
        "worker-list.json",
    ));
    let (code, _, err) = w.pernix(&["worker", "dispose", D2, "--wait-settle", "0"], &[]);
    assert_eq!(code, 4, "{err}");
    assert!(
        err.contains(&format!("{D2}  not settled after 0s (status: dispatched)")),
        "{err}"
    );
    assert!(!w.log().contains("worker-release"));
}

#[test]
fn created_worktree_occupancy() {
    let w = world("occ");
    stock(&w);
    // D1 created the worktree, D2 (dispatched) lives in it: exit 6, nothing released.
    w.rules(&dispose_rules(
        "worker-show-created-worktree.json",
        "worker-list.json",
    ));
    let (code, out, err) = w.pernix(&["worker", "dispose", D1], &[]);
    assert_eq!(code, 6, "{out}{err}");
    assert!(
        err.contains(&format!(
            "REFUSED: worktree still occupied — dispose these first: {D2}(dispatched)"
        )),
        "{err}"
    );
    assert!(err.contains(&format!("  worktree: {WT}")), "{err}");
    assert!(!w.log().contains("worker-release"));

    // D2 settled: disposed, with the removal reminder.
    let settled = w.put(
        "list-settled.json",
        &fx("worker-list.json").replace("dispatched", "completed"),
    );
    w.rules(&dispose_rules(
        "worker-show-created-worktree.json",
        &settled,
    ));
    let (code, out, _) = w.pernix(&["worker", "dispose", D1], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!(
            "  {D1}  worktree still alive: {WT} — remove when no longer needed: orca worktree rm --worktree \"id:repo_0001::{WT}\""
        )),
        "{out}"
    );

    // A reused worktree: no occupancy check, no reminder.
    w.rules(&dispose_rules(
        "worker-show-settled.json",
        "worker-list.json",
    ));
    let (code, out, _) = w.pernix(&["worker", "dispose", D1], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("worktree"), "{out}");
}

#[test]
fn still_alive_exit() {
    let w = world("alive");
    stock(&w);
    let mut r = dispose_rules("worker-show-settled.json", "worker-list.json");
    r.retain(|l| !l.starts_with("seq "));
    r.push(rule(TL, "terminal-list-live.json"));
    w.rules(&r);
    let (code, out, _) = w.pernix(&["worker", "dispose", D1], &[]);
    assert_eq!(code, 5, "{out}");
    assert!(
        out.contains(&format!("{D1}  {T1}  STILL ALIVE after close")),
        "{out}"
    );
    assert!(!out.contains("archive:"), "{out}");
}

#[test]
fn sweep_scoped() {
    let w = world("sweep");
    stock(&w);
    let mut r = vec![
        rule(&release(D1), "worker-release.json"),
        rule(&release("ctx_000000000003"), "worker-release.json"),
        rule(&close(T1), "terminal-close.json"),
        rule(&close(T3), "terminal-close.json"),
        format!("seq {TL}\tterminal-list-live.json,terminal-list-closed.json\t0"),
    ];
    r.extend(list(Some("run_0001"), "worker-list.json"));
    w.rules(&r);
    let (code, out, err) = w.pernix(
        &["worker", "sweep", "--run", "run_0001"],
        &[("ORCA_TERMINAL_HANDLE", T9)],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains(&format!("{D1}  {T1}  closed")), "{out}");
    // Page 2, concise row shape (`terminal`, `state: succeeded`).
    assert!(
        out.contains(&format!("ctx_000000000003  {T3}  closed")),
        "{out}"
    );
    assert!(
        out.contains(&format!("skip  {T2}  live dispatch: {D2}(dispatched)")),
        "{out}"
    );
    let log = w.log();
    for never in [T2, T5, T9] {
        assert!(!log.contains(&close(never)), "{never} closed:\n{log}");
    }
    assert!(
        !log.contains(&show(D2)),
        "sweep never polls an unsettled dispatch:\n{log}"
    );

    // No --run: worker-list is unscoped; nothing live in it is a worker terminal.
    let mut r = vec![rule(TL, "terminal-list-closed.json")];
    r.extend(list(None, "worker-list.json"));
    w.rules(&r);
    let (code, out, _) = w.pernix(&["worker", "sweep"], &[("ORCA_TERMINAL_HANDLE", T9)]);
    assert_eq!(code, 0, "{out}");
    assert!(
        w.log()
            .contains("orchestration worker-list --limit 100 --json --full")
    );
    assert!(!w.log().contains("terminal close"));

    // F6, no --run: the caller's own dispatch (on T9) is bound to run_0001, so only that run is
    // swept; another run's settled terminal T5 stays open.
    let (d5, d9) = ("ctx_000000000005", "ctx_000000000009");
    let all = w.put(
        "list-all.json",
        &format!(
            r#"{{"ok":true,"result":{{"workers":[{{"dispatchId":"{d5}","dispatchStatus":"completed","agentTerminalHandle":"{T5}"}},{{"dispatchId":"{d9}","dispatchStatus":"dispatched","agentTerminalHandle":"{T9}"}}],"page":{{"hasMore":false}}}}}}"#
        ),
    );
    let mine = w.put(
        "show-9.json",
        &fx("worker-show-dispatched.json")
            .replace(D2, d9)
            .replace(T2, T9),
    );
    let mut r = vec![
        rule(&show(d9), &mine),
        rule(&release(D1), "worker-release.json"),
        rule(&release("ctx_000000000003"), "worker-release.json"),
        rule(&release(d5), "worker-release.json"),
        rule(&close(T1), "terminal-close.json"),
        rule(&close(T3), "terminal-close.json"),
        rule(&close(T5), "terminal-close.json"),
        format!("seq {TL}\tterminal-list-live.json,terminal-list-closed.json\t0"),
        rule("orchestration worker-list --limit 100 --json --full", &all),
    ];
    r.extend(list(Some("run_0001"), "worker-list.json"));
    w.rules(&r);
    let (code, out, err) = w.pernix(&["worker", "sweep"], &[("ORCA_TERMINAL_HANDLE", T9)]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains(&format!("{D1}  {T1}  closed")), "{out}");
    let log = w.log();
    assert!(
        log.contains("orchestration worker-list --run run_0001"),
        "{log}"
    );
    assert!(
        !log.contains(&close(T5)),
        "another run's terminal closed:\n{log}"
    );
    assert!(!log.contains(&release(d5)), "{log}");
}

/// Rules of one `--keep-open` author on T1; `list` holds its dispatches, T3 is another worker's.
fn author_rules(w: &W, show1: &str, list1: &str) -> Vec<String> {
    let mut r = vec![
        rule(&show(D1), show1),
        rule(
            &show(D2),
            &w.put("kept-2.json", &fx("worker-show-kept-revision.json")),
        ),
        rule(&release(D1), "worker-release.json"),
        rule(&release(D2), "worker-release.json"),
        rule(&close(T1), "terminal-close.json"),
        rule(&release("ctx_000000000003"), "worker-release.json"),
        rule(&close(T3), "terminal-close.json"),
        format!("seq {TL}\tterminal-list-live.json,terminal-list-closed.json\t0"),
    ];
    r.extend(list(None, list1));
    r.extend(list(Some("run_0001"), list1));
    r
}

/// D1 and its revision D2, both settled on T1. Live Orca: only D2 still has a `terminalResource`.
fn revised(w: &W) -> (String, String) {
    let both = fx("worker-list.json")
        .replace("dispatched", "completed")
        .replace(T2, T1);
    // `worker-show-settled.json` has no `terminalResource`, as D1 after its revision.
    (
        "worker-show-settled.json".to_owned(),
        w.put("list-author.json", &both),
    )
}

/// A doc author started with `--keep-open` waits in T1 for the approval of its doc, before and
/// after a revision: the sweep of every mail wake leaves it open and names the dispose that closes
/// it. So does a `pernix role start` terminal, which Orca calls external: the start recorded it.
/// Any other mark is swept as before.
#[test]
fn sweep_keeps_keep_open_terminal() {
    let w = world("keep");
    stock(&w);
    let kept = fx("worker-show-kept.json");
    let external = kept.replace("user_requested", "external_terminal");
    let (show1, both) = revised(&w);
    let first = w.put("kept.json", &kept);
    let external = w.put("external.json", &external);
    let one = "worker-list.json".to_owned();
    let role = w.data.join("role-starts");
    std::fs::create_dir_all(&role).unwrap();
    for (show1, list1, recorded, want) in [
        (&first, &one, false, Some((D1.to_owned(), D1))),
        (&show1, &both, false, Some((format!("{D1},{D2}"), D2))),
        (&external, &one, false, None),
        (&external, &one, true, Some((D1.to_owned(), D1))),
    ] {
        if recorded {
            std::fs::write(role.join(T1), "").unwrap();
        }
        w.rules(&author_rules(&w, show1, list1));
        let (code, out, err) = w.pernix(&["worker", "sweep", "--run", "run_0001"], &[]);
        assert_eq!(code, 0, "{out}{err}");
        let log = w.log();
        assert!(log.contains(&close(T3)), "others still swept:\n{log}");
        assert_eq!(log.contains(&close(T1)), want.is_none(), "{log}");
        assert_eq!(log.contains(&release(D1)), want.is_none(), "{log}");
        if let Some((ids, named)) = want {
            let line =
                format!("{ids}  {T1}  kept open — close it with: pernix worker dispose {named}\n");
            assert!(out.contains(&line), "{out}");
        }
    }
}

/// A dispose named on the first dispatch of a revised terminal: the revision owns the session of
/// both, so it is released before the close, and it is the one to read.
#[test]
fn dispose_of_a_revised_terminal_releases_its_owner() {
    let w = world("revision");
    stock(&w);
    let (show1, both) = revised(&w);
    let mut r = author_rules(&w, &show1, &both);
    r.push(rule(&release(D1), "worker-release-transferred.json"));
    w.put(
        "worker-release-transferred.json",
        &fx("worker-release-transferred.json"),
    );
    w.rules(&r);
    let (code, out, err) = w.pernix(&["worker", "dispose", D1], &[]);
    assert_eq!(code, 0, "{out}{err}");
    let log = w.log();
    assert!(
        pos(&log, &release(D2)) < pos(&log, &close(T1)),
        "owner archived before the close:\n{log}"
    );
    for d in [D1, D2] {
        assert!(
            out.contains(&format!("  {d}  archive: transcript:archived  read: orca orchestration worker-read --dispatch {D2}\n")),
            "{out}"
        );
    }
}

/// No `worker-show` names an owner (an older Orca): each dispatch is reported from its own receipt.
#[test]
fn sweep_without_owner_reports_each_receipt() {
    let w = world("no-owner");
    stock(&w);
    let (show1, both) = revised(&w);
    let none = w.put(
        "no-archive.json",
        r#"{"ok":true,"result":{"state":"released"}}"#,
    );
    let mut r = author_rules(&w, &show1, &both);
    r.extend([rule(&show(D2), &show1), rule(&release(D1), &none)]);
    w.rules(&r);
    let (code, out, err) = w.pernix(&["worker", "sweep", "--run", "run_0001"], &[]);
    assert_eq!(code, 0, "{out}{err}");
    for line in [
        format!("  {D1}  archive: none — no transcript kept\n"),
        format!(
            "  {D2}  archive: transcript:archived  read: orca orchestration worker-read --dispatch {D2}\n"
        ),
    ] {
        assert!(out.contains(&line), "{out}");
    }
}

/// Sets exit 1 on the `worker-list` rule of `page` (1: first page, 2: the `--cursor` page).
fn fail_list(w: &W, page: u8) {
    let cfg = w.odir().join("fake-orca.cfg");
    let text = std::fs::read_to_string(&cfg).unwrap();
    let lines: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with("orchestration worker-list") && l.contains("--cursor") == (page == 2) {
                l.strip_suffix("\t0")
                    .map_or_else(|| l.to_owned(), |x| format!("{x}\t1"))
            } else {
                l.to_owned()
            }
        })
        .collect();
    std::fs::write(&cfg, lines.join("\n") + "\n").unwrap();
}

/// F3: a failed or truncated `worker-list` stops dispose and sweep before any release or close.
#[test]
fn worker_list_failure_changes_nothing() {
    let w = world("listfail");
    stock(&w);
    for page in [1, 2] {
        w.rules(&dispose_rules(
            "worker-show-settled.json",
            "worker-list.json",
        ));
        fail_list(&w, page);
        let (code, out, err) = w.pernix(&["worker", "dispose", D1], &[]);
        assert_eq!(code, 2, "page {page}: {out}{err}");
        assert!(err.contains("worker-list failed"), "{err}");
        let log = w.log();
        assert!(
            !log.contains("worker-release") && !log.contains("terminal close"),
            "page {page}:\n{log}"
        );

        let mut r = vec![
            rule(&release(D1), "worker-release.json"),
            rule(&close(T1), "terminal-close.json"),
            format!("seq {TL}\tterminal-list-live.json,terminal-list-closed.json\t0"),
        ];
        r.extend(list(None, "worker-list.json"));
        w.rules(&r);
        fail_list(&w, page);
        let (code, out, err) = w.pernix(&["worker", "sweep"], &[]);
        assert_eq!(code, 2, "page {page}: {out}{err}");
        assert!(err.contains("worker-list failed"), "{err}");
        let log = w.log();
        assert!(
            !log.contains("worker-release") && !log.contains("terminal close"),
            "page {page}:\n{log}"
        );
    }
}

// ---- rm-worktree (scratch git) ----

#[cfg(unix)]
fn git(w: &W, dir: &Path, args: &[&str]) -> String {
    let out = Command::new(w.bin.join("git"))
        .arg("-C")
        .arg(dir)
        .args(args)
        .env_clear()
        .env("HOME", &w.home)
        .env("PATH", &w.bin)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[cfg(unix)]
fn ref_exists(w: &W, r: &str) -> bool {
    Command::new(w.bin.join("git"))
        .arg("-C")
        .arg(&w.cwd)
        .args(["show-ref", "--verify", "--quiet", r])
        .env_clear()
        .env("HOME", &w.home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap()
        .success()
}

/// Spec checkout `<root>/repo` on `main`, worktree `<root>/wt` on `spec-1` (merged), a scratch
/// bare `origin` with `refs/remotes/origin/spec-1` set locally (no push); D1 created the worktree.
/// Returns the worktree path. `dirty`: one tracked edit and one untracked file.
#[cfg(unix)]
fn rm_world(tag: &str, dirty: bool) -> (W, PathBuf) {
    let mut w = world(tag);
    let (repo, wt, bare) = (
        w.root.join("repo"),
        w.root.join("wt"),
        w.root.join("remote.git"),
    );
    std::fs::create_dir_all(&repo).unwrap();
    git(
        &w,
        &w.root,
        &["init", "-q", "--bare", bare.to_str().unwrap()],
    );
    git(&w, &repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&w, &repo, &["add", "a.txt"]);
    git(&w, &repo, &["commit", "-q", "-m", "base"]);
    git(
        &w,
        &repo,
        &["remote", "add", "origin", bare.to_str().unwrap()],
    );
    git(
        &w,
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "spec-1",
            wt.to_str().unwrap(),
        ],
    );
    git(
        &w,
        &repo,
        &["update-ref", "refs/remotes/origin/spec-1", "HEAD"],
    );
    if dirty {
        std::fs::write(wt.join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(wt.join("new.txt"), "fresh\n").unwrap();
    }
    w.cwd = repo;
    stock(&w);
    let wtp = wt.to_str().unwrap();
    let created = w.put(
        "show-created.json",
        &fx("worker-show-created-worktree.json").replace(WT, wtp),
    );
    let settled = w.put(
        "list-settled.json",
        &fx("worker-list.json").replace("dispatched", "completed"),
    );
    let mut r = vec![
        "worktree-rm-removes".to_owned(),
        rule(&show(D1), &created),
        rule(TL, "terminal-list-closed.json"),
        rule(
            &format!("worktree rm --worktree id:repo_0001::{wtp} --force --json"),
            "worktree-rm.json",
        ),
        rule(
            &format!("worktree rm --worktree id:repo_0001::{wtp} --json"),
            "worktree-rm.json",
        ),
    ];
    r.extend(list(None, &settled));
    w.rules(&r);
    (w, wt)
}

#[cfg(unix)]
fn mode(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn rm_worktree_archives_first() {
    let (w, wt) = rm_world("rm", true);
    git(&w, &wt, &["commit", "-q", "-am", "unmerged work"]);
    std::fs::write(wt.join("a.txt"), "one\ntwo\nthree\n").unwrap();
    let wts = wt.display().to_string();

    // Unmerged: exit 7, kept, nothing archived.
    let (code, out, err) = w.pernix(&["worker", "rm-worktree", D1], &[]);
    assert_eq!(code, 7, "{out}{err}");
    assert!(
        out.contains(&format!(
            "{D1}  REFUSED: spec-1 is not merged into main — worktree kept: {wts}"
        )),
        "{out}"
    );
    assert!(wt.is_dir() && !w.data.exists());
    assert!(!w.log().contains("worktree rm"));

    // --abandoned: diff and patch archived, then the worktree and local branch go; remote kept.
    let (code, out, err) = w.pernix(&["worker", "rm-worktree", D1, "--abandoned"], &[]);
    assert_eq!(code, 0, "{out}{err}");
    let dir = w.data.join("archives").join(D1);
    let (diff, patch) = (
        dir.join("wt-uncommitted.diff"),
        dir.join("wt-commits.patch"),
    );
    assert!(
        out.contains(&format!(
            "{D1}  worktree removed: {wts}  branch deleted: spec-1; remote branch kept: git push origin --delete spec-1  archived: {} {}",
            diff.display(),
            patch.display()
        )),
        "{out}"
    );
    let d = std::fs::read_to_string(&diff).unwrap();
    assert!(d.contains("new.txt") && d.contains("+three"), "{d}");
    assert!(
        std::fs::read_to_string(&patch)
            .unwrap()
            .contains("unmerged work")
    );
    assert_eq!(
        (mode(&dir), mode(&diff), mode(&patch)),
        (0o700, 0o600, 0o600)
    );
    assert!(!wt.exists());
    assert!(!ref_exists(&w, "refs/heads/spec-1"));
    assert!(
        ref_exists(&w, "refs/remotes/origin/spec-1"),
        "RG5: remote branch kept"
    );
    assert!(w.log().contains("--force --json"), "dirty: forced rm");
}

#[cfg(unix)]
#[test]
fn rm_worktree_prints_archive_path() {
    let (w, wt) = rm_world("path", true);
    let (code, out, _) = w.pernix(&["worker", "rm-worktree", D1, "--dry-run"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!(
            "{D1}  would remove worktree {} and branch spec-1 (merged=1 dirty=1)",
            wt.display()
        )),
        "{out}"
    );
    assert!(wt.is_dir() && !w.data.exists());

    let (code, out, _) = w.pernix(&["worker", "rm-worktree", D1], &[]);
    assert_eq!(code, 0, "{out}");
    let printed = out
        .split("archived: ")
        .nth(1)
        .unwrap_or_else(|| panic!("no archive path: {out}"))
        .trim();
    assert_eq!(
        Path::new(printed),
        w.data.join("archives").join(D1).join("wt-uncommitted.diff")
    );
    assert!(Path::new(printed).is_file());
}

/// A role start's worktree, which Orca reports as reused: plain rm-worktree removes it only
/// when the start recorded that id as created.
#[cfg(unix)]
#[test]
fn rm_worktree_created_by_a_role_start() {
    let (w, wt) = rm_world("role", false);
    let wtp = wt.to_str().unwrap();
    let show = fx("worker-show-created-worktree.json").replace(WT, wtp);
    w.put(
        "show-created.json",
        &show.replace("created_child", "reused"),
    );
    let rm = || w.pernix(&["worker", "rm-worktree", D1], &[]);
    let (code, out, _) = rm();
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("no worktree created by this dispatch"),
        "{out}"
    );
    let record = w.data.join("created-worktrees");
    std::fs::create_dir_all(&record).unwrap();
    std::fs::write(record.join(D1), "repo_0001::/elsewhere").unwrap();
    let (_, out, _) = rm();
    assert!(
        out.contains("no worktree created by this dispatch") && wt.is_dir(),
        "{out}"
    );
    std::fs::write(record.join(D1), format!("repo_0001::{wtp}")).unwrap();
    let (code, out, err) = rm();
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        !out.contains("no worktree created by this dispatch"),
        "{out}"
    );
    let log = w.log();
    assert!(
        log.contains(&format!(
            "worktree rm --worktree id:repo_0001::{wtp} --json"
        )),
        "{log}"
    );
    assert!(!wt.exists() && !log.contains("--force"), "{log}");
}

#[cfg(unix)]
#[test]
fn archive_failure_leaves_checkout_as_found() {
    let (w, wt) = rm_world("fail", true);
    // The diff's target is a directory: the write fails after `add -A`.
    std::fs::create_dir_all(w.data.join("archives").join(D1).join("wt-uncommitted.diff")).unwrap();
    let index = w.cwd.join(".git/worktrees/wt/index");
    let snap = || {
        ["a.txt", "new.txt"]
            .map(|f| std::fs::read(wt.join(f)).unwrap())
            .into_iter()
            .chain([std::fs::read(&index).unwrap()])
            .collect::<Vec<_>>()
    };
    let before = snap();
    let (code, out, err) = w.pernix(&["worker", "rm-worktree", D1], &[]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(
        out.contains(&format!(
            "{D1}  REFUSED: could not archive uncommitted edits"
        )),
        "{out}"
    );
    assert!(
        out.contains(&format!("worktree kept: {}", wt.display())),
        "{out}"
    );
    assert!(before == snap(), "index or working files changed");
    assert!(wt.is_dir() && ref_exists(&w, "refs/heads/spec-1"));
    assert!(!w.log().contains("worktree rm"));
}

#[cfg(unix)]
#[test]
fn sweep_worktrees_removes_merged_keeps_unmerged() {
    // R12.6: D1's merged worktree goes; ctx_000000000003's unmerged one stays (exit 7, never --abandoned).
    let (w, wt) = rm_world("sweepwt", false);
    let (wt3, d3) = (w.root.join("wt3"), "ctx_000000000003");
    git(
        &w,
        &w.cwd,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "spec-3",
            wt3.to_str().unwrap(),
        ],
    );
    std::fs::write(wt3.join("b.txt"), "three\n").unwrap();
    git(&w, &wt3, &["add", "b.txt"]);
    git(&w, &wt3, &["commit", "-q", "-m", "unmerged work"]);
    let (wtp, wt3p) = (wt.to_str().unwrap(), wt3.to_str().unwrap());
    let created = |p: &str, d: &str| {
        fx("worker-show-created-worktree.json")
            .replace(WT, p)
            .replace(D1, d)
    };
    let s1 = w.put("show-1.json", &created(wtp, D1));
    let s3 = w.put("show-3.json", &created(wt3p, d3));
    let settled = w.put(
        "list-settled.json",
        &fx("worker-list.json").replace("dispatched", "completed"),
    );
    let mut r = vec![
        "worktree-rm-removes".to_owned(),
        rule(&show(D1), &s1),
        rule(&show(D2), "worker-show-dispatched.json"),
        rule(&show(d3), &s3),
        rule(TL, "terminal-list-closed.json"),
        rule(
            &format!("worktree rm --worktree id:repo_0001::{wtp} --json"),
            "worktree-rm.json",
        ),
    ];
    r.extend(list(Some("run_0001"), &settled));
    w.rules(&r);
    let (code, out, err) = w.pernix(
        &["worker", "sweep", "--run", "run_0001", "--worktrees"],
        &[],
    );
    assert_eq!(code, 7, "{out}{err}");
    assert!(
        out.contains(&format!("{D1}  worktree removed: {wtp}")),
        "{out}"
    );
    assert!(
        out.contains(&format!(
            "{d3}  REFUSED: spec-3 is not merged into main — worktree kept: {wt3p}"
        )),
        "{out}"
    );
    assert!(!wt.exists() && !ref_exists(&w, "refs/heads/spec-1"));
    assert!(wt3.is_dir() && ref_exists(&w, "refs/heads/spec-3"));
    let log = w.log();
    assert!(
        !log.contains(&format!("::{wt3p}")),
        "unmerged rm attempted:\n{log}"
    );
    assert!(!log.contains("--force"), "{log}");
}

/// F3: rm-worktree --abandoned with a failed `worker-list` skips nothing: no archive, no rm.
#[cfg(unix)]
#[test]
fn rm_worktree_list_failure_changes_nothing() {
    for page in [1, 2] {
        let (w, wt) = rm_world(&format!("rmlist{page}"), true);
        fail_list(&w, page);
        let (code, out, err) = w.pernix(&["worker", "rm-worktree", D1, "--abandoned"], &[]);
        assert_eq!(code, 2, "page {page}: {out}{err}");
        assert!(err.contains("worker-list failed"), "{err}");
        assert!(wt.is_dir() && ref_exists(&w, "refs/heads/spec-1"));
        assert!(!w.data.exists(), "archived");
        assert!(!w.log().contains("worktree rm"), "{}", w.log());
    }
}

/// F7: `orca worktree rm` leaves the path: exit 5 and the index is put back as found.
#[cfg(unix)]
#[test]
fn rm_still_present_restores_index() {
    let (w, wt) = rm_world("rmstay", true);
    let cfg = w.odir().join("fake-orca.cfg");
    let text = std::fs::read_to_string(&cfg).unwrap();
    std::fs::write(&cfg, text.replace("worktree-rm-removes\n", "")).unwrap();
    let index = w.cwd.join(".git/worktrees/wt/index");
    let before = std::fs::read(&index).unwrap();
    let (code, out, err) = w.pernix(&["worker", "rm-worktree", D1], &[]);
    assert_eq!(code, 5, "{out}{err}");
    assert!(out.contains("STILL PRESENT"), "{out}");
    assert!(wt.is_dir());
    assert!(
        std::fs::read(&index).unwrap() == before,
        "index left staged"
    );
}

#[test]
fn no_item_change() {
    // No daemon, no data dir: dispose and sweep run on Orca alone and write nothing there.
    let w = world("nodaemon");
    stock(&w);
    w.rules(&dispose_rules(
        "worker-show-settled.json",
        "worker-list.json",
    ));
    let (code, out, err) = w.pernix(&["worker", "dispose", D1], &[]);
    assert_eq!(code, 0, "{out}{err}");
    let mut r = vec![rule(TL, "terminal-list-closed.json")];
    r.extend(list(None, "worker-list.json"));
    w.rules(&r);
    assert_eq!(w.pernix(&["worker", "sweep"], &[]).0, 0);
    assert!(!w.data.exists(), "worker commands wrote to the data dir");
    // No daemon client in the worker modules.
    for f in ["src/worker.rs", "src/orca_worker.rs"] {
        let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(f)).unwrap();
        for bad in ["http::", "conn::listener", "conn::token", "/api/"] {
            assert!(!src.contains(bad), "{f} names {bad}");
        }
    }
}

#[test]
fn exit_codes_documented() {
    let w = world("codes");
    for sub in ["dispose", "sweep", "rm-worktree"] {
        let (code, out, _) = w.pernix(&["worker", sub, "--help"], &[]);
        assert_eq!(code, 0, "{out}");
        for c in [0, 2, 3, 4, 5, 6, 7] {
            assert!(
                out.contains(&format!("\n  {c}  ")),
                "{sub} --help lacks exit {c}:\n{out}"
            );
        }
    }
    // Usage and environment: exit 2.
    for args in [
        &["worker", "sweep", "--worktrees"][..],
        &["worker", "dispose", "not-a-dispatch"],
        &["worker", "dispose", D1, "--abandoned"],
        &["worker", "rm-worktree", D1, "--run", "r"],
        &["worker", "dispose", D1, "--wait-settle", "1.5"],
    ] {
        assert_eq!(w.pernix(args, &[]).0, 2, "{args:?}");
    }
    let (code, _, err) = w.pernix(
        &["worker", "sweep"],
        &[("PERNIX_TEST_ORCA", "/nonexistent/orca")],
    );
    assert_eq!(code, 2);
    assert!(err.contains("orca CLI not found"), "{err}");
}

/// G1: an unsettled dispatch whose `worker-show` fails counts as an occupant: dispose and
/// rm-worktree --abandoned refuse with exit 6 and remove nothing.
#[cfg(unix)]
#[test]
fn occupant_show_failure_refuses() {
    let fail_d2 = |w: &W| {
        let cfg = w.odir().join("fake-orca.cfg");
        let text = std::fs::read_to_string(&cfg).unwrap();
        let d2 = rule(&show(D2), "worker-show-dispatched.json");
        let text = text.replace(&format!("{d2}\n"), "");
        std::fs::write(
            &cfg,
            format!("{text}{}\t1\n", d2.strip_suffix("\t0").unwrap()),
        )
        .unwrap();
    };
    let w = world("occshow");
    stock(&w);
    w.rules(&dispose_rules(
        "worker-show-created-worktree.json",
        "worker-list.json",
    ));
    fail_d2(&w);
    let (code, out, err) = w.pernix(&["worker", "dispose", D1], &[]);
    assert_eq!(code, 6, "{out}{err}");
    assert!(
        err.contains(&format!("dispose these first: {D2}(unknown)")),
        "{err}"
    );
    assert!(!w.log().contains("worker-release"), "{}", w.log());

    let (w, wt) = rm_world("rmoccshow", true);
    let cfg = w.odir().join("fake-orca.cfg");
    let text = std::fs::read_to_string(&cfg).unwrap();
    std::fs::write(&cfg, text.replace("list-settled.json", "worker-list.json")).unwrap();
    fail_d2(&w);
    let (code, out, err) = w.pernix(&["worker", "rm-worktree", D1, "--abandoned"], &[]);
    assert_eq!(code, 6, "{out}{err}");
    assert!(
        format!("{out}{err}").contains(&format!("dispose these first: {D2}(unknown)")),
        "{out}{err}"
    );
    assert!(wt.is_dir() && ref_exists(&w, "refs/heads/spec-1"));
    assert!(!w.data.exists(), "archived");
    assert!(!w.log().contains("worktree rm"), "{}", w.log());
}
