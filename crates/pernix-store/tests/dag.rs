//! Spec-engine task 3: `state.json` key `dag` (R4.1), last-writer-wins on it (R4.5) and the
//! tasks of a lost `dag` record read back from `Lww` history (ruling a).

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::text::{parse_idem_key, parse_model_name};
use pernix_model::{
    ActorRef, Channel, Dag, DagVerdict, Effort, Item, ItemType, LwwLoss, Millis, Op, Round, Status,
    VerifyMode,
};
use pernix_store::testing::{load_dir, save_dir};
use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts, StoreError, lost_dag_tasks};
use support::testutil::Scratch;

struct Policy(bool);
impl PushPolicy for Policy {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        self.0
    }
}

fn open(s: &Scratch, main: &Path, push: bool, now: i64) -> Repo {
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
    Repo::open(&o, Millis(now)).unwrap().0
}

fn spec_item() -> Item {
    rules::fixture(ItemType::Spec, Status::InProgress)
}

/// A DAG with one coord carrying every optional key and one carrying none.
fn full_dag() -> Dag {
    let mut d = rules::dag(&[("1", false), ("2.1", true)]);
    let c = &mut d.coords[0];
    c.replaced = Box::new([rules::task(200), rules::task(201)]);
    c.pick.model = Some(parse_model_name("claude-opus-5-5").unwrap());
    c.pick.effort = Some(Effort::parse("high").unwrap());
    c.verify = VerifyMode::Custom("run the perf suite twice".into());
    c.isolation = true;
    c.spec_hash = 0x0123_4567_89ab_cdef;
    c.removed = true;
    c.rounds = vec![
        Round {
            sha: rules::sha(3),
            verify_task: Some(rules::task(202)),
            verdict: Some(DagVerdict::Reject),
            at: Millis(1_000),
        },
        Round {
            sha: rules::sha(4),
            verify_task: None,
            verdict: None,
            at: Millis(2_000),
        },
    ];
    c.rework = 1;
    c.rework_task = Some(rules::task(203));
    c.escalated = Some(Millis(3_000));
    c.grants = 2;
    d.coords[1].verify = VerifyMode::None;
    d
}

fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read(&p).unwrap())
        })
        .collect();
    out.sort();
    out
}

/// R4.1: every stored DAG field round-trips; optional keys are omitted when unset.
#[test]
fn dag_state_round_trip() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&s, &main, false, 0);
    let mut it = spec_item();
    it.dag = Some(Box::new(full_dag()));
    repo.create(&it, Millis(10)).unwrap();
    let dir = repo.item_dir(it.id).unwrap();
    let want = files(&dir);
    let state = fs::read_to_string(dir.join("state.json")).unwrap();
    for key in [
        "\"dag\"",
        "\"from\": \"at_",
        "\"hash\": \"sha256:",
        "\"specHash\": \"0123456789abcdef\"",
        "\"verify\": \"run the perf suite twice\"",
        "\"verify\": \"none\"",
        "\"reworkTask\"",
        "\"verifyTask\"",
        "\"verdict\": \"reject\"",
        "\"escalated\": \"",
        "\"grants\": 2",
    ] {
        assert!(state.contains(key), "{key}: {state}");
    }
    // Coord 2.1 sets none of the optional keys: each optional key appears once (coord 1 only).
    for key in [
        "\"replaced\"",
        "\"model\"",
        "\"effort\"",
        "\"isolation\"",
        "\"removed\"",
        "\"rounds\"",
        "\"rework\"",
        "\"approved\"",
    ] {
        let n = state.matches(&format!("{key}:")).count();
        assert_eq!(n, 1, "{key}: {state}");
    }

    let mut buf = Vec::new();
    let (got, mut p) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!(got, it);
    let staging = s.root.join("staging");
    let t = save_dir(&dir, &got, &mut p, &staging, Millis(20), &mut buf, None).unwrap();
    assert!(t.paths.is_empty(), "re-save wrote {:?}", t.paths);
    assert_eq!(files(&dir), want);
}

fn with_origin(s: &Scratch, name: &str, bare: &Path) -> PathBuf {
    let main = s.repo(name);
    s.ok(&main, &["remote", "add", "origin", bare.to_str().unwrap()]);
    s.ok(&main, &["push", "-q", "origin", "main"]);
    main
}

/// R4.5: two machines change one item's DAG between syncs; both resolve last-writer-wins to the
/// later DAG and keep the losing `state.json` text, with its `dag` key, in `Lww` history.
#[test]
fn dag_lww_losers_in_history() {
    let s = Scratch::new();
    let bare = s.bare("remote.git");
    let side = s.bare("side.git");
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open(&s, &a_main, true, 0);
    let mut it = spec_item();
    it.dag = Some(Box::new(rules::dag(&[("1", false)])));
    let id = it.id;
    a.create(&it, Millis(1)).unwrap();
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open(&s, &b_main, true, 3);

    let mut ia = a.load(id).unwrap();
    ia.dag.as_mut().unwrap().coords[0].task = rules::task(101);
    a.save(&ia, Millis(100)).unwrap();
    let mut ib = b.load(id).unwrap();
    ib.dag.as_mut().unwrap().coords[0].approved = true;
    b.save(&ib, Millis(200)).unwrap(); // later `wrote`: B's unit wins
    a.commit(Millis(210)).unwrap();
    b.commit(Millis(210)).unwrap();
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

    for repo in [&mut a, &mut b] {
        let got = repo.load(id).unwrap();
        assert_eq!(got.dag, ib.dag, "winner's DAG");
        let loss = got
            .history
            .as_slice()
            .iter()
            .find_map(|e| match &e.op {
                Op::Lww(x) => Some(x.clone()),
                _ => None,
            })
            .unwrap();
        assert!(loss.state.contains("\"dag\""), "{}", loss.state);
        assert!(
            loss.state.contains(rules::task(101).as_str()),
            "loser task: {}",
            loss.state
        );
        assert_eq!(
            lost_dag_tasks(&got),
            [(rules::coord("1"), rules::task(101))],
            "ruling a"
        );
    }
}

/// Ruling (a): every task of a loser `dag` record absent from the current DAG comes back once,
/// including replaced, verify and rework tasks; tasks the current DAG still holds do not.
#[test]
fn lost_dag_tasks_from_lww_loser() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&s, &main, false, 0);
    let mut loser = spec_item();
    loser.dag = Some(Box::new(full_dag()));
    repo.create(&loser, Millis(10)).unwrap();
    let state = fs::read_to_string(repo.item_dir(loser.id).unwrap().join("state.json")).unwrap();

    let mut it = spec_item();
    // The current DAG keeps coord 2.1's task and one replaced id of coord 1.
    let mut cur = rules::dag(&[("2.1", false)]);
    cur.coords[0].replaced = Box::new([rules::task(200)]);
    it.dag = Some(Box::new(cur));
    assert!(lost_dag_tasks(&it).is_empty(), "no Lww history");
    for (n, key) in [(1, "lww-1"), (2, "lww-2")] {
        // Two Lww events with the same loser: no duplicates.
        it.history.append(
            Millis(20),
            ActorRef::System,
            Channel::Ui,
            parse_idem_key(key).unwrap(),
            n,
            Op::Lww(Box::new(LwwLoss {
                won_at: Millis(15),
                lost_at: Millis(10),
                item_md: "".into(),
                state: state.clone().into(),
                fields: None,
                won_on: None,
                lost_on: None,
            })),
        );
    }
    let c1 = rules::coord("1");
    let c1_task = loser.dag.as_ref().unwrap().coords[0].task;
    assert_eq!(
        lost_dag_tasks(&it),
        [
            (c1, c1_task),
            (c1, rules::task(201)),
            (c1, rules::task(202)),
            (c1, rules::task(203)),
        ]
    );

    it.dag = None;
    let all = lost_dag_tasks(&it);
    assert_eq!(all.len(), 6, "{all:?}");
    assert!(all.contains(&(rules::coord("2.1"), rules::dag_coord("2.1", true).task)));
}
