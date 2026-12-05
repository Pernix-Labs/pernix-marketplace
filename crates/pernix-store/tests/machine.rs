//! R5.5-6, R5.11-12: clone machine name in `pernix.machine` and the `item.md` marker.

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::text::parse_machine_name;
use pernix_model::{Item, ItemType, Millis, Status};
use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts, StoreError};
use support::testutil::Scratch;

struct Policy;
impl PushPolicy for Policy {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        false
    }
}

fn open(s: &Scratch, main: &Path) -> (Repo, Vec<StoreError>) {
    let (clear, set) = s.env();
    let o = RepoOpts {
        path: main,
        login: Some("alice"),
        own_logins: &[],
        policy: &Policy,
        git: GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        },
        crash_at: None,
    };
    Repo::open(&o, Millis(0)).unwrap()
}

fn item(n: u8) -> Item {
    let mut i = rules::fixture(ItemType::Spec, Status::Planned);
    i.id = rules::id(n);
    i
}

fn md(repo: &Repo, it: &Item) -> String {
    fs::read_to_string(repo.item_dir(it.id).unwrap().join("item.md")).unwrap()
}

fn config(main: &Path) -> String {
    fs::read_to_string(main.join(".git").join("config")).unwrap()
}

fn os() -> &'static str {
    if cfg!(target_os = "macos") {
        "mac"
    } else if cfg!(target_os = "windows") {
        "win"
    } else {
        "linux"
    }
}

/// `^(mac|linux|win)-[0-9a-f]{4}$`, without a regex dependency.
fn default_shaped(n: &str) -> bool {
    n.split_once('-').is_some_and(|(os, hex)| {
        ["mac", "linux", "win"].contains(&os)
            && hex.len() == 4
            && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// Host facts read here only, to prove the name does not carry them (R5.11).
fn host_facts() -> Vec<String> {
    let host = std::process::Command::new("hostname")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    ["USER", "USERNAME", "LOGNAME", "HOSTNAME", "COMPUTERNAME"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .chain(host.ok())
        .map(|x| x.to_lowercase())
        .filter(|x| x.len() >= 3)
        .collect()
}

#[test]
fn default_name_is_os_and_seed_hex_in_clone_config_only() {
    let s = Scratch::new();
    let main = s.repo("r");
    let (mut repo, reports) = open(&s, &main);
    assert!(!reports.contains(&StoreError::MachineInvalid));
    assert_eq!(repo.machine(), None);
    repo.ensure_machine([0x7f, 0x3a]).unwrap();
    let name = repo.machine().unwrap();
    let name = name.as_str();
    assert_eq!(name, format!("{}-7f3a", os()));
    assert!(default_shaped(name), "{name}");
    for f in host_facts() {
        assert!(
            !name.to_lowercase().contains(&f),
            "name carries a host fact"
        );
    }
    assert!(config(&main).contains(&format!("machine = {name}")));
    assert_eq!(
        fs::read_to_string(s.root.join("gitconfig-global")).unwrap(),
        ""
    );
    assert_eq!(
        fs::read_to_string(s.root.join("gitconfig-system")).unwrap(),
        ""
    );
    assert!(!fs::read_dir(s.root.join("home")).unwrap().any(|_| true));
    // Set: a second call keeps it; a reopen reads it.
    repo.ensure_machine([0, 0]).unwrap();
    assert_eq!(repo.machine().unwrap().as_str(), name);
    drop(repo);
    let (repo, _) = open(&s, &main);
    assert_eq!(repo.machine().unwrap().as_str(), name);
    assert!(!format!("{repo:?}").contains(name), "name in Debug");
}

#[test]
fn invalid_config_writes_no_marker_and_reports() {
    for bad in ["bad name", "a/b", "-x"] {
        let s = Scratch::new();
        let main = s.repo("r");
        s.ok(&main, &["config", "--local", "pernix.machine", bad]);
        let (mut repo, reports) = open(&s, &main);
        assert!(reports.contains(&StoreError::MachineInvalid), "{bad}");
        assert!(!format!("{reports:?}").contains(bad));
        assert_eq!(repo.machine(), None);
        repo.ensure_machine([1, 2]).unwrap(); // set, so left alone
        assert_eq!(repo.machine(), None);
        assert!(config(&main).contains(bad));
        let it = item(1);
        repo.create(&it, Millis(10)).unwrap();
        assert!(!md(&repo, &it).contains("machine"), "{bad}");
    }
}

#[test]
fn set_applies_to_later_writes_only() {
    let s = Scratch::new();
    let main = s.repo("r");
    let (mut repo, _) = open(&s, &main);
    let mut a = item(1);
    repo.create(&a, Millis(10)).unwrap();
    let a_before = md(&repo, &a);
    let path: PathBuf = repo.item_dir(a.id).unwrap();
    repo.set_machine(&parse_machine_name("linux-09bc").unwrap())
        .unwrap();
    assert!(config(&main).contains("machine = linux-09bc"));
    assert_eq!(md(&repo, &a), a_before);
    let b = item(2);
    repo.create(&b, Millis(20)).unwrap();
    assert!(md(&repo, &b).contains("\nmachine: linux-09bc\n---\n"));
    assert_eq!(md(&repo, &a), a_before);
    a.title = "changed".into();
    repo.save(&a, Millis(30)).unwrap();
    assert!(md(&repo, &a).contains("\nmachine: linux-09bc\n---\n"));
    assert!(!path.to_string_lossy().contains("linux-09bc"));
    repo.set_machine(&parse_machine_name("mac-7f3a").unwrap())
        .unwrap();
    assert!(md(&repo, &b).contains("\nmachine: linux-09bc\n---\n"));
}

/// Pushes allowed: clone A puts its items on the shared branch.
struct Push;
impl PushPolicy for Push {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        true
    }
}

fn open_push(s: &Scratch, main: &Path) -> Repo {
    let (clear, set) = s.env();
    let o = RepoOpts {
        path: main,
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
    Repo::open(&o, Millis(0)).unwrap().0
}

/// The name `ensure_machine([0x7f, 0x3a])` picks on this OS.
fn taken() -> String {
    format!("{}-7f3a", os())
}

/// Bare remote whose `pernix` branch holds item 1 written by machine `taken()`; then clone B,
/// opened, bound to alice like A (the same human on a second machine). `reachable: false`
/// points B's `origin` at a missing remote before it opens.
fn shared(s: &Scratch, reachable: bool) -> (PathBuf, PathBuf, Repo) {
    let bare = s.bare("remote.git");
    let a_main = s.repo("a");
    s.ok(
        &a_main,
        &["remote", "add", "origin", bare.to_str().unwrap()],
    );
    s.ok(&a_main, &["push", "-q", "origin", "main"]);
    let mut a = open_push(s, &a_main);
    a.set_machine(&parse_machine_name(&taken()).unwrap())
        .unwrap();
    a.create(&item(1), Millis(1)).unwrap();
    a.sync(Millis(2)).unwrap();
    drop(a);
    let b_main = s.clone(&bare, "b");
    if !reachable {
        let gone = s.root.join("gone.git");
        s.ok(
            &b_main,
            &["remote", "set-url", "origin", gone.to_str().unwrap()],
        );
    }
    let b = open_push(s, &b_main);
    (bare, b_main, b)
}

fn fetch(repo: &mut Repo) -> Result<(), StoreError> {
    let job = repo.fetch_job().unwrap();
    repo.merge_fetched(job.run(), Millis(5)).map(|_| ())
}

fn machine_by(main: &Path) -> Option<String> {
    config(main)
        .lines()
        .find_map(|l| l.trim().strip_prefix("machineBy = ").map(str::to_owned))
}

/// 2026-12-05 ruling O1: a default name another clone wrote on the shared branch is replaced
/// before this clone's first write.
#[test]
fn taken_default_is_replaced_before_first_write() {
    let s = Scratch::new();
    let (_bare, b_main, mut b) = shared(&s, true);
    b.ensure_machine([0x7f, 0x3a]).unwrap();
    fetch(&mut b).unwrap();
    let it = item(2);
    b.create(&it, Millis(10)).unwrap();
    let name = b.machine().unwrap();
    let name = name.as_str();
    assert_ne!(name, taken());
    assert!(default_shaped(name), "{name}");
    assert!(md(&b, &it).contains(&format!("\nmachine: {name}\n---\n")));
    assert!(config(&b_main).contains(&format!("machine = {name}")));
}

#[test]
fn free_default_is_kept() {
    let s = Scratch::new();
    let (_bare, b_main, mut b) = shared(&s, true);
    b.ensure_machine([0x01, 0x02]).unwrap();
    fetch(&mut b).unwrap();
    let it = item(2);
    b.create(&it, Millis(10)).unwrap();
    let want = format!("{}-0102", os());
    assert_eq!(b.machine().unwrap().as_str(), want);
    assert!(md(&b, &it).contains(&format!("\nmachine: {want}\n---\n")));
    assert_eq!(machine_by(&b_main).as_deref(), Some("kept"));
}

/// `pernix repo login --machine` sets it: never replaced, even when another clone has it.
#[test]
fn human_name_is_never_changed() {
    let s = Scratch::new();
    let (_bare, b_main, mut b) = shared(&s, true);
    b.set_machine(&parse_machine_name(&taken()).unwrap())
        .unwrap();
    b.ensure_machine([1, 2]).unwrap();
    fetch(&mut b).unwrap();
    b.create(&item(2), Millis(10)).unwrap();
    assert_eq!(b.machine().unwrap().as_str(), taken());
    assert_eq!(machine_by(&b_main).as_deref(), Some("human"));
    drop(b);
    let mut b = open_push(&s, &b_main);
    fetch(&mut b).unwrap();
    b.create(&item(3), Millis(20)).unwrap();
    assert_eq!(b.machine().unwrap().as_str(), taken());
}

/// Remote unreadable at the first write: the write goes ahead with the default, and from then
/// on the name never changes, across fetches and restarts.
#[test]
fn name_never_changes_after_first_write() {
    let s = Scratch::new();
    let (bare, b_main, mut b) = shared(&s, false);
    b.ensure_machine([0x7f, 0x3a]).unwrap();
    assert!(fetch(&mut b).is_err());
    b.create(&item(2), Millis(10)).unwrap(); // not blocked
    assert_eq!(b.machine().unwrap().as_str(), taken());
    s.ok(
        &b_main,
        &["remote", "set-url", "origin", bare.to_str().unwrap()],
    );
    fetch(&mut b).unwrap();
    b.create(&item(3), Millis(20)).unwrap();
    assert_eq!(b.machine().unwrap().as_str(), taken());
    drop(b);
    let mut b = open_push(&s, &b_main);
    fetch(&mut b).unwrap();
    b.create(&item(4), Millis(30)).unwrap();
    assert_eq!(b.machine().unwrap().as_str(), taken());
}

/// Remote unreadable before any write: the default stays, marked unchecked across a restart,
/// and the next readable fetch replaces it before the first write.
#[test]
fn unreadable_remote_keeps_default_and_retries() {
    let s = Scratch::new();
    let (bare, b_main, mut b) = shared(&s, false);
    b.ensure_machine([0x7f, 0x3a]).unwrap();
    assert!(fetch(&mut b).is_err());
    assert_eq!(b.machine().unwrap().as_str(), taken());
    assert_eq!(machine_by(&b_main).as_deref(), Some("default"));
    drop(b);
    s.ok(
        &b_main,
        &["remote", "set-url", "origin", bare.to_str().unwrap()],
    );
    let mut b = open_push(&s, &b_main);
    fetch(&mut b).unwrap();
    let name = b.machine().unwrap();
    assert_ne!(name.as_str(), taken());
    let it = item(2);
    b.create(&it, Millis(10)).unwrap();
    assert!(md(&b, &it).contains(&format!("\nmachine: {}\n---\n", name.as_str())));
}
