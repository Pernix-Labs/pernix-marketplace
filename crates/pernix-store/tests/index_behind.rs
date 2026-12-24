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
    open_failing_after(s, path, glob, ":", now)
}

/// The same, and the shell runs `first` in place of the first matching call.
#[cfg(unix)]
fn open_failing_after(s: &Scratch, path: &Path, glob: &str, first: &str, now: i64) -> StoreError {
    use std::io::ErrorKind;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;
    let dir = s.root.join("failing-git");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    let real = s.ok(&s.root, &["--exec-path"]);
    let script = format!(
        r#"#!/bin/sh
d='{}'
git='{}/git'
[ "$*" = --exec-path ] && {{ echo "$d"; exit 0; }}
[ -z "$GIT_INDEX_FILE" ] && case " $* " in {glob}) [ -e "$d/dead" ] || {{ {first}; }}; : > "$d/dead" ;; esac
[ -e "$d/dead" ] && {{ echo "No space left on device" >&2; exit 128; }}
exec "$git" "$@"
"#,
        dir.display(),
        real.trim_end()
    );
    let bin = dir.join("git");
    fs::write(&bin, script).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    // On Linux a fork of a parallel test may still hold the script's write fd until its exec, so
    // exec fails with ETXTBSY. One clean exec proves no writer is left.
    while let Err(e) = Command::new(&bin).arg("--exec-path").output() {
        assert_eq!(e.kind(), ErrorKind::ExecutableFileBusy, "failing git: {e}");
        std::thread::yield_now();
    }
    let (clear, mut set) = s.env();
    let path_var = set.iter_mut().find(|(k, _)| k == "PATH").unwrap();
    let mut dirs = vec![dir.clone()];
    dirs.extend(std::env::split_paths(&path_var.1));
    path_var.1 = std::env::join_paths(dirs).unwrap();
    let e = open_env((clear, set), path, now).expect_err(glob);
    assert!(dir.join("dead").exists(), "{glob}: never called: {e}");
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
    /// `bare`, `main`, `data`, `index` and `old_index` relative to the scratch root: a copy joins
    /// them onto its own root (on Windows git gives `/`, 8.3 or `\\?\` forms of the root).
    rel: [PathBuf; 5],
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
        let data_name = Path::new("a").join(a.data_dir().file_name().unwrap());
        let args = ["rev-parse", "--path-format=absolute", "--git-path", "index"];
        let git_index = PathBuf::from(s.ok(&s.root.join(&data_name), &args).trim_end());
        let admin = git_index.parent().unwrap().file_name().unwrap();
        let rel = [
            PathBuf::from("remote.git"),
            PathBuf::from("a"),
            data_name,
            Path::new("a/.git/worktrees").join(admin).join("index"),
            PathBuf::from("old-index"),
        ];
        let [_, _, data, index, old_index] = rel.clone().map(|r| s.root.join(r));
        assert!(index.is_file(), "{} is not git's index", index.display());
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
            rel,
        };
        (w, a)
    }

    fn new() -> Self {
        Self::running().0
    }

    /// The world to copy per case: built once per test.
    fn template() -> Self {
        Self::new()
    }

    /// A copy of `template` in its own scratch, with B open again.
    fn copy_of(template: &World) -> Self {
        let s = Scratch::copy_of(&template.s);
        let rel = template.rel.clone();
        let [bare, main, data, index, old_index] = rel.clone().map(|r| s.root.join(r));
        let b = open(&s, &s.root.join("b"), 3).unwrap().0;
        Self {
            s,
            bare,
            main,
            data,
            index,
            old_index,
            b,
            rel,
        }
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
    let template = World::template();
    for (name, act) in ways {
        let mut w = World::copy_of(&template);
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
    let template = World::template();
    for (name, act) in ways {
        let mut w = World::copy_of(&template);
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

fn broken(reports: &[StoreError]) -> Option<&Path> {
    reports.iter().find_map(|r| match r {
        StoreError::IndexBroken { kept } => Some(kept.as_path()),
        _ => None,
    })
}

/// An index git cannot read is moved aside and kept, and the join makes a new one, also when the
/// repo was open and the first save failed. The index of the user's checkout stays as it is.
#[test]
fn broken_index_is_repaired() {
    for while_open in [false, true] {
        let (mut w, mut a) = World::running();
        let mine = fs::read(w.main.join(".git/index")).unwrap();
        fs::write(&w.index, "junk").unwrap();
        let (mut reports, mut want) = (Vec::new(), vec![1, 2, 3, 4]);
        if while_open {
            a.create(&item(5), Millis(48)).unwrap_err();
            a.create(&item(6), Millis(49)).unwrap();
            want.extend([5, 6]);
            reports = a.commit(Millis(50)).unwrap().reports;
        }
        drop(a);
        reports.extend(w.assert_kept("broken", &want));
        assert!(joined(&reports), "{while_open}: {reports:?}");
        let kept = broken(&reports).expect("report");
        assert_eq!(fs::read(kept).unwrap(), b"junk");
        assert_eq!(fs::read(w.main.join(".git/index")).unwrap(), mine);
    }
}

/// The repair is cut right after the move, and the next index is broken too: both files are kept.
#[cfg(unix)]
#[test]
fn cut_index_repair_is_finished() {
    let mut w = World::new();
    fs::write(&w.index, "first").unwrap();
    open_failing(&w.s, &w.main, "*' diff-index '*", 50);
    assert!(!w.index.exists());
    fs::write(&w.index, "second").unwrap();
    let reports = w.assert_kept("cut", &[1, 2, 3, 4]);
    assert_eq!(fs::read(broken(&reports).unwrap()).unwrap(), b"second");
    let first = w.main.join(".git/pernix/index.broken-1");
    assert_eq!(fs::read(first).unwrap(), b"first");
}

/// The folder is gone too: only the broken index names the objects of the uncommitted writes, so
/// nothing is moved. With the folder back, the index is repaired.
#[test]
fn broken_index_without_the_folder_stays_closed() {
    let mut w = World::new();
    let away = w.s.root.join("away");
    fs::write(&w.index, "junk").unwrap();
    fs::rename(&w.data, &away).unwrap();
    for now in [50, 60] {
        let e = open(&w.s, &w.main, now).map(|(_, r)| r).unwrap_err();
        assert!(
            matches!(&e, StoreError::IndexBrokenFolderGone { .. }),
            "{e:?}"
        );
        assert!(e.closed_text().contains("keep that index file"), "{e}");
        assert_eq!(fs::read(&w.index).unwrap(), b"junk");
        assert!(!w.data.exists());
    }
    fs::rename(&away, &w.data).unwrap();
    let reports = w.assert_kept("folder back", &[1, 2, 3, 4]);
    assert!(broken(&reports).is_some(), "{reports:?}");
}

/// A damaged pack index is another fault: the repo stays closed and the index stays in place.
#[test]
fn damaged_pack_index_is_not_a_broken_index() {
    let w = World::new();
    w.git(&w.main, &["repack", "-adq"]);
    let index = fs::read(&w.index).unwrap();
    for e in fs::read_dir(w.main.join(".git/objects/pack")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "idx") {
            fs::rename(&p, w.s.root.join("good-idx")).unwrap(); // read-only
            fs::write(&p, "junk").unwrap();
        }
    }
    let e = open(&w.s, &w.main, 50).map(|(_, r)| r).unwrap_err();
    assert!(matches!(e, StoreError::Git { .. }), "{e:?}");
    assert_eq!(fs::read(&w.index).unwrap(), index);
}

/// `git reset` before the commit: the new item is off the board, an edit gives way to the committed
/// version, and the report names the item and where its content is. A sealed item stays in place.
#[test]
fn git_reset_reports_where_the_item_is_kept() {
    let (mut w, mut a) = World::running();
    let mut it = a.load(rules::id(1)).unwrap();
    it.title = "from a".into();
    a.save(&it, Millis(40_000)).unwrap();
    let mut done = item(5);
    done.status = Status::Done;
    a.create(&done, Millis(40_001)).unwrap();
    drop(a);
    w.git(&w.data, &["reset", "-q"]);
    let (a, reports) = open(&w.s, &w.main, 50_000).unwrap();
    for (n, text, end) in [
        (1, "from a", "store version restored"),
        (4, "title: ", "the item is not on the board"),
    ] {
        let of = |r: &&StoreError| matches!(r, StoreError::ForeignEdit { item, .. } if *item == Some(rules::id(n)));
        let report = reports.iter().find(of).expect("report");
        let StoreError::ForeignEdit {
            kept: Some(dir), ..
        } = report
        else {
            panic!("{report}");
        };
        let shown = report.to_string();
        assert!(shown.contains(&rules::id(n).to_string()), "{shown}");
        assert!(shown.contains(&*dir.to_string_lossy()), "{shown}");
        assert!(shown.ends_with(end), "{shown}");
        let list = fs::read_to_string(dir.with_extension("jsonl")).unwrap();
        let md = format!("\"path\":\"{}/item.md\",\"blob\":\"", rel(n));
        let (_, rest) = list.split_once(&md).expect("listed");
        let blob = dir.join(format!("{}.bin", &rest[..32]));
        assert!(fs::read_to_string(blob).unwrap().contains(text), "{n}");
    }
    let sealed = |r: &StoreError| matches!(r, StoreError::Tampered { item } if *item == done.id);
    assert!(reports.iter().any(sealed), "{reports:?}");
    let on_board = |n| pernix_store::Index::scan(&[&a]).0.index(rules::id(n));
    assert_eq!(on_board(4), None);
    assert!(on_board(1).is_some() && on_board(2).is_some() && on_board(5).is_some());
    drop(a);
    fs::remove_dir_all(w.data.join(rel(5))).unwrap();
    w.assert_kept("git reset", &[1, 2, 3]);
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
    let template = World::template();
    for glob in [
        "*' diff-index '*",
        "*' checkout-index '*",
        "*' worktree repair '*",
        "*' diff-index --cached --name-only '*",
    ] {
        let mut w = World::copy_of(&template);
        fs::remove_dir_all(&w.data).unwrap();
        open_failing(&w.s, &w.main, glob, 50);
        if glob.contains("checkout") {
            assert!(!w.data.exists());
            open_failing(&w.s, &w.main, glob, 60);
        }
        let reports = w.assert_kept(glob, &[1, 2, 3, 4]);
        assert!(
            !reports
                .iter()
                .any(|r| matches!(r, StoreError::ForeignEdit { .. })),
            "{glob}: {reports:?}"
        );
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
    let ways: [(&str, Act); 4] = [
        ("intent lost", |_| {}),
        ("index lost", |w| fs::remove_file(&w.index).unwrap()),
        ("index broken", |w| fs::write(&w.index, "junk").unwrap()),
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

/// DATA-19: git cannot give back the seal object of an item. The branch tree still names the seal,
/// so a file staged in the item goes to quarantine as with the object there.
#[test]
fn item_with_an_empty_seal_object_is_still_sealed() {
    let (w, mut a) = World::running();
    let mut done = item(9);
    done.status = Status::Done;
    a.create(&done, Millis(50)).unwrap();
    a.commit(Millis(51)).unwrap();
    drop(a);
    fs::write(w.data.join(rel(9)).join("extra.txt"), "added\n").unwrap();
    w.git(&w.data, &["add", "-A"]);
    fs::write(object(&w, &format!("{}/seal", rel(9))), "").unwrap();
    let mut a = open(&w.s, &w.main, 60).unwrap().0;
    a.commit(Millis(61)).unwrap();
    let check = a.seal_check(done.id, Millis(62)).unwrap().0;
    assert_eq!(check, SealCheck::Match);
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

/// The same when no quarantine file can be written: the lines are never only in memory,
/// also when index and branch agree after a `git reset`.
#[cfg(unix)]
#[test]
fn quarantine_lines_survive_a_failed_write() {
    use std::os::unix::fs::PermissionsExt;
    let template = World::template();
    for reset in [false, true] {
        let w = World::copy_of(&template);
        fs::write(w.data.join("alice/by-hand.txt"), "by hand\n").unwrap();
        open(&w.s, &w.main, 50).unwrap();
        let man = w.data.join("alice/quarantine.jsonl");
        let lines = fs::read_to_string(&man).unwrap();
        if reset {
            w.git(&w.data, &["reset", "-q"]);
        } else {
            fs::remove_file(&w.index).unwrap();
        }
        let dir = w.data.join("alice/quarantine");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
        let _ = open(&w.s, &w.main, 60);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(on_disk(&w.data, &lines), "{reset}: after the failed write");
        let (mut a, reports) = open(&w.s, &w.main, 70).unwrap();
        a.commit(Millis(71)).unwrap();
        assert!(on_disk(&w.data, &lines), "{reset}: {reports:?}");
    }
}

/// B sealed item 1 and the branch has it. A's late thread in it is in no commit.
#[cfg(unix)]
fn late_for_a_seal() -> (World, PathBuf) {
    let (mut w, mut a) = World::running();
    let mut it = a.load(rules::id(1)).unwrap();
    post(&mut it, LATE, 10_000);
    a.save(&it, Millis(10_000)).unwrap();
    drop(a);
    let mut threads = fs::read_dir(w.data.join(rel(1)).join("threads")).unwrap();
    let late = threads.next().unwrap().unwrap().path();
    let mut it = w.b.load(rules::id(1)).unwrap();
    it.title = "from b".into();
    it.status = Status::Done;
    w.b.save(&it, Millis(20_000)).unwrap();
    w.b.sync(Millis(20_001)).unwrap();
    w.move_to_merge();
    (w, late)
}

/// DATA-6: cut in the join, then cut again while the next scan quarantines a file: the blobs the
/// join put in the index are not taken for deletions.
#[cfg(unix)]
#[test]
fn two_cuts_in_a_row_keep_the_quarantine() {
    for on_disk in [true, false] {
        for first in ["*' ls-files '*' -m '*", "*' checkout-index '*"] {
            for second in ["*' update-index '*", "*' checkout-index '*"] {
                let (mut w, late) = late_for_a_seal();
                if !on_disk {
                    fs::remove_file(&late).unwrap(); // only the index has it
                }
                open_failing(&w.s, &w.main, first, 35_000);
                fs::write(w.data.join("alice/by-hand.txt"), "by hand\n").unwrap();
                open_failing(&w.s, &w.main, second, 36_000);
                let name = format!("{on_disk} {first} {second}");
                assert_sealed(&mut w, &name, &late);
            }
        }
    }
}

/// Any file of the data folder holds `text`.
#[cfg(unix)]
fn on_disk(dir: &Path, text: &str) -> bool {
    fs::read_dir(dir).unwrap().any(|e| {
        let p = e.unwrap().path();
        if p.is_dir() {
            on_disk(&p, text)
        } else {
            String::from_utf8_lossy(&fs::read(p).unwrap()).contains(text)
        }
    })
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.path().is_dir() {
            copy_dir(&e.path(), &to.join(e.file_name()));
        } else {
            fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

/// A saves item 4 once more, not committed.
fn newer_title(w: &World) {
    let mut a = open(&w.s, &w.main, 55).unwrap().0;
    let mut it = a.load(rules::id(4)).unwrap();
    it.title = "newer title".into();
    a.save(&it, Millis(60_000)).unwrap();
}

/// DATA-7: the git dir comes back from a copy made while a repair was cut, and the data folder has
/// newer files.
#[cfg(unix)]
#[test]
fn git_dir_of_a_cut_repair_put_back_keeps_newer_files() {
    let mut w = World::new();
    fs::remove_dir_all(&w.data).unwrap();
    open_failing(&w.s, &w.main, "*' checkout-index '*", 50);
    let (git, copy) = (w.main.join(".git"), w.s.root.join("git-copy"));
    copy_dir(&git, &copy);
    newer_title(&w);
    fs::remove_dir_all(&git).unwrap();
    copy_dir(&copy, &git);
    let reports = w.assert_kept("git dir put back", &[1, 2, 3, 4]);
    assert!(on_disk(&w.data, "newer title"), "{reports:?}");
    let edit = |r: &StoreError| matches!(r, StoreError::ForeignEdit { item, .. } if *item == Some(rules::id(4)));
    assert!(reports.iter().any(edit), "{reports:?}");
}

/// DATA-7: a `pending.index` beside a newer write changes nothing, with and without the folder.
#[test]
fn old_pending_index_does_not_replace_a_newer_write() {
    let template = World::template();
    for gone in [false, true] {
        let mut w = World::copy_of(&template);
        fs::copy(&w.index, w.main.join(".git/pernix/pending.index")).unwrap();
        let saved = w.s.root.join("saved");
        fs::rename(w.main.join(".git/pernix/pending.index"), &saved).unwrap();
        newer_title(&w);
        fs::rename(&saved, w.main.join(".git/pernix/pending.index")).unwrap();
        if gone {
            fs::remove_dir_all(&w.data).unwrap();
        }
        let reports = w.assert_kept("old pending index", &[1, 2, 3, 4]);
        let it = w.b.load(rules::id(4)).unwrap();
        assert_eq!(&*it.title, "newer title", "{gone}: {reports:?}");
    }
}

/// DATA-7: a repair is cut, then the user puts the folder back with a hand edit in it.
#[cfg(unix)]
#[test]
fn folder_put_back_after_a_cut_repair_keeps_its_hand_edit() {
    let mut w = World::new();
    let trash = w.s.root.join("trash");
    fs::rename(&w.data, &trash).unwrap();
    open_failing(&w.s, &w.main, "*' checkout-index '*", 50);
    let md = trash.join(rel(4)).join("item.md");
    let text = fs::read_to_string(&md).unwrap();
    fs::write(&md, format!("{text}\nby hand\n")).unwrap();
    let _ = fs::remove_dir_all(&w.data);
    fs::rename(&trash, &w.data).unwrap();
    let reports = w.assert_kept("folder put back", &[1, 2, 3, 4]);
    assert!(on_disk(&w.data, "\nby hand\n"), "{reports:?}");
    let edit = |r: &StoreError| matches!(r, StoreError::ForeignEdit { item, .. } if *item == Some(rules::id(4)));
    assert!(reports.iter().any(edit), "{reports:?}");
}

/// DATA-8: `git gc` between a cut repair and the next open does not take the pending writes.
#[cfg(unix)]
#[test]
fn gc_after_a_cut_repair_keeps_the_pending_item() {
    let template = World::template();
    for glob in ["*' checkout-index '*", "*' worktree repair '*"] {
        let mut w = World::copy_of(&template);
        fs::remove_dir_all(&w.data).unwrap();
        open_failing(&w.s, &w.main, glob, 50);
        w.git(&w.main, &["gc", "-q", "--prune=now"]);
        w.assert_kept(glob, &[1, 2, 3, 4]);
    }
}

/// The object file of the blob that the index has at `path`, made writable: git makes objects read-only, which
/// stops a change on Windows.
fn object(w: &World, path: &str) -> PathBuf {
    let oid = w.git(&w.data, &["rev-parse", &format!(":{path}")]);
    let object = w.main.join(".git/objects").join(&oid[..2]).join(&oid[2..]);
    let mut p = fs::metadata(&object).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    p.set_readonly(false);
    fs::set_permissions(&object, p).unwrap();
    object
}

/// Git cannot give back the object of an uncommitted write: the repo stays closed and the index is
/// the same byte for byte. Once the object is back, every item is on the board.
fn closed_until_the_object_is_back(fault: &str, spoil: fn(&Path)) {
    let template = World::template();
    for gone in [false, true] {
        let name = format!("{fault}, folder gone: {gone}");
        let mut w = World::copy_of(&template);
        let at = object(&w, &format!("{}/item.md", rel(4)));
        if gone {
            fs::remove_dir_all(&w.data).unwrap();
        }
        let (bytes, index) = (fs::read(&at).unwrap(), fs::read(&w.index).unwrap());
        spoil(&at);
        for now in [50, 60] {
            let e = open(&w.s, &w.main, now).map(|(_, r)| r).expect_err(&name);
            assert!(matches!(e, StoreError::Git { .. }), "{name}: {e:?}");
            assert_eq!(fs::read(&w.index).unwrap(), index, "{name}: index");
            assert_eq!(w.data.exists(), !gone, "{name}");
        }
        let _ = fs::remove_file(&at);
        fs::write(&at, bytes).unwrap();
        let reports = w.assert_kept(&name, &[1, 2, 3, 4]);
        let repaired = |r: &StoreError| matches!(r, StoreError::WorktreeRepaired { .. });
        assert!(reports.iter().all(repaired), "{name}: {reports:?}");
    }
}

#[test]
fn missing_object_keeps_the_repo_closed() {
    closed_until_the_object_is_back("missing", |at| fs::remove_file(at).unwrap());
}

#[test]
fn empty_object_keeps_the_repo_closed() {
    closed_until_the_object_is_back("empty", |at| fs::write(at, b"").unwrap());
}

#[cfg(unix)]
#[test]
fn unreadable_object_keeps_the_repo_closed() {
    use std::os::unix::fs::PermissionsExt;
    closed_until_the_object_is_back("unreadable", |at| {
        fs::set_permissions(at, fs::Permissions::from_mode(0o000)).unwrap();
    });
}

/// DATA-13: git hits a write limit and leaves a half written file. The next open gives the whole
/// file back, in each place that checks files out: the folder repair, the scan and the join.
#[cfg(unix)]
#[test]
fn half_written_file_is_whole_after_the_next_open() {
    let limited = r#"(trap '' XFSZ; ulimit -f 8; "$git" "$@")"#;
    for place in ["repair", "scan", "join"] {
        let (mut w, mut a) = World::running();
        let n = if place == "join" { 3 } else { 4 };
        let repo = if n == 3 { &mut w.b } else { &mut a };
        let mut it = repo.load(rules::id(n)).unwrap();
        post(&mut it, &"long post ".repeat(2_000), 9_000);
        repo.save(&it, Millis(9_000)).unwrap();
        let threads = repo.item_dir(it.id).unwrap().join("threads");
        let log = fs::read_dir(threads).unwrap().next().unwrap().unwrap();
        let whole = fs::read(log.path()).unwrap();
        let log = Path::new(&rel(n)).join("threads").join(log.file_name());
        drop(a);
        let mut at = w.data.clone();
        match place {
            "repair" => {
                fs::remove_dir_all(&w.data).unwrap();
                at = w.main.join(".~pxdata").join(w.data.file_name().unwrap());
            }
            "scan" => fs::remove_dir_all(w.data.join(rel(4))).unwrap(),
            _ => {
                w.b.sync(Millis(9_001)).unwrap();
                w.move_to_merge();
            }
        }
        let glob = "*' checkout-index '*";
        open_failing_after(&w.s, &w.main, glob, limited, 10_000);
        let half = fs::read(at.join(&log)).unwrap().len();
        assert!(half > 0 && half < whole.len(), "{place}: {half}");
        let reports = w.assert_kept(place, &[1, 2, 3, 4]);
        assert_eq!(fs::read(w.data.join(&log)).unwrap(), whole, "{place}");
        assert_eq!(w.b.load(it.id).unwrap().threads.len(), 1, "{reports:?}");
    }
}

/// A save was killed before git had its files, then the branch moved, then the join was cut: the
/// older files on disk do not go over the joined index.
#[cfg(unix)]
#[test]
fn cut_join_after_a_cut_save_keeps_the_branch_edit() {
    let (mut w, mut a) = World::running();
    let mut it = a.load(rules::id(1)).unwrap();
    it.title = "from a".into();
    a.save(&it, Millis(40_000)).unwrap();
    let before = w.s.root.join("before-save");
    fs::copy(&w.index, &before).unwrap();
    let mut it = a.load(rules::id(1)).unwrap();
    it.title = "again from a".into();
    a.save(&it, Millis(41_000)).unwrap();
    drop(a);
    fs::copy(&before, &w.index).unwrap();
    fs::write(w.main.join(".git/pernix/intent"), format!("{}\0", rel(1))).unwrap();
    let mut it = w.b.load(rules::id(1)).unwrap();
    post(&mut it, "post of b", 50_000);
    it.title = "from b".into();
    w.b.save(&it, Millis(50_000)).unwrap();
    w.b.sync(Millis(50_001)).unwrap();
    w.move_to_merge();
    open_failing(&w.s, &w.main, "*' ls-files '*' -m '*", 60_000);
    let reports = w.assert_kept("cut save, cut join", &[1, 2, 3, 4]);
    let it = w.b.load(rules::id(1)).unwrap();
    assert_eq!(&*it.title, "from b", "{reports:?}");
    assert!(format!("{:?}", it.history).contains("again from a"));
}

/// A restore that was killed after its writes wins over the record of a join in the same item.
#[test]
fn killed_restore_wins_over_a_join_record() {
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
    let sealed = s.ok(&main, &["rev-parse", "pernix"]);
    fs::write(dir.join("extra.txt"), "added\n").unwrap();
    fs::write(dir.join("state.json"), "{}\n").unwrap();
    s.ok(&data, &["add", "-A"]);
    s.ok(&data, &["commit", "-q", "-m", "tamper"]);
    let pernix = main.join(".git/pernix");
    let intent = format!("{}\0:restore {}\0", rel(9), sealed.trim());
    fs::write(pernix.join("intent"), intent).unwrap();
    fs::write(pernix.join("join-intent"), format!("\0{}\0", rel(9))).unwrap();
    let (mut a, reports) = open(&s, &main, 10).unwrap();
    assert!(reports.is_empty(), "{reports:?}");
    a.commit(Millis(11)).unwrap();
    let check = a.seal_check(done.id, Millis(12)).unwrap().0;
    assert_eq!(check, SealCheck::Match);
    assert!(!dir.join("extra.txt").exists());
}

/// A root file that someone staged by hand is taken, as when nothing is behind.
#[test]
fn staged_root_file_is_kept_by_a_join() {
    let mut w = World::new();
    let notes = w.data.join(".gitattributes");
    let text = fs::read_to_string(&notes).unwrap() + "# by hand\n";
    fs::write(&notes, &text).unwrap();
    w.git(&w.data, &["add", ".gitattributes"]);
    w.git(&w.data, &["rm", "-rq", "--cached", &rel(1)]);
    let reports = w.assert_kept("root file", &[1, 2, 3, 4]);
    assert!(joined(&reports), "{reports:?}");
    let kept = w.git(&w.main, &["show", "pernix:.gitattributes"]);
    assert_eq!(kept, text.trim_end(), "{reports:?}");
}

/// `state.json` on disk is taken only with a newer `item.md`: alone it is a hand edit.
#[test]
fn state_on_disk_is_taken_only_with_a_newer_item() {
    for with_item in [true, false] {
        let (mut w, mut a) = World::running();
        let state = w.data.join(rel(1)).join("state.json");
        let mut it = a.load(rules::id(1)).unwrap();
        it.title = "from a".into();
        a.save(&it, Millis(8_500)).unwrap();
        a.commit(Millis(8_501)).unwrap();
        let old = fs::read(&state).unwrap();
        let mut it = a.load(rules::id(1)).unwrap();
        post(&mut it, LATE, 9_000);
        it.review.rejections = 1;
        a.save(&it, Millis(9_000)).unwrap();
        drop(a);
        let new = fs::read(&state).unwrap();
        assert_ne!(new, old);
        if with_item {
            // The index is from before the commit, the files on disk are newer than both.
            fs::copy(&w.old_index, &w.index).unwrap();
        } else {
            fs::write(&state, &old).unwrap();
            w.git(
                &w.data,
                &["rm", "-q", "--cached", &format!("{}/item.md", rel(1))],
            );
            w.git(&w.data, &["add", &format!("{}/item.md", rel(1))]);
            let threads = w.git(
                &w.data,
                &[
                    "ls-tree",
                    "-r",
                    "--name-only",
                    "pernix",
                    &format!("{}/", rel(1)),
                ],
            );
            let log = threads.lines().find(|l| l.ends_with(".jsonl")).unwrap();
            w.git(&w.data, &["rm", "-q", "--cached", log]);
        }
        let reports = w.assert_kept("state", &[1, 2, 3, 4]);
        assert!(joined(&reports), "{with_item}: {reports:?}");
        assert_eq!(fs::read(&state).unwrap(), new, "{with_item}: {reports:?}");
    }
}

/// The join brings a newer schema marker: the open repo refuses writes at once.
#[test]
fn join_with_a_newer_schema_stops_writes() {
    let w = World::new();
    let dir = w.main.join("../newer");
    let add = ["worktree", "add", "-q", "--detach", "../newer", "pernix"];
    w.git(&w.main, &add);
    fs::write(dir.join("pernix.toml"), "schema = 2\n").unwrap();
    w.git(&dir, &["commit", "-qam", "newer"]);
    let new = w.git(&dir, &["rev-parse", "HEAD"]);
    w.git(&w.main, &["update-ref", "refs/heads/pernix", &new]);
    let (a, reports) = open(&w.s, &w.main, 50).unwrap();
    assert!(joined(&reports), "{reports:?}");
    assert!(!a.is_writable());
}

/// A quarantine write was cut and its save intent is gone, then the index is lost: the scan does
/// not delete the blob as a foreign file of its own content.
#[cfg(unix)]
#[test]
fn cut_quarantine_write_keeps_its_blob() {
    let w = World::new();
    fs::write(w.data.join("alice/by-hand.txt"), "by hand\n").unwrap();
    open_failing(&w.s, &w.main, "*' update-index '*", 50);
    fs::remove_file(w.main.join(".git/pernix/intent")).unwrap();
    for now in [60, 70] {
        let reports = open(&w.s, &w.main, now).unwrap().1;
        assert!(
            on_disk(&w.data.join("alice/quarantine"), "by hand\n"),
            "{now}: {reports:?}"
        );
        fs::remove_file(&w.index).unwrap();
    }
}

/// The index is lost and the join is cut, which leaves an index without the schema marker. Then
/// the folder is deleted: the repo still opens, with every item of the branch.
#[cfg(unix)]
#[test]
fn index_lost_then_folder_gone_opens() {
    let mut w = World::new();
    fs::remove_file(&w.index).unwrap();
    open_failing(&w.s, &w.main, "*' ls-tree '*", 50);
    open_failing(&w.s, &w.main, "*' read-tree '*", 60);
    fs::remove_dir_all(&w.data).unwrap();
    w.assert_kept("index and folder", &[1, 2, 3]);
}

/// An old save intent beside older files: they do not replace a newer write in the index.
#[test]
fn old_save_intent_does_not_stage_older_files() {
    let (mut w, mut a) = World::running();
    let older = w.s.root.join("older");
    copy_dir(&w.data.join(rel(4)), &older);
    let mut it = a.load(rules::id(4)).unwrap();
    post(&mut it, LATE, 9_000);
    it.title = "newer title".into();
    a.save(&it, Millis(9_000)).unwrap();
    drop(a);
    fs::remove_dir_all(w.data.join(rel(4))).unwrap();
    copy_dir(&older, &w.data.join(rel(4)));
    let intent = w.main.join(".git/pernix/intent");
    fs::write(intent, format!("{}\0", rel(4))).unwrap();
    let reports = w.assert_kept("old intent", &[1, 2, 3, 4]);
    let it = w.b.load(rules::id(4)).unwrap();
    assert_eq!(&*it.title, "newer title", "{reports:?}");
    assert_eq!(it.threads.len(), 1, "{reports:?}");
    let edit = |r: &StoreError| matches!(r, StoreError::ForeignEdit { item, .. } if *item == Some(rules::id(4)));
    assert!(reports.iter().any(edit), "{reports:?}");
}
