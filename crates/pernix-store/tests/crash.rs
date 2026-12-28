//! R17.6 crash recovery: the test binary re-execs itself as `crash_child`, which aborts at one
//! `CrashPoint`; the parent reopens and asserts R8.2.

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::collections::BTreeMap;
use std::fs;
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::process::Command;

use pernix_model::models;
use pernix_model::text::ModelName;
use pernix_model::{Item, ItemId, ItemType, Millis, SealCheck, Status};
use pernix_store::{CrashPoint, GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts, StoreError};
use support::testutil::Scratch;

const ENV_POINT: &str = "PERNIX_TEST_CRASH_POINT";
const ENV_ROOT: &str = "PERNIX_TEST_CRASH_ROOT";
const ENV_OP: &str = "PERNIX_TEST_CRASH_OP";
const CRASHED: &str = "written by the crashed save";
/// A wide model name only the other machine of `fetched_name_is_known_without_a_restart` writes.
const FETCHED: &str = "openai/gpt-6-fetched";
/// A wide model name only `killed_save_keeps_the_name_of_every_token_it_wrote` writes.
const WIDE: &str = "openrouter/crash/kept:free";

struct Push;
impl PushPolicy for Push {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        true
    }
}

fn open(s: &Scratch, path: &Path, crash_at: Option<CrashPoint>, now: i64) -> Repo {
    open_reports(s, path, crash_at, now).0
}

fn open_reports(
    s: &Scratch,
    path: &Path,
    crash_at: Option<CrashPoint>,
    now: i64,
) -> (Repo, Vec<StoreError>) {
    let (clear, set) = s.env();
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
        crash_at,
    };
    Repo::open(&o, Millis(now)).unwrap()
}

fn item(n: u8) -> Item {
    let mut i = rules::fixture(ItemType::Spec, Status::Planned);
    i.id = rules::id(n);
    i
}

fn point(name: &str) -> CrashPoint {
    use CrashPoint::*;
    [
        AfterTmpWrite,
        AfterRename,
        AfterUpdateIndex,
        AfterCommitTree,
        AfterMergeUpdateRef,
        BeforeWorktreeReadTree,
        PushSpawned,
        BeforeFolderRename,
        AfterFolderRename,
    ]
    .into_iter()
    .find(|p| format!("{p:?}") == name)
    .unwrap()
}

fn tip(s: &Scratch, dir: &Path, r: &str) -> Option<String> {
    let out = s.git(dir, &["rev-parse", "-q", "--verify", r]);
    out.status
        .success()
        .then(|| String::from_utf8(out.stdout).unwrap().trim().to_owned())
}

/// The child half: runs the operation that hits the armed point. A no-op in a normal test run.
#[test]
fn crash_child() {
    let (Ok(name), Some(root)) = (std::env::var(ENV_POINT), std::env::var_os(ENV_ROOT)) else {
        return;
    };
    // The parent owns the scratch dir; never remove it here.
    let s = ManuallyDrop::new(Scratch {
        root: PathBuf::from(root),
    });
    let p = point(&name);
    if std::env::var(ENV_OP).as_deref() == Ok("remote-model") {
        // Another machine: names a wide model only this process knows, pushes, then ends.
        let mut b = open(&s, &s.root.join("b"), None, 100);
        let mut it = item(5);
        it.model = ModelName::new(FETCHED);
        b.create(&it, Millis(101)).unwrap();
        b.sync(Millis(102)).unwrap();
        std::process::abort();
    }
    let mut repo = open(&s, &s.root.join("a"), Some(p), 100);
    if std::env::var(ENV_OP).as_deref() == Ok("restore") {
        let r = repo.restore_sealed(rules::id(9), Millis(100));
        panic!("{p:?} was never reached: {r:?}");
    }
    if std::env::var(ENV_OP).as_deref() == Ok("model") {
        let mut it = repo.load(rules::id(1)).unwrap();
        it.model = ModelName::new(WIDE);
        let r = repo.save(&it, Millis(100));
        panic!("{p:?} was never reached: {r:?}");
    }
    match p {
        CrashPoint::AfterTmpWrite | CrashPoint::AfterRename | CrashPoint::AfterUpdateIndex => {
            let mut it = repo.load(rules::id(1)).unwrap();
            it.title = CRASHED.into();
            repo.save(&it, Millis(100)).unwrap();
        }
        CrashPoint::AfterCommitTree => {
            repo.commit(Millis(100)).unwrap();
        }
        CrashPoint::AfterMergeUpdateRef
        | CrashPoint::BeforeWorktreeReadTree
        | CrashPoint::PushSpawned => {
            repo.sync(Millis(100)).unwrap();
        }
        CrashPoint::BeforeFolderRename | CrashPoint::AfterFolderRename => {} // hit in the open
    }
    panic!("{p:?} was never reached");
}

/// Every file name under `dir`, `.git` excluded.
fn names(dir: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }
        if p.is_dir() {
            names(&p, out);
        }
        out.push(name);
    }
}

/// Re-runs this test binary as `crash_child`, which must abort at `p`.
fn kill(s: &Scratch, p: CrashPoint) {
    kill_op(s, p, "");
}

/// `kill` running operation `op` (empty: the one `p` belongs to).
fn kill_op(s: &Scratch, p: CrashPoint, op: &str) {
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "crash_child", "--nocapture"])
        .env(ENV_POINT, format!("{p:?}"))
        .env(ENV_OP, op)
        .env(ENV_ROOT, &s.root)
        .output()
        .unwrap();
    assert!(
        !status.status.success(),
        "{p:?}: child did not abort: {}",
        String::from_utf8_lossy(&status.stdout)
    );
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(
            status.status.signal(),
            Some(6),
            "{p:?}: not SIGABRT: {status:?}"
        );
    }
}

/// Item 1 committed and pushed by A; item 3 pushed by B (so A's next sync merges); item 2 a
/// completed, uncommitted store write on A. Then the child crashes at `p`; R8.2 is asserted.
fn crash(p: CrashPoint) {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    s.ok(&bare, &["config", "core.logAllRefUpdates", "always"]);
    let a_main = s.repo("a");
    s.ok(
        &a_main,
        &["remote", "add", "origin", bare.to_str().unwrap()],
    );
    s.ok(&a_main, &["push", "-q", "origin", "main"]);
    let mut a = open(&s, &a_main, None, 0);
    a.create(&item(1), Millis(1)).unwrap();
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open(&s, &b_main, None, 3);
    b.create(&item(3), Millis(4)).unwrap();
    b.sync(Millis(5)).unwrap();
    a.create(&item(2), Millis(6)).unwrap();
    drop(a);
    let remote_before = tip(&s, &bare, "pernix");

    kill(&s, p);

    let mut a = open(&s, &a_main, None, 200);
    let data = a.data_dir().to_path_buf();
    // No temp files, no leftover intents, no git conflict state.
    let mut all = Vec::new();
    names(&data, &mut all);
    assert!(
        !all.iter().any(|n| n.starts_with(".~px")),
        "{p:?}: temp file left"
    );
    let common = a_main.join(".git");
    for f in ["pernix/intent", "pernix/merge-intent"] {
        assert!(!common.join(f).exists(), "{p:?}: {f} left");
    }
    // The data worktree's MERGE_HEAD lives in its own git-dir.
    for which in ["--git-dir", "--git-common-dir"] {
        let g = PathBuf::from(
            s.ok(&data, &["rev-parse", "--path-format=absolute", which])
                .trim(),
        );
        for f in ["MERGE_HEAD", "rebase-merge", "rebase-apply"] {
            assert!(!g.join(f).exists(), "{p:?}: {} has {f}", g.display());
        }
    }
    assert_eq!(s.ok(&data, &["ls-files", "-u"]), "");
    // Every completed store write is present.
    assert_eq!(a.load(rules::id(2)).unwrap(), item(2), "{p:?}");
    let one = a.load(rules::id(1)).unwrap();
    let want = match p {
        CrashPoint::AfterTmpWrite => item(1).title,
        CrashPoint::AfterRename | CrashPoint::AfterUpdateIndex => CRASHED.into(),
        _ => item(1).title,
    };
    assert_eq!(one.title, want, "{p:?}");
    if matches!(
        p,
        CrashPoint::AfterMergeUpdateRef | CrashPoint::BeforeWorktreeReadTree
    ) {
        assert_eq!(
            a.load(rules::id(3)).unwrap(),
            item(3),
            "{p:?}: merge not finished"
        );
    }
    if p == CrashPoint::PushSpawned {
        assert_eq!(
            tip(&s, &bare, "pernix"),
            remote_before,
            "push not killed mid-flight"
        );
    }
    // Pending is committed by the next commit; the next sync converges.
    a.commit(Millis(210)).unwrap();
    assert_eq!(
        s.ok(&data, &["status", "--porcelain", "--untracked-files=all"]),
        ""
    );
    assert_eq!(
        s.ok(&data, &["diff-index", "--cached", "--name-only", "HEAD"]),
        ""
    );
    let tree = s.ok(&data, &["ls-tree", "-r", "--name-only", "pernix"]);
    assert!(
        tree.contains(&format!("alice/items/{}/item.md", rules::id(2))),
        "{p:?}"
    );
    a.sync(Millis(220)).unwrap();
    b.sync(Millis(230)).unwrap();
    let remote = tip(&s, &bare, "pernix");
    assert_eq!(tip(&s, &data, "pernix"), remote, "{p:?}");
    assert_eq!(tip(&s, b.data_dir(), "pernix"), remote, "{p:?}");
    for n in 1..=3 {
        let id: ItemId = rules::id(n);
        assert_eq!(a.load(id).unwrap(), b.load(id).unwrap(), "{p:?}: item {n}");
    }
    let log = s.ok(
        &bare,
        &["reflog", "show", "--format=%H", "refs/heads/pernix"],
    );
    let shas: Vec<&str> = log.lines().collect();
    for pair in shas.windows(2) {
        let ff = s.git(&bare, &["merge-base", "--is-ancestor", pair[1], pair[0]]);
        assert!(ff.status.success(), "{p:?}: forced update on the remote");
    }
}

#[test]
fn after_tmp_write() {
    crash(CrashPoint::AfterTmpWrite);
}

#[test]
fn after_rename() {
    crash(CrashPoint::AfterRename);
}

#[test]
fn after_update_index() {
    crash(CrashPoint::AfterUpdateIndex);
}

#[test]
fn after_commit_tree() {
    crash(CrashPoint::AfterCommitTree);
}

#[test]
fn after_merge_update_ref() {
    crash(CrashPoint::AfterMergeUpdateRef);
}

#[test]
fn before_worktree_read_tree() {
    crash(CrashPoint::BeforeWorktreeReadTree);
}

#[test]
fn push_spawned() {
    crash(CrashPoint::PushSpawned);
}

/// The data folder is gone and its repair is killed just before or after the folder gets its
/// name, twice: the next open has the uncommitted writes.
#[test]
fn killed_folder_repair_is_finished() {
    for p in [
        CrashPoint::BeforeFolderRename,
        CrashPoint::AfterFolderRename,
    ] {
        let s = Scratch::new();
        let main = s.repo("a");
        let mut a = open(&s, &main, None, 0);
        a.create(&item(1), Millis(1)).unwrap();
        a.commit(Millis(2)).unwrap();
        a.create(&item(2), Millis(3)).unwrap();
        let mut it = a.load(rules::id(1)).unwrap();
        it.title = CRASHED.into();
        a.save(&it, Millis(4)).unwrap();
        let data = a.data_dir().to_path_buf();
        drop(a);
        for _ in 0..2 {
            fs::remove_dir_all(&data).unwrap();
            kill(&s, p);
            assert_eq!(data.exists(), p == CrashPoint::AfterFolderRename, "{p:?}");
            assert_eq!(s.ok(&main, &["status", "--porcelain"]), "", "{p:?}");
            if !data.exists() {
                fs::create_dir(&data).unwrap(); // for the next round
            }
        }
        if p == CrashPoint::BeforeFolderRename {
            fs::remove_dir(&data).unwrap();
        }
        let mut a = open(&s, &main, None, 10);
        assert_eq!(&*a.load(rules::id(1)).unwrap().title, CRASHED, "{p:?}");
        assert_eq!(a.load(rules::id(2)).unwrap(), item(2), "{p:?}");
        assert!(!main.join(".~pxdata").exists(), "{p:?}");
        a.commit(Millis(11)).unwrap();
        let status = ["status", "--porcelain", "--untracked-files=all"];
        assert_eq!(s.ok(&data, &status), "", "{p:?}");
    }
}

/// Review 2 F1: killed after the merge moved the ref, then a hand edit to a file the merge
/// changes. The reopen quarantines the edit and still lands the merge, with no git conflict state.
#[test]
fn after_merge_update_ref_then_hand_edit() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let a_main = s.repo("a");
    s.ok(
        &a_main,
        &["remote", "add", "origin", bare.to_str().unwrap()],
    );
    s.ok(&a_main, &["push", "-q", "origin", "main"]);
    let mut a = open(&s, &a_main, None, 0);
    a.create(&item(1), Millis(1)).unwrap();
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open(&s, &b_main, None, 3);
    let mut theirs = b.load(rules::id(1)).unwrap();
    theirs.title = "from b".into();
    b.save(&theirs, Millis(4)).unwrap();
    b.sync(Millis(5)).unwrap();
    a.create(&item(2), Millis(6)).unwrap();
    let md = a.item_dir(rules::id(1)).unwrap().join("item.md");
    drop(a);
    kill(&s, CrashPoint::AfterMergeUpdateRef);
    fs::write(&md, "hand edit\n").unwrap();

    let (mut a, reports) = open_reports(&s, &a_main, None, 200);
    assert!(
        reports.iter().any(
            |r| matches!(r, StoreError::ForeignEdit { item: Some(i), .. } if *i == rules::id(1))
        ),
        "{reports:?}"
    );
    assert_eq!(a.load(rules::id(1)).unwrap().title, "from b".into());
    assert_eq!(a.load(rules::id(2)).unwrap(), item(2));
    let data = a.data_dir().to_path_buf();
    let man = fs::read_to_string(data.join("alice/quarantine.jsonl")).unwrap();
    assert!(man.contains("foreign-edit"), "{man}");
    let kept = fs::read_dir(data.join("alice/quarantine"))
        .unwrap()
        .any(|e| fs::read(e.unwrap().path()).unwrap() == b"hand edit\n");
    assert!(kept, "hand edit bytes not quarantined");
    assert!(!a_main.join(".git/pernix/merge-intent").exists());
    for which in ["--git-dir", "--git-common-dir"] {
        let g = PathBuf::from(
            s.ok(&data, &["rev-parse", "--path-format=absolute", which])
                .trim(),
        );
        assert!(
            !g.join("MERGE_HEAD").exists(),
            "{} has MERGE_HEAD",
            g.display()
        );
    }
    assert_eq!(s.ok(&data, &["ls-files", "-u"]), "");
    a.commit(Millis(210)).unwrap();
    assert_eq!(
        s.ok(&data, &["status", "--porcelain", "--untracked-files=all"]),
        ""
    );
    a.sync(Millis(220)).unwrap();
    b.sync(Millis(230)).unwrap();
    let remote = tip(&s, &bare, "pernix");
    assert_eq!(tip(&s, &data, "pernix"), remote);
    assert_eq!(tip(&s, b.data_dir(), "pernix"), remote);
    for n in 1..=2 {
        let id: ItemId = rules::id(n);
        assert_eq!(a.load(id).unwrap(), b.load(id).unwrap(), "item {n}");
    }
}

/// Every file under `dir` with its bytes, keyed by item-relative path.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let bytes = fs::read(&p).unwrap();
                out.insert(p.strip_prefix(dir).unwrap().to_path_buf(), bytes);
            }
        }
    }
    out
}

/// R4.9: restore killed at each write crash point. After reopen and commit, with no second
/// restore, the item dir and the committed tree hold exactly the sealed set or exactly the
/// tampered set; the tampered bytes stay reachable on the data branch.
fn crash_restore(p: CrashPoint) {
    let s = Scratch::new();
    let main = s.repo("a");
    let id = rules::id(9);
    let mut a = open(&s, &main, None, 0);
    let mut done = item(9);
    done.status = Status::Done;
    a.create(&done, Millis(1)).unwrap();
    a.commit(Millis(2)).unwrap();
    let data = a.data_dir().to_path_buf();
    let dir = a.item_dir(id).unwrap();
    drop(a);
    let sealed_set = files(&dir);
    let sealed = fs::read(dir.join("item.md")).unwrap();
    // A foreign commit changes two files and adds one.
    let tampered = [&sealed[..], b"\nhand\n"].concat();
    fs::write(dir.join("item.md"), &tampered).unwrap();
    fs::write(dir.join("state.json"), "{}\n").unwrap();
    fs::write(dir.join("extra.txt"), "added\n").unwrap();
    s.ok(&data, &["add", "-A"]);
    s.ok(&data, &["commit", "-q", "-m", "tamper"]);
    let sha = s.ok(&data, &["rev-parse", "HEAD"]).trim().to_owned();
    let tampered_set = files(&dir);

    kill_op(&s, p, "restore");

    let mut a = open(&s, &main, None, 200);
    let mut all = Vec::new();
    names(&data, &mut all);
    assert!(
        !all.iter().any(|n| n.starts_with(".~px")),
        "{p:?}: temp file left"
    );
    assert!(
        !main.join(".git/pernix/intent").exists(),
        "{p:?}: intent left"
    );
    a.commit(Millis(210)).unwrap();
    assert_eq!(
        s.ok(&data, &["status", "--porcelain", "--untracked-files=all"]),
        "",
        "{p:?}"
    );
    s.ok(&data, &["merge-base", "--is-ancestor", &sha, "pernix"]);
    let rel = dir
        .strip_prefix(&data)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let kept = s.git(&data, &["show", &format!("{sha}:{rel}/item.md")]);
    assert_eq!(kept.stdout, tampered, "{p:?}: tampered bytes lost");
    let now = files(&dir);
    if now == sealed_set {
        assert_eq!(a.seal_check(id, Millis(220)).unwrap().0, SealCheck::Match);
    } else {
        assert_eq!(now, tampered_set, "{p:?}: mixed state");
    }
}

#[test]
fn restore_after_tmp_write() {
    crash_restore(CrashPoint::AfterTmpWrite);
}

#[test]
fn restore_after_rename() {
    crash_restore(CrashPoint::AfterRename);
}

#[test]
fn restore_after_update_index() {
    crash_restore(CrashPoint::AfterUpdateIndex);
}

/// custom-models D6 (F2): a save killed right after its first file lands leaves no token on disk
/// whose name the dictionary lacks, and the reopen stages the dictionary with the write.
#[test]
fn killed_save_keeps_the_name_of_every_token_it_wrote() {
    let s = Scratch::new();
    let main = s.repo("a");
    let mut a = open(&s, &main, None, 0);
    a.create(&item(1), Millis(1)).unwrap();
    a.commit(Millis(2)).unwrap();
    drop(a);

    kill_op(&s, CrashPoint::AfterRename, "model");

    let mut a = open(&s, &main, None, 200);
    let data = a.data_dir().to_path_buf();
    let token = models::intern(WIDE);
    let dir = data.join(format!("alice/items/{}", rules::id(1)));
    let holds = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| fs::read(e.unwrap().path()).ok())
        .any(|b| b.windows(token.len()).any(|w| w == token.as_bytes()));
    assert!(holds, "the killed save landed no file with the token");
    let dict = fs::read_to_string(data.join("alice/project/models.jsonl")).unwrap_or_default();
    assert!(
        dict.contains(WIDE),
        "token on disk without its name: {dict:?}"
    );
    a.commit(Millis(210)).unwrap();
    assert_eq!(
        s.ok(&data, &["status", "--porcelain", "--untracked-files=all"]),
        ""
    );
}

/// custom-models D6 (F1): a wide name that arrives with a fetch is known at once, without a
/// reopen. The name is written in another process, so this one learns it only from the merge.
#[test]
fn fetched_name_is_known_without_a_restart() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let a_main = s.repo("a");
    s.ok(
        &a_main,
        &["remote", "add", "origin", bare.to_str().unwrap()],
    );
    s.ok(&a_main, &["push", "-q", "origin", "main"]);
    let mut a = open(&s, &a_main, None, 0);
    a.create(&item(1), Millis(1)).unwrap();
    a.sync(Millis(2)).unwrap();
    s.clone(&bare, "b");

    kill_op(&s, CrashPoint::PushSpawned, "remote-model");

    a.sync(Millis(200)).unwrap();
    let model = a.load(rules::id(5)).unwrap().model.unwrap();
    assert_eq!(model.as_str(), FETCHED);
}
