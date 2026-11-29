//! R10 fetch and merge, R11 push and policy, through `Repo` against local bare remotes.

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::{Item, ItemType, Millis, Status};
use pernix_store::{DefaultPolicy, GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts, StoreError};
use support::testutil::Scratch;

struct Policy(bool);
impl PushPolicy for Policy {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        self.0
    }
}

fn open_policy(s: &Scratch, main: &Path, policy: &dyn PushPolicy, now: i64) -> Repo {
    open_errs(s, main, policy, now).0
}

fn open_errs(
    s: &Scratch,
    main: &Path,
    policy: &dyn PushPolicy,
    now: i64,
) -> (Repo, Vec<StoreError>) {
    let (clear, set) = s.env();
    let o = RepoOpts {
        path: main,
        login: Some("alice"),
        own_logins: &[],
        policy,
        git: GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        },
        crash_at: None,
    };
    Repo::open(&o, Millis(now)).unwrap()
}

fn open(s: &Scratch, main: &Path, push: bool, now: i64) -> Repo {
    open_policy(s, main, &Policy(push), now)
}

fn item(n: u8) -> Item {
    let mut i = rules::fixture(ItemType::Spec, Status::Planned);
    i.id = rules::id(n);
    i
}

fn tip(s: &Scratch, dir: &Path, r: &str) -> Option<String> {
    let out = s.git(dir, &["rev-parse", "-q", "--verify", r]);
    out.status
        .success()
        .then(|| String::from_utf8(out.stdout).unwrap().trim().to_owned())
}

/// Repo `name` whose `origin` is `bare`, with `main` pushed.
fn with_origin(s: &Scratch, name: &str, bare: &Path) -> PathBuf {
    let main = s.repo(name);
    s.ok(&main, &["remote", "add", "origin", bare.to_str().unwrap()]);
    s.ok(&main, &["push", "-q", "origin", "main"]);
    main
}

/// Repo with a committed data branch and no `origin`, then `origin` set to `url`.
fn branch_then_origin(s: &Scratch, url: &str) -> PathBuf {
    let main = s.repo("r");
    let mut repo = open(s, &main, false, 0);
    repo.create(&item(1), Millis(1)).unwrap();
    repo.commit(Millis(1)).unwrap();
    drop(repo);
    s.ok(&main, &["remote", "add", "origin", url]);
    main
}

#[test]
fn fetch_due_five_minutes_after_each_run() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let main = with_origin(&s, "a", &bare);
    let mut repo = open(&s, &main, true, 7);
    assert_eq!(repo.due().fetch, Millis(7)); // at open: now
    repo.sync(Millis(1_000)).unwrap();
    assert_eq!(repo.due().fetch, Millis(301_000));
    let job = repo.fetch_job().unwrap();
    repo.merge_fetched(job.run(), Millis(2_000)).unwrap();
    assert_eq!(repo.due().fetch, Millis(302_000));
}

#[test]
fn no_remote_and_no_remote_branch_are_no_ops() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&s, &main, true, 0);
    repo.create(&item(1), Millis(1)).unwrap();
    let out = repo.sync(Millis(5)).unwrap();
    assert!(out.changed.is_empty() && out.reports.is_empty(), "{out:?}");
    assert!(repo.fetch_job().is_none());
    assert!(repo.push_job().is_none());
    assert_eq!(repo.due().push, None);
    let head = tip(&s, &main, "pernix");
    drop(repo);

    let bare = s.bare("remote.git");
    s.ok(&main, &["remote", "add", "origin", bare.to_str().unwrap()]);
    let mut repo = open(&s, &main, false, 0);
    let job = repo.fetch_job().unwrap();
    let out = repo.merge_fetched(job.run(), Millis(10)).unwrap();
    assert!(out.changed.is_empty() && out.reports.is_empty(), "{out:?}");
    assert_eq!(tip(&s, &main, "pernix"), head);
    assert!(repo.push_job().is_none()); // commit-only
    assert_eq!(repo.sync(Millis(20)).unwrap().changed, Vec::new());
    assert_eq!(tip(&s, &bare, "pernix"), None);
}

#[test]
fn unreachable_remote_is_network_and_keeps_local_data() {
    let s = Scratch::new();
    let main = branch_then_origin(&s, "https://127.0.0.1:1/x");
    let mut repo = open(&s, &main, true, 0);
    let mut it = repo.load(item(1).id).unwrap();
    it.title = "edited offline".into();
    repo.save(&it, Millis(100)).unwrap();
    let err = repo.sync(Millis(2_100)).unwrap_err();
    assert!(
        matches!(&err, StoreError::Network { remote, .. } if &**remote == "origin"),
        "{err:?}"
    );
    // The commit landed, nothing else moved; fetch and push stay callable on their due times.
    assert_eq!(repo.load(it.id).unwrap(), it);
    assert_eq!(s.ok(repo.data_dir(), &["status", "--porcelain"]), "");
    assert_eq!(tip(&s, &main, "refs/remotes/origin/pernix"), None);
    assert_eq!(repo.due().fetch, Millis(302_100));
    // Open saw commits ahead and set it to now 0 + 60 s; the commit keeps the earlier time.
    assert_eq!(repo.due().push, Some(Millis(60_000)));
    assert!(repo.fetch_job().is_some());
}

#[test]
fn reopen_schedules_push_for_commits_ahead() {
    let s = Scratch::new();
    let main = branch_then_origin(&s, "https://github.com/Alice/board.git");
    let mut repo = open_policy(&s, &main, &DefaultPolicy, 0);
    let mut it = repo.load(item(1).id).unwrap();
    it.title = "own".into();
    repo.save(&it, Millis(10)).unwrap();
    repo.commit(Millis(10)).unwrap();
    drop(repo);
    let repo = open_policy(&s, &main, &DefaultPolicy, 0);
    assert!(repo.ahead() > 0);
    assert!(repo.due().push.is_some(), "{:?}", repo.due());
}

#[test]
fn default_policy_decides_push() {
    let s = Scratch::new();
    let main = branch_then_origin(&s, "https://github.com/Alice/board.git");
    // Own GitHub remote: push due and a job, never run here (no network in tests).
    let mut repo = open_policy(&s, &main, &DefaultPolicy, 0);
    let mut it = repo.load(item(1).id).unwrap();
    it.title = "own".into();
    repo.save(&it, Millis(10)).unwrap();
    repo.commit(Millis(10)).unwrap();
    assert_eq!(repo.due().push, Some(Millis(60_000))); // set at open: commits ahead
    assert!(repo.push_job().is_some());
    drop(repo);

    // Someone else's remote: commit-only, no push job, no remote contact.
    s.ok(
        &main,
        &[
            "remote",
            "set-url",
            "origin",
            "git@github.com:pernix-labs/board.git",
        ],
    );
    let mut repo = open_policy(&s, &main, &DefaultPolicy, 0);
    it.title = "org".into();
    repo.save(&it, Millis(20)).unwrap();
    repo.commit(Millis(20)).unwrap();
    assert_eq!(repo.due().push, None);
    assert!(repo.push_job().is_none());

    // `pernix.push` toggles the org remote at once, no reopen; it persists across opens.
    repo.set_push(true).unwrap();
    assert_eq!(s.ok(&main, &["config", "--local", "pernix.push"]), "true\n");
    assert!(repo.push_job().is_some());
    it.title = "org opted in".into();
    repo.save(&it, Millis(30)).unwrap();
    repo.commit(Millis(30)).unwrap();
    assert_eq!(repo.due().push, Some(Millis(60_030)));
    repo.set_push(false).unwrap();
    assert!(repo.push_job().is_none());
    assert_eq!(repo.due().push, None);
    repo.set_push(true).unwrap();
    drop(repo);
    let repo = open_policy(&s, &main, &DefaultPolicy, 0);
    assert!(repo.push_job().is_some());
    drop(repo);

    // No `origin`: commit-only, fetch no-op.
    s.ok(&main, &["remote", "remove", "origin"]);
    let repo = open_policy(&s, &main, &DefaultPolicy, 0);
    assert!(repo.push_job().is_none() && repo.fetch_job().is_none());
}

#[test]
fn protected_branch_is_push_rejected_and_commits_kept() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let main = with_origin(&s, "a", &bare);
    let hook = bare.join("hooks").join("pre-receive");
    fs::write(
        &hook,
        "#!/bin/sh\necho 'error: protected branch update failed' >&2\nexit 1\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut repo = open(&s, &main, true, 0);
    repo.create(&item(1), Millis(1)).unwrap();
    let err = repo.sync(Millis(10)).unwrap_err();
    let StoreError::PushRejected { remote, reason } = &err else {
        panic!("{err:?}");
    };
    assert_eq!(&**remote, "origin");
    assert!(reason.contains("protected branch"), "{reason}");
    assert_eq!(tip(&s, &bare, "pernix"), None);
    assert!(tip(&s, &main, "pernix").is_some());
    assert_eq!(repo.due().push, Some(Millis(60_010))); // no retry before the next due time
    assert_eq!(repo.load(item(1).id).unwrap(), item(1));
}

#[test]
fn injected_race_converges_with_fast_forwards_only() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    s.ok(&bare, &["config", "core.logAllRefUpdates", "always"]);
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open(&s, &a_main, true, 0);
    a.create(&item(1), Millis(1)).unwrap();
    a.sync(Millis(10)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open(&s, &b_main, true, 20);
    assert!(b.item_dir(item(1).id).is_some()); // adopted from the remote

    b.create(&item(2), Millis(30)).unwrap();
    a.create(&item(3), Millis(30)).unwrap();
    a.commit(Millis(40)).unwrap();
    let job = a.fetch_job().unwrap();
    a.merge_fetched(job.run(), Millis(40)).unwrap();
    // The race: B pushes between A's fetch and A's push.
    b.sync(Millis(50)).unwrap();
    let push = a.push_job().unwrap();
    assert_eq!(
        a.record_push(push.run(), Millis(60)),
        Err(StoreError::PushRaced { tries: 1 })
    );
    assert_eq!(a.due().fetch, Millis(60));

    let out = a.sync(Millis(70)).unwrap();
    assert_eq!(out.changed, vec![item(2).id]);
    b.sync(Millis(80)).unwrap();
    let remote = tip(&s, &bare, "pernix").unwrap();
    assert_eq!(tip(&s, &a_main, "pernix").as_ref(), Some(&remote));
    assert_eq!(tip(&s, &b_main, "pernix").as_ref(), Some(&remote));
    for repo in [&a, &b] {
        for n in 1..=3 {
            assert!(repo.item_dir(item(n).id).is_some(), "item {n}");
        }
        assert!(repo.push_job().is_none());
    }

    let log = s.ok(
        &bare,
        &["reflog", "show", "--format=%H", "refs/heads/pernix"],
    );
    let shas: Vec<&str> = log.lines().collect();
    assert!(shas.len() >= 3, "{log}");
    for pair in shas.windows(2) {
        let ff = s.git(&bare, &["merge-base", "--is-ancestor", pair[1], pair[0]]);
        assert!(
            ff.status.success(),
            "{} -> {} is not a fast-forward",
            pair[1],
            pair[0]
        );
    }
}

/// F1: a worktree update failing after the ref moved must not strand the in-memory head.
#[test]
fn merge_failing_after_ref_move_keeps_commits_working() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open(&s, &a_main, true, 0);
    a.create(&item(1), Millis(1)).unwrap();
    a.sync(Millis(10)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open(&s, &b_main, true, 20);
    let mut it = b.load(item(1).id).unwrap();
    it.title = "from b".into();
    b.save(&it, Millis(30)).unwrap();
    b.sync(Millis(40)).unwrap();

    let data = a.data_dir().to_path_buf();
    let lock = data.join(
        s.ok(&data, &["rev-parse", "--git-path", "index.lock"])
            .trim(),
    );
    fs::write(&lock, "").unwrap();
    let job = a.fetch_job().unwrap();
    assert!(a.merge_fetched(job.run(), Millis(50)).is_err());
    fs::remove_file(&lock).unwrap();

    a.create(&item(2), Millis(60)).unwrap();
    a.commit(Millis(70)).unwrap();
    a.sync(Millis(80)).unwrap();
    assert_eq!(a.load(item(1).id).unwrap().title, it.title);
    drop(a);
    let mut a = open(&s, &a_main, true, 90);
    assert_eq!(a.load(item(1).id).unwrap().title, it.title);
    assert!(a.load(item(2).id).is_ok());
}

/// F5: a merge that brings a newer schema marker stops writes (R1.6).
#[test]
fn merge_bringing_newer_schema_stops_writes() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open(&s, &a_main, true, 0);
    a.create(&item(1), Millis(1)).unwrap();
    a.sync(Millis(10)).unwrap();
    let c = s.clone(&bare, "c");
    s.ok(&c, &["checkout", "-q", "pernix"]);
    fs::write(c.join("pernix.toml"), "schema = 2\n").unwrap();
    s.ok(&c, &["commit", "-q", "-am", "up", "-m", "Pernix-Store: 1"]);
    s.ok(&c, &["push", "-q", "origin", "pernix"]);
    a.sync(Millis(20)).unwrap();
    assert!(
        matches!(
            a.create(&item(2), Millis(30)),
            Err(StoreError::SchemaTooNew { found: 2, .. })
        ),
        "writes must stop after the merge"
    );
}

#[test]
fn ahead_counts_unpushed_commits_also_when_push_is_forbidden() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let main = with_origin(&s, "a", &bare);
    let mut repo = open(&s, &main, true, 0);
    repo.sync(Millis(1)).unwrap();
    assert_eq!(repo.ahead(), 0);
    repo.create(&item(1), Millis(2)).unwrap();
    repo.commit(Millis(2)).unwrap();
    assert_eq!(repo.ahead(), 1);
    let mut i = item(1);
    i.title = "renamed".into();
    repo.save(&i, Millis(3)).unwrap();
    repo.commit(Millis(3)).unwrap();
    assert_eq!(repo.ahead(), 2);
    repo.sync(Millis(4)).unwrap();
    assert_eq!(repo.ahead(), 0);
    drop(repo);

    let mut repo = open(&s, &main, false, 5);
    repo.create(&item(2), Millis(6)).unwrap();
    repo.commit(Millis(6)).unwrap();
    assert!(repo.push_job().is_none());
    assert_eq!(repo.ahead(), 1);
    drop(repo);
    assert_eq!(open(&s, &main, false, 7).ahead(), 1, "recounted at open");
}

/// R5.2: two clones resolving the same LWW pair write byte-identical `lww` lines naming the
/// differing fields and both machines (DS12).
#[test]
fn two_clones_resolve_same_pair_to_identical_lww_lines() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let side = s.bare("side.git");
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open(&s, &a_main, true, 0);
    let id = item(1).id;
    a.create(&item(1), Millis(1)).unwrap();
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open(&s, &b_main, true, 3);
    let machine = |m| pernix_model::text::parse_machine_name(m).unwrap();
    a.set_machine(&machine("linux-09bc")).unwrap();
    b.set_machine(&machine("mac-7f3a")).unwrap();

    let mut ia = a.load(id).unwrap();
    ia.title = "title from a".into();
    a.save(&ia, Millis(100)).unwrap();
    let mut ib = b.load(id).unwrap();
    ib.skips = ib.skips.with(pernix_model::Stage::Qa);
    b.save(&ib, Millis(200)).unwrap(); // later `wrote`: B's unit wins
    a.commit(Millis(210)).unwrap();
    b.commit(Millis(210)).unwrap();
    // B's commit reaches A through a side remote; A's commit reaches B through origin.
    s.ok(
        b.data_dir(),
        &["push", "-q", side.to_str().unwrap(), "pernix:pernix"],
    );
    let push = a.push_job().unwrap();
    a.record_push(push.run(), Millis(220)).unwrap();
    s.ok(
        &a_main,
        &["remote", "set-url", "origin", side.to_str().unwrap()],
    );
    let job = a.fetch_job().unwrap();
    let ra = a.merge_fetched(job.run(), Millis(230)).unwrap().reports;
    let job = b.fetch_job().unwrap();
    let rb = b.merge_fetched(job.run(), Millis(240)).unwrap().reports;
    for r in [&ra, &rb] {
        assert!(
            matches!(&r[..], [StoreError::Lww { item, .. }] if *item == id),
            "{r:?}"
        );
    }

    let lww_line = |r: &Repo| {
        let h = fs::read_to_string(r.item_dir(id).unwrap().join("history.jsonl")).unwrap();
        let lines: Vec<String> = h
            .lines()
            .filter(|l| l.contains(r#""op":"lww""#))
            .map(str::to_owned)
            .collect();
        assert_eq!(lines.len(), 1, "{h}");
        lines[0].clone()
    };
    let (la, lb) = (lww_line(&a), lww_line(&b));
    assert_eq!(la, lb);
    assert!(
        la.ends_with(r#","fields":["title","skip-qa"],"wonOn":"mac-7f3a","lostOn":"linux-09bc"}"#),
        "{la}"
    );
    let loss = a
        .load(id)
        .unwrap()
        .history
        .as_slice()
        .iter()
        .find_map(|e| match &e.op {
            pernix_model::Op::Lww(x) => Some(x.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        loss.fields.as_deref(),
        Some(
            &[
                pernix_model::Field::Title,
                pernix_model::Field::Skip(pernix_model::Stage::Qa)
            ][..]
        )
    );
    assert_eq!(loss.won_on, Some(machine("mac-7f3a")));
    assert_eq!(loss.lost_on, Some(machine("linux-09bc")));
}

/// `item(1)` whose history also holds a `DocApproved` line.
fn approved_item() -> Item {
    use pernix_model::{ActorRef, Channel, DocKind, Op};
    let mut i = item(1);
    let approval = Box::new(i.docs.as_ref().unwrap()[0].approval.clone().unwrap());
    i.history.append(
        Millis(6),
        ActorRef::Human,
        Channel::Ui,
        pernix_model::text::parse_idem_key("approve-1").unwrap(),
        0,
        Op::DocApproved {
            doc: DocKind::Requirements,
            approval,
        },
    );
    i
}

/// Plain clone `name` of `bare` rewrites every approval `by`/`via` of item 1 in `state.json` and
/// `history.jsonl` to a name this build cannot parse, commits as a store commit and pushes.
/// Returns the item dir relative to the data root and the pushed commit.
fn push_unknown_approval(s: &Scratch, bare: &Path, name: &str) -> (String, String) {
    let c = s.clone(bare, name);
    s.ok(&c, &["checkout", "-q", "pernix"]);
    let ls = s.ok(&c, &["ls-files", "*/state.json"]);
    let state = ls.lines().next().expect("one item").to_owned();
    let rel = state.strip_suffix("/state.json").unwrap().to_owned();
    let mut n = 0;
    for f in ["state.json", "history.jsonl"] {
        let p = c.join(&rel).join(f);
        let Ok(text) = fs::read_to_string(&p) else {
            continue;
        };
        let mut out = text.clone();
        for v in [
            "human",
            "foreman",
            "system",
            "ui",
            "cli",
            "verbal",
            "auto-approve",
            "migrated",
        ] {
            for (k, sep) in [("by", ":"), ("via", ":"), ("by", ": "), ("via", ": ")] {
                out = out.replace(
                    &format!(r#""{k}"{sep}"{v}""#),
                    &format!(r#""{k}"{sep}"zz-future""#),
                );
            }
        }
        n += usize::from(out != text);
        fs::write(&p, out).unwrap();
    }
    assert_eq!(n, 2, "state.json and history.jsonl rewritten");
    s.ok(
        &c,
        &["commit", "-q", "-am", "future", "-m", "Pernix-Store: 1"],
    );
    s.ok(&c, &["push", "-q", "origin", "pernix"]);
    let sha = s.ok(&c, &["rev-parse", "HEAD"]).trim().to_owned();
    (rel, sha)
}

/// Tree id of `rel` at `rev` in `dir`.
fn tree_of(s: &Scratch, dir: &Path, rev: &str, rel: &str) -> String {
    s.ok(dir, &["rev-parse", &format!("{rev}:{rel}")])
        .trim()
        .to_owned()
}

/// `b` after the sync that brought the unknown approval: `load` fails as `Corrupt` at
/// `state.json`, and the item is read-side only (`unchanged_by_sync`).
fn read_only(s: &Scratch, bare: &Path, b: &mut Repo, out: &pernix_store::Outcome, rel: &str) {
    match b.load(item(1).id) {
        Err(StoreError::Corrupt { path, .. }) => assert!(path.ends_with("state.json"), "{path:?}"),
        other => panic!("{other:?}"),
    }
    unchanged_by_sync(s, bare, b, out, rel);
}

/// `b` after a sync that brought item 1 from another clone: nothing reported, written,
/// quarantined, pushed or committed because of it; the index lists the item without an error.
fn unchanged_by_sync(
    s: &Scratch,
    bare: &Path,
    b: &mut Repo,
    out: &pernix_store::Outcome,
    rel: &str,
) {
    let id = item(1).id;
    assert!(out.reports.is_empty(), "{out:?}");
    let (ix, errs) = pernix_store::Index::scan(&[&*b]);
    assert!(errs.is_empty(), "{errs:?}");
    let e = ix.get(ix.index(id).expect("indexed"));
    assert!(e.error.is_none(), "{:?}", e.error);
    let data = b.data_dir().to_path_buf();
    assert_eq!(
        tree_of(s, &data, "HEAD", rel),
        tree_of(s, bare, "pernix", rel)
    );
    assert_eq!(s.ok(&data, &["status", "--porcelain"]), "");
    assert!(
        !s.ok(&data, &["ls-files"]).contains("quarantine.jsonl"),
        "quarantined"
    );
    let head = tip(s, &data, "HEAD");
    b.commit(Millis(10_000)).unwrap();
    assert_eq!(tip(s, &data, "HEAD"), head, "new commit");
    assert!(b.push_job().is_none());
}

/// Review r1 F5: a daemon that cannot parse an approval's `by`/`via` (a newer build's name, as
/// an older build sees `system`/`migrated`) treats the item read-side only, whether the item is
/// new to it or already synced, and a diverged merge keeps the remote's item dir byte for byte.
#[test]
fn unknown_approval_from_remote_is_read_only() {
    // Item new on B.
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let a_main = with_origin(&s, "a", &bare);
    let b_main = s.clone(&bare, "b");
    let mut b = open(&s, &b_main, true, 0);
    b.sync(Millis(1)).unwrap();
    let mut a = open(&s, &a_main, true, 0);
    a.create(&approved_item(), Millis(2)).unwrap();
    a.sync(Millis(3)).unwrap();
    let (rel, _) = push_unknown_approval(&s, &bare, "c");
    let out = b.sync(Millis(400_000)).unwrap();
    read_only(&s, &bare, &mut b, &out, &rel);

    // Item already synced to B before the edit.
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open(&s, &a_main, true, 0);
    a.create(&approved_item(), Millis(1)).unwrap();
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open(&s, &b_main, true, 3);
    b.sync(Millis(4)).unwrap();
    assert!(b.load(item(1).id).is_ok());
    let (rel, _) = push_unknown_approval(&s, &bare, "c");
    let out = b.sync(Millis(400_000)).unwrap();
    read_only(&s, &bare, &mut b, &out, &rel);

    // B diverged: its own commit, then the merge keeps the remote's item dir.
    let mut i2 = item(2);
    i2.title = "b only".into();
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open(&s, &a_main, true, 0);
    a.create(&approved_item(), Millis(1)).unwrap();
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open(&s, &b_main, true, 3);
    b.sync(Millis(4)).unwrap();
    b.create(&i2, Millis(5)).unwrap();
    b.commit(Millis(5)).unwrap();
    let (rel, theirs) = push_unknown_approval(&s, &bare, "c");
    let out = b.sync(Millis(400_000)).unwrap();
    assert!(out.reports.is_empty(), "{out:?}");
    let data = b.data_dir().to_path_buf();
    let parents = s.ok(&data, &["rev-list", "--parents", "-n1", "HEAD"]);
    assert_eq!(
        parents.split_whitespace().count(),
        3,
        "merge commit: {parents}"
    );
    assert_eq!(
        tree_of(&s, &data, "HEAD", &rel),
        tree_of(&s, &data, &theirs, &rel)
    );
    assert_eq!(s.ok(&data, &["status", "--porcelain"]), "");
    assert!(!s.ok(&data, &["ls-files"]).contains("quarantine.jsonl"));
    assert!(b.load(i2.id).is_ok());
}

/// `item(1)` whose history also holds an `AutoMerge` line.
fn auto_merge_item() -> Item {
    use pernix_model::{ActorRef, Channel, Op};
    let mut i = item(1);
    i.auto_merge = Some(true);
    i.history.append(
        Millis(6),
        ActorRef::Human,
        Channel::Ui,
        pernix_model::text::parse_idem_key("auto-merge-1").unwrap(),
        0,
        Op::AutoMerge {
            from: Some(false),
            to: Some(true),
        },
    );
    i
}

/// Plain clone `name` of `bare` writes what a newer build writes for item 1 (`unset`: `item.md`
/// without its `autoMerge:` line; else the `auto-merge` history line with `"from":null`),
/// commits as a store commit and pushes. Returns the item dir relative to the data root and the
/// pushed commit.
fn push_newer_auto_merge(s: &Scratch, bare: &Path, name: &str, unset: bool) -> (String, String) {
    let c = s.clone(bare, name);
    s.ok(&c, &["checkout", "-q", "pernix"]);
    let ls = s.ok(&c, &["ls-files", "*/item.md"]);
    let md = ls.lines().next().expect("one item").to_owned();
    let rel = md.strip_suffix("/item.md").unwrap().to_owned();
    let (f, edit): (&str, fn(&str) -> String) = if unset {
        ("item.md", |t| {
            t.lines()
                .filter(|l| !l.starts_with("autoMerge:"))
                .flat_map(|l| [l, "\n"])
                .collect()
        })
    } else {
        // Only `auto-merge` lines carry a boolean `from`.
        ("history.jsonl", |t| {
            t.replace(r#""from":false"#, r#""from":null"#)
        })
    };
    let p = c.join(&rel).join(f);
    let text = fs::read_to_string(&p).unwrap();
    let out = edit(&text);
    assert_ne!(out, text, "{f} rewritten");
    fs::write(&p, out).unwrap();
    s.ok(
        &c,
        &["commit", "-q", "-am", "newer", "-m", "Pernix-Store: 1"],
    );
    s.ok(&c, &["push", "-q", "origin", "pernix"]);
    let sha = s.ok(&c, &["rev-parse", "HEAD"]).trim().to_owned();
    (rel, sha)
}

/// R9.1 after D13a (the task 1 probe, flipped): an item from another clone with unset Auto Merge
/// (no `autoMerge:` key) or a tri-state `auto-merge` history line loads, whether the item is new
/// to B or already synced, writes nothing, and a diverged merge keeps the remote's item dir.
#[test]
fn tri_state_from_remote_loads() {
    for unset in [true, false] {
        // Item new on B.
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let a_main = with_origin(&s, "a", &bare);
        let b_main = s.clone(&bare, "b");
        let mut b = open(&s, &b_main, true, 0);
        b.sync(Millis(1)).unwrap();
        let mut a = open(&s, &a_main, true, 0);
        a.create(&auto_merge_item(), Millis(2)).unwrap();
        a.sync(Millis(3)).unwrap();
        let (rel, _) = push_newer_auto_merge(&s, &bare, "c", unset);
        let out = b.sync(Millis(400_000)).unwrap();
        loads_tri_state(&mut b, unset);
        unchanged_by_sync(&s, &bare, &mut b, &out, &rel);

        // Item already synced to B before the edit.
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let a_main = with_origin(&s, "a", &bare);
        let mut a = open(&s, &a_main, true, 0);
        a.create(&auto_merge_item(), Millis(1)).unwrap();
        a.sync(Millis(2)).unwrap();
        let b_main = s.clone(&bare, "b");
        let mut b = open(&s, &b_main, true, 3);
        b.sync(Millis(4)).unwrap();
        assert!(b.load(item(1).id).is_ok());
        let (rel, _) = push_newer_auto_merge(&s, &bare, "c", unset);
        let out = b.sync(Millis(400_000)).unwrap();
        loads_tri_state(&mut b, unset);
        unchanged_by_sync(&s, &bare, &mut b, &out, &rel);

        // B diverged: its own commit, then the merge keeps the remote's item dir.
        let mut i2 = item(2);
        i2.title = "b only".into();
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let a_main = with_origin(&s, "a", &bare);
        let mut a = open(&s, &a_main, true, 0);
        a.create(&auto_merge_item(), Millis(1)).unwrap();
        a.sync(Millis(2)).unwrap();
        let b_main = s.clone(&bare, "b");
        let mut b = open(&s, &b_main, true, 3);
        b.sync(Millis(4)).unwrap();
        b.create(&i2, Millis(5)).unwrap();
        b.commit(Millis(5)).unwrap();
        let (rel, theirs) = push_newer_auto_merge(&s, &bare, "c", unset);
        let out = b.sync(Millis(400_000)).unwrap();
        assert!(out.reports.is_empty(), "{out:?}");
        let data = b.data_dir().to_path_buf();
        let parents = s.ok(&data, &["rev-list", "--parents", "-n1", "HEAD"]);
        assert_eq!(
            parents.split_whitespace().count(),
            3,
            "merge commit: {parents}"
        );
        assert_eq!(
            tree_of(&s, &data, "HEAD", &rel),
            tree_of(&s, &data, &theirs, &rel)
        );
        assert_eq!(s.ok(&data, &["status", "--porcelain"]), "");
        assert!(!s.ok(&data, &["ls-files"]).contains("quarantine.jsonl"));
        assert!(b.load(i2.id).is_ok());
        loads_tri_state(&mut b, unset);
    }
}

/// Item 1 as `push_newer_auto_merge` left it: unset, or On with a `from: null` history line.
fn loads_tri_state(b: &mut Repo, unset: bool) {
    use pernix_model::Op;
    let i = b.load(item(1).id).expect("loads");
    let last = i.history.as_slice().iter().rev().find_map(|e| match e.op {
        Op::AutoMerge { from, to } => Some((from, to)),
        _ => None,
    });
    if unset {
        assert_eq!(i.auto_merge, None);
        assert_eq!(last, Some((Some(false), Some(true))));
    } else {
        assert_eq!(i.auto_merge, Some(true));
        assert_eq!(last, Some((None, Some(true))));
    }
}

/// Spec items set Off by the rules: by `SetAutoMerge` (item 1) and by create with `autoMerge:
/// false` (item 2). Both carry an `auto-merge` event (D4).
fn explicit_off_items() -> [Item; 2] {
    use pernix_model::CommandKind;
    let mut set = item(1);
    let b = rules::VecBoard::of(&[&set]);
    let kind = CommandKind::SetAutoMerge { on: Some(false) };
    pernix_rules::apply(
        &mut set,
        rules::cmd("off", kind),
        &rules::H,
        &rules::ctx(&b),
    )
    .unwrap();
    let mut c = rules::create_args(ItemType::Spec, Status::Planned);
    c.auto_merge = Some(false);
    let b = rules::VecBoard::default();
    let mut created =
        pernix_rules::create(c, rules::key("c2"), &rules::H, &rules::ctx(&b)).unwrap();
    created.id = rules::id(2);
    [set, created]
}

fn assert_off(repo: &mut Repo, ids: &[pernix_model::ItemId], at: &str) {
    for id in ids {
        assert_eq!(repo.load(*id).unwrap().auto_merge, Some(false), "{at} {id}");
    }
}

/// R1.3, R8.1 (ruling point 1): an explicit Off never loads as unset: after save/load, on clone
/// B after A -> remote -> B, and back on A after B edits the title and syncs.
#[test]
fn explicit_off_never_loads_unset() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open(&s, &a_main, true, 0);
    let items = explicit_off_items();
    let ids: Vec<_> = items.iter().map(|i| i.id).collect();
    for i in &items {
        assert_eq!(i.auto_merge, Some(false));
        a.create(i, Millis(1)).unwrap();
    }
    assert_off(&mut a, &ids, "A save/load");
    a.sync(Millis(2)).unwrap();

    let b_main = s.clone(&bare, "b");
    let mut b = open(&s, &b_main, true, 3);
    b.sync(Millis(4)).unwrap();
    assert_off(&mut b, &ids, "B after sync");
    for id in &ids {
        let mut i = b.load(*id).unwrap();
        i.title = "Edited on B".into();
        b.save(&i, Millis(5)).unwrap();
    }
    b.sync(Millis(400_000)).unwrap();

    a.sync(Millis(800_000)).unwrap();
    for id in &ids {
        assert_eq!(&*a.load(*id).unwrap().title, "Edited on B");
    }
    assert_off(&mut a, &ids, "A after B's edit");
}

/// D2 project events, one line per op, a 64 KiB charter line included.
const PROJECT_EVENTS: &str = include_str!("fixtures/project/events.jsonl");
const PROJECT_REL: &str = "alice/project";

/// Clone `c` (a checkout of `pernix`) commits `text` as `alice/project/events.jsonl` with git
/// plumbing as a store commit and pushes. Returns the pushed commit.
fn push_project(s: &Scratch, c: &Path, text: &str) -> String {
    let rel = format!("{PROJECT_REL}/events.jsonl");
    let p = c.join(&rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, text).unwrap();
    let blob = s.ok(c, &["hash-object", "-w", &rel]);
    let info = format!("100644,{},{rel}", blob.trim());
    s.ok(c, &["update-index", "--add", "--cacheinfo", &info]);
    let tree = s.ok(c, &["write-tree"]);
    let commit = s.ok(
        c,
        &[
            "commit-tree",
            tree.trim(),
            "-p",
            "HEAD",
            "-m",
            "project",
            "-m",
            "Pernix-Store: 1",
        ],
    );
    let commit = commit.trim().to_owned();
    s.ok(c, &["update-ref", "refs/heads/pernix", &commit]);
    s.ok(c, &["push", "-q", "origin", "pernix"]);
    commit
}

/// A, B and plain clone `c` of one remote; A pushed item 1 and B synced it.
fn project_clones(s: &Scratch) -> (PathBuf, PathBuf, PathBuf, Repo) {
    let bare = s.bare("remote.git");
    let a_main = with_origin(s, "a", &bare);
    let mut a = open(s, &a_main, true, 0);
    a.create(&item(1), Millis(1)).unwrap();
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open(s, &b_main, true, 3);
    b.sync(Millis(4)).unwrap();
    assert!(b.load(item(1).id).is_ok());
    let c = s.clone(&bare, "c");
    s.ok(&c, &["checkout", "-q", "pernix"]);
    (bare, b_main, c, b)
}

/// R6.1 (D14): a store on base code treats project files written by a newer daemon read-side
/// only: new to B, grown after B synced it, merged into B's diverged branch, and at reopen.
#[test]
fn older_store_keeps_project_files_read_only() {
    let first = PROJECT_EVENTS.lines().next().unwrap();
    assert_eq!(PROJECT_EVENTS.lines().count(), 8);

    // 1. New to B.
    let s = Scratch::new();
    let (bare, _, c, mut b) = project_clones(&s);
    push_project(&s, &c, PROJECT_EVENTS);
    let out = b.sync(Millis(400_000)).unwrap();
    unchanged_by_sync(&s, &bare, &mut b, &out, PROJECT_REL);

    // 2. B synced an earlier, shorter file, then it grows.
    let s = Scratch::new();
    let (bare, _, c, mut b) = project_clones(&s);
    push_project(&s, &c, &format!("{first}\n"));
    let out = b.sync(Millis(400_000)).unwrap();
    unchanged_by_sync(&s, &bare, &mut b, &out, PROJECT_REL);
    push_project(&s, &c, PROJECT_EVENTS);
    let out = b.sync(Millis(800_000)).unwrap();
    unchanged_by_sync(&s, &bare, &mut b, &out, PROJECT_REL);

    // 3. B diverged: its own item commit, then a 3-parent merge keeps the remote's project dir.
    let s = Scratch::new();
    let (bare, b_main, c, mut b) = project_clones(&s);
    let mut i2 = item(2);
    i2.title = "b only".into();
    b.create(&i2, Millis(5)).unwrap();
    b.commit(Millis(5)).unwrap();
    let theirs = push_project(&s, &c, PROJECT_EVENTS);
    let out = b.sync(Millis(400_000)).unwrap();
    let data = b.data_dir().to_path_buf();
    let parents = s.ok(&data, &["rev-list", "--parents", "-n1", "HEAD"]);
    assert_eq!(
        parents.split_whitespace().count(),
        3,
        "merge commit: {parents}"
    );
    assert_eq!(
        tree_of(&s, &data, "HEAD", PROJECT_REL),
        tree_of(&s, &data, &theirs, PROJECT_REL)
    );
    assert!(b.load(i2.id).is_ok());
    // The merge pushed; the remote now holds the same tree.
    unchanged_by_sync(&s, &bare, &mut b, &out, PROJECT_REL);

    // 4. B reopened on a branch holding the file.
    drop(b);
    let (mut b, errs) = open_errs(&s, &b_main, &Policy(true), 900_000);
    assert!(errs.is_empty(), "{errs:?}");
    let out = b.sync(Millis(1_000_000)).unwrap();
    unchanged_by_sync(&s, &bare, &mut b, &out, PROJECT_REL);
}

/// `item(1)` whose history also holds an `AutoApprove` line.
fn auto_approve_item() -> Item {
    use pernix_model::{ActorRef, Channel, DocKind, DocSet, Op};
    let mut i = item(1);
    i.auto_approve = Some(DocSet::ALL);
    i.history.append(
        Millis(6),
        ActorRef::Human,
        Channel::Ui,
        pernix_model::text::parse_idem_key("auto-approve-1").unwrap(),
        0,
        Op::AutoApprove {
            from: Some(DocSet::NONE.with(DocKind::Design)),
            to: Some(DocSet::ALL),
        },
    );
    i
}

/// Plain clone `name` of `bare` writes what a newer build writes for item 1 (`unset`: `item.md`
/// without its `autoApprove:` line; else the `auto-approve` history line with `"from":null`),
/// commits as a store commit and pushes. Returns the item dir relative to the data root and the
/// pushed commit.
fn push_newer_auto_approve(s: &Scratch, bare: &Path, name: &str, unset: bool) -> (String, String) {
    let c = s.clone(bare, name);
    s.ok(&c, &["checkout", "-q", "pernix"]);
    let ls = s.ok(&c, &["ls-files", "*/item.md"]);
    let md = ls.lines().next().expect("one item").to_owned();
    let rel = md.strip_suffix("/item.md").unwrap().to_owned();
    let (f, edit): (&str, fn(&str) -> String) = if unset {
        ("item.md", |t| {
            t.lines()
                .filter(|l| !l.starts_with("autoApprove:"))
                .flat_map(|l| [l, "\n"])
                .collect()
        })
    } else {
        ("history.jsonl", |t| {
            t.replace(
                r#""op":"auto-approve","from":["design"]"#,
                r#""op":"auto-approve","from":null"#,
            )
        })
    };
    let p = c.join(&rel).join(f);
    let text = fs::read_to_string(&p).unwrap();
    let out = edit(&text);
    assert_ne!(out, text, "{f} rewritten");
    fs::write(&p, out).unwrap();
    s.ok(
        &c,
        &["commit", "-q", "-am", "newer", "-m", "Pernix-Store: 1"],
    );
    s.ok(&c, &["push", "-q", "origin", "pernix"]);
    let sha = s.ok(&c, &["rev-parse", "HEAD"]).trim().to_owned();
    (rel, sha)
}

/// `b` after the sync that brought the newer Auto Approve: item 1 loads (unset, or all three
/// backed by a `from: null` line) and the sync wrote nothing (`unchanged_by_sync`).
fn auto_approve_loads(
    s: &Scratch,
    bare: &Path,
    b: &mut Repo,
    out: &pernix_store::Outcome,
    rel: &str,
    unset: bool,
) {
    loads_approve_tri_state(b, unset);
    unchanged_by_sync(s, bare, b, out, rel);
}

/// Item 1 as `push_newer_auto_approve` left it: unset, or all three with a `from: null` line.
fn loads_approve_tri_state(b: &mut Repo, unset: bool) {
    use pernix_model::{DocKind, DocSet, Op};
    let i = b.load(item(1).id).expect("loads");
    let last = i.history.as_slice().iter().rev().find_map(|e| match e.op {
        Op::AutoApprove { from, to } => Some((from, to)),
        _ => None,
    });
    if unset {
        assert_eq!(i.auto_approve, None);
        assert_eq!(
            last,
            Some((Some(DocSet::NONE.with(DocKind::Design)), Some(DocSet::ALL)))
        );
    } else {
        assert_eq!(i.auto_approve, Some(DocSet::ALL));
        assert_eq!(last, Some((None, Some(DocSet::ALL))));
    }
}

/// R10.1, D18: the task 1 probe (`newer_auto_approve_from_remote_is_read_only`, commit 44e44f0)
/// passed on base store code, so no `SCHEMA` bump. Flipped: this store code loads an item from
/// a newer clone with unset Auto Approve or a tri-state `auto-approve` line, new or already
/// synced, without writing; a diverged merge keeps the remote's item dir byte for byte.
#[test]
fn approve_tri_state_from_remote_loads() {
    for unset in [true, false] {
        // Item new on B.
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let a_main = with_origin(&s, "a", &bare);
        let b_main = s.clone(&bare, "b");
        let mut b = open(&s, &b_main, true, 0);
        b.sync(Millis(1)).unwrap();
        let mut a = open(&s, &a_main, true, 0);
        a.create(&auto_approve_item(), Millis(2)).unwrap();
        a.sync(Millis(3)).unwrap();
        let (rel, _) = push_newer_auto_approve(&s, &bare, "c", unset);
        let out = b.sync(Millis(400_000)).unwrap();
        auto_approve_loads(&s, &bare, &mut b, &out, &rel, unset);

        // Item already synced to B before the edit.
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let a_main = with_origin(&s, "a", &bare);
        let mut a = open(&s, &a_main, true, 0);
        a.create(&auto_approve_item(), Millis(1)).unwrap();
        a.sync(Millis(2)).unwrap();
        let b_main = s.clone(&bare, "b");
        let mut b = open(&s, &b_main, true, 3);
        b.sync(Millis(4)).unwrap();
        assert!(b.load(item(1).id).is_ok());
        let (rel, _) = push_newer_auto_approve(&s, &bare, "c", unset);
        let out = b.sync(Millis(400_000)).unwrap();
        auto_approve_loads(&s, &bare, &mut b, &out, &rel, unset);

        // B diverged: its own commit, then the merge keeps the remote's item dir.
        let mut i2 = item(2);
        i2.title = "b only".into();
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let a_main = with_origin(&s, "a", &bare);
        let mut a = open(&s, &a_main, true, 0);
        a.create(&auto_approve_item(), Millis(1)).unwrap();
        a.sync(Millis(2)).unwrap();
        let b_main = s.clone(&bare, "b");
        let mut b = open(&s, &b_main, true, 3);
        b.sync(Millis(4)).unwrap();
        b.create(&i2, Millis(5)).unwrap();
        b.commit(Millis(5)).unwrap();
        let (rel, theirs) = push_newer_auto_approve(&s, &bare, "c", unset);
        let out = b.sync(Millis(400_000)).unwrap();
        assert!(out.reports.is_empty(), "{out:?}");
        let data = b.data_dir().to_path_buf();
        let parents = s.ok(&data, &["rev-list", "--parents", "-n1", "HEAD"]);
        assert_eq!(
            parents.split_whitespace().count(),
            3,
            "merge commit: {parents}"
        );
        assert_eq!(
            tree_of(&s, &data, "HEAD", &rel),
            tree_of(&s, &data, &theirs, &rel)
        );
        assert_eq!(s.ok(&data, &["status", "--porcelain"]), "");
        assert!(!s.ok(&data, &["ls-files"]).contains("quarantine.jsonl"));
        assert!(b.load(i2.id).is_ok());
        loads_approve_tri_state(&mut b, unset);
    }
}
