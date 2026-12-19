//! Q3 compatibility: item files written before spec api-gaps load, render byte-identical
//! and keep their seal (R12.7, test 1); files carrying every new key round-trip byte-stable
//! (R12.8, test 2). Spec api-gaps-2 extends both: F4-F6 absent means today's meaning (R1.4,
//! R7.3) and F4-F6 present round-trip byte-stable (R7.4).

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::text::{parse_agent_name, parse_idem_key, parse_machine_name, parse_model_name};
use pernix_model::{
    ActorRef, CaseReview, Category, Channel, Check, CheckState, Ci, Effort, Field, FlagReason, Id,
    ItemType, LwwLoss, Millis, Observations, Op, Post, Priority, RuleError, SealCheck, Size, Stage,
    StartRequest, Status, Thread, ThreadState, Verdict,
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

/// R12.7, R1.4, R7.3: main-era item dirs parse with F4-F6 absent (thread titles `None`, round
/// `findings` `None`, `case_reviews` empty), loading writes nothing, they re-render
/// byte-identical, and the sealed one checks `Match`.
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
        assert!(!item.threads.is_empty() || name == "item-sealed", "{name}");
        assert!(item.threads.iter().all(|t| t.title.is_none()), "{name} F4");
        assert!(!item.review.rounds.is_empty(), "{name}");
        assert!(
            item.review.rounds.iter().all(|r| r.findings.is_none()),
            "{name} F5"
        );
        assert!(item.qa.case_review.is_some(), "{name}");
        assert!(item.qa.case_reviews.is_empty(), "{name} F6");
        assert_eq!(files(&fixture), want, "{name} load wrote");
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
        let mut loaded = files(&dir);
        if sealed {
            loaded.push(("seal".into(), fs::read(fixture.join("seal")).unwrap()));
            loaded.sort();
        }
        assert_eq!(loaded, want, "{name} load wrote");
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
/// `wonOn`, `lostOn`) loads and re-renders byte-identical; so do F4 (thread open line `title`),
/// F5 (round `findings`) and F6 (`state.json` qa `caseReviews`) (R7.4).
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
    let mut it = rules::fixture(ItemType::Task, Status::Pr);
    let pr = it.pr.as_mut().unwrap();
    pr.checks = Some(checks.clone().into_boxed_slice());
    pr.run_url = Some(run_url.into());
    it.review.rounds.last_mut().unwrap().findings = Some(3);
    it.qa.case_reviews = vec![
        CaseReview {
            case: "docs/test-cases/feature/a.md".into(),
            verdict: Verdict::ChangesRequested,
            note: Some("Step 3 has no expected result".into()),
        },
        CaseReview {
            case: "docs/test-cases/feature/b.md".into(),
            verdict: Verdict::Pass,
            note: None,
        },
    ];
    it.threads.push(Thread {
        id: Id::from_raw([0x3f, 0x9a, 0x01, 0xc2, 0x01]),
        opened_by: ActorRef::Human,
        at: Millis(58),
        state: ThreadState::Open,
        posts: vec![Post {
            id: Id::from_raw([0x3f, 0x9a, 0x01, 0xc2, 0x02]),
            author: ActorRef::Human,
            at: Millis(58),
            body: "Which budget?".into(),
            needs_reply: true,
            images: Box::new([]),
            cites: Box::new([]),
        }],
        title: Some("Retry budget for flaky CI".into()),
    });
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
    assert!(state.contains("\"caseReviews\""), "F6: {state}");
    assert!(text("reviews.jsonl").contains("\"findings\":3,"), "F5");
    assert!(
        text("threads/th_3f9a01c201.jsonl").contains("\"title\":\"Retry budget for flaky CI\""),
        "F4"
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

/// R1.6: pre-matrix items (agent/model outside it) load unchanged and re-render byte-identical.
#[test]
fn pre_matrix_items_load_unchanged() {
    let s = Scratch::new();
    let staging = s.root.join("staging");
    let fixture = Path::new(FIXTURES).join("item-golden");
    let want = files(&fixture);
    let dir = s.root.join("item");
    copy_dir(&fixture, &dir);
    let mut buf = Vec::new();
    let (item, mut p) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!(item.agent.as_ref().map(|a| a.as_str()), Some("claude"));
    assert_eq!(
        item.model.as_ref().map(|m| m.as_str()),
        Some("claude-opus-5-5")
    );
    assert_eq!(item.start_request, None);
    let t = save_dir(&dir, &item, &mut p, &staging, Millis(9), &mut buf, None).unwrap();
    assert!(t.paths.is_empty(), "re-save wrote {:?}", t.paths);
    assert_eq!(files(&dir), want);
}

/// `item-draft-go` was written by v0.0.16: approved, then moved back to Draft with `humanGo`
/// kept. It loads and re-saves unchanged, waits for the human, and stays closed to T18 without a quote.
#[test]
fn old_draft_with_kept_go_loads_and_waits_for_the_human() {
    let s = Scratch::new();
    let staging = s.root.join("staging");
    let fixture = Path::new(FIXTURES).join("item-draft-go");
    let dir = s.root.join("item");
    copy_dir(&fixture, &dir);
    let mut buf = Vec::new();
    let (mut item, mut p) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!((item.status, item.human_go), (Status::Draft, true));
    let t = save_dir(&dir, &item, &mut p, &staging, Millis(9), &mut buf, None).unwrap();
    assert!(t.paths.is_empty(), "re-save wrote {:?}", t.paths);
    assert_eq!(files(&dir), files(&fixture));

    let board = rules::VecBoard::default();
    let f = pernix_rules::flags(&item, &board, &Observations::default(), 2, rules::NOW);
    assert!(f.iter().any(|f| f.reason == FlagReason::Proposal), "{f:?}");
    // Closed by the stored flag and, once that is cleared, by history alone.
    for go in [true, false] {
        item.human_go = go;
        let cmd = rules::cmd("k1", rules::mv_unquoted(Status::Abandoned));
        let got = pernix_rules::apply(&mut item, cmd, &rules::fm(), &rules::ctx(&board));
        assert!(
            matches!(got, Err(RuleError::ActorNotAllowed { .. })),
            "{got:?}"
        );
    }
}

/// R9.4: `startRequest` is absent unless pending; set, it and both ops round-trip byte-identical.
#[test]
fn request_key_absent_and_round_trip() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&s, &main);
    let mut it = rules::fixture(ItemType::Task, Status::Planned);
    repo.create(&it, Millis(10)).unwrap();
    let dir = repo.item_dir(it.id).unwrap();
    let state = fs::read_to_string(dir.join("state.json")).unwrap();
    assert!(!state.contains("startRequest"), "absent: {state}");

    it.start_request = Some(StartRequest {
        by: ActorRef::Human,
        at: Millis(20),
        restart: true,
    });
    let mut ev = |key: &str, op| {
        let fp = it.history.len() as u64 + 1;
        it.history.append(
            Millis(20),
            ActorRef::Human,
            Channel::Ui,
            parse_idem_key(key).unwrap(),
            fp,
            op,
        );
    };
    ev(
        "rs-1",
        Op::StartRequested {
            agent: parse_agent_name("claude").unwrap(),
            model: parse_model_name("opus-5.5").unwrap(),
            restart: false,
        },
    );
    ev(
        "rs-2",
        Op::StartRequested {
            agent: parse_agent_name("claude").unwrap(),
            model: parse_model_name("opus-5.5").unwrap(),
            restart: true,
        },
    );
    ev(
        "cs-1",
        Op::StartRequestCancelled {
            reason: Some("Wrong model".into()),
        },
    );
    ev("cs-2", Op::StartRequestCancelled { reason: None });
    repo.save(&it, Millis(30)).unwrap();

    let want = files(&dir);
    let text = |name: &str| {
        let (_, b) = want.iter().find(|(p, _)| p == name).unwrap();
        String::from_utf8_lossy(b).into_owned()
    };
    let state = text("state.json");
    assert!(state.contains("\"startRequest\""), "set: {state}");
    assert!(state.contains("\"restart\": true"), "restart: {state}");
    let history = text("history.jsonl");
    // `restart` is written only when set (Q7 b1): one of the two request lines carries it.
    assert_eq!(history.matches("\"restart\":true").count(), 1, "{history}");
    for key in ["\"start-requested\"", "\"start-request-cancelled\""] {
        assert!(history.contains(key), "{key}: {history}");
    }

    let mut buf = Vec::new();
    let (got, mut p) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!(got, it);
    let staging = s.root.join("staging");
    let t = save_dir(&dir, &got, &mut p, &staging, Millis(40), &mut buf, None).unwrap();
    assert!(t.paths.is_empty(), "re-save wrote {:?}", t.paths);
    assert_eq!(files(&dir), want);

    it.start_request = None;
    repo.save(&it, Millis(50)).unwrap();
    let state = fs::read_to_string(dir.join("state.json")).unwrap();
    assert!(!state.contains("startRequest"), "cleared: {state}");
}

/// R12.10 (R-3b): an item file and a history line with each old effort keep their bytes,
/// load and re-save byte-identical; `xhigh` writes and round-trips the same way.
#[test]
fn old_effort_values_round_trip_byte_identical() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&s, &main);
    let staging = s.root.join("staging");
    let mut buf = Vec::new();
    for (n, v) in ["low", "medium", "high", "xhigh"].into_iter().enumerate() {
        let e = Effort::parse(v).unwrap();
        let mut it = rules::fixture(ItemType::Task, Status::Planned);
        it.id = Id::from_raw([0x3f, 0x9a, 0x02, 0xc2, n as u8]);
        it.effort = Some(e);
        it.history.append(
            Millis(20),
            ActorRef::Human,
            Channel::Ui,
            parse_idem_key("ef-1").unwrap(),
            1,
            Op::Effort {
                from: None,
                to: Some(e),
            },
        );
        repo.create(&it, Millis(30)).unwrap();
        let dir = repo.item_dir(it.id).unwrap();
        let want = files(&dir);
        let text = |name: &str| {
            let (_, b) = want.iter().find(|(p, _)| p == name).unwrap();
            String::from_utf8_lossy(b).into_owned()
        };
        assert!(text("item.md").contains(&format!("\neffort: {v}\n")), "{v}");
        assert!(
            text("history.jsonl").contains(&format!("\"op\":\"effort\",\"to\":\"{v}\"}}")),
            "{v}: {}",
            text("history.jsonl")
        );
        let (got, mut p) = load_dir(&dir, &mut buf).unwrap();
        assert_eq!(got, it, "{v}");
        let t = save_dir(&dir, &got, &mut p, &staging, Millis(40), &mut buf, None).unwrap();
        assert!(t.paths.is_empty(), "{v} re-save wrote {:?}", t.paths);
        assert_eq!(files(&dir), want, "{v}");
    }
}

/// R5.1: an item with priority, size and category keeps its keys after `machine`, and each of
/// the three history lines is written as one op. Load equals the item; re-save writes nothing.
#[test]
fn priority_size_category_round_trip_byte_identical() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&s, &main);
    repo.set_machine(&parse_machine_name("mac-7f3a").unwrap())
        .unwrap();
    let staging = s.root.join("staging");
    let mut buf = Vec::new();
    let mut it = rules::fixture(ItemType::Spec, Status::Planned);
    it.id = Id::from_raw([0x3f, 0x9a, 0x02, 0xc3, 0]);
    it.priority = Some(Priority::High);
    it.size = Some(Size::Small);
    it.category = Some(Category::Bug);
    let events = [
        Op::Priority {
            from: None,
            to: Priority::High,
            quote: None,
        },
        Op::Size {
            from: None,
            to: Size::Small,
        },
        Op::Category {
            from: None,
            to: Category::Bug,
        },
    ];
    for (n, op) in events.into_iter().enumerate() {
        it.history.append(
            Millis(20 + n as i64),
            ActorRef::Human,
            Channel::Ui,
            parse_idem_key(&format!("pq-{n}")).unwrap(),
            1,
            op,
        );
    }
    repo.create(&it, Millis(30)).unwrap();
    let dir = repo.item_dir(it.id).unwrap();
    let want = files(&dir);
    let text = |name: &str| {
        let (_, b) = want.iter().find(|(p, _)| p == name).unwrap();
        String::from_utf8_lossy(b).into_owned()
    };
    let head = text("item.md");
    let lines: Vec<&str> = head.lines().collect();
    let m = lines
        .iter()
        .position(|l| l.starts_with("machine: "))
        .unwrap();
    assert_eq!(
        lines[m + 1..m + 5],
        ["priority: high", "size: small", "category: bug", "---"],
        "{head}"
    );
    let history = text("history.jsonl");
    assert_eq!(history.lines().count(), 3, "{history}");
    for line in [
        r#""op":"priority","to":"high"}"#,
        r#""op":"size","to":"small"}"#,
        r#""op":"category","to":"bug"}"#,
    ] {
        assert!(history.contains(line), "{line}: {history}");
    }
    let (got, mut p) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!(got, it);
    let t = save_dir(&dir, &got, &mut p, &staging, Millis(40), &mut buf, None).unwrap();
    assert!(t.paths.is_empty(), "re-save wrote {:?}", t.paths);
    assert_eq!(files(&dir), want);
}

/// R4.2: main-era files carry no `dag` key and load as not materialized, re-save byte-identical
/// with no backfill, and the sealed one checks `Match`; a file with the key round-trips
/// byte-identical.
#[test]
fn dag_keys_absent_and_round_trip() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&s, &main);
    let staging = s.root.join("staging");
    let mut buf = Vec::new();
    for name in ["item-golden", "item-sealed"] {
        let fixture = Path::new(FIXTURES).join(name);
        let want = files(&fixture);
        let state = fs::read_to_string(fixture.join("state.json")).unwrap();
        assert!(!state.contains("\"dag\""), "{name}: {state}");
        let (item, _) = load_dir(&fixture, &mut buf).unwrap();
        assert_eq!(item.dag, None, "{name}");
        let dir = repo
            .data_dir()
            .join(LOGIN)
            .join("items")
            .join(item.id.to_string());
        copy_dir(&fixture, &dir);
        let sealed = name == "item-sealed";
        if sealed {
            assert_eq!(
                repo.seal_check(item.id, Millis(1)).unwrap().0,
                SealCheck::Match
            );
            continue;
        }
        let (got, mut p) = load_dir(&dir, &mut buf).unwrap();
        let t = save_dir(&dir, &got, &mut p, &staging, Millis(9), &mut buf, None).unwrap();
        assert!(t.paths.is_empty(), "{name} re-save wrote {:?}", t.paths);
        assert_eq!(files(&dir), want, "{name}");
    }

    let mut it = rules::fixture(ItemType::Spec, Status::InProgress);
    it.id = Id::from_raw([0x3f, 0x9a, 0x02, 0xd0, 1]);
    let mut d = rules::dag(&[("1", true), ("2", false)]);
    d.coords[1].rework_task = Some(rules::task(9));
    d.coords[1].rounds.push(pernix_model::Round {
        sha: rules::sha(5),
        verify_task: Some(rules::task(8)),
        verdict: Some(pernix_model::DagVerdict::Reject),
        at: Millis(70),
    });
    it.dag = Some(Box::new(d));
    repo.create(&it, Millis(30)).unwrap();
    let dir = repo.item_dir(it.id).unwrap();
    let want = files(&dir);
    let (got, mut p) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!(got, it);
    let t = save_dir(&dir, &got, &mut p, &staging, Millis(40), &mut buf, None).unwrap();
    assert!(t.paths.is_empty(), "re-save wrote {:?}", t.paths);
    assert_eq!(files(&dir), want);
}
