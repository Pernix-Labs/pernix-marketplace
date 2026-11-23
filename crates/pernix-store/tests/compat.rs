//! Q3 compatibility: item files written before spec api-gaps load, render byte-identical
//! and keep their seal (R12.7, test 1).

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::{ItemType, Millis, SealCheck, Status};
use pernix_store::testing::{load_dir, save_dir};
use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts};
use support::testutil::Scratch;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
const LOGIN: &str = "alice";

struct NoPush;
impl PushPolicy for NoPush {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        false
    }
}

fn open(s: &Scratch, main: &Path) -> Repo {
    let (clear, set) = s.env();
    let o = RepoOpts {
        path: main,
        login: Some(LOGIN),
        own_logins: &[],
        policy: &NoPush,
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

/// Sorted (relative path, bytes) of every file under `dir`.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn copy_dir(from: &Path, to: &Path) {
    for (rel, b) in files(from) {
        let p = to.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b).unwrap();
    }
}

/// Run once on main-era code: `cargo test -p pernix-store --test compat -- --ignored`.
#[test]
#[ignore = "generates tests/fixtures/item-sealed from main-era code"]
fn generate_item_sealed() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&s, &main);
    let mut it = rules::fixture(ItemType::Spec, Status::Pr);
    it.outcome = None;
    repo.create(&it, Millis(10)).unwrap();
    repo.commit(Millis(10)).unwrap();
    it = rules::fixture(ItemType::Spec, Status::Done);
    it.status_since = Millis(20);
    repo.save(&it, Millis(20)).unwrap();
    repo.commit(Millis(2_020)).unwrap();
    assert_eq!(
        repo.seal_check(it.id, Millis(1)).unwrap().0,
        SealCheck::Match
    );
    let out = Path::new(FIXTURES).join("item-sealed");
    let _ = fs::remove_dir_all(&out);
    copy_dir(&repo.item_dir(it.id).unwrap(), &out);
}

/// R12.7: main-era item dirs parse, re-render byte-identical, and the sealed one checks `Match`.
#[test]
fn main_era_files_load() {
    let s = Scratch::new();
    let main = s.repo("r");
    let repo = open(&s, &main);
    for name in ["item-golden", "item-sealed"] {
        let fixture = Path::new(FIXTURES).join(name);
        let want = files(&fixture);
        let mut buf = Vec::new();
        let (item, _) = load_dir(&fixture, &mut buf).unwrap();
        let dir: PathBuf = repo
            .data_dir()
            .join(LOGIN)
            .join("items")
            .join(item.id.to_string());
        copy_dir(&fixture, &dir);
        // A sealed dir refuses every save: drop `seal` so the re-save renders it again.
        let sealed = fs::remove_file(dir.join("seal")).is_ok();
        assert_eq!(sealed, name == "item-sealed");
        let (got, mut p) = load_dir(&dir, &mut buf).unwrap();
        assert_eq!(got, item, "{name}");
        let staging = s.root.join("staging");
        let t = save_dir(&dir, &item, &mut p, &staging, Millis(9), &mut buf, None).unwrap();
        let seal_only: &[PathBuf] = if sealed { &[dir.join("seal")] } else { &[] };
        assert_eq!(t.paths, seal_only, "{name}");
        assert_eq!(files(&dir), want, "{name}");
        if sealed {
            assert_eq!(
                repo.seal_check(item.id, Millis(1)).unwrap().0,
                SealCheck::Match,
                "{name}"
            );
        }
    }
}
