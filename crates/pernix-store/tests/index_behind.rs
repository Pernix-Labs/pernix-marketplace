//! it_a68b3c28df: an index of the data folder that is behind the data branch is joined with it. No
//! commit removes an item, and the writes not committed yet stay.

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::{Channel, CommandKind, Item, ItemType, Millis, NewPost, Op, SealCheck, Status};
use pernix_rules::Ctx;
use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts, StoreError};
use support::testutil::Scratch;

struct Push;
impl PushPolicy for Push {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        true
    }
}

fn open(s: &Scratch, path: &Path, now: i64) -> Result<(Repo, Vec<StoreError>), StoreError> {
    open_env(s.env(), path, now)
}

fn open_env(
    (clear, set): (bool, Vec<(OsString, OsString)>),
    path: &Path,
    now: i64,
) -> Result<(Repo, Vec<StoreError>), StoreError> {
    let o = RepoOpts {
        path,
        login: Some("alice"),
        own_logins: &[],
        policy: &Push,
        git: GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        },
        crash_at: None,
    };
    Repo::open(&o, Millis(now))
}

fn item(n: u8) -> Item {
    let mut i = rules::fixture(ItemType::Spec, Status::Planned);
    i.id = rules::id(n);
    i
}

fn rel(n: u8) -> String {
    format!("alice/items/{}", rules::id(n))
}

fn joined(reports: &[StoreError]) -> bool {
    reports.iter().any(|r| {
        r.to_string()
            .contains("index of the data folder was behind branch pernix")
    })
}

/// Opens with a git that fails from the first call matching `glob` on, as after a kill or on a
/// full disk at that step. Calls on Pernix's own temp indexes do not match.
#[cfg(unix)]
fn open_failing(s: &Scratch, path: &Path, glob: &str, now: i64) -> StoreError {
    use std::os::unix::fs::PermissionsExt;
    let dir = s.root.join("failing-git");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    let real = s.ok(&s.root, &["--exec-path"]);
    let script = format!(
        r#"#!/bin/sh
d='{}'
[ "$*" = --exec-path ] && {{ echo "$d"; exit 0; }}
[ -z "$GIT_INDEX_FILE" ] && case " $* " in {glob}) : > "$d/dead" ;; esac
[ -e "$d/dead" ] && {{ echo "No space left on device" >&2; exit 128; }}
exec '{}/git' "$@"
"#,
        dir.display(),
        real.trim_end()
    );
    let bin = dir.join("git");
    fs::write(&bin, script).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    let (clear, mut set) = s.env();
    let path_var = set.iter_mut().find(|(k, _)| k == "PATH").unwrap();
    let mut dirs = vec![dir.clone()];
    dirs.extend(std::env::split_paths(&path_var.1));
    path_var.1 = std::env::join_paths(dirs).unwrap();
    let e = open_env((clear, set), path, now).expect_err(glob);
    assert!(dir.join("dead").exists(), "{glob}: never called");
    e
}

/// Opens a thread with `body` in `it`.
fn post(it: &mut Item, body: &str, now: i64) {
    let board = rules::VecBoard::of(&[&*it]);
    let entropy: Vec<u8> = (0..40).collect();
    let ctx = Ctx {
        now: Millis(now),
        entropy: &entropy,
        board: &board,
        cap: rules::CAP,
        channel: Channel::Unknown,
    };
    let new = NewPost {
        body: body.into(),
        needs_reply: false,
        images: Box::new([]),
        cites: Box::new([]),
        title: None,
    };
    let cmd = rules::cmd("late-post", CommandKind::OpenThread(new));
    pernix_rules::apply(it, cmd, &rules::H, &ctx).unwrap();
}

/// Clone A with items: 1 pushed, 2 committed and not pushed, 3 pushed by clone B and not fetched
/// by A, 4 written and not committed.
struct World {
    s: Scratch,
    bare: PathBuf,
    main: PathBuf,
    data: PathBuf,
    index: PathBuf,
    /// The index as it was when only item 1 existed.
    old_index: PathBuf,
    b: Repo,
}

impl World {
    /// The world and A's open repo.
    fn running() -> (Self, Repo) {
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let main = s.repo("a");
        s.ok(&main, &["remote", "add", "origin", bare.to_str().unwrap()]);
        s.ok(&main, &["push", "-q", "origin", "main"]);
        let mut a = open(&s, &main, 0).unwrap().0;
        a.create(&item(1), Millis(1)).unwrap();
        a.sync(Millis(2)).unwrap();
        let data = a.data_dir().to_path_buf();
        let args = ["rev-parse", "--path-format=absolute", "--git-path", "index"];
        let index = PathBuf::from(s.ok(&data, &args).trim_end());
        let old_index = s.root.join("old-index");
        fs::copy(&index, &old_index).unwrap();
        let b_main = s.clone(&bare, "b");
        let mut b = open(&s, &b_main, 3).unwrap().0;
        b.create(&item(3), Millis(4)).unwrap();
        b.sync(Millis(5)).unwrap();
        a.create(&item(2), Millis(6)).unwrap();
        a.commit(Millis(7)).unwrap();
        a.create(&item(4), Millis(8)).unwrap();
        let w = Self {
            s,
            bare,
            main,
            data,
            index,
            old_index,
            b,
        };
        (w, a)
    }

    fn new() -> Self {
        Self::running().0
    }

    fn git(&self, dir: &Path, args: &[&str]) -> String {
        self.s.ok(dir, args).trim_end().to_owned()
    }

    /// The branch at a merge with origin, index and files left behind. Returns (old, new) tip.
    fn move_to_merge(&self) -> (String, String) {
        let old = self.git(&self.main, &["rev-parse", "pernix"]);
        self.git(&self.main, &["fetch", "-q", "origin", "pernix"]);
        let add = ["worktree", "add", "-q", "--detach", "../merge", "pernix"];
        self.git(&self.main, &add);
        let dir = self.main.join("../merge");
        self.git(&dir, &["merge", "-q", "-m", "m", "origin/pernix"]);
        let new = self.git(&dir, &["rev-parse", "HEAD"]);
        self.git(&self.main, &["update-ref", "refs/heads/pernix", &new]);
        (old, new)
    }

    /// Items in the tree of `r`.
    fn items(&self, dir: &Path, r: &str) -> Vec<u8> {
        let tree = self.git(dir, &["ls-tree", "-r", "--name-only", r]);
        (1..=9)
            .filter(|n| tree.contains(&format!("{}/item.md", rel(*n))))
            .collect()
    }

    /// Opens A, commits, syncs and opens again: A, B and origin hold `want`, every item loads, and
    /// no commit on the branch deletes a file.
    fn assert_kept(&mut self, name: &str, want: &[u8]) -> Vec<StoreError> {
        let (mut a, reports) = open(&self.s, &self.main, 100).unwrap();
        a.commit(Millis(200)).unwrap();
        a.sync(Millis(300)).unwrap();
        drop(a);
        let (mut a, again) = open(&self.s, &self.main, 400).unwrap();
        assert!(again.is_empty(), "{name}: {again:?}");
        self.b.sync(Millis(500)).unwrap();
        assert_eq!(self.items(&self.main, "pernix"), want, "{name}: here");
        assert_eq!(self.items(&self.bare, "pernix"), want, "{name}: origin");
        for n in want {
            let here = a.load(rules::id(*n)).unwrap();
            assert_eq!(here, self.b.load(rules::id(*n)).unwrap(), "{name}: {n}");
        }
        let args = ["log", "-m", "--first-parent", "--diff-filter=D"];
        let deleted = self.git(
            &self.main,
            &[&args[..], &["--format=%s", "pernix"]].concat(),
        );
        assert_eq!(deleted, "", "{name}: a commit deletes files");
        let status = ["status", "--porcelain", "--untracked-files=all"];
        assert_eq!(self.git(&self.data, &status), "", "{name}");
        reports
    }
}

/// Each way an index can fall behind the branch keeps every item, here and on origin, and the open
/// says that it joined them.
#[test]
fn index_behind_is_joined() {
    type Act = fn(&World);
    let ways: [(&str, Act); 9] = [
        ("index lost", |w| fs::remove_file(&w.index).unwrap()),
        ("old index put back", |w| {
            fs::copy(&w.old_index, &w.index).unwrap();
        }),
        ("merge killed, its intent lost", |w| {
            w.move_to_merge();
        }),
        ("branch set to origin by hand", |w| {
            w.git(&w.main, &["fetch", "-q", "origin", "pernix"]);
            let args = ["update-ref", "refs/heads/pernix", "origin/pernix"];
            w.git(&w.main, &args);
        }),
        ("branch deleted, origin adopted", |w| {
            w.git(&w.main, &["fetch", "-q", "origin", "pernix"]);
            w.git(&w.main, &["update-ref", "-d", "refs/heads/pernix"]);
        }),
        ("forced fetch into the branch", |w| {
            let args = ["fetch", "-q", "--update-head-ok", "origin"];
            w.git(&w.main, &[&args[..], &["+pernix:pernix"]].concat());
        }),
        ("folder gone, branch moved", |w| {
            fs::remove_dir_all(&w.data).unwrap();
            w.move_to_merge();
        }),
        ("item removed from the index by hand", |w| {
            w.git(&w.data, &["rm", "-rq", "--cached", &rel(1)]);
        }),
        ("item removed by hand, not committed", |w| {
            w.git(&w.data, &["rm", "-rq", &rel(1)]);
        }),
    ];
    for (name, act) in ways {
        let mut w = World::new();
        act(&w);
        let reports = w.assert_kept(name, &[1, 2, 3, 4]);
        assert!(joined(&reports), "{name}: {reports:?}");
    }
}

/// Ways that leave index and branch in step: nothing to join, every item kept.
#[test]
fn index_in_step_is_left_alone() {
    type Act = fn(&World);
    let ways: [(&str, Act); 5] = [
        ("restart", |_| {}),
        ("fetch cut before the merge", |w| {
            w.git(&w.main, &["fetch", "-q", "origin", "pernix"]);
        }),
        ("git refuses a fetch into the branch", |w| {
            let args = ["fetch", "-q", "origin", "+pernix:pernix"];
            assert!(!w.s.git(&w.main, &args).status.success());
        }),
        ("last commit undone, index kept", |w| {
            w.git(&w.data, &["reset", "-q", "--soft", "HEAD~1"]);
        }),
        ("merge killed, intent there", |w| {
            let (old, new) = w.move_to_merge();
            let f = w.main.join(".git/pernix/merge-intent");
            fs::write(f, format!("{old} {new}\n")).unwrap();
        }),
    ];
    for (name, act) in ways {
        let mut w = World::new();
        act(&w);
        let reports = w.assert_kept(name, &[1, 2, 3, 4]);
        assert!(reports.is_empty(), "{name}: {reports:?}");
    }
}

/// A backup older than items 2 and 4 put back over index and files: the branch still has item 2.
/// Item 4 was only in what the backup replaced.
#[test]
fn backup_of_index_and_files_keeps_every_committed_item() {
    let mut w = World::new();
    fs::copy(&w.old_index, &w.index).unwrap();
    for n in [2, 4] {
        fs::remove_dir_all(w.data.join(rel(n))).unwrap();
    }
    let reports = w.assert_kept("backup", &[1, 2, 3]);
    assert!(joined(&reports), "{reports:?}");
}

/// Merge killed and the index lost with it: the open finishes both.
#[test]
fn killed_merge_with_its_index_lost() {
    let mut w = World::new();
    let (old, new) = w.move_to_merge();
    let f = w.main.join(".git/pernix/merge-intent");
    fs::write(f, format!("{old} {new}\n")).unwrap();
    fs::remove_file(&w.index).unwrap();
    w.assert_kept("merge and index", &[1, 2, 3, 4]);
}

/// The folder and its index are both gone: the write that was only there is reported as lost.
#[test]
fn folder_and_index_gone_says_writes_were_lost() {
    let mut w = World::new();
    fs::remove_file(&w.index).unwrap();
    fs::remove_dir_all(&w.data).unwrap();
    let reports = w.assert_kept("folder and index", &[1, 2, 3]);
    let lost = |r: &StoreError| {
        matches!(
            r,
            StoreError::WorktreeRepaired {
                lost_pending: true,
                ..
            }
        )
    };
    assert!(reports.iter().any(lost), "{reports:?}");
}

/// An index git cannot read keeps the repo closed and the branch as it was.
#[test]
fn unreadable_index_stays_closed() {
    let w = World::new();
    let tip = w.git(&w.main, &["rev-parse", "pernix"]);
    fs::write(&w.index, "junk").unwrap();
    let e = open(&w.s, &w.main, 100).unwrap_err();
    assert!(matches!(e, StoreError::Git { .. }), "{e:?}");
    assert_eq!(w.git(&w.main, &["rev-parse", "pernix"]), tip);
}

/// The index is lost or set back while the repo is open and a write waits for its commit.
#[test]
fn index_lost_while_open_keeps_every_item() {
    type Act = fn(&World);
    let ways: [(&str, Act); 2] = [
        ("lost", |w| fs::remove_file(&w.index).unwrap()),
        ("set back", |w| {
            fs::copy(&w.old_index, &w.index).unwrap();
        }),
    ];
    for (name, act) in ways {
        let (mut w, mut a) = World::running();
        act(&w);
        let out = a.commit(Millis(50)).unwrap();
        assert!(joined(&out.reports), "{name}: {:?}", out.reports);
        assert_eq!(w.items(&w.main, "pernix"), [1, 2, 4], "{name}");
        // Lost once more, and the next save starts a new index with only its own files.
        act(&w);
        a.create(&item(5), Millis(60)).unwrap();
        a.commit(Millis(70)).unwrap();
        drop(a);
        w.assert_kept(name, &[1, 2, 3, 4, 5]);
    }
}

/// B's edit of item 1 is on the branch and A's index is behind. Without an own edit, B's version
/// stays as it is. With one, the later write wins and the other is in the history.
#[test]
fn edits_on_both_sides_are_joined() {
    for own in [None, Some(40), Some(60)] {
        let (mut w, mut a) = World::running();
        if let Some(at) = own {
            let mut it = a.load(rules::id(1)).unwrap();
            it.title = "from a".into();
            a.save(&it, Millis(at * 1_000)).unwrap();
        }
        drop(a);
        let mut it = w.b.load(rules::id(1)).unwrap();
        it.title = "from b".into();
        w.b.save(&it, Millis(50_000)).unwrap();
        w.b.sync(Millis(50_001)).unwrap();
        w.move_to_merge();
        let reports = w.assert_kept("edits", &[1, 2, 3, 4]);
        assert!(joined(&reports), "{own:?}: {reports:?}");
        let it = w.b.load(rules::id(1)).unwrap();
        let (title, lost) = match own {
            None => ("from b", None),
            Some(40) => ("from b", Some("from a")),
            _ => ("from a", Some("from b")),
        };
        assert_eq!(&*it.title, title, "{own:?}");
        let losses: Vec<String> = it
            .history
            .as_slice()
            .iter()
            .filter(|e| matches!(e.op, Op::Lww(_)))
            .map(|e| format!("{:?}", e.op))
            .collect();
        assert_eq!(losses.len(), usize::from(lost.is_some()), "{own:?}");
        if let Some(t) = lost {
            assert!(losses[0].contains(t), "{own:?}: {}", losses[0]);
        }
    }
}

/// A seal restore deletes a file that a foreign commit added. Pernix staged that itself, so a
/// restart before the commit keeps the deletion, also when the index is behind for another item.
#[test]
fn staged_seal_restore_still_deletes() {
    for other_behind in [false, true] {
        let s = Scratch::new();
        let main = s.repo("a");
        let mut a = open(&s, &main, 0).unwrap().0;
        let mut done = item(9);
        done.status = Status::Done;
        a.create(&done, Millis(1)).unwrap();
        a.create(&item(1), Millis(1)).unwrap();
        a.commit(Millis(2)).unwrap();
        let data = a.data_dir().to_path_buf();
        let dir = a.item_dir(done.id).unwrap();
        drop(a);
        let extra = dir.join("extra.txt");
        fs::write(&extra, "added\n").unwrap();
        fs::write(dir.join("state.json"), "{}\n").unwrap();
        s.ok(&data, &["add", "-A"]);
        s.ok(&data, &["commit", "-q", "-m", "tamper"]);
        let mut a = open(&s, &main, 10).unwrap().0;
        a.restore_sealed(done.id, Millis(11)).unwrap();
        drop(a);
        if other_behind {
            s.ok(&data, &["rm", "-rq", "--cached", &rel(1)]);
        }
        let (mut a, reports) = open(&s, &main, 20).unwrap();
        assert_eq!(joined(&reports), other_behind, "{reports:?}");
        a.commit(Millis(21)).unwrap();
        assert!(!extra.exists());
        assert_eq!(
            a.seal_check(done.id, Millis(22)).unwrap().0,
            SealCheck::Match
        );
        let tree = s.ok(&main, &["ls-tree", "-r", "--name-only", "pernix"]);
        assert!(!tree.contains("extra.txt"), "{tree}");
        assert!(tree.contains(&format!("{}/item.md", rel(1))), "{tree}");
    }
}

/// A hand edit of an item the mismatch does not touch is still quarantined, not taken as a write.
#[test]
fn hand_edit_beside_a_mismatch_is_quarantined() {
    let mut w = World::new();
    let md = w.data.join(rel(2)).join("item.md");
    let text = fs::read_to_string(&md).unwrap();
    fs::write(&md, format!("{text}\nby hand\n")).unwrap();
    w.git(&w.data, &["rm", "-rq", "--cached", &rel(1)]);
    let reports = w.assert_kept("hand edit", &[1, 2, 3, 4]);
    assert!(joined(&reports), "{reports:?}");
    let edit = |r: &StoreError| matches!(r, StoreError::ForeignEdit { item, .. } if *item == Some(rules::id(2)));
    assert!(reports.iter().any(edit), "{reports:?}");
    assert_eq!(fs::read_to_string(&md).unwrap(), text);
}

/// A clock that steps back does not make a normal write look like an old version.
#[test]
fn write_after_a_clock_step_back_is_not_behind() {
    let s = Scratch::new();
    let main = s.repo("a");
    let mut a = open(&s, &main, 0).unwrap().0;
    let mut it = item(1);
    a.create(&it, Millis(90_000)).unwrap();
    a.commit(Millis(90_001)).unwrap();
    it = a.load(it.id).unwrap();
    it.title = "after the step".into();
    a.save(&it, Millis(10_000)).unwrap();
    let out = a.commit(Millis(10_001)).unwrap();
    assert!(out.reports.is_empty(), "{:?}", out.reports);
    let md = s.ok(&main, &["show", &format!("pernix:{}/item.md", rel(1))]);
    assert!(md.contains("after the step"), "{md}");
}

/// A join that cannot finish leaves the repo closed with branch and index as they were; the next
/// open joins them.
#[test]
fn failed_join_changes_nothing() {
    let mut w = World::new();
    w.move_to_merge();
    let tip = w.git(&w.main, &["rev-parse", "pernix"]);
    let index = w.git(&w.data, &["ls-files", "-s"]);
    let block = w.main.join(".git/pernix/join.index");
    fs::create_dir_all(&block).unwrap();
    let e = open(&w.s, &w.main, 50).unwrap_err();
    assert!(matches!(e, StoreError::Io { .. }), "{e:?}");
    assert_eq!(w.git(&w.main, &["rev-parse", "pernix"]), tip);
    assert_eq!(w.git(&w.data, &["ls-files", "-s"]), index);
    fs::remove_dir(&block).unwrap();
    fs::write(&block, "left by a kill").unwrap();
    fs::write(w.main.join(".git/pernix/join.index.lock"), "").unwrap();
    w.assert_kept("after a failed join", &[1, 2, 3, 4]);
}

/// DATA-1: the folder is gone and the repair stops at any step: the next open still brings back
/// the write that was only in the old index.
#[cfg(unix)]
#[test]
fn folder_gone_and_repair_cut_keeps_the_pending_item() {
    for glob in [
        "*' worktree add '*",
        "*' update-index '*",
        "*' checkout-index '*",
    ] {
        let mut w = World::new();
        fs::remove_dir_all(&w.data).unwrap();
        open_failing(&w.s, &w.main, glob, 50);
        if glob.contains("checkout") {
            // Cut twice, and the folder deleted once more in between.
            fs::remove_dir_all(&w.data).unwrap();
            open_failing(&w.s, &w.main, glob, 60);
        }
        let reports = w.assert_kept(glob, &[1, 2, 3, 4]);
        let repaired = |r: &StoreError| matches!(r, StoreError::WorktreeRepaired { restored, lost_pending: false } if *restored > 0);
        assert!(reports.iter().any(repaired), "{glob}: {reports:?}");
    }
}

/// The folder is gone and the branch was deleted by hand: origin is adopted, and what only the old
/// index held comes back.
#[test]
fn folder_gone_and_branch_deleted_keeps_every_item() {
    let mut w = World::new();
    w.git(&w.main, &["fetch", "-q", "origin", "pernix"]);
    fs::remove_dir_all(&w.data).unwrap();
    w.git(&w.main, &["update-ref", "-d", "refs/heads/pernix"]);
    w.assert_kept("folder and branch", &[1, 2, 3, 4]);
}

const LATE: &str = "late post of a";

/// B sealed item 1 and A merged that, which dropped A's late thread of it. Then A's index and
/// files went back to before the merge. A wrote at `at`, B at 20 s. Returns the thread file.
fn sealed_behind(at: i64) -> (World, PathBuf) {
    let (mut w, mut a) = World::running();
    let mut it = a.load(rules::id(1)).unwrap();
    post(&mut it, LATE, at);
    it.title = "from a".into();
    a.save(&it, Millis(at)).unwrap();
    a.commit(Millis(at + 1)).unwrap();
    let before = w.s.root.join("before-merge");
    fs::copy(&w.index, &before).unwrap();
    let mut it = w.b.load(rules::id(1)).unwrap();
    it.title = "from b".into();
    it.status = Status::Done;
    w.b.save(&it, Millis(20_000)).unwrap();
    w.b.sync(Millis(20_001)).unwrap();
    let threads = w.data.join(rel(1)).join("threads");
    let late = fs::read_dir(&threads)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    a.sync(Millis(30_000)).unwrap();
    assert!(!late.exists());
    drop(a);
    fs::copy(&before, &w.index).unwrap();
    w.git(&w.data, &["clean", "-fdq"]);
    w.git(&w.data, &["checkout-index", "-a", "-f"]);
    assert!(late.exists());
    (w, late)
}

/// A opens, item 1 is as B sealed it, and nothing A wrote is lost.
fn assert_sealed(w: &mut World, name: &str, late: &Path) {
    let (mut a, reports) = open(&w.s, &w.main, 40_000).unwrap();
    let tampered = |r: &StoreError| matches!(r, StoreError::Tampered { .. });
    assert!(!reports.iter().any(tampered), "{name}: {reports:?}");
    assert!(!late.exists(), "{name}");
    a.commit(Millis(40_001)).unwrap();
    let check = a.seal_check(rules::id(1), Millis(40_001)).unwrap().0;
    assert_eq!(check, SealCheck::Match, "{name}: before the sync");
    a.sync(Millis(40_001)).unwrap();
    w.b.sync(Millis(40_002)).unwrap();
    for r in [&mut a, &mut w.b] {
        let check = r.seal_check(rules::id(1), Millis(40_003)).unwrap().0;
        assert_eq!(check, SealCheck::Match, "{name}");
        assert_eq!(&*r.load(rules::id(1)).unwrap().title, "from b", "{name}");
    }
    drop(a);
    let (_, again) = open(&w.s, &w.main, 50_000).unwrap();
    assert!(again.is_empty(), "{name}: {again:?}");
    assert_eq!(w.items(&w.main, "pernix"), [1, 2, 3, 4], "{name}");
    let status = ["status", "--porcelain", "--untracked-files=all"];
    assert_eq!(w.git(&w.data, &status), "", "{name}");
    let kept = fs::read_dir(w.data.join("alice/quarantine"))
        .unwrap()
        .any(|e| String::from_utf8_lossy(&fs::read(e.unwrap().path()).unwrap()).contains(LATE));
    assert!(kept, "{name}: late post not in quarantine");
}

/// DATA-2: a join leaves an item that the branch sealed exactly as sealed.
#[test]
fn join_makes_a_sealed_item_equal_the_branch() {
    type Act = fn(&World);
    let ways: [(&str, Act); 3] = [
        ("intent lost", |_| {}),
        ("index lost", |w| fs::remove_file(&w.index).unwrap()),
        ("save killed, then the branch moved", |w| {
            // The save intent must not stage old files over the sealed ones.
            fs::remove_file(&w.index).unwrap();
            fs::write(w.main.join(".git/pernix/intent"), format!("{}\0", rel(1))).unwrap();
        }),
    ];
    for (name, act) in ways {
        let (mut w, late) = sealed_behind(10_000);
        act(&w);
        assert_sealed(&mut w, name, &late);
    }
}

/// Only the index has the seal: the branch and the files are from before the merge. No file of
/// the item is taken from disk into the sealed version, also not one written later than the seal.
#[test]
fn older_files_do_not_change_an_item_sealed_in_the_index() {
    for at in [10_000, 25_000] {
        for behind in [true, false] {
            let (mut w, late) = sealed_behind(at);
            w.git(&w.data, &["read-tree", "pernix"]);
            w.git(&w.main, &["update-ref", "refs/heads/pernix", "pernix^1"]);
            if !behind {
                // The index is ahead for item 1, and behind only for item 2.
                w.git(&w.main, &["update-ref", "refs/heads/pernix", "pernix^1"]);
                w.git(&w.data, &["rm", "-rq", "--cached", &rel(2)]);
            }
            assert_sealed(&mut w, &format!("{at} {behind}"), &late);
        }
    }
}

/// DATA-2: the same when the join is cut at any step.
#[cfg(unix)]
#[test]
fn cut_join_of_a_sealed_item_is_finished() {
    for index_lost in [false, true] {
        for glob in [
            "*' read-tree '*",
            "*' ls-files '*' -m '*",
            "*' checkout-index '*",
            "*' status '*",
            "*' update-index '*",
        ] {
            let (mut w, late) = sealed_behind(10_000);
            if index_lost {
                fs::remove_file(&w.index).unwrap();
            } else if glob.contains("update-index") {
                continue; // nothing left for the scan to quarantine
            }
            open_failing(&w.s, &w.main, glob, 35_000);
            assert_sealed(&mut w, glob, &late);
        }
    }
}

/// DATA-3: files older than the index do not replace it, though both have the same `rev`.
#[test]
fn older_files_do_not_replace_a_newer_index() {
    let (mut w, mut a) = World::running();
    let mut it = a.load(rules::id(1)).unwrap();
    it.title = "from a".into();
    a.save(&it, Millis(40_000)).unwrap();
    a.commit(Millis(40_001)).unwrap();
    let old = w.git(&w.main, &["rev-parse", "pernix"]);
    let md = w.data.join(rel(1)).join("item.md");
    let older = fs::read(&md).unwrap();
    let mut it = w.b.load(rules::id(1)).unwrap();
    it.title = "from b".into();
    w.b.save(&it, Millis(50_000)).unwrap();
    w.b.sync(Millis(50_001)).unwrap();
    a.sync(Millis(60_000)).unwrap();
    drop(a);
    w.git(&w.main, &["update-ref", "refs/heads/pernix", &old]);
    fs::write(&md, older).unwrap();
    w.git(&w.data, &["rm", "-rq", "--cached", &rel(2)]);
    let (mut a, reports) = open(&w.s, &w.main, 70_000).unwrap();
    assert!(joined(&reports), "{reports:?}");
    assert_eq!(&*a.load(rules::id(1)).unwrap().title, "from b");
}

/// DATA-3: a hand edit in an item the mismatch touches keeps the stamp, so it is no write.
#[test]
fn hand_edit_in_a_touched_item_is_quarantined() {
    let mut w = World::new();
    let md = w.data.join(rel(4)).join("item.md");
    let text = fs::read_to_string(&md).unwrap();
    fs::write(&md, format!("{text}\nby hand\n")).unwrap();
    w.git(&w.data, &["rm", "-rq", "--cached", &rel(1)]);
    let reports = w.assert_kept("hand edit", &[1, 2, 3, 4]);
    let edit = |r: &StoreError| matches!(r, StoreError::ForeignEdit { item, .. } if *item == Some(rules::id(4)));
    assert!(reports.iter().any(edit), "{reports:?}");
    assert_eq!(fs::read_to_string(&md).unwrap(), text);
}

/// DATA-4: an index that holds other files for an item the branch sealed does not get them back
/// on the branch: from before a committed restore, with or without its files, or staged by hand.
#[test]
fn index_never_changes_an_item_the_branch_sealed() {
    for way in ["old index", "old index and files", "staged by hand"] {
        let s = Scratch::new();
        let main = s.repo("a");
        let mut a = open(&s, &main, 0).unwrap().0;
        let mut done = item(9);
        done.status = Status::Done;
        a.create(&done, Millis(1)).unwrap();
        a.commit(Millis(2)).unwrap();
        let data = a.data_dir().to_path_buf();
        let dir = a.item_dir(done.id).unwrap();
        drop(a);
        let args = ["rev-parse", "--path-format=absolute", "--git-path", "index"];
        let index = PathBuf::from(s.ok(&data, &args).trim_end());
        let extra = dir.join("extra.txt");
        fs::write(&extra, "added\n").unwrap();
        fs::write(dir.join("state.json"), "{}\n").unwrap();
        s.ok(&data, &["add", "-A"]);
        if way != "staged by hand" {
            s.ok(&data, &["commit", "-q", "-m", "tamper"]);
            let old = s.root.join("tampered-index");
            fs::copy(&index, &old).unwrap();
            let mut a = open(&s, &main, 10).unwrap().0;
            a.restore_sealed(done.id, Millis(11)).unwrap();
            a.commit(Millis(12)).unwrap();
            drop(a);
            fs::copy(&old, &index).unwrap();
            if way == "old index and files" {
                s.ok(&data, &["checkout-index", "-a", "-f"]);
            }
        }
        let (mut a, reports) = open(&s, &main, 20).unwrap();
        assert!(joined(&reports), "{way}: {reports:?}");
        a.commit(Millis(21)).unwrap();
        let check = a.seal_check(done.id, Millis(22)).unwrap().0;
        assert_eq!(check, SealCheck::Match, "{way}");
        let tree = s.ok(&main, &["ls-tree", "-r", "--name-only", "pernix"]);
        assert!(!tree.contains("extra.txt"), "{way}: {tree}");
        drop(a);
        let again = open(&s, &main, 30).unwrap().1;
        assert!(again.is_empty(), "{way}: {again:?}");
        if way == "staged by hand" {
            let q = fs::read_dir(data.join("alice/quarantine")).unwrap();
            let kept = q
                .filter(|e| fs::read(e.as_ref().unwrap().path()).unwrap() == b"added\n")
                .count();
            assert_eq!(kept, 1, "{way}");
        }
    }
}

/// TEXT-2: only a root file was behind, so the report names no items.
#[test]
fn join_of_a_root_file_names_no_items() {
    let mut w = World::new();
    w.git(&w.data, &["rm", "-q", "--cached", ".gitattributes"]);
    let reports = w.assert_kept("root file", &[1, 2, 3, 4]);
    assert!(joined(&reports), "{reports:?}");
    let text = reports[0].to_string();
    assert!(!text.contains("item(s)"), "{text}");
}

/// The quarantine manifest and its blobs are store writes too: lines not committed yet stay when
/// the index is lost.
#[test]
fn quarantine_lines_survive_a_lost_index() {
    let w = World::new();
    fs::write(w.data.join("alice/by-hand.txt"), "by hand\n").unwrap();
    open(&w.s, &w.main, 50).unwrap();
    let man = w.data.join("alice/quarantine.jsonl");
    let lines = fs::read_to_string(&man).unwrap();
    assert!(lines.contains("by-hand.txt"));
    fs::remove_file(&w.index).unwrap();
    let (mut a, reports) = open(&w.s, &w.main, 60).unwrap();
    a.commit(Millis(61)).unwrap();
    let blobs: Vec<String> = fs::read_dir(w.data.join("alice/quarantine"))
        .unwrap()
        .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    let now = fs::read_to_string(&man).unwrap();
    assert!(
        now.starts_with(&lines),
        "now: {now}\nblobs: {blobs:?}\nreports: {reports:?}"
    );
    assert!(blobs.iter().any(|b| b == "by hand\n"), "{blobs:?}");
    let edit = |r: &StoreError| matches!(r, StoreError::ForeignEdit { .. });
    assert!(!reports.iter().any(edit), "{reports:?}");
}

/// The same when no quarantine file can be written: the lines are never only in memory.
#[cfg(unix)]
#[test]
fn quarantine_lines_survive_a_failed_write() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new();
    fs::write(w.data.join("alice/by-hand.txt"), "by hand\n").unwrap();
    open(&w.s, &w.main, 50).unwrap();
    let man = w.data.join("alice/quarantine.jsonl");
    let lines = fs::read_to_string(&man).unwrap();
    fs::remove_file(&w.index).unwrap();
    let dir = w.data.join("alice/quarantine");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    let _ = open(&w.s, &w.main, 60);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    let (mut a, reports) = open(&w.s, &w.main, 70).unwrap();
    a.commit(Millis(71)).unwrap();
    let now = fs::read_to_string(&man).unwrap_or_default();
    assert!(now.starts_with(&lines), "{now}\n{reports:?}");
}
