//! Engine matrix from the Orca catalog (assignee-start C14).

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::Duration;

use pernix_engine::catalog::{self, FILE};
use pernix_engine::ci::testing::Scripted;
use pernix_engine::orca::Published;
use pernix_engine::rules::matrix::{Matrix, MatrixSource};
use pernix_engine::verify::TermIndex;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::{Effort, Millis};
use pernix_orca::fake::FakeRuntime;
use pernix_orca::{
    AgentModels, Catalog, CatalogMiss, CatalogModel, CliEnv, InstalledAgent, OrcaState, Path as RP,
    Reader, Reason, Sections, Snapshot, Timeouts,
};
use pernix_store::GitEnv;
use serde_json::Value;
use testutil::Scratch;

struct TestClock(AtomicI64, AtomicU64);

impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(self.0.load(Ordering::Relaxed))
    }
    fn mono_ms(&self) -> u64 {
        self.1.load(Ordering::Relaxed)
    }
}

struct NoEntropy;

impl Entropy for NoEntropy {
    fn fill(&self, buf: &mut [u8]) {
        buf.fill(7);
    }
}

const NOW: i64 = 1_795_000_000_000;
const MONO: u64 = 50_000;

fn clock() -> Arc<TestClock> {
    Arc::new(TestClock(AtomicI64::new(NOW), AtomicU64::new(MONO)))
}

fn core(s: &Scratch, data: &Path, clock: &Arc<TestClock>) -> Core {
    std::fs::create_dir_all(data).unwrap();
    let (clear, set) = s.env();
    let cfg = Config {
        data: DataDir(data.to_path_buf()),
        cap: 2,
        git: GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        },
        orca: pernix_orca::Config {
            user_data_dir: Some(s.root.join("orca")),
            orca_cli: None,
            cli_env: CliEnv(Box::new([])),
            timeouts: Timeouts::default(),
        },
        orca_install_dir: None,
        clock: Arc::clone(clock) as Arc<dyn Clock>,
        entropy: Arc::new(NoEntropy) as Arc<dyn Entropy>,
        github: Arc::new(Scripted::default()),
    };
    Core::open(cfg, &[], 7)
}

fn up() -> OrcaState {
    OrcaState::Connected {
        app_version: "1.4.278".into(),
        runtime_id: "rt".into(),
        protocol: Some(1),
        unread_hosts: 0,
        last_read: MONO,
    }
}

fn down() -> OrcaState {
    OrcaState::Unavailable {
        reason: Reason::NotRunning,
        since: MONO,
        last_good_read: Some(MONO),
    }
}

fn publish(state: OrcaState, cat: Arc<Catalog>, read_at: Option<u64>) -> Published {
    let mut snap = Snapshot::empty();
    snap.catalog.rows = cat;
    snap.catalog.read_at = read_at;
    let terms = Arc::new(TermIndex::build(
        &snap.terminals.rows,
        &snap.runs.rows,
        &snap.workers.rows,
    ));
    Published {
        snap: Arc::new(snap),
        state,
        paths: [(Sections::STATUS, RP::Socket); 9],
        fresh: Arc::new(std::array::from_fn(|_| AtomicU64::new(MONO))),
        terms,
        at: MONO,
        endpoint: None,
    }
}

fn agent(id: &str, is_default: bool) -> InstalledAgent {
    InstalledAgent {
        id: id.into(),
        name: None,
        is_default,
    }
}

fn model(id: &str, efforts: &[&str]) -> CatalogModel {
    CatalogModel {
        id: id.into(),
        label: Some(format!("{id} label").into()),
        is_default: false,
        efforts: efforts.iter().map(|&e| e.into()).collect(),
    }
}

fn entry(agent: &str, models: Vec<CatalogModel>, miss: Option<CatalogMiss>) -> AgentModels {
    AgentModels {
        agent: agent.into(),
        models: models.into(),
        miss,
    }
}

fn two(miss: Option<CatalogMiss>) -> Catalog {
    Catalog {
        agents: Box::new([agent("claude", true), agent("codex", false)]),
        models: Box::new([
            entry("claude", vec![model("opus-5.5", &["low", "high"])], None),
            entry("codex", vec![model("gpt-6-luna", &["low"])], miss),
        ]),
    }
}

fn efforts(m: &Matrix, agent: &str, model: &str) -> Vec<String> {
    let a = m.agent(agent).expect(agent);
    let x = a
        .models
        .iter()
        .find(|x| x.id.as_str() == model)
        .expect(model);
    x.efforts.iter().map(|e| e.as_str().to_owned()).collect()
}

fn fixture_catalog() -> Arc<Catalog> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/orca/1.4.259");
    let fake = FakeRuntime::start(&fixtures);
    let secs = Duration::from_secs(2);
    let mut reader = Reader::new(pernix_orca::Config {
        user_data_dir: Some(fake.user_data_dir().to_owned()),
        orca_cli: Some(fake.user_data_dir().join("no-orca")),
        cli_env: CliEnv::default(),
        timeouts: Timeouts {
            socket: secs,
            worker_list: secs,
            cli: secs,
        },
    });
    let mut now = 1_000;
    while reader.snapshot().catalog.rows.models.is_empty() && now < 100_000 {
        reader.tick(now);
        now += 1_000;
    }
    Arc::clone(&reader.snapshot().catalog.rows)
}

#[test]
fn matrix_built_from_catalog() {
    let (m, _) = catalog::build(&fixture_catalog(), Millis(NOW));
    assert_eq!(m.source, MatrixSource::Orca);
    assert_eq!(m.reason, None);
    assert_eq!(m.read_at, Some(Millis(NOW)));
    let names: Vec<&str> = m.agents().iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["claude", "codex"], "opencode is disabled in Orca");
    let claude = m.agent("claude").unwrap();
    assert!(claude.is_default && !m.agent("codex").unwrap().is_default);
    assert_eq!(&*claude.label, "claude");
    let rows: Vec<(&str, &str, bool, bool)> = claude
        .models
        .iter()
        .map(|x| (x.id.as_str(), &*x.label, x.is_default, x.recommended))
        .collect();
    assert_eq!(
        rows,
        [
            ("claude-opus-5-5", "Opus 5.5", true, true),
            ("opus-5.5", "Opus 5.5 alias", false, true),
            ("sonnet-5.5", "Sonnet 5.5", false, false),
            ("fable-5-2", "Fable 5.2", false, true),
            ("haiku-5-5", "Haiku 5.5", false, false),
        ]
    );
    let codex: Vec<&str> = m
        .agent("codex")
        .unwrap()
        .models
        .iter()
        .map(|x| x.id.as_str())
        .collect();
    assert_eq!(codex, ["gpt-6-luna"]);
    let v: Value = serde_json::to_value(catalog::view(&m)).unwrap();
    assert_eq!(v["source"], "orca");
    assert_eq!(v["agents"][0]["models"][0]["id"], "claude-opus-5-5");
    assert_eq!(v["agents"][0]["models"][0]["recommended"], true);
}

#[test]
fn matrix_efforts_exactly_as_listed() {
    let (m, log) = catalog::build(&fixture_catalog(), Millis(NOW));
    assert_eq!(
        efforts(&m, "claude", "claude-opus-5-5"),
        ["low", "medium", "high", "xhigh", "max"]
    );
    assert_eq!(efforts(&m, "claude", "opus-5.5"), ["high", "ultra"]);
    assert_eq!(efforts(&m, "claude", "fable-5-2"), ["medium"]);
    assert!(efforts(&m, "claude", "haiku-5-5").is_empty());
    assert_eq!(efforts(&m, "codex", "gpt-6-luna"), ["low", "high"]);
    assert_eq!(log, ["catalog claude/fable-5-2: 1 effort values dropped"]);
    let e = Effort::parse("xhigh").unwrap();
    assert!(
        m.check(Some("claude"), Some("claude-opus-5-5"), Some(e), false)
            .is_ok()
    );
    assert!(
        m.check(Some("claude"), Some("opus-5.5"), Some(e), false)
            .is_err()
    );
}

#[test]
fn matrix_source_states() {
    let (m, _) = catalog::build(&two(None), Millis(NOW));
    assert_eq!((m.source, m.reason.as_deref()), (MatrixSource::Orca, None));

    let refused = CatalogMiss::Refused {
        code: "fake_capability_denied".into(),
        message: "savedOnly is not supported by this host".into(),
    };
    for (miss, why) in [
        (
            refused,
            "catalog refused by Orca for codex: fake_capability_denied savedOnly is not supported by this host",
        ),
        (CatalogMiss::Shape, "catalog shape unknown for codex"),
        (CatalogMiss::Incomplete, "catalog incomplete for codex"),
        (CatalogMiss::Unreachable, "catalog unreachable for codex"),
    ] {
        let (m, _) = catalog::build(&two(Some(miss)), Millis(NOW));
        assert_eq!(m.source, MatrixSource::AgentsOnly);
        assert_eq!(m.reason.as_deref(), Some(why));
        assert!(m.agent("codex").unwrap().models.is_empty(), "{why}");
        assert_eq!(m.agent("claude").unwrap().models.len(), 1);
    }
    let mut c = two(Some(CatalogMiss::Shape));
    c.models[0].miss = Some(CatalogMiss::Incomplete);
    let (m, _) = catalog::build(&c, Millis(NOW));
    assert_eq!(
        m.reason.as_deref(),
        Some("catalog incomplete for claude; catalog shape unknown for codex")
    );
    let c = Catalog {
        agents: Box::new([agent("claude", true)]),
        models: Box::new([]),
    };
    let (m, _) = catalog::build(&c, Millis(NOW));
    assert_eq!(m.reason.as_deref(), Some("catalog unreachable for claude"));
    let (m, _) = catalog::build(&Catalog::default(), Millis(NOW));
    assert_eq!(m.source, MatrixSource::Orca);
    assert!(m.agents().is_empty() && m.read_at.is_some());

    let s = Scratch::new();
    let clock = clock();
    let mut core = core(&s, &s.root.join("data"), &clock);
    assert_eq!(core.matrix().source, MatrixSource::Unavailable);
    assert_eq!(
        core.matrix().reason.as_deref(),
        Some("nothing read from Orca and no last-good list")
    );
    let cat = Arc::new(two(None));
    core.sync_matrix(&publish(up(), Arc::new(Catalog::default()), None));
    assert_eq!(core.matrix().source, MatrixSource::Unavailable);
    core.sync_matrix(&publish(up(), Arc::clone(&cat), Some(MONO - 10_000)));
    assert_eq!(core.matrix().source, MatrixSource::Orca);
    assert_eq!(core.matrix().read_at, Some(Millis(NOW - 10_000)));
    let json: Value = serde_json::from_slice(&core.agents_json()).unwrap();
    assert_eq!(json["source"], "orca");
    let before = Arc::clone(core.matrix());
    core.sync_matrix(&publish(up(), Arc::clone(&cat), Some(MONO - 10_000)));
    assert!(Arc::ptr_eq(&before, core.matrix()));
    clock.0.store(NOW + 60_000, Ordering::Relaxed);
    core.sync_matrix(&publish(down(), Arc::clone(&cat), Some(MONO - 10_000)));
    let m = core.matrix();
    assert_eq!(m.source, MatrixSource::Stale);
    assert_eq!(m.agents, before.agents, "last value kept");
    assert_eq!(m.read_at, Some(Millis(NOW - 10_000)));
    assert_eq!(
        m.reason.as_deref(),
        Some(&*format!(
            "orca unreachable since {}; last list read {}",
            catalog::utc(Millis(NOW + 60_000)),
            catalog::utc(Millis(NOW - 10_000))
        ))
    );
    let json: Value = serde_json::from_slice(&core.agents_json()).unwrap();
    assert_eq!(json["source"], "stale");
    core.sync_matrix(&publish(up(), cat, Some(MONO - 10_000)));
    assert_eq!(core.matrix().source, MatrixSource::Orca);
    assert_eq!(catalog::utc(Millis(NOW)), "2026-11-18T11:06:40Z");
}

#[test]
fn last_good_survives_restart() {
    let s = Scratch::new();
    let clock = clock();
    let data = s.root.join("data");
    let mut a = core(&s, &data, &clock);
    a.sync_matrix(&publish(up(), Arc::new(two(None)), Some(MONO)));
    let saved = Arc::clone(a.matrix());
    drop(a);
    let file: Value = serde_json::from_slice(&std::fs::read(data.join(FILE)).unwrap()).unwrap();
    assert_eq!(file["source"], "orca");
    assert!(!data.join(format!("{FILE}.tmp")).exists());
    let before = std::fs::read(data.join(FILE)).unwrap();
    let mut b = core(&s, &data, &clock);
    let m = b.matrix();
    assert_eq!(m.source, MatrixSource::Stale);
    assert_eq!(m.agents, saved.agents);
    assert_eq!(m.read_at, Some(Millis(NOW)));
    assert_eq!(
        m.reason.as_deref(),
        Some(&*format!(
            "last-good list from {}, no Orca read yet",
            catalog::utc(Millis(NOW))
        ))
    );
    b.sync_matrix(&publish(down(), Arc::new(Catalog::default()), None));
    assert_eq!(b.matrix().source, MatrixSource::Stale);
    b.sync_matrix(&publish(
        up(),
        Arc::new(two(Some(CatalogMiss::Shape))),
        Some(MONO),
    ));
    assert_eq!(b.matrix().source, MatrixSource::AgentsOnly);
    drop(b);
    assert_eq!(std::fs::read(data.join(FILE)).unwrap(), before);

    let seed = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/orca/catalog/last-good.json");
    std::fs::copy(seed, data.join(FILE)).unwrap();
    let c = core(&s, &data, &clock);
    let ids: Vec<&str> = c
        .matrix()
        .agent("claude")
        .unwrap()
        .models
        .iter()
        .map(|m| m.id.as_str())
        .collect();
    assert_eq!(ids, ["opus-5.5", "sonnet-5.5"]);
    assert_eq!(c.matrix().source, MatrixSource::Stale);
    drop(c);

    std::fs::write(data.join(FILE), b"{not json").unwrap();
    let d = core(&s, &data, &clock);
    let bad = format!("{FILE}.bad-{NOW}");
    assert_eq!(d.matrix().source, MatrixSource::Unavailable);
    assert_eq!(
        d.matrix().reason.as_deref(),
        Some(&*format!("last-good list malformed, renamed {bad}"))
    );
    assert!(data.join(&bad).exists() && !data.join(FILE).exists());
}
