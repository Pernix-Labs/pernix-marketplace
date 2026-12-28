//! R9 commit, R12 seal, R13 foreign edits and recovery, through `Repo`.

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::text::{parse_agent_name, parse_handle, parse_idem_key, parse_machine_name};
use pernix_model::wire::{WaitKind, WaitRole};
use pernix_model::{Item, ItemType, Millis, SealCheck, StartBlockedLine, Status};
use pernix_store::testing::{load_dir, save_dir};
use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts, StoreError};
use support::testutil::Scratch;

struct Policy(bool);
impl PushPolicy for Policy {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        self.0
    }
}

fn open_with(s: &Scratch, main: &Path, push: bool, now: i64) -> (Repo, Vec<StoreError>) {
    let (clear, set) = s.env();
    let o = RepoOpts {
        path: main,
        login: Some("alice"),
        own_logins: &[],
        policy: &Policy(push),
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

fn open(s: &Scratch, main: &Path) -> (Repo, Vec<StoreError>) {
    open_with(s, main, false, 0)
}

fn item(n: u8) -> Item {
    let mut i = rules::fixture(ItemType::Spec, Status::Planned);
    i.id = rules::id(n);
    i
}

fn md(repo: &Repo, it: &Item) -> PathBuf {
    repo.item_dir(it.id).unwrap().join("item.md")
}

fn tree(s: &Scratch, main: &Path) -> String {
    s.ok(main, &["ls-tree", "-r", "--name-only", "pernix"])
}

/// Repo with items 1 (open) and 2 (open) committed.
fn setup(s: &Scratch) -> (PathBuf, Repo, Item, Item) {
    let main = s.repo("r");
    let (mut repo, _) = open(s, &main);
    let (a, b) = (item(1), item(2));
    repo.create(&a, Millis(10)).unwrap();
    repo.create(&b, Millis(10)).unwrap();
    repo.commit(Millis(10)).unwrap();
    (main, repo, a, b)
}

/// Makes `it` pending again so the next commit runs (and scans).
fn touch(repo: &mut Repo, it: &mut Item, title: &str, now: i64) {
    it.title = title.into();
    repo.save(it, Millis(now)).unwrap();
}

#[test]
fn commit_due_debounces_and_clears() {
    let s = Scratch::new();
    let main = s.repo("r");
    let (mut repo, _) = open(&s, &main);
    let due = repo.due();
    assert_eq!((due.commit, due.push, due.fetch), (None, None, Millis(0)));
    let mut it = item(1);
    repo.create(&it, Millis(10)).unwrap();
    assert_eq!(repo.due().commit, Some(Millis(2_010)));
    touch(&mut repo, &mut it, "second", 500);
    assert_eq!(repo.due().commit, Some(Millis(2_500)));
    repo.save(&it, Millis(900)).unwrap(); // unchanged: no write, due stays
    assert_eq!(repo.due().commit, Some(Millis(2_500)));
    let out = repo.commit(Millis(2_500)).unwrap();
    assert!(out.reports.is_empty(), "{:?}", out.reports);
    assert_eq!(repo.due().commit, None);
    assert_eq!(repo.due().push, None); // no origin
    assert_eq!(s.ok(repo.data_dir(), &["status", "--porcelain"]), "");
    assert_eq!(repo.load(it.id).unwrap(), it);
}

#[test]
fn push_due_after_commit_when_policy_allows() {
    let s = Scratch::new();
    let main = s.repo("r");
    let bare = s.bare("remote.git");
    s.ok(&main, &["remote", "add", "origin", bare.to_str().unwrap()]);
    let (mut repo, _) = open_with(&s, &main, true, 0);
    let mut it = item(1);
    repo.create(&it, Millis(10)).unwrap();
    repo.commit(Millis(2_010)).unwrap();
    // The unpushed bootstrap commit set it at open (now 0 + 60 s); commits keep the earlier time.
    assert_eq!(repo.due().push, Some(Millis(60_000)));
    touch(&mut repo, &mut it, "later", 3_000);
    repo.commit(Millis(5_000)).unwrap();
    assert_eq!(repo.due().push, Some(Millis(60_000)));
    drop(repo);
    let (mut denied, _) = open_with(&s, &main, false, 0);
    touch(&mut denied, &mut it, "denied", 10);
    denied.commit(Millis(2_010)).unwrap();
    assert_eq!(denied.due().push, None);
}

#[test]
fn commit_message_trailer_and_unsigned() {
    let s = Scratch::new();
    let main = s.repo("r");
    s.ok(&main, &["config", "commit.gpgSign", "true"]);
    let nogpg = s.root.join("no-gpg");
    s.ok(&main, &["config", "gpg.program", nogpg.to_str().unwrap()]);
    let (mut repo, _) = open(&s, &main);
    let it = item(1);
    repo.create(&it, Millis(10)).unwrap();
    repo.commit(Millis(2_010)).unwrap();
    let msg = s.ok(&main, &["log", "-1", "--format=%B", "pernix"]);
    assert_eq!(
        msg,
        format!("pernix: save {} [skip ci]\n\nPernix-Store: 1\n\n", it.id)
    );
    let trailer = s.ok(
        &main,
        &[
            "log",
            "-1",
            "--format=%(trailers:key=Pernix-Store,valueonly)",
            "pernix",
        ],
    );
    assert_eq!(trailer.trim(), "1");
    assert!(
        !s.ok(&main, &["cat-file", "commit", "pernix"])
            .contains("gpgsig")
    );
    assert_eq!(s.ok(&main, &["rev-list", "--count", "pernix"]), "2\n");
    // Main checkout untouched (R9.5).
    assert_eq!(s.ok(&main, &["status", "--porcelain"]), "");
    assert_eq!(
        s.ok(&main, &["rev-parse", "--abbrev-ref", "HEAD"]),
        "main\n"
    );
}

#[test]
fn hooks_never_run() {
    let s = Scratch::new();
    let main = s.repo("r");
    let custom = s.root.join("hooks");
    let default = main.join(".git/hooks");
    for dir in [&custom, &default] {
        fs::create_dir_all(dir).unwrap();
        for name in [
            "pre-commit",
            "commit-msg",
            "post-commit",
            "post-checkout",
            "post-index-change",
            "reference-transaction",
        ] {
            let hook = dir.join(name);
            fs::write(&hook, "#!/bin/sh\ntouch \"$0.ran\"\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
    }
    let ran = |dir: &Path| {
        fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().ends_with(".ran"))
    };
    // Sanity: the hooks do run for the user's own git.
    s.ok(&main, &["commit", "-q", "--allow-empty", "-m", "probe"]);
    assert!(ran(&default));
    for e in fs::read_dir(&default).unwrap().filter_map(Result::ok) {
        if e.file_name().to_string_lossy().ends_with(".ran") {
            fs::remove_file(e.path()).unwrap();
        }
    }
    let (mut repo, _) = open(&s, &main);
    s.ok(
        &main,
        &["config", "core.hooksPath", custom.to_str().unwrap()],
    );
    let it = item(1);
    repo.create(&it, Millis(10)).unwrap();
    repo.commit(Millis(2_010)).unwrap();
    assert!(tree(&s, &main).contains("item.md"));
    assert!(!ran(&custom) && !ran(&default));
}

#[test]
fn identity_unset_keeps_pending() {
    let s = Scratch::new();
    let main = s.repo("r");
    let (mut repo, _) = open(&s, &main);
    s.ok(&main, &["config", "--unset", "user.email"]);
    let it = item(1);
    repo.create(&it, Millis(10)).unwrap();
    assert_eq!(repo.commit(Millis(2_010)), Err(StoreError::IdentityUnset));
    assert_eq!(repo.due().commit, Some(Millis(2_010)));
    assert!(!tree(&s, &main).contains("item.md"));
    s.ok(&main, &["config", "user.email", "scratch@example.invalid"]);
    repo.commit(Millis(3_000)).unwrap();
    assert!(tree(&s, &main).contains("item.md"));
}

#[test]
fn sealing_save_then_sealed_and_seal_check() {
    let s = Scratch::new();
    let (main, mut repo, mut a, b) = setup(&s);
    assert_eq!(
        repo.seal_check(b.id, Millis(7)),
        Ok((SealCheck::Match, Millis(7)))
    );
    a.status = Status::Done;
    repo.save(&a, Millis(20)).unwrap();
    repo.commit(Millis(2_020)).unwrap();
    assert!(tree(&s, &main).contains(&format!("{}/seal", a.id)));
    assert_eq!(
        repo.seal_check(a.id, Millis(8)),
        Ok((SealCheck::Match, Millis(8)))
    );
    let before = fs::read(md(&repo, &a)).unwrap();
    a.title = "late".into();
    assert_eq!(
        repo.save(&a, Millis(30)),
        Err(StoreError::Sealed { item: a.id })
    );
    assert_eq!(fs::read(md(&repo, &a)).unwrap(), before);
    assert_eq!(repo.due().commit, None);
    let dir = repo.item_dir(a.id).unwrap();
    fs::write(dir.join("extra.txt"), "x").unwrap();
    assert_eq!(
        repo.seal_check(a.id, Millis(9)).unwrap().0,
        SealCheck::Mismatch
    );
    fs::remove_file(dir.join("extra.txt")).unwrap();
    fs::remove_file(dir.join("seal")).unwrap();
    assert_eq!(
        repo.seal_check(a.id, Millis(9)).unwrap().0,
        SealCheck::Mismatch
    );
}

#[test]
fn hand_edit_added_and_deleted_files_are_quarantined_and_restored() {
    let s = Scratch::new();
    let (main, mut repo, a, mut b) = setup(&s);
    let dir = repo.item_dir(a.id).unwrap();
    let store_md = fs::read(dir.join("item.md")).unwrap();
    fs::write(dir.join("item.md"), "hand edit\n").unwrap();
    fs::write(dir.join("notes.txt"), "added by hand\n").unwrap();
    let bdir = repo.item_dir(b.id).unwrap();
    let b_md = fs::read(bdir.join("item.md")).unwrap();
    fs::remove_file(bdir.join("item.md")).unwrap();
    // A save of an unrelated item is what makes the next commit run.
    let mut c = item(3);
    repo.create(&c, Millis(20)).unwrap();
    let out = repo.commit(Millis(2_020)).unwrap();
    let rel = |id: &pernix_model::ItemId, f: &str| PathBuf::from(format!("alice/items/{id}/{f}"));
    let want = [
        StoreError::ForeignEdit {
            item: Some(a.id),
            paths: [rel(&a.id, "item.md"), rel(&a.id, "notes.txt")].into(),
            kept: Some(repo.data_dir().join("alice/quarantine").into()),
            off_board: false,
        },
        StoreError::ForeignEdit {
            item: Some(b.id),
            paths: [rel(&b.id, "item.md")].into(),
            kept: None, // only a deletion
            off_board: false,
        },
    ];
    assert_eq!(out.reports.len(), 2, "{:?}", out.reports);
    assert!(
        want.iter().all(|w| out.reports.contains(w)),
        "{:?}",
        out.reports
    );
    assert_eq!(fs::read(dir.join("item.md")).unwrap(), store_md);
    assert!(!dir.join("notes.txt").exists());
    assert_eq!(fs::read(bdir.join("item.md")).unwrap(), b_md);
    let t = tree(&s, &main);
    assert_eq!(t.matches("alice/quarantine/").count(), 2, "{t}");
    assert!(t.contains("alice/quarantine.jsonl"));
    let manifest = fs::read_to_string(repo.data_dir().join("alice/quarantine.jsonl")).unwrap();
    assert_eq!(manifest.matches("\"why\":\"foreign-edit\"").count(), 2);
    assert_eq!(s.ok(repo.data_dir(), &["status", "--porcelain"]), "");
    assert_eq!(repo.load(a.id).unwrap(), a);
    touch(&mut repo, &mut c, "again", 3_000);
    assert!(repo.commit(Millis(5_000)).unwrap().reports.is_empty());
    touch(&mut repo, &mut b, "b2", 6_000);
    assert_eq!(repo.load(b.id).unwrap(), b);
}

#[test]
fn hand_edit_inside_commit_window_restores_store_write() {
    let s = Scratch::new();
    let (_main, mut repo, mut a, _b) = setup(&s);
    touch(&mut repo, &mut a, "store wrote this", 20);
    let saved = fs::read(md(&repo, &a)).unwrap();
    fs::write(md(&repo, &a), "hand edit\n").unwrap();
    let out = repo.commit(Millis(2_020)).unwrap();
    assert!(
        matches!(&out.reports[..], [StoreError::ForeignEdit { item: Some(id), .. }] if *id == a.id),
        "{:?}",
        out.reports
    );
    assert_eq!(fs::read(md(&repo, &a)).unwrap(), saved);
    assert_eq!(repo.load(a.id).unwrap(), a);
    assert_eq!(s.ok(repo.data_dir(), &["status", "--porcelain"]), "");
}

/// A save that fails after its files are written is finished by the next save of another item.
#[test]
fn save_after_a_failed_save_keeps_both() {
    let s = Scratch::new();
    let (_main, mut repo, mut a, mut b) = setup(&s);
    let args = ["rev-parse", "--path-format=absolute", "--git-path", "index"];
    let lock = format!("{}.lock", s.ok(repo.data_dir(), &args).trim_end());
    fs::create_dir(&lock).unwrap(); // a folder: never cleared as a stale lock
    a.title = "first".into();
    repo.save(&a, Millis(20)).unwrap_err();
    fs::remove_dir(&lock).unwrap();
    touch(&mut repo, &mut b, "second", 30);
    let out = repo.commit(Millis(2_030)).unwrap();
    assert!(out.reports.is_empty(), "{:?}", out.reports);
    assert_eq!(repo.load(a.id).unwrap(), a);
    assert_eq!(repo.load(b.id).unwrap(), b);
}

#[test]
fn sealed_item_edit_is_left_and_reported_tampered() {
    let s = Scratch::new();
    let (_main, mut repo, mut a, mut b) = setup(&s);
    a.status = Status::Done;
    repo.save(&a, Millis(20)).unwrap();
    repo.commit(Millis(2_020)).unwrap();
    let dir = repo.item_dir(a.id).unwrap();
    fs::write(dir.join("item.md"), "hand edit\n").unwrap();
    fs::write(dir.join("extra.txt"), "added\n").unwrap();
    touch(&mut repo, &mut b, "b2", 3_000);
    let out = repo.commit(Millis(5_000)).unwrap();
    assert_eq!(out.reports, vec![StoreError::Tampered { item: a.id }]);
    assert_eq!(
        fs::read_to_string(dir.join("item.md")).unwrap(),
        "hand edit\n"
    );
    assert!(dir.join("extra.txt").exists());
    assert_eq!(
        repo.seal_check(a.id, Millis(1)).unwrap().0,
        SealCheck::Mismatch
    );
}

#[test]
fn temp_files_are_deleted_at_open() {
    let s = Scratch::new();
    let (main, repo, a, _b) = setup(&s);
    let dir = repo.item_dir(a.id).unwrap();
    let data = repo.data_dir().to_path_buf();
    drop(repo);
    fs::write(dir.join(".~pxitem.md"), "torn").unwrap();
    fs::write(data.join(".~pxroot"), "torn").unwrap();
    let (repo, reports) = open(&s, &main);
    assert!(reports.is_empty(), "{reports:?}");
    assert!(!dir.join(".~pxitem.md").exists() && !data.join(".~pxroot").exists());
    assert_eq!(repo.due().commit, None);
}

#[test]
fn leftover_save_intent_is_completed_not_quarantined() {
    let s = Scratch::new();
    let (main, repo, mut a, _b) = setup(&s);
    let dir = repo.item_dir(a.id).unwrap();
    drop(repo);
    // A save killed after its renames, before `update-index`.
    let (_, mut p) = load_dir(&dir, &mut Vec::new()).unwrap();
    a.title = "written before the kill".into();
    let staging = s.root.join("staging");
    save_dir(
        &dir,
        &a,
        &mut p,
        &staging,
        Millis(20),
        &mut Vec::new(),
        None,
    )
    .unwrap();
    fs::write(
        main.join(".git/pernix/intent"),
        format!("alice/items/{}\0", a.id),
    )
    .unwrap();
    let (mut repo, reports) = open_with(&s, &main, false, 100);
    assert!(reports.is_empty(), "{reports:?}");
    assert!(!main.join(".git/pernix/intent").exists());
    assert_eq!(repo.due().commit, Some(Millis(100)));
    assert!(repo.commit(Millis(100)).unwrap().reports.is_empty());
    assert_eq!(s.ok(repo.data_dir(), &["status", "--porcelain"]), "");
    assert_eq!(repo.load(a.id).unwrap(), a);
    assert!(!tree(&s, &main).contains("quarantine"));
}

/// F3: a save refused as `Sealed` leaves no intent that would stage hand edits.
#[test]
fn sealed_save_leaves_no_intent_for_hand_edits() {
    let s = Scratch::new();
    let (main, mut repo, mut a, _b) = setup(&s);
    a.status = Status::Done;
    repo.save(&a, Millis(20)).unwrap();
    repo.commit(Millis(2_020)).unwrap();
    let dir = repo.item_dir(a.id).unwrap();
    fs::write(dir.join("extra.txt"), "x").unwrap();
    a.title = "late".into();
    assert_eq!(
        repo.save(&a, Millis(30)),
        Err(StoreError::Sealed { item: a.id })
    );
    drop(repo);
    let (mut repo, _) = open(&s, &main);
    repo.create(&item(3), Millis(40)).unwrap();
    repo.commit(Millis(2_040)).unwrap();
    assert!(!tree(&s, &main).contains("extra.txt"));
}

/// F3: a save failing before any rename removes its intent.
#[test]
fn failed_save_before_rename_leaves_no_intent() {
    let s = Scratch::new();
    let (main, mut repo, a, _b) = setup(&s);
    let mut bad = repo.load(a.id).unwrap();
    bad.assignee = pernix_model::Assignee::Agent(99); // no such actor: render fails
    let dir = repo.item_dir(a.id).unwrap();
    fs::write(dir.join("notes.txt"), "hand\n").unwrap();
    assert!(matches!(
        repo.save(&bad, Millis(20)),
        Err(StoreError::Corrupt { .. })
    ));
    drop(repo);
    let (mut repo, reports) = open(&s, &main);
    assert!(
        reports
            .iter()
            .any(|r| matches!(r, StoreError::ForeignEdit { item: Some(i), .. } if *i == a.id)),
        "{reports:?}"
    );
    repo.commit(Millis(100)).unwrap();
    assert!(!tree(&s, &main).contains(&format!("{}/notes.txt", a.id)));
}

/// F4: a symlinked item dir is never followed out of the data worktree.
#[cfg(unix)]
#[test]
fn symlinked_item_dir_is_not_followed() {
    let s = Scratch::new();
    let (_main, repo, a, _b) = setup(&s);
    let outside = s.root.join("outside");
    let src = repo.item_dir(a.id).unwrap();
    fs::create_dir_all(&outside).unwrap();
    for e in fs::read_dir(&src).unwrap() {
        let e = e.unwrap();
        if e.path().is_file() {
            fs::copy(e.path(), outside.join(e.file_name())).unwrap();
        }
    }
    let id = rules::id(9);
    let link = repo.data_dir().join(format!("bob/items/{id}"));
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    assert_eq!(repo.item_dir(id), None);
}

/// F6: scan reports survive a commit that fails afterwards.
#[test]
fn scan_reports_survive_a_failed_commit() {
    let s = Scratch::new();
    let (main, mut repo, a, mut b) = setup(&s);
    fs::write(md(&repo, &a), "hand edit\n").unwrap();
    touch(&mut repo, &mut b, "b2", 20);
    s.ok(&main, &["config", "--unset", "user.email"]);
    assert_eq!(repo.commit(Millis(2_020)), Err(StoreError::IdentityUnset));
    s.ok(&main, &["config", "user.email", "scratch@example.invalid"]);
    let out = repo.commit(Millis(3_000)).unwrap();
    assert!(
        out.reports
            .iter()
            .any(|r| matches!(r, StoreError::ForeignEdit { item: Some(i), .. } if *i == a.id)),
        "{:?}",
        out.reports
    );
}

/// F7: foreign bytes stay in place when writing them to quarantine fails.
#[test]
fn quarantine_failure_leaves_foreign_files_in_place() {
    let s = Scratch::new();
    let (_main, mut repo, a, mut b) = setup(&s);
    fs::write(md(&repo, &a), "hand edit\n").unwrap();
    let blocker = repo.data_dir().join("alice/quarantine.jsonl");
    fs::create_dir_all(&blocker).unwrap();
    fs::write(blocker.join("x"), "x").unwrap();
    touch(&mut repo, &mut b, "b2", 20);
    assert!(repo.commit(Millis(2_020)).is_err());
    assert_eq!(fs::read_to_string(md(&repo, &a)).unwrap(), "hand edit\n");
    assert!(blocker.join("x").exists());
}

/// F8: the seal covers the store's files only; an untracked file is quarantined first.
#[test]
fn seal_excludes_untracked_files_in_item_dir() {
    let s = Scratch::new();
    let (main, mut repo, mut a, _b) = setup(&s);
    let dir = repo.item_dir(a.id).unwrap();
    fs::write(dir.join("extra.txt"), "x").unwrap();
    a.status = Status::Done;
    repo.save(&a, Millis(20)).unwrap();
    let out = repo.commit(Millis(2_020)).unwrap();
    assert!(
        out.reports
            .iter()
            .any(|r| matches!(r, StoreError::ForeignEdit { item: Some(i), .. } if *i == a.id)),
        "{:?}",
        out.reports
    );
    assert!(!dir.join("extra.txt").exists());
    assert!(!tree(&s, &main).contains(&format!("{}/extra.txt", a.id)));
    assert_eq!(
        repo.seal_check(a.id, Millis(1)).unwrap().0,
        SealCheck::Match
    );
}

/// Review 2 F2: a frontmatter over the 64 KiB read cap is refused before anything is written.
#[test]
fn oversized_frontmatter_is_refused_before_any_write() {
    let s = Scratch::new();
    let (main, mut repo, a, _b) = setup(&s);
    let before = fs::read(md(&repo, &a)).unwrap();
    let mut big = a.clone();
    big.relates_to = vec![rules::id(2); 5_000].into();
    let err = repo.save(&big, Millis(20)).unwrap_err();
    assert!(
        matches!(err, StoreError::FrontmatterTooLarge { item, limit: 65_536, size } if item == a.id && size > 65_536),
        "{err:?}"
    );
    let mut new = big.clone();
    new.id = rules::id(3);
    assert!(matches!(
        repo.create(&new, Millis(20)),
        Err(StoreError::FrontmatterTooLarge { .. })
    ));
    assert_eq!(fs::read(md(&repo, &a)).unwrap(), before);
    assert!(repo.item_dir(new.id).is_none());
    assert!(!main.join(".git/pernix/intent").exists());
    let st = ["status", "--porcelain", "--untracked-files=all"];
    assert_eq!(s.ok(repo.data_dir(), &st), "");
    assert_eq!(repo.load(a.id).unwrap(), a);
}

/// F3a, R12.6: no key while `pernix.machine` is unset (loads as today); `machine` after
/// `wrote` once set; load -> save of an unchanged item is byte-stable.
#[test]
fn item_md_machine_marker() {
    let s = Scratch::new();
    let main = s.repo("r");
    let (mut repo, _) = open(&s, &main);
    let mut a = item(1);
    repo.create(&a, Millis(10)).unwrap();
    assert!(
        !fs::read_to_string(md(&repo, &a))
            .unwrap()
            .contains("machine")
    );
    assert_eq!(repo.load(a.id).unwrap(), a);
    repo.set_machine(&parse_machine_name("mac-7f3a").unwrap())
        .unwrap();
    touch(&mut repo, &mut a, "second", 20);
    let after = fs::read_to_string(md(&repo, &a)).unwrap();
    assert!(
        after.contains("\nwrote: 1970-01-01T00:00:00.020Z\nmachine: mac-7f3a\n---\n"),
        "{after}"
    );
    assert_eq!(repo.load(a.id).unwrap(), a);
    repo.save(&a, Millis(30)).unwrap();
    assert_eq!(fs::read_to_string(md(&repo, &a)).unwrap(), after);
}

/// wait-permission D14, R4.5: `starts.jsonl` takes one line per key, a missing file loads empty,
/// and a sealed item writes nothing.
#[test]
fn start_blocked_lines_append_once_per_key() {
    let s = Scratch::new();
    let main = s.repo("r");
    let (mut repo, _) = open(&s, &main);
    let a = item(1);
    repo.create(&a, Millis(10)).unwrap();
    repo.commit(Millis(10)).unwrap();
    assert_eq!(repo.start_blocked_lines(a.id).unwrap(), []);

    let line = StartBlockedLine {
        key: parse_idem_key("sb-0123456789abcdef").unwrap(),
        at: Millis(20),
        role: WaitRole::Worker,
        agent: parse_agent_name("claude").unwrap(),
        dispatch: None,
        reason: "failed".into(),
        kind: WaitKind::Permission,
        terminal: parse_handle("term_0b7a11").unwrap(),
    };
    repo.append_start_blocked(a.id, &line, Millis(20)).unwrap();
    repo.append_start_blocked(a.id, &line, Millis(30)).unwrap();
    assert_eq!(repo.start_blocked_lines(a.id).unwrap(), vec![line.clone()]);

    fs::write(repo.item_dir(a.id).unwrap().join("seal"), b"").unwrap();
    let other = StartBlockedLine {
        key: parse_idem_key("sb-fedcba9876543210").unwrap(),
        ..line.clone()
    };
    assert_eq!(
        repo.append_start_blocked(a.id, &other, Millis(40)),
        Err(StoreError::Sealed { item: a.id })
    );
    assert_eq!(repo.start_blocked_lines(a.id).unwrap(), [line]);
}
