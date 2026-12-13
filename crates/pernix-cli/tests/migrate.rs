//! `pernix migrate` end to end (migrate task 5; R1, R2, R3.2-R3.5, R8.1, R9.6, R10, R11,
//! R12.1, R12.2, R12.4, D2): the binary against an in-process daemon over scratch clones
//! `alpha` and `beta` holding scratch copies of `tests/fixtures/migrate/`.

mod common;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Output;
#[cfg(unix)]
use std::time::Duration;
use std::time::Instant;

use common::support::world::find_dir;
use common::*;
use serde_json::Value;

const RERUN: &str = "rerun the same pernix migrate command to finish; created items, charter and rulings report existing";

fn s(p: &Path) -> &str {
    p.to_str().expect("utf-8 path")
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn errs(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[track_caller]
fn code(o: &Output, want: i32) {
    assert_eq!(
        o.status.code(),
        Some(want),
        "stdout:\n{}\nstderr:\n{}",
        out(o),
        errs(o)
    );
}

/// Item lines of a text report: `[id, source, type, status, result, (active)]`.
fn items(text: &str) -> Vec<Vec<String>> {
    text.lines()
        .filter(|l| l.starts_with("it_"))
        .map(|l| l.split("  ").map(str::to_owned).collect())
        .collect()
}

fn result_of<'a>(rows: &'a [Vec<String>], source: &str) -> &'a str {
    &rows
        .iter()
        .find(|r| r[1] == source)
        .unwrap_or_else(|| panic!("no item {source}"))[4]
}

fn counts(text: &str) -> String {
    text.lines()
        .last()
        .filter(|l| l.starts_with("created "))
        .expect("counts line last")
        .to_owned()
}

fn board(m: &Mig) -> Vec<Value> {
    let o = expect(&m.d, &m.fakes, &[], &["--json", "item", "list"], 0);
    let v: Value = serde_json::from_str(&o).expect("board json");
    v["entries"].as_array().expect("entries").clone()
}

fn system(m: &Mig) -> Value {
    let o = expect(&m.d, &m.fakes, &[], &["--json", "system"], 0);
    serde_json::from_str(&o).expect("system json")
}

fn pernix_ref(m: &Mig, repo: &Path) -> String {
    let o =
        m.d.scratch
            .git(repo, &["rev-parse", "--verify", "-q", "refs/heads/pernix"]);
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

/// `.pernix/` data worktree: paths and bytes (no mtimes: git may touch its own files).
fn data_tree(repo: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    snapshot(&repo.join(".pernix"))
        .into_iter()
        .map(|(p, b, _)| (p, b))
        .collect()
}

/// Item dir files (relative path, bytes) of `id` under `repo`'s data worktree.
fn item_files(repo: &Path, id: &str) -> Vec<(PathBuf, Vec<u8>)> {
    let dir = find_dir(&repo.join(".pernix"), id).unwrap_or_else(|| panic!("no dir for {id}"));
    snapshot(&dir).into_iter().map(|(p, b, _)| (p, b)).collect()
}

fn staging_empty(repo: &Path) -> bool {
    std::fs::read_dir(repo.join(".git/pernix/staging")).map_or(true, |mut d| d.next().is_none())
}

fn sources(m: &Mig) -> Vec<Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>> {
    [m.alpha.join("docs"), m.beta.join("docs"), m.foreman.clone()]
        .iter()
        .map(|p| snapshot(p))
        .collect()
}

fn full<'a>(m: &'a Mig, fm: &'a str) -> [&'a str; 3] {
    [s(&m.alpha), "--foreman", fm]
}

#[test]
fn reads_specs_and_foreman() {
    let m = migrate_world("mig-reads");
    // Foreman dir inside the checkout: entries naming no repo are migrated (R8.3).
    let inside = m.alpha.join("foreman");
    copy_tree(&m.foreman, &inside, &m.d.scratch.root);
    let o = m.run(&[s(&m.alpha), "--foreman", s(&inside)], &[]);
    code(&o, 0);
    let rows = items(&out(&o));
    for prefix in ["spec:", "plan:", "task:", "cand:", "human:"] {
        assert!(
            rows.iter().any(|r| r[1].starts_with(prefix)),
            "no {prefix} item: {}",
            out(&o)
        );
    }
    assert!(rows.iter().all(|r| r[4] == "created"), "{}", out(&o));
    assert_eq!(board(&m).len(), rows.len());
}

#[test]
fn specs_only_without_foreman() {
    let m = migrate_world("mig-specs-only");
    let o = m.run(&[s(&m.alpha)], &[]);
    code(&o, 0);
    let rows = items(&out(&o));
    assert_eq!(rows.len(), 10, "{}", out(&o));
    assert!(
        rows.iter().all(|r| r[1].starts_with("spec:")),
        "{}",
        out(&o)
    );
    assert!(!out(&o).contains("plan.md") && !out(&o).contains("registry.md"));
}

#[test]
fn missing_source_exits_5() {
    let m = migrate_world("mig-missing");
    let before = data_tree(&m.alpha);
    let gone = m.d.scratch.root.join("no-such-repo");
    let o = m.run(&[s(&gone)], &[]);
    code(&o, 5);
    assert!(errs(&o).contains(s(&gone)), "{}", errs(&o));

    let fm = m.d.scratch.root.join("no-such-foreman");
    let o = m.run(&[s(&m.alpha), "--foreman", s(&fm)], &[]);
    code(&o, 5);
    assert!(errs(&o).contains(s(&fm)), "{}", errs(&o));

    std::fs::remove_file(m.foreman.join("registry.md")).expect("rm registry");
    let o = m.run(&full(&m, s(&m.foreman)), &[]);
    code(&o, 5);
    assert!(errs(&o).contains("registry.md"), "{}", errs(&o));

    let bare = m.d.scratch.root.join("no-specs");
    std::fs::create_dir_all(&bare).expect("dir");
    let o = m.run(&[s(&bare)], &[]);
    code(&o, 5);
    let specs = Path::new("docs").join("specs");
    assert!(errs(&o).contains(s(&specs)), "{}", errs(&o));

    assert!(board(&m).is_empty());
    assert_eq!(data_tree(&m.alpha), before);
}

#[test]
fn dry_run_writes_nothing() {
    let m = migrate_world("mig-dry");
    let (before, r0) = (data_tree(&m.alpha), pernix_ref(&m, &m.alpha));
    let waiting = system(&m)["sync"]["commitsWaiting"].clone();
    let fm = s(&m.foreman).to_owned();
    let o = m.run(&[s(&m.alpha), "--foreman", &fm, "--dry-run"], &[]);
    code(&o, 0);
    assert!(
        errs(&o).lines().any(|l| l == "dry run: nothing written"),
        "{}",
        errs(&o)
    );
    let rows = items(&out(&o));
    assert!(!rows.is_empty() && rows.iter().all(|r| r[4] == "created"));
    for r in &rows {
        assert!(
            find_dir(&m.alpha.join(".pernix"), &r[0]).is_none(),
            "{} written",
            r[0]
        );
    }
    assert!(board(&m).is_empty());
    assert!(staging_empty(&m.alpha), "staging file left");
    assert_eq!(
        system(&m)["sync"]["commitsWaiting"],
        waiting,
        "commit queued"
    );
    assert_eq!(pernix_ref(&m, &m.alpha), r0, "commit made");
    assert_eq!(data_tree(&m.alpha), before);
    // The report a real run prints (R1.3).
    let real = m.run(&full(&m, &fm), &[]);
    code(&real, 0);
    assert_eq!(out(&real), out(&o));
    assert!(!errs(&real).contains("dry run"));
}

#[test]
fn bad_args_exit_2() {
    let m = migrate_world("mig-args");
    for args in [
        &["--bogus"][..],
        &["a", "b"],
        &["--foreman"],
        &["--from-marketplace", "x"],
    ] {
        let o = m.run(args, &[]);
        code(&o, 2);
        assert_eq!(errs(&o).lines().count(), 1, "{args:?}: {}", errs(&o));
        assert!(out(&o).is_empty());
    }
    assert!(board(&m).is_empty());
}

#[test]
fn skips_and_warnings_exit_0() {
    let m = migrate_world("mig-skips");
    let o = m.run(&full(&m, s(&m.foreman)), &[]);
    code(&o, 0);
    let c = counts(&out(&o));
    assert!(!c.contains("skipped 0") && !c.contains("warnings 0"), "{c}");
}

#[test]
fn help_lists_flags() {
    let m = migrate_world("mig-help");
    let o = m.run(&["--help"], &[]);
    code(&o, 0);
    let h = out(&o);
    assert!(h.contains("[repo path]"), "{h}");
    let mut longs: Vec<&str> = h
        .split(|c: char| c.is_whitespace() || c == ',' || c == '[' || c == ']' || c == '<')
        .filter(|w| w.starts_with("--") && w.len() > 2)
        .collect();
    longs.sort_unstable();
    longs.dedup();
    // R1.6: the command's own flags plus the globals every command shares.
    assert_eq!(
        longs,
        [
            "--data-dir",
            "--dry-run",
            "--foreman",
            "--help",
            "--json",
            "--key",
            "--timeout"
        ],
        "{h}"
    );
}

#[test]
fn sources_untouched() {
    let m = migrate_world("mig-untouched");
    let fm = s(&m.foreman).to_owned();
    let before = sources(&m);
    code(
        &m.run(&[s(&m.alpha), "--foreman", &fm, "--dry-run"], &[]),
        0,
    );
    assert_eq!(sources(&m), before, "dry run");
    code(
        &m.run(&full(&m, &fm), &[("PERNIX_TEST_MIGRATE_FAIL_AT", "3")]),
        40,
    );
    assert_eq!(sources(&m), before, "failed run");
    // Interrupted: killed while the third request is in flight (the stub never answers it).
    #[cfg(unix)]
    {
        let data = m.d.scratch.root.join("hang-data");
        std::fs::create_dir_all(data.join("run")).expect("hang run dir");
        std::fs::copy(m.d.data.join("cli.token"), data.join("cli.token")).expect("token");
        let posts = stub::start(&data, m.d.data.join("run").join("pernixd.sock"), Some(3));
        let home = m.d.scratch.root.join("home");
        let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_pernix"))
            .arg("--data-dir")
            .arg(&data)
            .args(["migrate", s(&m.alpha), "--foreman", &fm])
            .env_clear()
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("PATH", harness_path(&m.fakes))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn");
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        while *posts.lock().expect("lock") < 3 {
            assert!(
                std::time::Instant::now() < deadline,
                "third request never sent"
            );
            assert!(child.try_wait().expect("wait").is_none(), "run ended early");
            std::thread::sleep(Duration::from_millis(10));
        }
        child.kill().expect("kill");
        let _ = child.wait();
    }
    assert_eq!(sources(&m), before, "interrupted run");
    code(&m.run(&full(&m, &fm), &[]), 0);
    assert_eq!(sources(&m), before, "real run");
}

#[test]
fn source_in_pernix_dir_refused() {
    let m = migrate_world("mig-pernix-dir");
    code(&m.run(&[s(&m.alpha), "--dry-run"], &[]), 0); // the data worktree exists
    let data = m.alpha.join(".pernix");
    assert!(data.is_dir());
    let before = data_tree(&m.alpha);
    let o = m.run(&[s(&m.alpha), "--foreman", s(&data)], &[]);
    code(&o, 2);
    assert!(errs(&o).contains(".pernix"), "{}", errs(&o));
    assert!(out(&o).is_empty());
    // A spec dir that resolves into `.pernix/` (symlink) is refused the same way.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&data, m.alpha.join("docs/specs/2026-03-01-link")).expect("ln");
        let o = m.run(&[s(&m.alpha)], &[]);
        code(&o, 2);
        assert!(errs(&o).contains(".pernix"), "{}", errs(&o));
    }
    assert!(board(&m).is_empty());
    assert_eq!(data_tree(&m.alpha), before);
}

#[test]
fn scratch_copies_only() {
    let m = migrate_world("mig-scratch");
    let root = m.d.scratch.root.clone();
    for p in [&m.alpha, &m.beta, &m.foreman] {
        assert_scratch(p, &root);
    }
    for (base, snap) in [m.alpha.join("docs"), m.beta.join("docs"), m.foreman.clone()]
        .iter()
        .zip(sources(&m))
    {
        assert!(!snap.is_empty());
        for (rel, _, _) in snap {
            assert_scratch(&base.join(rel), &root);
        }
    }
    let o = m.run(&["--json", s(&m.alpha), "--foreman", s(&m.foreman)], &[]);
    code(&o, 0);
    let canon = root.canonicalize().expect("canonical");
    for r in [&root, &canon] {
        assert!(!out(&o).contains(s(r)), "absolute path in report");
    }
}

#[test]
fn rerun_changes_nothing() {
    let m = migrate_world("mig-rerun");
    let fm = s(&m.foreman).to_owned();
    let first = m.run(&full(&m, &fm), &[]);
    code(&first, 0);
    let (tree, r, waiting) = (
        data_tree(&m.alpha),
        pernix_ref(&m, &m.alpha),
        system(&m)["sync"]["commitsWaiting"].clone(),
    );
    let o = m.run(&full(&m, &fm), &[]);
    code(&o, 0);
    let rows = items(&out(&o));
    assert_eq!(rows.len(), items(&out(&first)).len());
    assert!(rows.iter().all(|r| r[4] == "existing"), "{}", out(&o));
    assert!(counts(&out(&o)).starts_with(&format!("created 0 existing {} ", rows.len())));
    assert_eq!(data_tree(&m.alpha), tree, "file or history line written");
    assert_eq!(pernix_ref(&m, &m.alpha), r, "commit made");
    assert_eq!(
        system(&m)["sync"]["commitsWaiting"],
        waiting,
        "commit queued"
    );
}

#[test]
fn existing_never_modified() {
    let m = migrate_world("mig-existing");
    let o = m.run(&[s(&m.alpha)], &[]);
    code(&o, 0);
    let rows = items(&out(&o));
    let id = rows
        .iter()
        .find(|r| r[1] == "spec:2026-01-05-done-spec")
        .expect("done spec")[0]
        .clone();
    let held = item_files(&m.alpha, &id);
    let journal = m.alpha.join("docs/specs/2026-01-05-done-spec/journal.md");
    let mut j = std::fs::read(&journal).expect("journal");
    j.extend_from_slice(b"- 2026-01-07T00:00:00Z note \xE2\x80\x94 edited after migration\n");
    std::fs::write(&journal, j).expect("edit journal");
    let o = m.run(&[s(&m.alpha)], &[]);
    code(&o, 0);
    let rows = items(&out(&o));
    assert_eq!(result_of(&rows, "spec:2026-01-05-done-spec"), "changed");
    assert_eq!(result_of(&rows, "spec:2026-01-06-draft-only"), "existing");
    assert_eq!(item_files(&m.alpha, &id), held, "existing item modified");
}

/// Run-time fields: the test clock does not move between the two worlds, so the items compare
/// byte for byte once each world's own data is read.
#[test]
fn interrupted_run_completes() {
    let a = migrate_world("mig-interrupt-a");
    let fa = s(&a.foreman).to_owned();
    let o = a.run(&full(&a, &fa), &[("PERNIX_TEST_MIGRATE_FAIL_AT", "4")]);
    code(&o, 40);
    assert_eq!(items(&out(&o)).len(), 3);
    let o = a.run(&full(&a, &fa), &[]);
    code(&o, 0);
    let rows = items(&out(&o));
    assert!(rows[..3].iter().all(|r| r[4] == "existing"), "{}", out(&o));
    assert!(rows[3..].iter().all(|r| r[4] == "created"), "{}", out(&o));

    let b = migrate_world("mig-interrupt-b");
    let fb = s(&b.foreman).to_owned();
    let once = b.run(&full(&b, &fb), &[]);
    code(&once, 0);
    let ids: Vec<String> = items(&out(&once))
        .into_iter()
        .map(|r| r[0].clone())
        .collect();
    assert_eq!(
        ids,
        rows.iter().map(|r| r[0].clone()).collect::<Vec<_>>(),
        "same ids"
    );
    assert_eq!(board(&a).len(), ids.len(), "no duplicate");
    for id in &ids {
        assert_eq!(item_files(&a.alpha, id), item_files(&b.alpha, id), "{id}");
    }
}

#[test]
fn terminal_items_sealed_match() {
    let m = migrate_world("mig-sealed");
    let o = m.run(&full(&m, s(&m.foreman)), &[]);
    code(&o, 0);
    let terminal: Vec<Vec<String>> = items(&out(&o))
        .into_iter()
        .filter(|r| r[3] == "done" || r[3] == "abandoned")
        .collect();
    assert!(
        terminal.iter().any(|r| r[3] == "done") && terminal.iter().any(|r| r[3] == "abandoned")
    );
    for r in &terminal {
        let v: Value = serde_json::from_str(&expect(
            &m.d,
            &m.fakes,
            &[],
            &["--json", "item", "show", &r[0]],
            0,
        ))
        .expect("item json");
        assert_ne!(v["seal"], "mismatch", "{}", r[0]); // `item show` answers `unchecked`
        assert!(
            item_files(&m.alpha, &r[0])
                .iter()
                .any(|(p, _)| p.ends_with("seal")),
            "{} written without a seal",
            r[0]
        );
        // `GET /api/items/{id}/seal` answers `not-tampered` (409, exit 11) only when the seal
        // check is `match`; the seal file exists, so "never sealed" is ruled out above.
        let o = pernix(&m.d, &m.fakes, &["--json", "item", "seal", &r[0]], &[]);
        code(&o, 11);
        let v: Value = serde_json::from_str(&out(&o)).expect("seal json");
        assert_eq!(v["kind"], "store", "{}", out(&o));
        assert_eq!(v["detail"]["store"]["code"], "not-tampered", "{}", out(&o));
        assert_eq!(v["detail"]["store"]["item"], r[0].as_str(), "{}", out(&o));
    }
}

#[test]
fn two_repos_no_duplicates() {
    let m = migrate_world("mig-two-repos");
    let fm = s(&m.foreman).to_owned();
    let a = m.run(&full(&m, &fm), &[]);
    code(&a, 0);
    let b = m.run(&[s(&m.beta), "--foreman", &fm], &[]);
    code(&b, 0);
    let (ra, rb) = (items(&out(&a)), items(&out(&b)));
    assert!(
        rb.iter().any(|r| r[1] == "spec:2026-01-20-beta-spec"),
        "{}",
        out(&b)
    );
    assert!(
        ra.iter()
            .all(|x| rb.iter().all(|y| x[0] != y[0] && x[1] != y[1]))
    );
    assert!(out(&a).contains("other repo beta") && out(&b).contains("other repo alpha"));
    let entries = board(&m);
    assert_eq!(entries.len(), ra.len() + rb.len());
    for (rows, repo) in [(&ra, ALPHA), (&rb, BETA)] {
        for r in rows {
            let e = entries
                .iter()
                .find(|e| e["id"] == r[0].as_str())
                .expect("on board");
            assert_eq!(e["repo"], repo, "{}", r[1]);
        }
    }
}

#[test]
fn history_marks_migrated() {
    let m = migrate_world("mig-history");
    let o = m.run(&[s(&m.alpha)], &[]);
    code(&o, 0);
    let id = items(&out(&o))[0][0].clone();
    let history = |id: &str| -> Vec<String> {
        let t = expect(&m.d, &m.fakes, &[], &["item", "show", id], 0);
        t.split("\nHistory\n")
            .nth(1)
            .expect("history")
            .lines()
            .take_while(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let h = history(&id);
    assert!(h.len() > 3);
    assert!(h.iter().all(|l| l.ends_with("  migrated")), "{h:?}");
    let native = expect(
        &m.d,
        &m.fakes,
        &[],
        &[
            "item",
            "create",
            "--type",
            "task",
            "--title",
            "Native",
            "--project",
            "alpha",
            "--repo",
            ALPHA,
        ],
        0,
    );
    let nid = native.lines().next().expect("id").to_owned();
    let h = history(&nid);
    assert!(
        !h.is_empty() && h.iter().all(|l| !l.contains("migrated")),
        "{h:?}"
    );
}

#[test]
fn report_text() {
    let m = migrate_world("mig-report-text");
    let o = m.run(&full(&m, s(&m.foreman)), &[]);
    code(&o, 0);
    let text = out(&o);
    for l in text.lines() {
        let kind = l.split("  ").next().unwrap_or_default();
        match kind {
            k if k.starts_with("it_") => {
                let f: Vec<&str> = l.split("  ").collect();
                assert!(f.len() == 5 || (f.len() == 6 && f[5] == "active"), "{l}");
                assert!(f[0].len() == 13 && f[0][3..].bytes().all(|b| b.is_ascii_hexdigit()));
                assert!(["created", "existing", "changed"].contains(&f[4]), "{l}");
            }
            "skip" | "warn" => assert_eq!(l.split("  ").count(), 3, "{l}"),
            _ if l.starts_with("project ") => {
                assert_eq!(l, "project charter created (plan.md:7-10)");
            }
            _ => assert!(l.starts_with("created "), "{l}"),
        }
    }
    let rows = items(&text);
    let active = |src: &str| rows.iter().find(|r| r[1] == src).expect(src).len() == 6;
    assert!(active("spec:2026-01-21-live") && active("plan:P3") && !active("plan:P2"));
    assert!(
        text.contains("skip  plan.md:42  unknown state PAUSED"),
        "{text}"
    );
    assert!(
        text.contains("skip  registry.md:21  malformed row"),
        "{text}"
    );
    assert!(
        text.contains("skip  docs/specs/_templates  not a spec dir"),
        "{text}"
    );
    let n = |k: &str| text.lines().filter(|l| l.starts_with(k)).count();
    assert_eq!(
        counts(&text),
        format!(
            "created {} existing 0 changed 0 collisions 0 skipped {} warnings {} \
             charter created, rulings 0 created 0 existing",
            rows.len(),
            n("skip  "),
            n("warn  ")
        )
    );
}

#[test]
fn report_json() {
    let m = migrate_world("mig-report-json");
    let fm = s(&m.foreman).to_owned();
    let text = m.run(&[s(&m.alpha), "--foreman", &fm, "--dry-run"], &[]);
    let o = m.run(&["--json", s(&m.alpha), "--foreman", &fm, "--dry-run"], &[]);
    code(&o, 0);
    let body = out(&o);
    assert_eq!(body.lines().count(), 1, "one document");
    let v: Value = serde_json::from_str(&body).expect("json");
    let rows = items(&out(&text));
    let js = v["items"].as_array().expect("items");
    assert_eq!(js.len(), rows.len());
    for (j, r) in js.iter().zip(&rows) {
        assert_eq!(j["id"], r[0].as_str());
        assert_eq!(j["source"], r[1].as_str());
        assert_eq!(j["type"], r[2].as_str());
        assert_eq!(j["status"], r[3].as_str());
        assert_eq!(j["result"], r[4].as_str());
        assert_eq!(j["active"], r.len() == 6);
    }
    let c = &v["counts"];
    assert_eq!(c["created"], rows.len());
    assert_eq!(c["skipped"], v["skips"].as_array().expect("skips").len());
    assert_eq!(
        c["warnings"],
        v["warnings"].as_array().expect("warnings").len()
    );
    assert_eq!(v["collisions"], serde_json::json!([]));
}

#[test]
fn partial_failure_exit_40() {
    let m = migrate_world("mig-partial");
    let fm = s(&m.foreman).to_owned();
    let o = m.run(&full(&m, &fm), &[("PERNIX_TEST_MIGRATE_FAIL_AT", "3")]);
    code(&o, 40);
    let rows = items(&out(&o));
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r[4] == "created"));
    assert!(counts(&out(&o)).starts_with("created 2 "));
    let e = errs(&o);
    assert!(e.lines().any(|l| l.starts_with("store: ")), "{e}");
    assert_eq!(e.lines().last(), Some(RERUN), "{e}");
    assert_eq!(board(&m).len(), 2);
    // DD5: a failed first request wrote nothing and keeps its daemon code.
    let m2 = migrate_world("mig-partial-first");
    let fm2 = s(&m2.foreman).to_owned();
    let o = m2.run(&full(&m2, &fm2), &[("PERNIX_TEST_MIGRATE_FAIL_AT", "1")]);
    code(&o, 11);
    assert!(!errs(&o).contains(RERUN));
    assert!(board(&m2).is_empty());
}

#[cfg(unix)]
mod stub {
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    /// One HTTP message (head and `content-length` body) from `s`; `None` at EOF.
    fn message(s: &mut UnixStream) -> Option<Vec<u8>> {
        let mut buf = Vec::new();
        let mut b = [0u8; 4096];
        let end = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
            let n = s.read(&mut b).ok().filter(|n| *n > 0)?;
            buf.extend_from_slice(&b[..n]);
        };
        let head = String::from_utf8_lossy(&buf[..end]).to_ascii_lowercase();
        let len: usize = head
            .lines()
            .find_map(|l| l.strip_prefix("content-length:"))
            .map_or(0, |v| v.trim().parse().expect("length"));
        while buf.len() < end + len {
            let n = s.read(&mut b).ok().filter(|n| *n > 0)?;
            buf.extend_from_slice(&b[..n]);
        }
        Some(buf)
    }

    /// CLI listener under `data` answering `POST /api/repos/migrate` with `created` and a fresh
    /// id, and `POST /api/project/migrate` with `created`, writing nothing; every other request goes to the real daemon at `real`. With
    /// `hang_at` = n, migrate requests before n go to the real daemon and request n never gets
    /// an answer. Returns the count of migrate requests.
    pub fn start(data: &Path, real: PathBuf, hang_at: Option<usize>) -> Arc<Mutex<usize>> {
        let l = UnixListener::bind(data.join("run").join("pernixd.sock")).expect("bind stub");
        let n = Arc::new(Mutex::new(0usize));
        let seen = Arc::clone(&n);
        std::thread::spawn(move || {
            for c in l.incoming() {
                let Ok(mut c) = c else { return };
                let (real, seen) = (real.clone(), Arc::clone(&seen));
                std::thread::spawn(move || {
                    while let Some(req) = message(&mut c) {
                        let migrate = req.starts_with(b"POST /api/repos/migrate ");
                        let project = req.starts_with(b"POST /api/project/migrate?");
                        let k = if migrate {
                            let mut g = seen.lock().expect("lock");
                            *g += 1;
                            *g
                        } else {
                            0
                        };
                        if hang_at.is_some_and(|h| k >= h) {
                            loop {
                                std::thread::park();
                            }
                        }
                        let reply = if (migrate || project) && hang_at.is_none() {
                            let body = if project {
                                r#"{"id":null,"result":"created"}"#.to_owned()
                            } else {
                                format!(
                                    r#"{{"id":"it_{k:010x}","result":"created","warnings":[]}}"#
                                )
                            };
                            format!(
                                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                                body.len()
                            )
                            .into_bytes()
                        } else {
                            let mut up = UnixStream::connect(&real).expect("real daemon");
                            up.write_all(&req).expect("forward");
                            message(&mut up).expect("daemon reply")
                        };
                        if c.write_all(&reply).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        n
    }

    /// CLI listener under `data` that forwards to the real daemon at `real` but answers every
    /// `/api/project` route `404 not-found route`, as a pernixd older than the project store.
    /// Returns the count of forwarded `POST /api/repos/migrate` requests.
    pub fn older(data: &Path, real: PathBuf) -> Arc<Mutex<usize>> {
        let l = UnixListener::bind(data.join("run").join("pernixd.sock")).expect("bind stub");
        let n = Arc::new(Mutex::new(0usize));
        let seen = Arc::clone(&n);
        std::thread::spawn(move || {
            for c in l.incoming() {
                let Ok(mut c) = c else { return };
                let (real, seen) = (real.clone(), Arc::clone(&seen));
                std::thread::spawn(move || {
                    while let Some(req) = message(&mut c) {
                        let project = req.starts_with(b"GET /api/project")
                            || req.starts_with(b"POST /api/project");
                        if req.starts_with(b"POST /api/repos/migrate ") {
                            *seen.lock().expect("lock") += 1;
                        }
                        let reply = if project {
                            let body = r#"{"kind":"not-found","detail":{"not-found":{"id":"route"}},"message":"not found"}"#;
                            format!(
                                "HTTP/1.1 404 Not Found\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                                body.len()
                            )
                            .into_bytes()
                        } else {
                            let mut up = UnixStream::connect(&real).expect("real daemon");
                            up.write_all(&req).expect("forward");
                            message(&mut up).expect("daemon reply")
                        };
                        if c.write_all(&reply).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        n
    }
}

#[cfg(unix)]
#[test]
fn cli_never_writes_pernix_dir() {
    let m = migrate_world("mig-cli-writes");
    let fm = s(&m.foreman).to_owned();
    let data = m.d.scratch.root.join("stub-data");
    std::fs::create_dir_all(data.join("run")).expect("stub run dir");
    std::fs::copy(m.d.data.join("cli.token"), data.join("cli.token")).expect("token");
    let posts = stub::start(&data, m.d.data.join("run").join("pernixd.sock"), None);
    let before = data_tree(&m.alpha);
    let home = m.d.scratch.root.join("home");
    let o = run_pernix(
        &data,
        &home,
        &m.fakes,
        &["migrate", s(&m.alpha), "--foreman", &fm],
        &[],
        b"",
    );
    code(&o, 0);
    let rows = items(&out(&o));
    assert!(!rows.is_empty() && rows.iter().all(|r| r[4] == "created"));
    assert_eq!(*posts.lock().expect("lock"), rows.len());
    assert_eq!(data_tree(&m.alpha), before, ".pernix/ changed");
    assert!(staging_empty(&m.alpha));
    assert!(board(&m).is_empty());
}

#[test]
fn repo_not_open_refused() {
    let m = migrate_world_with("mig-not-open", |d| {
        // `gamma`: listed by Orca, no login bound (needs-login).
        let bare = d.scratch.bare("gamma.git");
        let dir = d.scratch.clone(&bare, "gamma");
        copy_tree(
            &migrate_fixtures().join("beta/docs"),
            &dir.join("docs"),
            &d.scratch.root,
        );
        let path = d.fixtures.join("repo.list.json");
        let mut rl: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let mut row = rl["repos"][1].clone();
        row["id"] = "rg".into();
        row["path"] = s(&dir).into();
        row["displayName"] = "gamma".into();
        row["gitRemoteIdentity"]["canonicalKey"] = "example.test/o/gamma".into();
        rl["repos"].as_array_mut().unwrap().push(row);
        std::fs::write(&path, rl.to_string()).unwrap();
    });
    // Not listed at all: 16.
    let other = m.d.scratch.root.join("other");
    copy_tree(
        &migrate_fixtures().join("beta/docs"),
        &other.join("docs"),
        &m.d.scratch.root,
    );
    let o = m.run(&[s(&other)], &[]);
    code(&o, 16);
    assert!(
        errs(&o).contains(&format!("repo {} is not open in pernixd", s(&other))),
        "{}",
        errs(&o)
    );
    assert!(out(&o).is_empty());
    // Listed without a login: 18.
    let gamma = m.d.scratch.root.join("gamma");
    let o = m.run(&[s(&gamma)], &[]);
    code(&o, 18);
    let why = format!(
        "repo {}: needs a login: run `pernix repo login rg --login <login>`",
        s(&gamma)
    );
    assert!(errs(&o).contains(&why), "{}", errs(&o));
    assert!(board(&m).is_empty());
}

#[test]
fn daemon_down_exit_3() {
    let s0 = common::support::Scratch::new("mig-down");
    let repo = s0.root.join("alpha");
    copy_tree(
        &migrate_fixtures().join("alpha/docs"),
        &repo.join("docs"),
        &s0.root,
    );
    let data = s0.root.join("data");
    std::fs::create_dir_all(&data).expect("data");
    let fakes = s0.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes");
    let o = run_pernix(
        &data,
        &s0.root.join("home"),
        &fakes,
        &["migrate", s(&repo)],
        &[],
        b"",
    );
    code(&o, 3);
    assert!(errs(&o).contains("pernixd not reachable"), "{}", errs(&o));
    assert!(out(&o).is_empty());
}

#[test]
fn board_shows_items_without_restart() {
    let m = migrate_world("mig-board");
    assert!(board(&m).is_empty());
    let o = m.run(&full(&m, s(&m.foreman)), &[]);
    code(&o, 0);
    let rows = items(&out(&o));
    let entries = board(&m);
    for r in &rows {
        let e = entries
            .iter()
            .find(|e| e["id"] == r[0].as_str())
            .unwrap_or_else(|| panic!("{} not on board", r[0]));
        assert_eq!(e["status"], r[3].as_str());
    }
    // Committed by the daemon's normal commit, not by migrate.
    assert!(system(&m)["sync"]["commitsWaiting"].as_u64() > Some(0));
}

/// Human ruling 2026-12-12 (R5.2): a HOLD entry lands as Draft without a human go, its start
/// condition kept, and the human approves it by moving it to Planned.
#[test]
fn hold_entry_waits_for_human_go() {
    let m = migrate_world("mig-hold");
    std::fs::write(
        m.foreman.join("plan.md"),
        "## Queue\n\n### P20 Held work — HOLD\n- vehicle: one-off, alpha\n- start: after P19 lands\n",
    )
    .expect("plan.md");
    let fm = s(&m.foreman).to_owned();
    let dry = m.run(&[s(&m.alpha), "--foreman", &fm, "--dry-run"], &[]);
    code(&dry, 0);
    assert!(board(&m).is_empty());
    let real = m.run(&full(&m, &fm), &[]);
    code(&real, 0);
    let row = |o: &Output| {
        items(&out(o))
            .into_iter()
            .find(|r| r[1] == "plan:P20")
            .expect("P20 line")
    };
    let held = row(&real);
    assert_eq!(held[3..], ["draft", "created"]);
    assert_eq!(row(&dry), held);

    let show = || -> Value {
        let o = expect(
            &m.d,
            &m.fakes,
            &[],
            &["--json", "item", "show", &held[0]],
            0,
        );
        serde_json::from_str(&o).expect("item json")
    };
    let v = show();
    assert_eq!(v["status"], "draft");
    assert_eq!(v["humanGo"], false);
    let text = v["description"].as_str().expect("description");
    assert!(text.contains("- start: after P19 lands"), "{text}");

    for args in [
        &[
            "item", "edit", &held[0], "--agent", "claude", "--model", "opus-5.5",
        ][..],
        &["item", "move", &held[0], "--to", "planned"],
    ] {
        expect(&m.d, &m.fakes, &[], args, 0);
    }
    let v = show();
    assert_eq!(v["status"], "planned");
    assert_eq!(v["humanGo"], true);
}

#[test]
fn dry_run_reports_existing_and_changed() {
    let m = migrate_world("mig-dry-existing");
    code(&m.run(&[s(&m.alpha)], &[]), 0);
    let tree = data_tree(&m.alpha);
    let design = m.alpha.join("docs/specs/2026-01-07-pending/design.md");
    let mut t = std::fs::read(&design).expect("design");
    t.extend_from_slice(b"\nOne more line.\n");
    std::fs::write(&design, t).expect("edit design");
    let o = m.run(&[s(&m.alpha), "--dry-run"], &[]);
    code(&o, 0);
    let rows = items(&out(&o));
    assert_eq!(result_of(&rows, "spec:2026-01-07-pending"), "changed");
    assert_eq!(result_of(&rows, "spec:2026-01-05-done-spec"), "existing");
    assert_eq!(data_tree(&m.alpha), tree);
}

#[test]
fn orca_on_path_never_run() {
    let m = migrate_world("mig-no-orca");
    fakes(&m.fakes, &["gh", "git", "open", "agy"]);
    // `orca`, `claude`, `opencode`: the fake logs any run, then exits 2 (unknown persona).
    for p in ["orca", "claude", "opencode"] {
        let x = std::env::consts::EXE_SUFFIX;
        let exe = m.fakes.join(format!("gh{x}"));
        std::fs::hard_link(&exe, m.fakes.join(format!("{p}{x}"))).expect("link persona");
    }
    let fm = s(&m.foreman).to_owned();
    code(
        &m.run(&[s(&m.alpha), "--foreman", &fm, "--dry-run"], &[]),
        0,
    );
    code(&m.run(&full(&m, &fm), &[]), 0);
    code(
        &m.run(&full(&m, &fm), &[("PERNIX_TEST_MIGRATE_FAIL_AT", "1")]),
        11,
    );
    assert_eq!(calls(&m.fakes), Vec::<Value>::new(), "a tool ran");
}

/// D2: every id equal (engine seam on this daemon's `Core`). Dry run: in-run collision (nothing
/// held); real run: against the held item. Exit 0, no item for b.
#[test]
fn id_collision_reported() {
    let m = migrate_world("mig-collision");
    let core = m.d.running.as_ref().expect("up").core().expect("core");
    core.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .seam_migrate_same_id();
    let a = "spec:2026-01-05-done-spec";
    for dry in [true, false] {
        let mut args = vec![s(&m.alpha)];
        if dry {
            args.push("--dry-run");
        }
        let o = m.run(&args, &[]);
        code(&o, 0);
        let text = out(&o);
        let rows = items(&text);
        assert_eq!(rows.len(), 1, "{text}");
        assert_eq!(rows[0][1], a);
        let lines: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("id collision: "))
            .collect();
        assert_eq!(lines.len(), 9, "{text}");
        assert!(
            lines.contains(&format!("id collision: {a} / spec:2026-01-06-draft-only").as_str())
        );
        assert!(counts(&text).contains(" collisions 9 "), "{text}");
    }
    let entries = board(&m);
    assert_eq!(entries.len(), 1, "no item for b");
}

/// NFR perf: 30 spec dirs and 150 registry rows, dry run; elapsed printed, not asserted.
#[test]
fn dry_run_30_specs_150_rows() {
    let m = migrate_world("mig-perf");
    let specs = m.beta.join("docs/specs");
    std::fs::remove_dir_all(&specs).expect("rm beta specs");
    let front = "---\nstatus: approved\ncreatedAt: 2026-03-01T00:00:00Z\nupdatedAt: 2026-03-01T01:00:00Z\napprovedAt: 2026-03-01T02:00:00Z\n---\n\n";
    for n in 0..30 {
        let dir = specs.join(format!("2026-03-{:02}-perf-{n}", n % 28 + 1));
        std::fs::create_dir_all(&dir).expect("spec dir");
        std::fs::write(
            dir.join("requirements.md"),
            format!("{front}# Requirements: Perf {n}\n\nBody.\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("design.md"),
            format!("{front}# Design: Perf {n}\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("tasks.md"),
            format!("{front}# Tasks\n\n- [ ] 1 Do it\n"),
        )
        .unwrap();
        std::fs::write(dir.join("journal.md"), "- 2026-03-01T00:00:00Z note — x\n").unwrap();
    }
    let fm = m.d.scratch.root.join("foreman-perf");
    std::fs::create_dir_all(&fm).expect("foreman dir");
    assert_scratch(&fm, &m.d.scratch.root);
    std::fs::write(fm.join("plan.md"), "# Plan\n\n## Queue\n").unwrap();
    let mut reg =
        String::from("| repo | worktree | task | plan | status |\n|---|---|---|---|---|\n");
    for n in 0..150 {
        let _ = writeln!(reg, "| beta | wt-{n} | task_{n:04} | — | done #{n} |");
    }
    std::fs::write(fm.join("registry.md"), reg).unwrap();
    let t0 = Instant::now();
    let o = m.run(&[s(&m.beta), "--foreman", s(&fm), "--dry-run"], &[]);
    let elapsed = t0.elapsed();
    eprintln!("dry_run_30_specs_150_rows: {} ms", elapsed.as_millis());
    code(&o, 0);
    let rows = items(&out(&o));
    assert_eq!(rows.len(), 180, "{}", out(&o));
    assert_eq!(
        rows.iter().filter(|r| r[1].starts_with("spec:")).count(),
        30
    );
    assert!(rows.iter().all(|r| r[4] == "created"));
    assert!(board(&m).is_empty());
}

/// Review r1 #2: a symlink in `docs/specs` or the foreman dir that resolves outside it is
/// skipped and reported, never read or attached.
#[cfg(unix)]
#[test]
fn symlink_outside_sources_skipped() {
    use std::os::unix::fs::symlink;
    let m = migrate_world("mig-symlink");
    let root = &m.d.scratch.root;
    let secret = root.join("outside-secret.md");
    std::fs::write(&secret, "OUTSIDE-SECRET\n").expect("secret");
    let outside_dir = root.join("outside-spec");
    std::fs::create_dir_all(&outside_dir).expect("outside dir");
    std::fs::write(outside_dir.join("requirements.md"), "# OUTSIDE-SECRET\n").expect("req");
    let specs = m.alpha.join("docs/specs");
    symlink(&secret, specs.join("2026-01-05-done-spec/leak.md")).expect("file link");
    symlink(&outside_dir, specs.join("2026-03-01-leak")).expect("dir link");
    let fm = root.join("fm-linked");
    copy_tree(&m.foreman, &fm, root);
    let plan = root.join("outside-plan.md");
    std::fs::rename(fm.join("plan.md"), &plan).expect("move plan");
    symlink(&plan, fm.join("plan.md")).expect("plan link");
    let o = m.run(&[s(&m.alpha), "--foreman", s(&fm)], &[]);
    code(&o, 0);
    let text = out(&o);
    for line in [
        "skip  docs/specs/2026-01-05-done-spec/leak.md  symlink outside docs/specs",
        "skip  docs/specs/2026-03-01-leak  symlink outside docs/specs",
        "skip  plan.md  symlink outside the foreman dir",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    assert!(
        !items(&text).iter().any(|r| r[1].starts_with("plan:")),
        "{text}"
    );
    assert!(
        !data_tree(&m.alpha)
            .iter()
            .any(|(_, b)| b.windows(14).any(|w| w == b"OUTSIDE-SECRET")),
        "outside bytes attached"
    );
}

/// Review r2 #4: a dangling symlink or unreadable entry in `docs/specs` or the foreman dir is
/// skipped as `unreadable`; the run goes on and exits 0.
#[cfg(unix)]
#[test]
fn unreadable_entries_skipped() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    let m = migrate_world("mig-unreadable");
    let root = &m.d.scratch.root;
    let specs = m.alpha.join("docs/specs");
    let gone = root.join("gone.md");
    symlink(&gone, specs.join("2026-03-02-dangling")).expect("dir link");
    symlink(&gone, specs.join("2026-01-05-done-spec/dangling.md")).expect("file link");
    let locked = specs.join("2026-01-05-done-spec/locked.md");
    std::fs::write(&locked, "locked\n").expect("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).expect("chmod");
    let fm = root.join("fm-dangling");
    copy_tree(&m.foreman, &fm, root);
    std::fs::remove_file(fm.join("plan.md")).expect("rm plan");
    symlink(&gone, fm.join("plan.md")).expect("plan link");
    let o = m.run(&[s(&m.alpha), "--foreman", s(&fm)], &[]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).expect("chmod");
    code(&o, 0);
    let text = out(&o);
    for line in [
        "skip  docs/specs/2026-03-02-dangling  unreadable",
        "skip  docs/specs/2026-01-05-done-spec/dangling.md  unreadable",
        "skip  docs/specs/2026-01-05-done-spec/locked.md  unreadable",
        "skip  plan.md  unreadable",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    assert!(
        items(&text)
            .iter()
            .any(|r| r[1] == "spec:2026-01-05-done-spec"),
        "{text}"
    );
}

/// Review r1 #4: a registry row with no task and no worktree keeps its item when a row is
/// inserted above it.
#[test]
fn keyless_registry_row_stable_on_insert() {
    let m = migrate_world("mig-keyless-row");
    let root = &m.d.scratch.root;
    let fm = root.join("fm-keyless");
    copy_tree(&m.foreman, &fm, root);
    let reg = fm.join("registry.md");
    let text = std::fs::read_to_string(&reg).expect("registry");
    let with_row = text.replace(
        "| alpha | fix-f |",
        "| alpha |  |  | — | done |\n| alpha | fix-f |",
    );
    std::fs::write(&reg, &with_row).expect("add row");
    let first = m.run(&[s(&m.alpha), "--foreman", s(&fm)], &[]);
    code(&first, 0);
    assert!(out(&first).contains("task:row-"), "{}", out(&first));
    let n = board(&m).len();
    let above = with_row.replace(
        "| alpha | spec-done-spec |",
        "| alpha | x | y |\n| alpha | spec-done-spec |",
    );
    std::fs::write(&reg, above).expect("insert above");
    let o = m.run(&[s(&m.alpha), "--foreman", s(&fm)], &[]);
    code(&o, 0);
    let rows = items(&out(&o));
    assert!(rows.iter().all(|r| r[4] == "existing"), "{}", out(&o));
    assert_eq!(board(&m).len(), n, "no new item");
}

/// `start_world` (foreman `00`, plain agent `01` back in worktree `wt-01`, repo `r1`) with the
/// alpha fixture docs in the repo.
fn guarded_world(tag: &str) -> (common::support::Daemon, PathBuf, PathBuf) {
    let (d, fakes, _orca, main) = start_world_with(tag, |d, main| {
        let path = d.fixtures.join("terminal.list.json");
        let mut t: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for row in t["terminals"].as_array_mut().unwrap() {
            if row["handle"] == common::support::world::handle(WORKER).as_str() {
                row["worktreeId"] = format!("wt-{WORKER}").into();
            }
        }
        std::fs::write(&path, t.to_string()).unwrap();
        copy_tree(
            &migrate_fixtures().join("alpha/docs"),
            &main.join("docs"),
            &d.scratch.root,
        );
    });
    (d, fakes, main)
}

/// Review r1 F1: the route is human only. A plain agent and the foreman get the `rule` 403
/// (`human-only`, action `create`); the claim-less human gets `created`. A status outside
/// Draft/Planned/Done/Abandoned is a 400 in dry and real runs.
#[tokio::test(flavor = "current_thread")]
async fn migrate_route_human_only() {
    use common::support::world::{REPO, agent, err, ok};
    use serde_json::json;
    let (mut d, _fakes, _main) = guarded_world("mig-human-only");
    let item = json!({
        "source": "cand:a", "also": [], "origin": "plan.md:1", "ty": "task",
        "createdStatus": "draft", "status": "draft", "humanGo": false, "assignee": "none",
        "title": "Candidate", "description": "d", "outcome": null, "created": null,
        "ended": null, "docs": [null, null, null], "files": [],
    });
    let body = |dry: bool, item: &Value| json!({"repo": REPO, "project": "alpha", "dryRun": dry, "item": item});
    for n in [WORKER, FM] {
        let r = agent(&d, n)
            .post_json("/api/repos/migrate", &body(false, &item))
            .await;
        let e = err(&r, 403);
        assert_eq!(e["kind"], "rule", "{n}");
        assert_eq!(e["detail"]["rule"]["human-only"]["action"], "create", "{n}");
    }
    let mut bad = item.clone();
    bad["status"] = "in-progress".into();
    for dry in [true, false] {
        let r = d
            .cli()
            .post_json("/api/repos/migrate", &body(dry, &bad))
            .await;
        let e = err(&r, 400);
        assert_eq!(e["kind"], "bad-request", "dry {dry}");
    }
    let r = ok(&d
        .cli()
        .post_json("/api/repos/migrate", &body(false, &item))
        .await);
    assert_eq!(r["result"], "created");
    d.stop();
}

/// Review r1 F1: from a claimed terminal `pernix migrate` exits with the rule code and the
/// daemon writes no item.
#[test]
fn claimed_terminal_refused() {
    let (d, fakes, main) = guarded_world("mig-claimed");
    let env = claim_env(WORKER);
    let o = pernix(&d, &fakes, &["migrate", s(&main)], &env_ref(&env));
    code(&o, 10);
    assert!(items(&out(&o)).is_empty(), "{}", out(&o));
    assert!(errs(&o).contains("only the human"), "{}", errs(&o));
    let list = expect(&d, &fakes, &[], &["--json", "item", "list"], 0);
    let v: Value = serde_json::from_str(&list).expect("board json");
    assert_eq!(v["entries"], serde_json::json!([]));
}

// ---- project-store task 7: plan.md charter and standing rulings (D10, R10) ----

/// The fixture plan.md with its rulings section named as the real plan.md names it.
fn human_rulings(m: &Mig) {
    let p = m.foreman.join("plan.md");
    let text = std::fs::read_to_string(&p).expect("plan.md");
    let text = text.replace(
        "## Standing rulings\n\n- Tests use scratch directories only.\n",
        "## Standing human rulings (2026-01-20)\n\n- Tests use scratch directories only.\n  \
         Continued.\n- Remote branches stay.\nNEXT: not a ruling\n",
    );
    std::fs::write(&p, text).expect("write plan.md");
}

/// `GET /api/project?project=alpha&retired=true` through the binary.
fn project_view(m: &Mig) -> Value {
    let o = expect(
        &m.d,
        &m.fakes,
        &[],
        &["--json", "project", "show", "--project", "alpha"],
        0,
    );
    let mut v: Value = serde_json::from_str(&o).expect("project json");
    let o = expect(
        &m.d,
        &m.fakes,
        &[],
        &[
            "--json",
            "project",
            "rulings",
            "--all",
            "--project",
            "alpha",
        ],
        0,
    );
    v["rulings"] = serde_json::from_str(&o).expect("rulings json");
    v
}

fn project_lines(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("project ")).collect()
}

/// R10.3: `--dry-run` reports the charter and rulings a real run writes, and writes nothing.
#[test]
fn project_dry_run_writes_nothing() {
    let m = migrate_world("mig-proj-dry");
    human_rulings(&m);
    let fm = s(&m.foreman).to_owned();
    let (before, r0) = (data_tree(&m.alpha), pernix_ref(&m, &m.alpha));
    let o = m.run(&[s(&m.alpha), "--foreman", &fm, "--dry-run"], &[]);
    code(&o, 0);
    let text = out(&o);
    assert_eq!(
        project_lines(&text),
        [
            "project charter created (plan.md:7-10)",
            "project ruling created (plan.md:14)",
            "project ruling created (plan.md:16)",
        ],
        "{text}"
    );
    assert!(
        counts(&text).ends_with(" charter created, rulings 2 created 0 existing"),
        "{text}"
    );
    assert_eq!(data_tree(&m.alpha), before, ".pernix/ changed");
    assert_eq!(pernix_ref(&m, &m.alpha), r0, "commit made");
    assert!(!m.alpha.join(".pernix/alice/project").exists());
    // No project data anywhere: the project is unknown to the daemon.
    let o2 = pernix(
        &m.d,
        &m.fakes,
        &["project", "show", "--project", "alpha"],
        &[],
    );
    code(&o2, 16);
    // The report a real run prints (R1.3).
    let real = m.run(&full(&m, &fm), &[]);
    code(&real, 0);
    assert_eq!(out(&real), text);
    assert_eq!(
        project_view(&m)["rulings"].as_array().map(Vec::len),
        Some(2)
    );
}

/// R10.5: the project migrate route is human only; agents and the foreman get the `rule` 403
/// and nothing is written.
#[tokio::test(flavor = "current_thread")]
async fn project_migrate_human_only() {
    use common::support::world::{REPO, agent, err, ok};
    use serde_json::json;
    let (mut d, _fakes, main) = guarded_world("mig-proj-human-only");
    let path = "/api/project/migrate?project=alpha";
    let body = json!({
        "repo": REPO, "dryRun": false,
        "part": {"ruling": {"quote": "Ship small", "given": null, "origin": "plan.md:3"}},
    });
    for n in [WORKER, FM] {
        let r = agent(&d, n).post_json(path, &body).await;
        let e = err(&r, 403);
        assert_eq!(e["kind"], "rule", "{n}");
        assert_eq!(e["detail"]["rule"]["human-only"]["action"], "create", "{n}");
    }
    let data = main.join(".pernix");
    assert!(
        snapshot(&data)
            .iter()
            .all(|(p, _, _)| !p.to_string_lossy().contains("project")),
        "project data written"
    );
    let r = ok(&d.cli().post_json(path, &body).await);
    assert_eq!(r["result"], "created");
    d.stop();
}

/// R10.7, R10.4: the charter and rulings land in the target repo's project; the header, NEXT
/// lines and Queue `ruling:` lines stay as today; a rerun reports every part `existing`.
#[test]
fn project_migrate_target_project_and_skips_kept() {
    let m = migrate_world("mig-proj-target");
    human_rulings(&m);
    let fm = s(&m.foreman).to_owned();
    let o = m.run(&full(&m, &fm), &[]);
    code(&o, 0);
    let text = out(&o);
    // No Orca project lists alpha: the project is the repo name, as for items (D3).
    assert!(
        text.contains("repo has no project; items use project alpha"),
        "{text}"
    );
    let v = project_view(&m);
    assert_eq!(v["project"], "alpha");
    assert_eq!(
        v["charter"]["text"],
        "\n- K1 one board item per planned item.\n- K8 done items are sealed."
    );
    assert_eq!(v["charter"]["by"], "human");
    let rulings = v["rulings"].as_array().expect("rulings");
    let mut quotes: Vec<&str> = rulings.iter().filter_map(|r| r["quote"].as_str()).collect();
    quotes.sort_unstable();
    assert_eq!(
        quotes,
        [
            "Remote branches stay.",
            "Tests use scratch directories only.\n  Continued."
        ]
    );
    for r in rulings {
        assert_eq!(r["source"], "migrated", "{r}");
        // 2026-01-20T00:00:00Z
        assert_eq!(r["given"], 1_768_867_200_000_i64, "{r}");
    }
    // Target repo only: beta holds no project data.
    assert!(m.alpha.join(".pernix/alice/project/events.jsonl").exists());
    assert!(!m.beta.join(".pernix/alice/project").exists());
    // Header, NEXT and Queue `ruling:` lines as today (NG10).
    assert!(
        text.contains(
            "skip  plan.md:1-5  section \"Foreman plan (synthetic fixture)\" not migrated"
        ),
        "{text}"
    );
    assert!(
        text.contains("skip  plan.md:17  line not migrated"),
        "{text}"
    );
    let p2 = board(&m)
        .into_iter()
        .find(|e| {
            e["title"]
                .as_str()
                .is_some_and(|t| t.starts_with("Needs go work"))
        })
        .expect("P2 item");
    let id = p2["id"].as_str().expect("id").to_owned();
    let shown = expect(&m.d, &m.fakes, &[], &["--json", "item", "show", &id], 0);
    assert!(shown.contains("- ruling: keep it small"), "{shown}");
    assert!(!quotes.iter().any(|q| q.contains("keep it small")));
    // R10.4: a rerun writes nothing and reports every part existing.
    let tree = data_tree(&m.alpha);
    let o = m.run(&full(&m, &fm), &[]);
    code(&o, 0);
    let text = out(&o);
    assert_eq!(
        project_lines(&text),
        [
            "project charter existing (plan.md:7-10)",
            "project ruling existing (plan.md:14)",
            "project ruling existing (plan.md:16)",
        ],
        "{text}"
    );
    assert!(
        counts(&text).ends_with(" charter existing, rulings 0 created 2 existing"),
        "{text}"
    );
    assert_eq!(data_tree(&m.alpha), tree, "rerun wrote");
}

/// F4, R12.2: with a charter or rulings to migrate, a pernixd without the project routes is
/// named before anything is written: the upgrade line, exit 16, no item created.
#[cfg(unix)]
#[test]
fn project_parts_against_older_daemon_write_nothing() {
    let m = migrate_world("mig-proj-old");
    human_rulings(&m);
    let fm = s(&m.foreman).to_owned();
    let data = m.d.scratch.root.join("stub-data");
    std::fs::create_dir_all(data.join("run")).expect("stub run dir");
    std::fs::copy(m.d.data.join("cli.token"), data.join("cli.token")).expect("token");
    let posts = stub::older(&data, m.d.data.join("run").join("pernixd.sock"));
    let before = data_tree(&m.alpha);
    let home = m.d.scratch.root.join("home");
    let o = run_pernix(
        &data,
        &home,
        &m.fakes,
        &["migrate", s(&m.alpha), "--foreman", &fm],
        &[],
        b"",
    );
    code(&o, 16);
    let e = errs(&o);
    assert!(
        e.ends_with("does not know pernix project; upgrade pernixd\n") && e.starts_with("pernixd "),
        "{e}"
    );
    assert_eq!(*posts.lock().expect("lock"), 0);
    assert_eq!(data_tree(&m.alpha), before, ".pernix/ changed");
    assert!(board(&m).is_empty());
}
