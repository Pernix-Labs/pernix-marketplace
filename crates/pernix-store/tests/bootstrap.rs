//! R6 bootstrap matrix, R7 identity and R8.4 store lock, all through `Repo::open`.

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use pernix_model::{Item, ItemType, Millis, Status};
use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts, StoreError};
use support::testutil::Scratch;

struct Never;
impl PushPolicy for Never {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        false
    }
}

fn opts<'a>(
    s: &Scratch,
    path: &'a Path,
    login: Option<&'a str>,
    own: &'a [&'a str],
) -> RepoOpts<'a> {
    let (clear, set) = s.env();
    RepoOpts {
        path,
        login,
        own_logins: own,
        policy: &Never,
        git: GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        },
        crash_at: None,
    }
}

fn open(
    s: &Scratch,
    path: &Path,
    login: Option<&str>,
) -> Result<(Repo, Vec<StoreError>), StoreError> {
    Repo::open(&opts(s, path, login, &[]), Millis(1_000))
}

fn item(n: u8) -> Item {
    let mut i = rules::fixture(ItemType::Spec, Status::Planned);
    i.id = rules::id(n);
    i
}

fn real(p: &Path) -> PathBuf {
    p.canonicalize().unwrap()
}

fn exclude(main: &Path) -> String {
    fs::read_to_string(main.join(".git/info/exclude")).unwrap()
}

#[test]
fn fresh_repo_gets_orphan_branch_worktree_exclude_and_user() {
    let s = Scratch::new();
    let main = s.repo("r");
    let (repo, reports) = open(&s, &main, Some("Alice")).unwrap();
    assert!(reports.is_empty(), "{reports:?}");
    assert_eq!(repo.login(), "alice");
    assert_eq!(real(repo.data_dir()), real(&main.join(".pernix")));
    assert_eq!(s.ok(&main, &["config", "pernix.user"]), "alice\n");
    assert_eq!(s.ok(&main, &["status", "--porcelain"]), "");
    assert_eq!(exclude(&main).matches(".pernix/").count(), 1);
    let tree = s.ok(&main, &["ls-tree", "--name-only", "pernix"]);
    assert_eq!(tree, ".gitattributes\npernix.toml\n");
    assert_eq!(
        s.ok(&main, &["ls-tree", "-r", "--name-only", "main"]),
        "README.md\n"
    );
    assert_eq!(s.ok(&main, &["rev-list", "--count", "pernix"]), "1\n");
}

#[test]
fn remote_branch_is_adopted() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let a = s.clone(&bare, "a");
    s.ok(&a, &["commit", "-q", "--allow-empty", "-m", "init"]);
    s.ok(&a, &["push", "-q", "origin", "main"]);
    let it = item(1);
    {
        let (mut ra, _) = open(&s, &a, Some("alice")).unwrap();
        ra.create(&it, Millis(2_000)).unwrap();
        ra.commit(Millis(4_000)).unwrap();
    }
    s.ok(&a, &["push", "-q", "origin", "pernix"]);
    let b = s.clone(&bare, "b");
    let (mut rb, reports) = open(&s, &b, Some("alice")).unwrap();
    assert!(reports.is_empty(), "{reports:?}");
    assert_eq!(
        s.ok(&b, &["rev-parse", "pernix"]),
        s.ok(&a, &["rev-parse", "pernix"])
    );
    assert!(rb.item_dir(it.id).is_some());
    assert_eq!(rb.load(it.id).unwrap(), it);
}

#[test]
fn deleted_worktree_is_repaired_with_pending_writes() {
    let s = Scratch::new();
    let main = s.repo("r");
    let it = item(1);
    {
        let (mut repo, _) = open(&s, &main, Some("alice")).unwrap();
        repo.create(&it, Millis(2_000)).unwrap(); // pending, never committed
    }
    fs::remove_dir_all(main.join(".pernix")).unwrap();
    let (mut repo, reports) = open(&s, &main, Some("alice")).unwrap();
    assert!(
        matches!(
            reports[..],
            [StoreError::WorktreeRepaired {
                restored: 1..,
                lost_pending: false
            }]
        ),
        "{reports:?}"
    );
    assert_eq!(repo.load(it.id).unwrap(), it);
    assert_eq!(repo.due().commit, Some(Millis(1_000)));
    repo.commit(Millis(1_000)).unwrap();
    assert!(
        s.ok(&main, &["ls-tree", "-r", "--name-only", "pernix"])
            .contains("item.md")
    );
}

#[test]
fn occupied_path_is_refused_and_kept() {
    let s = Scratch::new();
    let main = s.repo("r");
    fs::create_dir(main.join(".pernix")).unwrap();
    fs::write(main.join(".pernix/mine.txt"), "keep").unwrap();
    assert!(matches!(
        open(&s, &main, Some("alice")),
        Err(StoreError::PathOccupied { .. })
    ));
    assert_eq!(
        fs::read_to_string(main.join(".pernix/mine.txt")).unwrap(),
        "keep"
    );
}

/// it_432d0be173: git still lists the user's own worktree at the data path, its folder gone. The
/// open is refused before the first write, and the step in the text keeps the staged file. On a disk
/// that ignores case, a path in other case is the same folder (it_09bfa71bf5). "live": an older
/// Pernix made the data folder again beside that registration, and the text keeps both indexes.
#[test]
fn staged_file_of_a_lost_user_worktree_never_reaches_the_board() {
    let template = Scratch::new();
    let first = template.repo("r");
    drop(open(&template, &first, Some("alice")).unwrap());
    template.ok(&first, &["worktree", "remove", "--force", ".pernix"]);
    for case in ["branch", "detached", "locked", "other case", "live"] {
        let dir = match case {
            "other case" | "live" if !first.join(".GIT").exists() => continue, // two folders on this disk
            "other case" | "live" => ".PERNIX",
            _ => ".pernix",
        };
        let s = Scratch::copy_of(&template);
        let main = s.root.join("r");
        let kind: &[&str] = match case {
            "detached" => &["--detach"],
            _ => &["-b", "feat"],
        };
        let add = ["worktree", "add", "-q", dir];
        s.ok(&main, &[&add, kind].concat());
        let data = main.join(dir);
        fs::write(data.join("secret.txt"), "mine").unwrap();
        s.ok(&data, &["add", "secret.txt"]);
        if case == "locked" {
            s.ok(&main, &["worktree", "lock", dir]);
        }
        fs::remove_dir_all(&data).unwrap();
        let hold = s.root.join("hold");
        if case == "live" {
            let at = hold.to_str().unwrap();
            s.ok(&main, &["worktree", "add", "-q", at, "pernix"]);
            fs::rename(&hold, main.join(".pernix")).unwrap();
            s.ok(&main, &["worktree", "repair", ".pernix"]);
        }
        let index = || s.ok(&main.join(".pernix"), &["ls-files", "-s"]);
        let staged = if case == "live" {
            index()
        } else {
            String::new()
        };
        // The admin dir of the data folder: its link, index and HEAD.
        let admin = || {
            let link = fs::read_to_string(main.join(".pernix/.git")).unwrap();
            let at = PathBuf::from(link.trim_end().strip_prefix("gitdir: ").unwrap());
            let read = |n: &str| fs::read(at.join(n)).unwrap();
            (link, read("index"), read("HEAD"))
        };
        let kept = (case == "live").then(admin);

        let o = opts(&s, &main, Some("alice"), &[]);
        let tree = || s.ok(&main, &["ls-tree", "-r", "--name-only", "pernix"]);
        let (tip, list) = (tree(), s.ok(&main, &["worktree", "list", "--porcelain"]));
        // git on Windows lists the other registration in the case of the live folder.
        let named = match case {
            "live" => list
                .split("\n\n")
                .filter(|w| !w.contains("branch refs/heads/pernix"))
                .filter_map(|w| Path::new(w.lines().next()?.strip_prefix("worktree ")?).file_name())
                .filter_map(|n| n.to_str())
                .find(|n| n.eq_ignore_ascii_case(".pernix"))
                .unwrap(),
            _ => dir,
        };
        let opened = open(&s, &main, Some("alice")).map(|(mut r, _)| r.commit(Millis(9_000)));
        assert!(!tree().contains("secret.txt"), "{case}: {}", tree());
        let e = opened.expect_err(case);
        assert_eq!(Repo::check(&o), Err(e.clone()), "{case}");
        assert!(!e.passes(), "{case}");
        let text = e.closed_text();
        assert!(
            text.contains("`git worktree move") && text.contains(&format!("{named}\" <new path>")),
            "{case}: {text}"
        );
        assert_eq!(data.exists(), case == "live", "{case}");
        assert_eq!(tree(), tip, "{case}");
        let now = s.ok(&main, &["worktree", "list", "--porcelain"]);
        assert_eq!(now, list, "{case}");

        // The step of the text.
        if case == "live" {
            assert!(
                text.contains("git worktree repair \"<free path>\""),
                "{text}"
            );
            fs::rename(main.join(".pernix"), &hold).unwrap();
            s.ok(&main, &["worktree", "repair", hold.to_str().unwrap()]);
        }
        fs::create_dir(main.join(named)).unwrap();
        s.ok(&main, &["worktree", "repair"]);
        if case == "locked" {
            s.ok(&main, &["worktree", "unlock", dir]);
        }
        s.ok(&main, &["worktree", "move", named, "../mine"]);
        if case == "live" {
            s.ok(
                &main,
                &["worktree", "move", hold.to_str().unwrap(), ".pernix"],
            );
            assert_eq!(index(), staged);
            assert_eq!(Some(admin()), kept);
        }
        drop(open(&s, &main, Some("alice")).expect(case));
        assert_eq!(tree(), tip, "{case}");
        let staged = s.ok(&s.root.join("mine"), &["show", ":secret.txt"]);
        assert_eq!(staged, "mine", "{case}");
    }
}

#[test]
fn foreign_branch_is_refused() {
    let s = Scratch::new();
    let main = s.repo("r");
    s.ok(&main, &["branch", "pernix"]);
    let tip = s.ok(&main, &["rev-parse", "pernix"]);
    assert!(matches!(
        open(&s, &main, Some("alice")),
        Err(StoreError::ForeignBranch { origin: false })
    ));
    assert_eq!(s.ok(&main, &["rev-parse", "pernix"]), tip);
    assert!(!main.join(".pernix").exists());
}

#[test]
fn branch_checked_out_elsewhere_is_refused() {
    let s = Scratch::new();
    let main = s.repo("r");
    drop(open(&s, &main, Some("alice")).unwrap());
    s.ok(&main, &["worktree", "remove", "--force", ".pernix"]);
    let other = s.root.join("elsewhere");
    s.ok(
        &main,
        &["worktree", "add", "-q", other.to_str().unwrap(), "pernix"],
    );
    assert!(matches!(
        open(&s, &main, Some("alice")),
        Err(StoreError::BranchCheckedOutElsewhere { .. })
    ));
}

#[test]
fn bare_repo_and_plain_dir_are_refused() {
    let s = Scratch::new();
    let bare = s.bare("b.git");
    assert!(matches!(
        open(&s, &bare, Some("alice")),
        Err(StoreError::BareRepo { .. })
    ));
    let plain = s.root.join("plain");
    fs::create_dir(&plain).unwrap();
    assert!(matches!(
        open(&s, &plain, Some("alice")),
        Err(StoreError::NotARepo { .. })
    ));
}

#[test]
fn linked_worktree_caller_acts_on_main_checkout() {
    let s = Scratch::new();
    let main = s.repo("r");
    let lw = s.root.join("lw");
    s.ok(
        &main,
        &["worktree", "add", "-q", "-b", "feat", lw.to_str().unwrap()],
    );
    let (repo, _) = open(&s, &lw, Some("alice")).unwrap();
    assert_eq!(real(repo.data_dir()), real(&main.join(".pernix")));
    assert!(!lw.join(".pernix").exists());
    assert_eq!(s.ok(&lw, &["status", "--porcelain"]), "");
}

#[test]
fn second_open_changes_nothing() {
    let s = Scratch::new();
    let main = s.repo("r");
    fs::write(main.join(".git/info/exclude"), "# mine\r\nfoo").unwrap();
    drop(open(&s, &main, Some("alice")).unwrap());
    let (head, ex) = (s.ok(&main, &["rev-parse", "pernix"]), exclude(&main));
    assert_eq!(ex, "# mine\r\nfoo\r\n.pernix/\r\n");
    let (_repo, reports) = open(&s, &main, None).unwrap();
    assert!(reports.is_empty(), "{reports:?}");
    assert_eq!(s.ok(&main, &["rev-parse", "pernix"]), head);
    assert_eq!(exclude(&main), ex);
}

#[test]
fn pernix_user_wins_over_passed_login() {
    let s = Scratch::new();
    let main = s.repo("r");
    s.ok(&main, &["config", "pernix.user", "alice"]);
    let (repo, _) = open(&s, &main, Some("bob")).unwrap();
    assert_eq!(repo.login(), "alice");
    assert_eq!(s.ok(&main, &["config", "pernix.user"]), "alice\n");
}

#[test]
fn unset_user_and_bad_logins_write_nothing() {
    let s = Scratch::new();
    let main = s.repo("r");
    assert!(matches!(open(&s, &main, None), Err(StoreError::UserUnset)));
    assert!(matches!(
        open(&s, &main, Some("no spaces!")),
        Err(StoreError::BadLogin { .. })
    ));
    let bad = Repo::open(&opts(&s, &main, Some("alice"), &["-bad"]), Millis(0));
    assert!(matches!(bad, Err(StoreError::BadLogin { .. })));
    assert!(!main.join(".pernix").exists());
    assert!(!s.git(&main, &["config", "pernix.user"]).status.success());
}

#[test]
fn own_logins_gate_writes_to_other_login_dirs() {
    let s = Scratch::new();
    let main = s.repo("r");
    let it = item(1);
    {
        let (mut dave, _) = open(&s, &main, Some("dave")).unwrap();
        dave.create(&it, Millis(2_000)).unwrap();
        dave.commit(Millis(4_000)).unwrap();
    }
    s.ok(&main, &["config", "pernix.user", "alice"]);
    let mut changed = it.clone();
    changed.title = "edited".into();
    {
        let (mut alice, _) = open(&s, &main, None).unwrap();
        assert_eq!(alice.load(it.id).unwrap(), it); // reads every login dir (R7.7)
        assert_eq!(
            alice.save(&changed, Millis(5_000)),
            Err(StoreError::NotOwnItem {
                login: "dave".into()
            })
        );
        assert_eq!(alice.due().commit, None);
    }
    let (mut alice, _) = Repo::open(&opts(&s, &main, None, &["Dave"]), Millis(6_000)).unwrap();
    alice.save(&changed, Millis(6_000)).unwrap();
    let dir = alice.item_dir(it.id).unwrap();
    let want = alice.data_dir().join("dave/items").join(it.id.to_string());
    assert_eq!(real(&dir), real(&want));
    assert_eq!(alice.load(it.id).unwrap(), changed);
    assert!(!alice.data_dir().join("alice").exists());
}

/// it_432d0be173: git is killed at each command of a first open in turn. The next open finishes
/// the setup, so no cut of our own is read as damage.
#[cfg(unix)]
#[test]
fn open_cut_at_any_git_command_is_finished_by_the_next() {
    use std::os::unix::fs::PermissionsExt as _;
    // Dies after call `$CUT`. A checkout by `worktree add` is cut before its first file. No
    // answer to `--exec-path`, so the store keeps to this wrapper.
    const GIT: &str = r#"#!/bin/sh
[ "$1" = --exec-path ] && exit 0
echo "$*" >> "$CALLS"
PATH=$REAL_PATH
[ "$(wc -l < "$CALLS")" -eq "$CUT" ] || exec git "$@"
case "$*" in *" worktree add "*) set -- "$@" --no-checkout ;; esac
git "$@"
kill -9 $$
"#;
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let a = s.clone(&bare, "a");
    s.ok(&a, &["commit", "-q", "--allow-empty", "-m", "init"]);
    let it = item(1);
    let (mut ra, _) = open(&s, &a, Some("alice")).unwrap();
    ra.create(&it, Millis(2_000)).unwrap();
    ra.commit(Millis(4_000)).unwrap();
    s.ok(&a, &["push", "-q", "origin", "main", "pernix"]);
    let bin = s.root.join("bin");
    fs::create_dir(&bin).unwrap();
    fs::write(bin.join("git"), GIT).unwrap();
    fs::set_permissions(bin.join("git"), fs::Permissions::from_mode(0o755)).unwrap();

    let mut bad = Vec::new();
    for cut in 1.. {
        let b = s.clone(&bare, &format!("b{cut}"));
        let log = s.root.join(format!("calls{cut}"));
        let mut o = opts(&s, &b, Some("alice"), &[]);
        o.git.set.extend([
            ("PATH".into(), bin.clone().into()),
            ("REAL_PATH".into(), std::env::var_os("PATH").unwrap()),
            ("CALLS".into(), log.clone().into()),
            ("CUT".into(), cut.to_string().into()),
        ]);
        let first = Repo::open(&o, Millis(1_000)).map(drop);
        let calls = fs::read_to_string(&log).unwrap();
        let Some(at) = calls.lines().nth(cut - 1) else {
            first.unwrap();
            break;
        };
        match open(&s, &b, Some("alice")) {
            Ok((mut rb, _)) => {
                assert_eq!(rb.load(it.id).unwrap(), it, "{at}");
                for dir in [&*b, rb.data_dir()] {
                    assert_eq!(s.ok(dir, &["status", "--porcelain"]), "", "{at}");
                }
            }
            Err(e) => bad.push(format!("{at}: {e}")),
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn second_open_in_process_is_locked_until_drop() {
    let s = Scratch::new();
    let main = s.repo("r");
    let first = open(&s, &main, Some("alice")).unwrap();
    match open(&s, &main, Some("alice")) {
        Err(StoreError::Locked { holder }) => {
            assert!(
                holder.starts_with(&format!("pid={} at=", std::process::id())),
                "{holder}"
            );
        }
        other => panic!("{other:?}"),
    }
    drop(first);
    open(&s, &main, Some("alice")).unwrap();
}

const CHILD_ROOT: &str = "PERNIX_TEST_LOCK_ROOT";

/// Child half of `lock_held_by_child_is_reclaimed_after_it_dies`: holds the lock until killed.
#[test]
fn lock_child() {
    let Some(root) = std::env::var_os(CHILD_ROOT) else {
        return;
    };
    // Borrowed scratch: the parent owns and removes it.
    let s = std::mem::ManuallyDrop::new(Scratch { root: root.into() });
    let _held = open(&s, &s.root.join("r"), Some("alice")).unwrap();
    fs::write(s.root.join("ready"), "").unwrap();
    loop {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn lock_held_by_child_is_reclaimed_after_it_dies() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "lock_child", "--nocapture", "--test-threads=1"])
        .env_clear()
        .envs(s.env().1)
        .env(CHILD_ROOT, &s.root)
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !s.root.join("ready").exists() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "child never took the lock"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    match open(&s, &main, Some("alice")) {
        Err(StoreError::Locked { holder }) => {
            assert!(
                holder.starts_with(&format!("pid={} at=", child.id())),
                "{holder}"
            );
        }
        other => panic!("{other:?}"),
    }
    child.kill().unwrap();
    child.wait().unwrap();
    open(&s, &main, Some("alice")).unwrap();
}
