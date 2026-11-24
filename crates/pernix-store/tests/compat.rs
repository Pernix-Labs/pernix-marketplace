//! Q3 compatibility: item files written before spec api-gaps load, render byte-identical
//! and keep their seal (R12.7, test 1); files carrying every new key round-trip byte-stable
//! (R12.8, test 2).

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::text::{parse_idem_key, parse_machine_name};
use pernix_model::{
    ActorRef, Channel, Check, CheckState, Ci, Field, ItemType, LwwLoss, Millis, Op, SealCheck,
    Stage, Status,
};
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

/// R12.8: an item written by this spec with every F1 key (`state.json` PR `checks`, `runUrl`;
/// `pr-ci` op `checks`, `runUrl`) and every F3 key (`item.md` `machine`; `lww` line `fields`,
/// `wonOn`, `lostOn`) loads and re-renders byte-identical.
#[test]
fn new_keys_round_trip() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&s, &main);
    let (mac, linux) = (
        parse_machine_name("mac-7f3a").unwrap(),
        parse_machine_name("linux-09bc").unwrap(),
    );
    repo.set_machine(&mac).unwrap();

    let checks = vec![
        Check {
            name: "build \u{b7} linux".into(),
            state: CheckState::Fail,
            url: Some("https://ci.example/j/1".into()),
            at: Millis(55),
        },
        Check {
            name: "lint".into(),
            state: CheckState::Pass,
            url: None,
            at: Millis(56),
        },
    ];
    let run_url = "https://github.com/o/r/actions/runs/7";
    let mut it = rules::fixture(ItemType::OneOff, Status::Pr);
    let pr = it.pr.as_mut().unwrap();
    pr.checks = Some(checks.clone().into_boxed_slice());
    pr.run_url = Some(run_url.into());
    let mut ev = |key: &str, actor, channel, op| {
        let fp = it.history.len() as u64 + 1;
        it.history.append(
            Millis(60),
            actor,
            channel,
            parse_idem_key(key).unwrap(),
            fp,
            op,
        );
    };
    ev(
        "ci-1",
        ActorRef::System,
        Channel::System,
        Op::PrCi {
            head: rules::sha(2),
            ci: Ci::Green,
            checks: Some(Box::new(checks)),
            run_url: Some(Box::new(run_url.into())),
        },
    );
    ev(
        "lww-00112233445566aa",
        ActorRef::System,
        Channel::System,
        Op::Lww(Box::new(LwwLoss {
            won_at: Millis(70),
            lost_at: Millis(65),
            item_md: "---\nid: it_3f9a01c2d4\nmachine: linux-09bc\n---\n".into(),
            state: "{}\n".into(),
            fields: Some(Box::new([
                Field::Title,
                Field::Skip(Stage::Qa),
                Field::AutoMerge,
            ])),
            won_on: Some(mac),
            lost_on: Some(linux),
        })),
    );
    repo.create(&it, Millis(80)).unwrap();

    let dir = repo.item_dir(it.id).unwrap();
    let want = files(&dir);
    let text = |name: &str| {
        let (_, b) = want.iter().find(|(p, _)| p == name).unwrap();
        String::from_utf8_lossy(b).into_owned()
    };
    assert!(text("item.md").contains("\nmachine: mac-7f3a\n"), "F3a");
    let state = text("state.json");
    assert!(
        state.contains("\"checks\"") && state.contains("\"runUrl\""),
        "F1a: {state}"
    );
    let history = text("history.jsonl");
    for key in [
        "\"checks\"",
        "\"runUrl\"",
        "\"fields\"",
        "\"wonOn\"",
        "\"lostOn\"",
    ] {
        assert!(history.contains(key), "F1b/F3b {key}: {history}");
    }

    let mut buf = Vec::new();
    let (got, mut p) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!(got, it);
    let staging = s.root.join("staging");
    let t = save_dir(&dir, &got, &mut p, &staging, Millis(90), &mut buf, None).unwrap();
    assert!(t.paths.is_empty(), "re-save wrote {:?}", t.paths);
    assert_eq!(files(&dir), want);
}
