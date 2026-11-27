//! Catalog rows (R12.1-R12.3, design C13, probe F5/F6) against `FakeRuntime`, the fake CLI and the
//! synthetic fixtures in `tests/fixtures/orca/catalog/`.

mod support;

use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use pernix_orca::fake::{FakeRuntime, Script};
use pernix_orca::{
    AgentModels, CatalogMiss, CliEnv, Config, ErrorKind, Method, OrcaState, Path, Reader, Sections,
    Timeouts,
};

const S: u64 = 1_000;
/// T2b cadence (FD4).
const T2B: u64 = 300 * S;

fn catalog(name: &str) -> PathBuf {
    support::fixtures_dir().join("catalog").join(name)
}

struct Env {
    _scratch: support::Scratch,
    fake: FakeRuntime,
    cli: PathBuf,
}

impl Env {
    /// Fake runtime on the 1.4.259 fixtures (catalog rows from the catalog defaults); fake CLI
    /// answering only `agent installed --json` with `installed-cli.json`.
    fn new(tag: &str) -> Env {
        let scratch = support::Scratch::new(tag);
        let fake = FakeRuntime::start(&support::fixtures_dir().join("1.4.259"));
        let rule = format!(
            "agent installed --json\t{}\t0",
            catalog("installed-cli.json").display()
        );
        let cli = support::fake_cli(scratch.path(), &[&rule]);
        Env {
            _scratch: scratch,
            fake,
            cli,
        }
    }

    fn reader(&self) -> Reader {
        Reader::new(config(self.fake.user_data_dir(), &self.cli))
    }

    fn models(&self, file: &str) {
        self.fake
            .script(Method::ModelCatalog, Script::Fixture(catalog(file)));
    }

    fn catalog_calls(&self) -> Vec<String> {
        self.fake
            .calls()
            .into_iter()
            .filter(|(m, _)| &**m == "agentSession.modelCatalog")
            .map(|(_, p)| String::from_utf8(p.into_vec()).unwrap())
            .collect()
    }
}

fn config(user_data: &FsPath, cli: &FsPath) -> Config {
    Config {
        user_data_dir: Some(user_data.to_owned()),
        orca_cli: Some(cli.to_owned()),
        cli_env: CliEnv::default(),
        timeouts: Timeouts {
            socket: Duration::from_millis(500),
            worker_list: Duration::from_secs(2),
            cli: Duration::from_secs(5),
        },
    }
}

fn agents(r: &Reader) -> Vec<(String, Option<String>, bool)> {
    r.snapshot()
        .catalog
        .rows
        .agents
        .iter()
        .map(|a| {
            (
                a.id.to_string(),
                a.name.as_deref().map(str::to_owned),
                a.is_default,
            )
        })
        .collect()
}

fn models_of<'a>(r: &'a Reader, agent: &str) -> &'a AgentModels {
    let snap: &'a Arc<_> = r.snapshot();
    snap.catalog
        .rows
        .models
        .iter()
        .find(|m| &*m.agent == agent)
        .unwrap_or_else(|| panic!("no catalog entry for {agent}"))
}

/// `(model id, efforts)` of one agent's catalog.
fn listed(r: &Reader, agent: &str) -> Vec<(String, Vec<String>)> {
    models_of(r, agent)
        .models
        .iter()
        .map(|m| {
            let efforts = m.efforts.iter().map(|e| e.to_string()).collect();
            (m.id.to_string(), efforts)
        })
        .collect()
}

fn dropped(r: &Reader, m: Method) -> u64 {
    r.stats().dropped[m.index()]
}

fn own(v: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    v.iter()
        .map(|(id, e)| (id.to_string(), e.iter().map(|x| x.to_string()).collect()))
        .collect()
}

const CLAUDE: &[(&str, &[&str])] = &[
    (
        "claude-opus-5-5",
        &["low", "medium", "high", "xhigh", "max"],
    ),
    ("opus-5.5", &["high", "ultra"]),
    ("sonnet-5.5", &["low", "medium", "high"]),
    ("fable-5-2", &["medium", "X-High"]),
    ("haiku-5-5", &[]),
];

// R12.1 + F5: socket bare id strings + settings, CLI `{id,name,default}` rows, drops, shape error,
// socket shape error routed to the CLI, zero agents visible.
#[test]
fn installed_agents_strict_shape() {
    let env = Env::new("cat-agents");
    let mut r = env.reader();
    let t = r.tick(0);
    assert!(t.changed.contains(Sections::CATALOG));
    // Socket: disabled `opencode` left out (not a drop), default from `settings.defaultTuiAgent`.
    assert_eq!(
        agents(&r),
        [("claude".into(), None, true), ("codex".into(), None, false)]
    );
    let sec = &r.snapshot().catalog;
    assert_eq!((sec.path, sec.read_at), (Path::Socket, Some(0)));
    assert_eq!(dropped(&r, Method::AgentsInstalled), 0);

    // Invalid ids and a non-string are dropped and counted, never fatal.
    env.fake.script(
        Method::AgentsInstalled,
        Script::Fixture(catalog("installed-drops.json")),
    );
    r.tick(T2B);
    assert_eq!(
        agents(&r),
        [("claude".into(), None, false), ("codex".into(), None, true)]
    );
    assert_eq!(dropped(&r, Method::AgentsInstalled), 2);
    assert!(r.stats().first_drop[Method::AgentsInstalled.index()].is_some());

    // A reachable Orca with zero agents is a read list with no rows, not a kept old list.
    env.fake.script(
        Method::AgentsInstalled,
        Script::Fixture(catalog("installed-empty.json")),
    );
    let t = r.tick(2 * T2B);
    assert!(t.changed.contains(Sections::CATALOG));
    assert!(agents(&r).is_empty());
    assert!(r.snapshot().catalog.rows.models.is_empty());
    assert_eq!(r.snapshot().catalog.read_at, Some(2 * T2B));

    // Object rows on the socket (the CLI's shape): every row dropped -> shape error, not silence.
    env.fake.script(
        Method::AgentsInstalled,
        Script::Fixture(catalog("installed-objects.json")),
    );
    r.tick(3 * T2B);
    let e = r.last_error(Method::AgentsInstalled).expect("shape error");
    assert!(
        matches!(&e.kind, ErrorKind::Shape { .. }) && e.path == Path::Socket,
        "{e:?}"
    );
    // ... which routes the row to the CLI envelope `{ok, result:{agents:[{id,name,default}]}}`.
    let t = r.tick(4 * T2B);
    assert!(t.changed.contains(Sections::CATALOG));
    assert_eq!(
        agents(&r),
        [
            ("claude".into(), Some("Claude".into()), true),
            ("codex".into(), Some("Codex".into()), false)
        ]
    );
    assert_eq!(r.snapshot().catalog.path, Path::Cli);
    // `Not An Id` and the row without `id`.
    assert_eq!(dropped(&r, Method::AgentsInstalled), 4);
    let log = std::fs::read_to_string(env.cli.with_file_name("fake-orca.log")).unwrap();
    assert!(
        log.lines()
            .any(|l| l.starts_with("agent installed --json\t"))
    );
}

// R12.2 + F6: saved-only reads, drops, effort strings kept, incomplete / listing / unknown origin /
// shape / refused / unreachable = no catalog for that agent this round, last round's models kept.
#[test]
fn model_catalog_strict_shape() {
    let env = Env::new("cat-models");
    let mut r = env.reader();
    r.tick(0);
    assert_eq!(listed(&r, "claude"), own(CLAUDE));
    assert_eq!(
        listed(&r, "codex"),
        own(&[("gpt-6-luna", &["low", "high"])])
    );
    let opus = &models_of(&r, "claude").models[0];
    assert_eq!(opus.label.as_deref(), Some("Opus 5.5"));
    assert!(opus.is_default && !models_of(&r, "claude").models[1].is_default);
    assert_eq!(models_of(&r, "claude").miss, None);
    assert_eq!(dropped(&r, Method::ModelCatalog), 0);
    // One saved-only call per enabled agent; nothing that starts a listing (F6).
    assert_eq!(
        env.catalog_calls(),
        [
            r#"{"savedOnly":true,"agent":"claude"}"#,
            r#"{"savedOnly":true,"agent":"codex"}"#
        ]
    );

    // Calls go claude, codex in list order: scripts pair up per tick.
    env.models("models-drops.json");
    env.models("models-incomplete.json");
    let t = r.tick(T2B);
    assert!(t.changed.contains(Sections::CATALOG));
    // Bad id, non-object row, row without id; 17-byte, non-string and value-less efforts.
    assert_eq!(listed(&r, "claude"), own(&[("sonnet-5.5", &["high"])]));
    assert_eq!(dropped(&r, Method::ModelCatalog), 6);
    assert_eq!(models_of(&r, "claude").miss, None);
    let codex = models_of(&r, "codex");
    assert_eq!(codex.miss, Some(CatalogMiss::Incomplete));
    assert_eq!(
        listed(&r, "codex"),
        own(&[("gpt-6-luna", &["low", "high"])])
    );

    env.models("models-listing.json");
    env.models("models-unknown.json");
    r.tick(2 * T2B);
    assert_eq!(models_of(&r, "claude").miss, Some(CatalogMiss::Incomplete));
    assert_eq!(listed(&r, "claude"), own(&[("sonnet-5.5", &["high"])]));
    assert_eq!(models_of(&r, "codex").miss, Some(CatalogMiss::Incomplete));

    let refused: serde_json::Value =
        serde_json::from_slice(&std::fs::read(catalog("refused.json")).unwrap()).unwrap();
    let (code, message) = (
        refused["code"].as_str().unwrap(),
        refused["message"].as_str().unwrap(),
    );
    env.models("bad-shape.json");
    env.fake.script(
        Method::ModelCatalog,
        Script::Error {
            code: code.into(),
            message: message.into(),
        },
    );
    r.tick(3 * T2B);
    assert_eq!(models_of(&r, "claude").miss, Some(CatalogMiss::Shape));
    assert_eq!(
        models_of(&r, "codex").miss,
        Some(CatalogMiss::Refused {
            code: code.into(),
            message: message.into()
        })
    );
    // A catalog miss is per agent: no route moves (the 1.4.259 rows are partial on their own).
    assert!(
        match r.state() {
            OrcaState::Connected { .. } => true,
            OrcaState::Degraded { cli, off, .. } => cli.is_empty() && off.is_empty(),
            _ => false,
        },
        "{}",
        r.state()
    );

    env.fake.script(Method::ModelCatalog, Script::Delay(800));
    r.tick(4 * T2B);
    assert_eq!(models_of(&r, "claude").miss, Some(CatalogMiss::Unreachable));
    // Fresh again: the default fixtures.
    r.tick(5 * T2B);
    assert_eq!(listed(&r, "claude"), own(CLAUDE));
    assert_eq!(models_of(&r, "claude").miss, None);
    assert_eq!(models_of(&r, "codex").miss, None);
    assert!(
        env.catalog_calls()
            .iter()
            .all(|p| !p.contains("relist") && !p.contains("waitForListing"))
    );
}

// R12.3: an unchanged answer publishes nothing (DD4 hash): same rows `Arc`, no change bit.
#[test]
fn unchanged_catalog_publishes_nothing() {
    let env = Env::new("cat-same");
    let mut r = env.reader();
    r.tick(0);
    let before = Arc::clone(&r.snapshot().catalog.rows);
    let t = r.tick(T2B);
    assert!(!t.changed.contains(Sections::CATALOG), "{:?}", t.changed);
    assert!(Arc::ptr_eq(&before, &r.snapshot().catalog.rows));
    assert_eq!(env.catalog_calls().len(), 4, "both agents read again");
}

// R12.3: a reorder-only answer publishes, in Orca order (efforts inside a model keep theirs).
#[test]
fn reordered_catalog_publishes_orca_order() {
    let env = Env::new("cat-order");
    let mut r = env.reader();
    r.tick(0);
    env.models("models-reordered.json");
    let t = r.tick(T2B);
    assert!(t.changed.contains(Sections::CATALOG), "{:?}", t.changed);
    let mut want = own(CLAUDE);
    want.reverse();
    assert_eq!(listed(&r, "claude"), want);
}

/// Adds a reachable `status --json` to the fake CLI (Degraded instead of Unavailable).
fn cli_status(env: &Env) {
    use std::io::Write;
    let rule = format!(
        "status --json\t{}\t0\n",
        support::fixtures_dir()
            .join("1.4.259/cli/status.json")
            .display()
    );
    std::fs::OpenOptions::new()
        .append(true)
        .open(env.cli.with_file_name("fake-orca.cfg"))
        .unwrap()
        .write_all(rule.as_bytes())
        .unwrap();
}

// D22: socket down with the CLI up (Degraded, `ModelCatalog` off): every listed agent carries
// `Unreachable`, last good models kept.
#[test]
fn socket_down_marks_every_agent_unreachable() {
    let env = Env::new("cat-down");
    cli_status(&env);
    env.fake.stop();
    let mut r = env.reader();
    r.tick(0);
    assert!(
        matches!(r.state(), OrcaState::Degraded { .. }),
        "{}",
        r.state()
    );
    assert_eq!(
        agents(&r).iter().map(|a| a.0.as_str()).collect::<Vec<_>>(),
        ["claude", "codex"]
    );
    for a in ["claude", "codex"] {
        assert_eq!(models_of(&r, a).miss, Some(CatalogMiss::Unreachable), "{a}");
        assert!(models_of(&r, a).models.is_empty(), "{a}");
    }

    let env = Env::new("cat-drop");
    cli_status(&env);
    let mut r = env.reader();
    r.tick(0);
    assert_eq!(models_of(&r, "claude").miss, None);
    env.fake.stop();
    r.tick(T2B);
    assert!(
        matches!(r.state(), OrcaState::Degraded { off, .. } if off.iter().any(|(m, _)| *m == Method::ModelCatalog)),
        "{}",
        r.state()
    );
    for a in ["claude", "codex"] {
        assert_eq!(models_of(&r, a).miss, Some(CatalogMiss::Unreachable), "{a}");
    }
    assert_eq!(listed(&r, "claude"), own(CLAUDE));
}

// Review round 1 F3: a socket timeout on one agent marks the rest `Unreachable` without a call,
// so one T2b tick waits out the timeout once.
#[test]
fn timeout_skips_the_remaining_agents() {
    let env = Env::new("cat-timeout");
    let mut r = env.reader();
    r.tick(0);
    let before = env.catalog_calls().len();
    env.fake.script(Method::ModelCatalog, Script::Delay(800));
    r.tick(T2B);
    assert_eq!(
        env.catalog_calls().len() - before,
        1,
        "one call waits out the timeout"
    );
    for a in ["claude", "codex"] {
        assert_eq!(models_of(&r, a).miss, Some(CatalogMiss::Unreachable), "{a}");
    }
}
