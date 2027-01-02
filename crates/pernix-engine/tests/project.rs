//! project-store task 4: `Core::project_*` over scratch stores (D1, D4-D6, D13, D16).

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use pernix_engine::core::{CoreError, RepoState};
use pernix_engine::events::Since;
use pernix_engine::roots::Root;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
    parse_repo_key,
};
use pernix_model::wire::{
    BoardQuery, Did, ExpertReason, ExpertSave, ExpertSaveCode, ExpertSaveRefusal, ExpertSaved,
    HISTORY_PAGE_BYTES, ProjectChange, ProjectCommand, ProjectMigratePart, ProjectMigrateRequest,
    ProjectWriteResult, SaveCode,
};
use pernix_model::{
    Actor, AgentActor, Channel, CreateItem, ExpertMark, ItemId, ItemType, Millis, ProjectEvent,
    ProjectEventId, ProjectKey, ProjectOp, RuleError, Status,
};
use pernix_orca::{Partial, Project, Snapshot};
use pernix_store::{GitEnv, StoreError};
use serde_json::Value;
use testutil::Scratch;

struct TestClock(AtomicI64);
impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(self.0.load(Ordering::Relaxed))
    }
    fn mono_ms(&self) -> u64 {
        0
    }
}

/// A counter in every 5-byte chunk: distinct ids across every core of one `Env`.
#[derive(Default)]
struct Counter(AtomicU64);
impl Entropy for Counter {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(5) {
            let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&[n[0], n[1], n[2], n[3], 0x5a][..chunk.len()]);
        }
    }
}

struct Env {
    s: Scratch,
    clock: Arc<TestClock>,
    ent: Arc<Counter>,
    /// `GIT_TRACE` file of every git run, when set.
    trace: Option<PathBuf>,
}

impl Env {
    fn new() -> Env {
        Env {
            s: Scratch::new(),
            clock: Arc::new(TestClock(AtomicI64::new(1_000_000))),
            ent: Arc::new(Counter::default()),
            trace: None,
        }
    }

    fn config(&self, data: &Path) -> Config {
        std::fs::create_dir_all(data).unwrap();
        let (clear, mut set) = self.s.env();
        if let Some(t) = &self.trace {
            set.push(("GIT_TRACE".into(), t.into()));
        }
        Config {
            data: DataDir(data.to_path_buf()),
            cap: 2,
            git: GitEnv {
                clear,
                set,
                remove: Vec::new(),
                credential_filter: false,
            },
            orca: pernix_orca::Config {
                user_data_dir: Some(self.s.root.join("orca")),
                orca_cli: None,
                cli_env: pernix_orca::CliEnv(Box::new([])),
                timeouts: pernix_orca::Timeouts::default(),
            },
            orca_install_dir: None,
            clock: Arc::clone(&self.clock) as Arc<dyn Clock>,
            entropy: Arc::clone(&self.ent) as Arc<dyn Entropy>,
            github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
        }
    }

    /// Core over `repos` (orca id, main path), data dir `<root>/<data>`, each bound to `login`.
    fn core(&self, repos: &[(&str, &Path)], data: &str, login: &str) -> Core {
        let core = self.core_some_closed(repos, data, login);
        for i in 0..repos.len() {
            assert!(
                core.slots()[i].repo.is_some(),
                "{:?}",
                core.slots()[i].state
            );
        }
        core
    }

    /// As `core`, but a slot whose checkout is gone (its path does not exist) may stay closed.
    fn core_some_closed(&self, repos: &[(&str, &Path)], data: &str, login: &str) -> Core {
        self.core_with(repos, data, login, None)
    }

    /// As `core_some_closed`; the first fetch of the repo `opening` does not run, so it is still
    /// opening.
    fn core_with(
        &self,
        repos: &[(&str, &Path)],
        data: &str,
        login: &str,
        opening: Option<&str>,
    ) -> Core {
        let roots: Vec<Root> = repos
            .iter()
            .map(|(id, main)| Root {
                orca_id: (*id).into(),
                name: "".into(),
                path: main.to_path_buf(),
                folder: *id == "folder",
                remote: None,
            })
            .collect();
        let mut core = Core::open(self.config(&self.s.root.join(data)), &roots, 7);
        for (i, (id, _)) in repos.iter().enumerate() {
            let s = &core.slots()[i];
            if s.state == RepoState::NeedsLogin && s.path.exists() {
                core.bind_login(id, login, None).unwrap();
            }
            // First fetches run inline, as `pernix-net` would (fetch-off-core-lock).
            for (job, key) in core.first_jobs() {
                if opening.is_some_and(|id| id == &*key.0) {
                    continue;
                }
                core.fold_first(&key, job.run(), self.clock.now());
            }
        }
        core
    }

    fn tick(&self) {
        self.clock.0.fetch_add(1_000, Ordering::Relaxed);
    }
}

/// Orca snapshot listing `projects` as (name, repo ids).
fn snap(projects: &[(&str, &[&str])]) -> Arc<Snapshot> {
    let mut s = Snapshot::empty();
    s.projects.rows = projects
        .iter()
        .map(|(name, repos)| Project {
            id: format!("id-{name}").into(),
            name: (*name).into(),
            repo_ids: repos.iter().map(|r| (*r).into()).collect(),
        })
        .collect::<Vec<_>>()
        .into();
    Arc::new(s)
}

fn pk(s: &str) -> ProjectKey {
    parse_project_key(s).unwrap()
}

fn render() -> impl FnMut(&str) -> Arc<str> {
    |s: &str| Arc::from(format!("<p>{s}</p>"))
}

fn fm() -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle("term_f1").unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman: true,
    })
}

#[allow(clippy::needless_pass_by_value)] // call sites build the command inline
fn write(
    core: &mut Core,
    key: &str,
    k: &str,
    c: ProjectCommand,
    actor: &Actor,
    ch: Channel,
) -> Result<ProjectWriteResult, CoreError> {
    core.project_command(&pk(key), &c, parse_idem_key(k).unwrap(), actor, ch)
}

fn h(core: &mut Core, k: &str, c: ProjectCommand) -> ProjectWriteResult {
    write(core, "proj", k, c, &Actor::Human, Channel::Ui).unwrap()
}

fn view(core: &Core, key: &str, retired: bool) -> Result<Value, CoreError> {
    let mut out = Vec::new();
    core.project_view(&pk(key), retired, true, &mut render(), &mut out)?;
    Ok(serde_json::from_slice(&out).unwrap())
}

fn v(core: &Core) -> Value {
    view(core, "proj", false).unwrap()
}

fn history(core: &Core, key: &str) -> Value {
    page(core, key, None, 200).unwrap()
}

fn page(
    core: &Core,
    key: &str,
    before: Option<ProjectEventId>,
    limit: usize,
) -> Result<Value, CoreError> {
    let mut out = Vec::new();
    core.project_history(&pk(key), before, limit, true, &mut render(), &mut out)?;
    Ok(serde_json::from_slice(&out).unwrap())
}

fn kinds(h: &Value) -> Vec<&str> {
    h.as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect()
}

fn charter(base: Option<ProjectEventId>, text: &str) -> ProjectCommand {
    ProjectCommand::SaveCharter {
        base,
        text: text.into(),
        resolves: None,
    }
}

fn ruling(quote: &str) -> ProjectCommand {
    ProjectCommand::AddRuling {
        quote: quote.into(),
        given: None,
        source: None,
        item: None,
    }
}

fn path_ctx(p: &str) -> ProjectCommand {
    ProjectCommand::AddContext {
        path: Some(p.into()),
        link: None,
        why: "because".into(),
    }
}

/// `alice/project/events.jsonl` in slot `ix`'s data worktree.
fn file(core: &Core, ix: usize, login: &str) -> PathBuf {
    core.slots()[ix]
        .repo
        .as_ref()
        .unwrap()
        .data_dir()
        .join(login)
        .join("project/events.jsonl")
}

fn lines(core: &Core, ix: usize) -> Vec<String> {
    std::fs::read_to_string(file(core, ix, "alice"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// `alice/project/experts.jsonl` in slot `ix`'s data worktree.
fn expert_file(core: &Core, ix: usize) -> PathBuf {
    core.slots()[ix]
        .repo
        .as_ref()
        .unwrap()
        .data_dir()
        .join("alice/project/experts.jsonl")
}

fn expert_lines(core: &Core, ix: usize) -> Vec<String> {
    std::fs::read_to_string(expert_file(core, ix))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn frames(core: &Core) -> Vec<String> {
    match core.log().since(core.log().boot(), 0) {
        Since::Replay(it) => it
            .map(|e| String::from_utf8(e.frame.to_vec()).unwrap())
            .collect(),
        Since::Resync => Vec::new(),
    }
}

fn project_frames(core: &Core) -> usize {
    frames(core)
        .iter()
        .filter(|f| f.contains("\nevent: project\ndata: {\"project\":\"proj\"}\n\n"))
        .count()
}

/// One repo `pernix` in project `proj`.
fn one(env: &Env) -> Core {
    let main = env.s.repo("r");
    let mut core = env.core(&[("pernix", &main)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["pernix"])]));
    core
}

fn rev(r: &Value) -> ProjectEventId {
    ProjectEventId::parse(r.as_str().unwrap()).unwrap()
}

// ---- charter ----

/// R1.1: no charter -> empty view, no error; a save shows text, version, who and when.
#[test]
fn charter_empty_then_saved_view() {
    let env = Env::new();
    let mut core = one(&env);
    let e = v(&core);
    assert!(e.get("charter").is_none(), "{e}");
    assert_eq!(e["conflicts"], Value::Array(vec![]));
    assert_eq!(e["rulings"], Value::Array(vec![]));
    assert_eq!(e["context"], Value::Array(vec![]));
    assert_eq!(e["repos"], 1);
    let r = h(&mut core, "c1", charter(None, "# Charter"));
    assert_eq!((r.held, r.repos, &*r.summary), (1, 1, "Saved."));
    let c = &v(&core)["charter"];
    assert_eq!(c["text"], "# Charter");
    assert_eq!(c["html"], "<p># Charter</p>");
    assert_eq!(c["version"], 1);
    assert_eq!(rev(&c["rev"]), r.id);
    assert_eq!(c["by"], serde_json::json!("human"));
    assert_eq!(c["at"], 1_000_000);
}

/// R1.2: a save from the current rev is version 2; history holds the previous text.
#[test]
fn save_appends_version_previous_in_history() {
    let env = Env::new();
    let mut core = one(&env);
    let first = h(&mut core, "c1", charter(None, "one"));
    env.tick();
    let second = h(&mut core, "c2", charter(Some(first.id), "two"));
    let c = &v(&core)["charter"];
    assert_eq!(
        (c["version"].as_u64(), c["text"].as_str()),
        (Some(2), Some("two"))
    );
    let hist = history(&core, "proj");
    assert_eq!(kinds(&hist), ["charter-saved", "charter-saved"]);
    assert_eq!(rev(&hist[0]["id"]), second.id);
    assert_eq!(hist[0]["previous"]["text"], "one");
    assert_eq!(hist[0]["previous"]["version"], 1);
    assert!(hist[1].get("previous").is_none());
    assert_eq!(lines(&core, 0).len(), 2);
}

/// R1.3: a save from a rev that is not current is `stale-charter`, naming it; nothing written.
#[test]
fn stale_base_refused_nothing_written() {
    let env = Env::new();
    let mut core = one(&env);
    let first = h(&mut core, "c1", charter(None, "one"));
    let before = std::fs::read(file(&core, 0, "alice")).unwrap();
    let other = ProjectEventId::from_raw([9; 5]);
    for (k, base) in [("c2", None), ("c3", Some(other))] {
        let e = write(
            &mut core,
            "proj",
            k,
            charter(base, "two"),
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap_err();
        let CoreError::Store(s @ StoreError::StaleCharter { current }) = &e else {
            panic!("{e:?}")
        };
        assert_eq!(*current, Some((1, first.id)));
        assert_eq!(
            s.to_string(),
            format!(
                "the charter changed since you opened it; current version 1 ({})",
                first.id
            )
        );
    }
    assert_eq!(std::fs::read(file(&core, 0, "alice")).unwrap(), before);
    assert_eq!(v(&core)["charter"]["text"], "one");
}

/// Pushes A's commits and merges them into B (B commits its own first).
fn sync(env: &Env, a: &mut Core, b: &mut Core) {
    env.tick();
    let now = env.clock.now();
    a.commit_due(now, true);
    b.commit_due(now, true);
    if let Some((job, key)) = a.push_job(0) {
        a.fold_push(&key, job.run(), now);
    }
    let (job, key) = b.fetch_job(0).unwrap();
    b.fold_fetch(&key, job.run(), now);
    assert!(
        !matches!(b.slots()[0].state, RepoState::FetchFailing { .. }),
        "{:?}",
        b.slots()[0].state
    );
}

/// Clones A and B of one remote, both login alice, in project `proj`.
fn two_clones(env: &Env) -> (Core, Core) {
    let bare = env.s.bare("remote.git");
    let ma = env.s.repo("a");
    env.s
        .ok(&ma, &["remote", "add", "origin", bare.to_str().unwrap()]);
    env.s.ok(&ma, &["push", "-q", "origin", "main"]);
    let mb = env.s.clone(&bare, "b");
    let mut a = env.core(&[("pernix", &ma)], "data-a", "alice");
    let mut b = env.core(&[("pernix", &mb)], "data-b", "alice");
    assert!(a.set_push("pernix", true).unwrap());
    for c in [&mut a, &mut b] {
        c.observe_projects(&snap(&[("proj", &["pernix"])]));
    }
    (a, b)
}

/// R1.3, D4: both clones save from one rev; after sync the higher `(v, id)` is current, the
/// other is a conflict with its text, the UI gets a frame, and `resolves` settles it.
#[test]
fn two_clone_saves_conflict_surfaced() {
    let env = Env::new();
    let (mut a, mut b) = two_clones(&env);
    let x = h(&mut a, "c1", charter(None, "base"));
    sync(&env, &mut a, &mut b);
    assert_eq!(rev(&v(&b)["charter"]["rev"]), x.id);
    let ra = h(&mut a, "c2", charter(Some(x.id), "from a"));
    let rb = h(&mut b, "c3", charter(Some(x.id), "from b"));
    let frames_before = project_frames(&b);
    sync(&env, &mut a, &mut b);
    assert_eq!(project_frames(&b), frames_before + 1, "{:?}", frames(&b));
    let e = v(&b);
    let (win, lose, lose_text) = if ra.id > rb.id {
        (ra.id, rb.id, "from b")
    } else {
        (rb.id, ra.id, "from a")
    };
    assert_eq!(rev(&e["charter"]["rev"]), win);
    let conflicts = e["conflicts"].as_array().unwrap();
    assert_eq!(conflicts.len(), 1, "{e}");
    assert_eq!(rev(&conflicts[0]["rev"]), lose);
    assert_eq!(conflicts[0]["text"], lose_text);
    assert_eq!(conflicts[0]["version"], 2);
    // Every version stays in history with its text.
    let hist = history(&b, "proj");
    let texts: Vec<&str> = hist
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["charter"]["text"].as_str().unwrap())
        .collect();
    assert!(
        texts.contains(&"from a") && texts.contains(&"from b"),
        "{texts:?}"
    );
    let settle = ProjectCommand::SaveCharter {
        base: Some(win),
        text: "merged".into(),
        resolves: Some(Box::new([lose])),
    };
    h(&mut b, "c4", settle);
    let e = v(&b);
    assert_eq!(e["conflicts"], Value::Array(vec![]), "{e}");
    assert_eq!(e["charter"]["version"], 3);
}

/// R1.6, R2.7, R3.7: same key and content -> first result, nothing written; other content -> conflict.
#[test]
fn retry_same_key_returns_first() {
    let env = Env::new();
    let mut core = one(&env);
    let c = h(&mut core, "k-charter", charter(None, "one"));
    let r = h(&mut core, "k-ruling", ruling("ship it"));
    let x = h(&mut core, "k-ctx", path_ctx("docs/a.md"));
    let gone = h(
        &mut core,
        "k-retire",
        ProjectCommand::RetireRuling { id: r.id },
    );
    let n = lines(&core, 0).len();
    for (k, cmd, first) in [
        ("k-charter", charter(None, "one"), c.id),
        ("k-ruling", ruling("ship it"), r.id),
        ("k-ctx", path_ctx("docs/a.md"), x.id),
        // Retired now: the retry still answers the first result, not `not-found`.
        (
            "k-retire",
            ProjectCommand::RetireRuling { id: r.id },
            gone.id,
        ),
    ] {
        let again = h(&mut core, k, cmd);
        assert_eq!(again.id, first, "{k}");
        assert_eq!((again.held, again.repos), (1, 1));
    }
    assert_eq!(lines(&core, 0).len(), n);
    for (k, cmd) in [
        ("k-charter", charter(None, "two")),
        ("k-ruling", ruling("ship that")),
        ("k-ctx", path_ctx("docs/b.md")),
        ("k-retire", ProjectCommand::RetireRuling { id: c.id }),
    ] {
        let e = write(&mut core, "proj", k, cmd, &Actor::Human, Channel::Ui).unwrap_err();
        assert!(
            matches!(e, CoreError::Rule(RuleError::IdempotencyConflict)),
            "{k}: {e:?}"
        );
    }
    assert_eq!(lines(&core, 0).len(), n);
}

// ---- rulings ----

/// R2.2: quote stored byte for byte; given defaults to the record time; source by channel.
#[test]
fn ruling_quote_byte_for_byte_given_default() {
    let env = Env::new();
    let mut core = one(&env);
    let quote = "  Keep it — \"exact\"\n\ttabs, trailing  ";
    h(&mut core, "r1", ruling(quote));
    env.tick();
    let item = ItemId::from_raw([1, 2, 3, 4, 5]);
    let cited = ProjectCommand::AddRuling {
        quote: "cited".into(),
        given: Some(Millis(5)),
        source: None,
        item: Some(item.to_string().into()),
    };
    write(&mut core, "proj", "r2", cited, &fm(), Channel::CliTerminal).unwrap();
    write(
        &mut core,
        "proj",
        "r3",
        ruling("said"),
        &Actor::Human,
        Channel::CliHuman,
    )
    .unwrap();
    let e = v(&core);
    let rs = e["rulings"].as_array().unwrap();
    // Oldest given first: r2 (given 5), r1 (1_000_000), r3 (1_001_000).
    assert_eq!(rs[0]["quote"], "cited");
    assert_eq!(rs[0]["given"], 5);
    assert_eq!(rs[0]["source"], "thread");
    assert_eq!(rs[0]["item"], item.to_string());
    assert_eq!(rs[1]["quote"], quote);
    assert_eq!(rs[1]["given"], 1_000_000);
    assert_eq!(rs[1]["at"], 1_000_000);
    assert_eq!(rs[1]["source"], "ui");
    assert_eq!(rs[2]["source"], "verbal");
    let stored = lines(&core, 0).concat();
    assert!(
        stored.contains(&serde_json::to_string(quote).unwrap()),
        "{stored}"
    );
}

/// R2.4: a retired ruling leaves the active list and stays in history with retirer and time.
#[test]
fn retire_leaves_list_stays_in_history() {
    let env = Env::new();
    let mut core = one(&env);
    let r = h(&mut core, "r1", ruling("old rule"));
    env.tick();
    h(&mut core, "x1", ProjectCommand::RetireRuling { id: r.id });
    assert_eq!(v(&core)["rulings"], Value::Array(vec![]));
    let all = view(&core, "proj", true).unwrap();
    let got = &all["rulings"][0];
    assert_eq!(rev(&got["id"]), r.id);
    assert_eq!(got["retiredBy"], "human");
    assert_eq!(got["retiredAt"], 1_001_000);
    let hist = history(&core, "proj");
    assert_eq!(kinds(&hist), ["ruling-retired", "ruling-added"]);
    assert_eq!(rev(&hist[0]["ruling"]["id"]), r.id);
    assert_eq!(hist[1]["ruling"]["quote"], "old rule");
}

/// R2.5, DV5: unknown or already retired -> `not-found` id `ruling`, nothing written.
#[test]
fn retire_unknown_or_retired_not_found() {
    let env = Env::new();
    let mut core = one(&env);
    let r = h(&mut core, "r1", ruling("rule"));
    h(&mut core, "x1", ProjectCommand::RetireRuling { id: r.id });
    let n = lines(&core, 0).len();
    let unknown = ProjectEventId::from_raw([7; 5]);
    for (k, id) in [("x2", unknown), ("x3", r.id)] {
        let e = write(
            &mut core,
            "proj",
            k,
            ProjectCommand::RetireRuling { id },
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap_err();
        assert!(matches!(e, CoreError::NoEntry("ruling")), "{e:?}");
    }
    assert_eq!(lines(&core, 0).len(), n);
}

/// R2.8: adding a ruling changes no item file.
#[test]
fn ruling_add_leaves_item_history() {
    let env = Env::new();
    let mut core = one(&env);
    let mut out = Vec::new();
    let id = core
        .create(
            new_item("proj"),
            parse_idem_key("i1").unwrap(),
            &Actor::Human,
            Channel::Ui,
            &mut |s: &str, _| Arc::from(s),
            &mut out,
        )
        .unwrap();
    let dir = core.slots()[0].repo.as_ref().unwrap().item_dir(id).unwrap();
    let before = tree(&dir);
    let cited = ProjectCommand::AddRuling {
        quote: "about this item".into(),
        given: None,
        source: None,
        item: Some(id.to_string().into()),
    };
    h(&mut core, "r1", cited);
    assert_eq!(tree(&dir), before);
}

fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else {
                out.push((p.clone(), std::fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn new_item(project: &str) -> CreateItem {
    CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Task,
        needs_qa: Some(true),
        status: Status::Draft,
        title: "Item".into(),
        description: "Body".into(),
        project: pk(project),
        repo: parse_repo_key("pernix").unwrap(),
        agent: None,
        model: None,
        effort: None,
        auto_approve: None,
        auto_merge: None,
        relates_to: Box::new([]),
        quote: None,
        deps: None,
        skips: None,
        skips_reason: None,
    }
}

// ---- context ----

/// R3.2: H and FM add entries; each is a `context-added` event, list in add order.
#[test]
fn context_add_event() {
    let env = Env::new();
    let mut core = one(&env);
    let a = h(&mut core, "x1", path_ctx("docs/a.md"));
    env.tick();
    let link = ProjectCommand::AddContext {
        path: None,
        link: Some("https://example.com/x".into()),
        why: "spec".into(),
    };
    write(&mut core, "proj", "x2", link, &fm(), Channel::CliTerminal).unwrap();
    let cx = v(&core)["context"].clone();
    assert_eq!(rev(&cx[0]["id"]), a.id);
    assert_eq!(cx[0]["path"], "docs/a.md");
    assert_eq!(cx[0]["why"], "because");
    assert!(cx[0].get("link").is_none());
    assert_eq!(cx[1]["link"], "https://example.com/x");
    assert_eq!(cx[1]["by"]["agent"]["foreman"], true, "{cx}");
    assert_eq!(
        kinds(&history(&core, "proj")),
        ["context-added", "context-added"]
    );
}

/// R3.4: a removed entry leaves the list and stays in history.
#[test]
fn context_remove_stays_in_history() {
    let env = Env::new();
    let mut core = one(&env);
    let a = h(&mut core, "x1", path_ctx("docs/a.md"));
    env.tick();
    write(
        &mut core,
        "proj",
        "x2",
        ProjectCommand::RemoveContext { id: a.id },
        &fm(),
        Channel::CliTerminal,
    )
    .unwrap();
    assert_eq!(v(&core)["context"], Value::Array(vec![]));
    let hist = history(&core, "proj");
    assert_eq!(kinds(&hist), ["context-removed", "context-added"]);
    assert_eq!(hist[0]["context"]["path"], "docs/a.md");
}

/// R3.5: unknown or removed entry -> `not-found` id `context`, nothing written.
#[test]
fn context_remove_unknown_not_found() {
    let env = Env::new();
    let mut core = one(&env);
    let a = h(&mut core, "x1", path_ctx("docs/a.md"));
    h(&mut core, "x2", ProjectCommand::RemoveContext { id: a.id });
    let n = lines(&core, 0).len();
    for (k, id) in [("x3", ProjectEventId::from_raw([3; 5])), ("x4", a.id)] {
        let e = write(
            &mut core,
            "proj",
            k,
            ProjectCommand::RemoveContext { id },
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap_err();
        assert!(matches!(e, CoreError::NoEntry("context")), "{e:?}");
    }
    assert_eq!(lines(&core, 0).len(), n);
}

/// it_3402bde059: a note's view says `kind` and `text`; the 31st note is refused naming
/// `replaces`, with a reason that says `NOTES_MAX`.
#[test]
fn notes_view_kind_and_cap() {
    let env = Env::new();
    let mut core = one(&env);
    let note = |n: usize| ProjectCommand::AddNote {
        title: format!("t{n}").into(),
        text: "x".into(),
        machine: None,
        replaces: None,
    };
    h(&mut core, "p0", path_ctx("docs/a.md"));
    for n in 0..pernix_model::NOTES_MAX {
        h(&mut core, &format!("n{n}"), note(n));
    }
    let cx = v(&core)["context"].clone();
    assert_eq!(
        (cx[0]["kind"].as_str(), cx[1]["kind"].as_str()),
        (Some("path"), Some("note"))
    );
    assert_eq!(
        (cx[1]["text"].as_str(), cx[1]["why"].as_str()),
        (Some("x"), Some("t0"))
    );
    let e = write(
        &mut core,
        "proj",
        "full",
        note(99),
        &fm(),
        Channel::CliTerminal,
    )
    .unwrap_err();
    assert!(
        matches!(
            e,
            CoreError::BadValue {
                field: "replaces",
                reason: pernix_engine::project::NOTES_FULL
            }
        ),
        "{e:?}"
    );
    let cap = format!("holds {} notes", pernix_model::NOTES_MAX);
    assert!(
        pernix_engine::project::NOTES_FULL.contains(&cap),
        "notes_full_names_the_cap"
    );
}

// ---- scope ----

/// R4.1, DV1: a key neither Orca nor any event knows is `not-found` id `project`; a stored
/// key Orca no longer lists stays readable, its writes `Unavailable`.
#[test]
fn unknown_key_not_found_stored_key_readable() {
    let env = Env::new();
    let mut core = one(&env);
    for e in [
        view(&core, "nope", false).unwrap_err(),
        write(
            &mut core,
            "nope",
            "k1",
            ruling("x"),
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap_err(),
    ] {
        assert!(matches!(e, CoreError::NoEntry("project")), "{e:?}");
    }
    let mut out = Vec::new();
    let e = core
        .project_history(&pk("nope"), None, 50, true, &mut render(), &mut out)
        .unwrap_err();
    assert!(matches!(e, CoreError::NoEntry("project")), "{e:?}");
    h(&mut core, "r1", ruling("kept"));
    core.observe_projects(&snap(&[]));
    assert_eq!(v(&core)["rulings"][0]["quote"], "kept");
    assert_eq!(v(&core)["repos"], 0);
    let e = write(
        &mut core,
        "proj",
        "r2",
        ruling("y"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap_err();
    assert!(matches!(e, CoreError::Unavailable("project repo")), "{e:?}");
}

/// R4.2: no open repo of the project -> writes `Unavailable`, reads empty; several repos
/// accept writes and say how many hold them.
#[test]
fn no_member_unavailable_multi_repo_writes() {
    let env = Env::new();
    let (ma, mb, mc) = (env.s.repo("a"), env.s.repo("b"), env.s.repo("c"));
    let mut core = env.core(&[("ra", &ma), ("rb", &mb), ("rc", &mc)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["elsewhere"])]));
    let e = write(
        &mut core,
        "proj",
        "k1",
        ruling("x"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap_err();
    assert!(matches!(e, CoreError::Unavailable("project repo")), "{e:?}");
    let e = v(&core);
    assert_eq!(
        (e["repos"].as_u64(), e["rulings"].as_array().map(Vec::len)),
        (Some(0), Some(0))
    );
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    let r = h(&mut core, "k2", ruling("two"));
    assert_eq!(
        (r.held, r.repos, &*r.summary),
        (2, 2, "Saved in both repos of the project.")
    );
    core.observe_projects(&snap(&[("proj", &["ra", "rb", "rc"])]));
    let r = h(&mut core, "k3", ruling("three"));
    assert_eq!(
        (r.held, r.repos, &*r.summary),
        (3, 3, "Saved in all 3 repos of the project.")
    );
}

/// R4.3: every event newest first with its kind; charter-saved carries the previous text.
#[test]
fn history_newest_first_kinds_previous() {
    let env = Env::new();
    let mut core = one(&env);
    let c = h(&mut core, "k1", charter(None, "one"));
    env.tick();
    h(&mut core, "k2", charter(Some(c.id), "two"));
    env.tick();
    let r = h(&mut core, "k3", ruling("rule"));
    env.tick();
    h(&mut core, "k4", ProjectCommand::RetireRuling { id: r.id });
    env.tick();
    let x = h(&mut core, "k5", path_ctx("docs/a.md"));
    env.tick();
    h(&mut core, "k6", ProjectCommand::RemoveContext { id: x.id });
    let hist = history(&core, "proj");
    assert_eq!(
        kinds(&hist),
        [
            "context-removed",
            "context-added",
            "ruling-retired",
            "ruling-added",
            "charter-saved",
            "charter-saved"
        ]
    );
    let at: Vec<i64> = hist
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["at"].as_i64().unwrap())
        .collect();
    assert!(at.windows(2).all(|w| w[0] > w[1]), "{at:?}");
    assert_eq!(hist[4]["charter"]["text"], "two");
    assert_eq!(hist[4]["previous"]["text"], "one");
    assert_eq!(hist[0]["by"], "human");
}

/// R4.4: reads fold every own login and every repo, deduplicated by id; another login's
/// file is not read.
#[test]
fn fold_own_logins_and_repos_dedup() {
    let env = Env::new();
    let bare = env.s.bare("remote.git");
    let ma = env.s.repo("a");
    env.s
        .ok(&ma, &["remote", "add", "origin", bare.to_str().unwrap()]);
    env.s.ok(&ma, &["push", "-q", "origin", "main"]);
    let mb = env.s.clone(&bare, "b");
    let other = env.s.repo("o");
    // A: alice with repos `pernix` (shared remote) and `other`; B: bob on the same remote.
    let mut a = env.core(&[("pernix", &ma), ("other", &other)], "data-a", "alice");
    let mut b = env.core(&[("pernix", &mb)], "data-b", "bob");
    assert!(b.set_push("pernix", true).unwrap());
    a.observe_projects(&snap(&[("proj", &["pernix", "other"])]));
    b.observe_projects(&snap(&[("proj", &["pernix"])]));
    // Fan-out puts one event in both of A's repos; it reads once.
    let mine = h(&mut a, "k1", ruling("alice says"));
    assert_eq!((mine.held, mine.repos), (2, 2));
    h(&mut b, "k2", ruling("bob says"));
    sync(&env, &mut b, &mut a);
    let quotes = |c: &Core| -> Vec<String> {
        v(c)["rulings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["quote"].as_str().unwrap().to_owned())
            .collect()
    };
    // bob is not an own login of A yet.
    assert_eq!(quotes(&a), ["alice says"]);
    a.set_logins(&["alice".into(), "bob".into()]).unwrap();
    assert_eq!(quotes(&a), ["alice says", "bob says"]);
    assert_eq!(history(&a, "proj").as_array().unwrap().len(), 2);
    // A repairs bob's event into its own login of both repos, still read once.
    a.observe_projects(&snap(&[("proj", &["pernix"])]));
    a.observe_projects(&snap(&[("proj", &["pernix", "other"])]));
    assert_eq!(lines(&a, 1).len(), 2);
    assert_eq!(quotes(&a), ["alice says", "bob says"]);
}

// ---- storage ----

/// R5.1: one event, one id, the same line under the own login dir of every member repo.
#[test]
fn write_fans_out_own_login_only() {
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    let r = h(&mut core, "k1", ruling("everywhere"));
    assert_eq!((r.held, r.repos), (2, 2));
    let (la, lb) = (lines(&core, 0), lines(&core, 1));
    assert_eq!(la.len(), 1);
    assert_eq!(la, lb);
    assert!(la[0].contains(&format!(r#""id":"{}""#, r.id)), "{}", la[0]);
    for ix in 0..2 {
        let data = core.slots()[ix]
            .repo
            .as_ref()
            .unwrap()
            .data_dir()
            .to_path_buf();
        let files: Vec<PathBuf> = tree(&data)
            .into_iter()
            .map(|(p, _)| p)
            .filter(|p| p.components().any(|c| c.as_os_str() == "project"))
            .collect();
        assert_eq!(files, [file(&core, ix, "alice")], "{files:?}");
        let d = core.slots()[ix].repo.as_ref().unwrap().data_dir();
        let st = env.s.ok(d, &["status", "--porcelain"]);
        assert!(st.is_empty() || st.contains("alice/project"), "{st}");
    }
}

/// R5.5, D16: a repo whose project file fails to parse is out of reads and members, listed
/// as unreadable, its file untouched; items unaffected.
#[test]
fn unreadable_project_file_isolated() {
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let repos: [(&str, &Path); 2] = [("ra", &ma), ("rb", &mb)];
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    let mut out = Vec::new();
    core.create(
        CreateItem {
            repo: parse_repo_key("rb").unwrap(),
            ..new_item("proj")
        },
        parse_idem_key("i1").unwrap(),
        &Actor::Human,
        Channel::Ui,
        &mut |s: &str, _| Arc::from(s),
        &mut out,
    )
    .unwrap();
    h(&mut core, "k1", ruling("first"));
    env.tick();
    core.commit_due(env.clock.now(), true);
    // A bad line committed on the branch, as a merge from elsewhere would bring it.
    let bad = file(&core, 1, "alice");
    std::fs::write(&bad, "{not json}\n").unwrap();
    let data = core.slots()[1]
        .repo
        .as_ref()
        .unwrap()
        .data_dir()
        .to_path_buf();
    env.s.ok(&data, &["add", "alice/project/events.jsonl"]);
    env.s.ok(&data, &["commit", "-q", "-m", "bad project line"]);
    drop(core);
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    let e = v(&core);
    assert_eq!(e["unreadable"], serde_json::json!(["rb"]));
    assert_eq!(e["repos"], 1);
    assert_eq!(e["rulings"][0]["quote"], "first");
    let r = h(&mut core, "k2", ruling("second"));
    assert_eq!((r.held, r.repos), (1, 1));
    assert_eq!(std::fs::read_to_string(&bad).unwrap(), "{not json}\n");
    let mut out = Vec::new();
    core.board(&BoardQuery::default(), &Actor::Human, &mut out)
        .unwrap();
    let board: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(board["entries"].as_array().unwrap().len(), 1, "{board}");
}

/// R5.6: reads come from memory: the file removed after load leaves the view unchanged.
#[test]
fn project_reads_from_memory() {
    let env = Env::new();
    let mut core = one(&env);
    h(&mut core, "k1", charter(None, "kept"));
    h(&mut core, "k2", ruling("kept too"));
    let before = v(&core);
    std::fs::remove_file(file(&core, 0, "alice")).unwrap();
    assert_eq!(v(&core), before);
    assert_eq!(history(&core, "proj").as_array().unwrap().len(), 2);
}

#[cfg(unix)]
fn deny(core: &Core, ix: usize, on: bool) {
    use std::os::unix::fs::PermissionsExt as _;
    let f = file(core, ix, "alice");
    let (dm, fm) = if on { (0o500, 0o400) } else { (0o755, 0o644) };
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(fm)).unwrap();
    std::fs::set_permissions(f.parent().unwrap(), std::fs::Permissions::from_mode(dm)).unwrap();
}

#[cfg(unix)]
fn two_members(env: &Env) -> Core {
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    let r = h(&mut core, "k0", ruling("both"));
    assert_eq!(r.held, 2);
    core
}

fn count_id(core: &Core, ix: usize, id: ProjectEventId) -> usize {
    let needle = format!(r#""id":"{id}""#);
    lines(core, ix)
        .iter()
        .filter(|l| l.contains(&needle))
        .count()
}

/// R5.7: a write that fails on one member keeps it in the rest, says how many hold it, and
/// the next write completes the failed member without a duplicate.
#[cfg(unix)]
#[test]
fn partial_fan_out_held_count_then_repair() {
    let env = Env::new();
    let mut core = two_members(&env);
    deny(&core, 1, true);
    let r = h(&mut core, "k1", ruling("partial"));
    deny(&core, 1, false);
    // Review 2 F2: one append attempt, so one report, per write for the failing slot.
    assert_eq!(core.slots()[1].reports.iter().count(), 1);
    assert_eq!(
        (r.held, r.repos, &*r.summary),
        (
            1,
            2,
            "Saved in 1 of 2 repos; the rest get it at the next sync."
        )
    );
    assert_eq!(count_id(&core, 0, r.id), 1);
    assert_eq!(count_id(&core, 1, r.id), 0);
    // Reported like a failed item write: on the failing repo's reports, not the other's.
    assert!(core.slots()[0].reports.iter().next().is_none());
    let rep = core.slots()[1].reports.last();
    assert!(matches!(rep, Some(StoreError::Io { .. })), "{rep:?}");
    let next = h(&mut core, "k2", ruling("next"));
    assert_eq!(next.held, 2);
    for ix in 0..2 {
        assert_eq!(count_id(&core, ix, r.id), 1, "slot {ix}");
        assert_eq!(lines(&core, ix).len(), 3, "slot {ix}");
    }
    // Every member failing: the first store error, nothing in memory.
    deny(&core, 0, true);
    deny(&core, 1, true);
    let e = write(
        &mut core,
        "proj",
        "k3",
        ruling("none"),
        &Actor::Human,
        Channel::Ui,
    );
    deny(&core, 0, false);
    deny(&core, 1, false);
    assert!(matches!(e, Err(CoreError::Store(_))), "{e:?}");
    assert_eq!(v(&core)["rulings"].as_array().unwrap().len(), 3);
    assert_eq!((lines(&core, 0).len(), lines(&core, 1).len()), (3, 3));
}

/// expert-projects R12.6: the old route answers an edit that reached one project and not the
/// other with `partial`. A complete save has no `partial` key in its JSON.
#[cfg(unix)]
#[test]
fn old_route_expert_partial_only_when_held_back() {
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["ra"]), ("beta", &["rb"])]));
    let made = change(
        None,
        Some("PostgreSQL DBA"),
        Some("persona v1"),
        vec![put("alpha", true), put("beta", true)],
    );
    let x = save(&mut core, "s1", &made).unwrap().expert;
    env.tick();
    deny_experts(&core, 1, true);
    let held = write(
        &mut core,
        "alpha",
        "x2",
        sync_edit(x, "persona v2"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    deny_experts(&core, 1, false);
    assert_eq!(held.partial, Some(true), "{}", held.summary);
    assert!(
        held.summary.starts_with("Saved in alpha. Not yet in beta"),
        "{}",
        held.summary
    );
    let done = write(
        &mut core,
        "alpha",
        "x3",
        sync_edit(x, "persona v3"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    assert_eq!(done.partial, None);
    let json = serde_json::to_value(&done).unwrap();
    assert!(json.get("partial").is_none(), "{json}");
}

/// R5.7: a retry with the same key writes only the members that lack the event.
#[cfg(unix)]
#[test]
fn retry_completes_without_duplicate() {
    let env = Env::new();
    let mut core = two_members(&env);
    deny(&core, 1, true);
    let first = h(&mut core, "k1", ruling("retry me"));
    deny(&core, 1, false);
    assert_eq!(first.held, 1);
    let again = h(&mut core, "k1", ruling("retry me"));
    assert_eq!(again.id, first.id);
    assert_eq!((again.held, again.repos), (2, 2));
    assert_eq!(&*again.summary, "Saved in both repos of the project.");
    for ix in 0..2 {
        assert_eq!(count_id(&core, ix, first.id), 1, "slot {ix}");
        assert_eq!(lines(&core, ix).len(), 2, "slot {ix}");
    }
}

/// R5.7 (Q4 condition 4): a repo added to the project gets every event of the key, once,
/// before or at the next sync; reads lose nothing meanwhile.
#[test]
fn added_repo_gets_events_at_next_sync() {
    let env = Env::new();
    let bare = env.s.bare("remote.git");
    let ma = env.s.repo("a");
    env.s
        .ok(&ma, &["remote", "add", "origin", bare.to_str().unwrap()]);
    env.s.ok(&ma, &["push", "-q", "origin", "main"]);
    let mb = env.s.repo("b");
    let mut core = env.core(&[("pernix", &ma), ("rb", &mb)], "data", "alice");
    assert!(core.set_push("pernix", true).unwrap());
    core.observe_projects(&snap(&[("proj", &["pernix"])]));
    let c = h(&mut core, "k1", charter(None, "c"));
    let r = h(&mut core, "k2", ruling("r"));
    assert_eq!(lines(&core, 1).len(), 0);
    // Orca adds rb to the project: the new mapping reaches the core before the next sync.
    core.observe_projects(&snap(&[("proj", &["pernix", "rb"])]));
    assert_eq!(v(&core)["repos"], 2);
    for id in [c.id, r.id] {
        assert_eq!(count_id(&core, 1, id), 1);
    }
    // The next sync (fetch merge) repairs again and adds nothing twice.
    env.tick();
    let now = env.clock.now();
    core.commit_due(now, true);
    if let Some((job, key)) = core.push_job(0) {
        core.fold_push(&key, job.run(), now);
    }
    let (job, key) = core.fetch_job(0).unwrap();
    core.fold_fetch(&key, job.run(), now);
    assert_eq!(lines(&core, 1).len(), 2);
    assert_eq!(v(&core)["rulings"].as_array().unwrap().len(), 1);
}

/// D5: a fetch merge alone, with no write and no Orca change, repairs a member missing an event.
#[cfg(unix)]
#[test]
fn fetch_merge_repairs_missing_member() {
    let env = Env::new();
    let bare = env.s.bare("remote.git");
    let ma = env.s.repo("a");
    env.s
        .ok(&ma, &["remote", "add", "origin", bare.to_str().unwrap()]);
    env.s.ok(&ma, &["push", "-q", "origin", "main"]);
    let mb = env.s.repo("b");
    let mut core = env.core(&[("pernix", &ma), ("rb", &mb)], "data", "alice");
    assert!(core.set_push("pernix", true).unwrap());
    core.observe_projects(&snap(&[("proj", &["pernix", "rb"])]));
    assert_eq!(h(&mut core, "k0", ruling("both")).held, 2);
    deny(&core, 1, true);
    let r = h(&mut core, "k1", ruling("late"));
    deny(&core, 1, false);
    assert_eq!(r.held, 1);
    assert_eq!(count_id(&core, 1, r.id), 0);
    env.tick();
    let now = env.clock.now();
    core.commit_due(now, true);
    if let Some((job, key)) = core.push_job(0) {
        core.fold_push(&key, job.run(), now);
    }
    let (job, key) = core.fetch_job(0).unwrap();
    core.fold_fetch(&key, job.run(), now);
    assert_eq!(count_id(&core, 1, r.id), 1);
    assert_eq!(lines(&core, 1).len(), 2);
}

/// D1: a repo with a newer schema marker is read but is no write member.
#[test]
fn schema_too_new_repo_read_not_member() {
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let repos: [(&str, &Path); 2] = [("ra", &ma), ("rb", &mb)];
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    assert_eq!(h(&mut core, "k0", ruling("both")).held, 2);
    let data = core.slots()[1]
        .repo
        .as_ref()
        .unwrap()
        .data_dir()
        .to_path_buf();
    std::fs::write(data.join("pernix.toml"), "schema = 2\n").unwrap();
    drop(core);
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    assert_eq!(v(&core)["repos"], 1);
    let before = std::fs::read(file(&core, 1, "alice")).unwrap();
    let r = h(&mut core, "k1", ruling("one"));
    assert_eq!((r.held, r.repos), (1, 1));
    assert_eq!(std::fs::read(file(&core, 1, "alice")).unwrap(), before);
    assert_eq!(v(&core)["rulings"].as_array().unwrap().len(), 2);
}

/// R5.8, D1: an Orca rename splits items and project data alike: both keep the old key,
/// the new name starts empty and takes writes.
#[test]
fn rename_splits_items_and_project_alike() {
    let env = Env::new();
    let mut core = one(&env);
    let mut out = Vec::new();
    core.create(
        new_item("proj"),
        parse_idem_key("i1").unwrap(),
        &Actor::Human,
        Channel::Ui,
        &mut |s: &str, _| Arc::from(s),
        &mut out,
    )
    .unwrap();
    h(&mut core, "k1", ruling("old name"));
    core.observe_projects(&snap(&[("proj-new", &["pernix"])]));
    let board = |core: &Core, p: &str| {
        let q = BoardQuery {
            project: Some(pk(p)),
            ..BoardQuery::default()
        };
        let mut out = Vec::new();
        core.board(&q, &Actor::Human, &mut out).unwrap();
        let b: Value = serde_json::from_slice(&out).unwrap();
        b["entries"].as_array().unwrap().len()
    };
    assert_eq!((board(&core, "proj"), board(&core, "proj-new")), (1, 0));
    assert_eq!(v(&core)["rulings"][0]["quote"], "old name");
    let fresh = view(&core, "proj-new", false).unwrap();
    assert_eq!(fresh["rulings"], Value::Array(vec![]));
    assert_eq!(fresh["repos"], 1);
    let r = write(
        &mut core,
        "proj-new",
        "k2",
        ruling("new name"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    assert_eq!(r.held, 1);
    let e = write(
        &mut core,
        "proj",
        "k3",
        ruling("old"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap_err();
    assert!(matches!(e, CoreError::Unavailable("project repo")), "{e:?}");
    assert_eq!(v(&core)["rulings"].as_array().unwrap().len(), 1);
    // Paths hold no key: both keys' lines sit in the one own-login file.
    assert_eq!(lines(&core, 0).len(), 2);
}

/// D13: every fold change by a write emits one `event: project` frame; refusals emit none.
#[test]
fn write_emits_project_frame() {
    let env = Env::new();
    let mut core = one(&env);
    let before = project_frames(&core);
    h(&mut core, "k1", ruling("x"));
    assert_eq!(project_frames(&core), before + 1);
    h(&mut core, "k1", ruling("x"));
    let _ = write(
        &mut core,
        "proj",
        "k2",
        ProjectCommand::RetireRuling {
            id: ProjectEventId::from_raw([1; 5]),
        },
        &Actor::Human,
        Channel::Ui,
    );
    assert_eq!(project_frames(&core), before + 1);
    let f = frames(&core);
    let last = f.last().unwrap();
    assert!(last.starts_with("id: 0000000000000007-"), "{last}");
}

fn agent() -> Actor {
    Actor::Agent(agent_actor())
}

fn agent_actor() -> AgentActor {
    AgentActor {
        handle: parse_handle("term_a1").unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman: false,
    }
}

/// D7, R2.6: a refused call writes nothing, not even the repair a member is waiting for.
#[cfg(unix)]
#[test]
fn refused_actor_writes_nothing_even_with_pending_repair() {
    let env = Env::new();
    let mut core = two_members(&env);
    deny(&core, 1, true);
    let r = h(&mut core, "k1", ruling("pending"));
    deny(&core, 1, false);
    assert_eq!(r.held, 1);
    let dirs: Vec<PathBuf> = (0..2)
        .map(|ix| {
            core.slots()[ix]
                .repo
                .as_ref()
                .unwrap()
                .data_dir()
                .to_path_buf()
        })
        .collect();
    let before: Vec<_> = dirs.iter().map(|d| tree(d)).collect();
    for actor in [agent(), Actor::System] {
        let e = write(
            &mut core,
            "proj",
            "k2",
            ProjectCommand::RetireRuling { id: r.id },
            &actor,
            Channel::CliTerminal,
        )
        .unwrap_err();
        assert!(
            matches!(e, CoreError::Rule(RuleError::HumanOnly { .. })),
            "{e:?}"
        );
    }
    let after: Vec<_> = dirs.iter().map(|d| tree(d)).collect();
    assert_eq!(after, before);
    assert_eq!(count_id(&core, 1, r.id), 0);
}

/// D7: a replay of H's key and body by FM is checked like a fresh call.
#[test]
fn retry_key_by_other_actor_refused() {
    let env = Env::new();
    let mut core = one(&env);
    h(&mut core, "k1", charter(None, "one"));
    let n = lines(&core, 0).len();
    let e = write(
        &mut core,
        "proj",
        "k1",
        charter(None, "one"),
        &fm(),
        Channel::CliTerminal,
    )
    .unwrap_err();
    assert!(
        matches!(e, CoreError::Rule(RuleError::HumanOnly { .. })),
        "{e:?}"
    );
    assert_eq!(lines(&core, 0).len(), n);
}

/// F6: the view renders the current charter and its conflicts only, not every version.
#[test]
fn view_renders_current_and_conflicts_only() {
    let env = Env::new();
    let mut core = one(&env);
    let mut base = None;
    for i in 0..5 {
        base = Some(h(&mut core, &format!("k{i}"), charter(base, &format!("v{i}"))).id);
    }
    let mut calls = Vec::new();
    let mut out = Vec::new();
    core.project_view(
        &pk("proj"),
        false,
        true,
        &mut |s: &str| {
            calls.push(s.to_owned());
            Arc::from(s)
        },
        &mut out,
    )
    .unwrap();
    assert_eq!(calls, ["v4"]);
}

/// F7, D5: a repo joining a project gets every missing event in one journal append.
#[test]
fn added_repo_repair_is_one_append() {
    let mut env = Env::new();
    let trace = env.s.root.join("git-trace");
    env.trace = Some(trace.clone());
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"])]));
    for i in 0..5 {
        h(&mut core, &format!("k{i}"), ruling(&format!("r{i}")));
    }
    std::fs::write(&trace, "").unwrap();
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    assert_eq!(lines(&core, 1).len(), 5);
    let t = std::fs::read_to_string(&trace).unwrap();
    let n = t.lines().filter(|l| l.contains("git update-index")).count();
    assert_eq!(n, 1, "{t}");
}

/// F5: history pages newest first; `before` starts after that event; an unknown cursor is a
/// bad request.
#[test]
fn history_pages_newest_first_before_cursor() {
    let env = Env::new();
    let mut core = one(&env);
    for i in 0..7 {
        h(&mut core, &format!("k{i}"), ruling(&format!("r{i}")));
        env.tick();
    }
    let all = history(&core, "proj");
    let all = all.as_array().unwrap();
    assert_eq!(all.len(), 7);
    let mut got = Vec::new();
    let mut before = None;
    let mut sizes = Vec::new();
    loop {
        let p = page(&core, "proj", before, 3).unwrap();
        let rows = p.as_array().unwrap().clone();
        sizes.push(rows.len());
        before = rows.last().map(|r| rev(&r["id"]));
        got.extend(rows.iter().cloned());
        if rows.len() < 3 {
            break;
        }
    }
    assert_eq!(sizes, [3, 3, 1]);
    assert_eq!(&got, all);
    let e = page(&core, "proj", Some(ProjectEventId::from_raw([9; 5])), 3).unwrap_err();
    assert!(matches!(e, CoreError::BadRequest("before")), "{e:?}");
}

/// Review 2 F1: a history page ends once its rows pass the byte budget, with at least one row,
/// and the pages together hold every row.
#[test]
fn history_page_bounded_by_bytes() {
    let env = Env::new();
    let mut core = one(&env);
    let mut base = None;
    for i in 0..30 {
        let mut text = format!("v{i:02}\n");
        text.push_str(&"x".repeat(65536 - text.len()));
        base = Some(h(&mut core, &format!("k{i}"), charter(base, &text)).id);
    }
    let mut before = None;
    let mut total = 0;
    loop {
        let mut out = Vec::new();
        core.project_history(&pk("proj"), before, 200, true, &mut render(), &mut out)
            .unwrap();
        assert!(out.len() <= HISTORY_PAGE_BYTES, "{}", out.len());
        let rows: Value = serde_json::from_slice(&out).unwrap();
        let rows = rows.as_array().unwrap();
        if rows.is_empty() {
            break;
        }
        assert!(rows.len() < 30, "page not bounded: {}", rows.len());
        total += rows.len();
        before = rows.last().map(|r| rev(&r["id"]));
    }
    assert_eq!(total, 30);
}

/// Review 2 F3: role before state; an agent's retire on a project with no open repo is
/// `HumanOnly`, not `Unavailable`.
#[test]
fn refused_actor_before_member_check() {
    let env = Env::new();
    let m = env.s.repo("a");
    let mut core = env.core(&[("ra", &m)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["elsewhere"])]));
    let e = write(
        &mut core,
        "proj",
        "k1",
        ProjectCommand::RetireRuling {
            id: ProjectEventId::from_raw([7; 5]),
        },
        &agent(),
        Channel::CliTerminal,
    )
    .unwrap_err();
    assert!(
        matches!(e, CoreError::Rule(RuleError::HumanOnly { .. })),
        "{e:?}"
    );
}

// ---- experts ----

/// experts R1.1, R2.1-R2.4, R10.1: add, edit and remove in the view and history, with who and
/// when, read again after a core reopen; expert lines live in `experts.jsonl` only.
#[test]
fn experts_add_edit_remove_survive_reopen() {
    let env = Env::new();
    let main = env.s.repo("r");
    let repos = [("pernix", main.as_path())];
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("proj", &["pernix"])]));
    let add = |name: &str| ProjectCommand::AddExpert {
        name: name.into(),
        description: "Schema design".into(),
        instructions: "You are a DBA.".into(),
        agent: None,
        reason: None,
        git: Some(true),
    };
    let dba = h(&mut core, "x1", add("PostgreSQL DBA"));
    env.tick();
    let gcp = write(
        &mut core,
        "proj",
        "x2",
        add("GCP"),
        &fm(),
        Channel::CliTerminal,
    )
    .unwrap();
    env.tick();
    let edit = ProjectCommand::EditExpert {
        expert: dba.id,
        name: None,
        description: Some("Indexes".into()),
        instructions: None,
        agent: None,
        reason: Some("query plans too".into()),
    };
    h(&mut core, "x3", edit);
    env.tick();
    let rm = ProjectCommand::RmExpert {
        expert: gcp.id,
        reason: Some("moved off GCP".into()),
    };
    h(&mut core, "x4", rm);
    assert_eq!(lines(&core, 0).len(), 0, "events.jsonl untouched");
    let live = &v(&core)["experts"];
    assert_eq!(live.as_array().unwrap().len(), 1, "GCP removed: {live}");
    assert_eq!(rev(&live[0]["id"]), dba.id);
    drop(core);
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("proj", &["pernix"])]));
    let e = v(&core);
    let x = &e["experts"];
    assert_eq!(x.as_array().unwrap().len(), 1, "{e}");
    assert_eq!(rev(&x[0]["id"]), dba.id);
    assert_eq!(x[0]["name"], "PostgreSQL DBA");
    assert_eq!(x[0]["description"], "Indexes");
    assert_eq!(x[0]["instructions"], "You are a DBA.");
    assert_eq!(x[0]["instructionsHidden"], false);
    assert_eq!(
        (&x[0]["agent"], &x[0]["model"], &x[0]["effort"]),
        (
            &Value::from("claude"),
            &Value::from("opus"),
            &Value::from("medium")
        )
    );
    assert_eq!(x[0]["reason"], "query plans too");
    assert_eq!(x[0]["by"], "human");
    let hist = history(&core, "proj");
    assert_eq!(
        kinds(&hist),
        [
            "expert-removed",
            "expert-edited",
            "expert-added",
            "expert-added"
        ]
    );
    assert_eq!(hist[0]["expert"]["name"], "GCP");
    assert_eq!(hist[0]["expert"]["reason"], "moved off GCP");
    assert_eq!(hist[0]["by"], "human");
    assert_eq!(hist[1]["expert"]["description"], "Indexes");
    assert_eq!(hist[2]["by"]["agent"]["foreman"], true);
    assert_eq!(hist[3]["at"], 1_000_000);
}

/// experts R1.2, R1.7 (D10): an edit by another actor changes `by` and `at`, and keeps who
/// added the expert and why.
#[test]
fn expert_added_survives_edit_by_another_actor() {
    let env = Env::new();
    let main = env.s.repo("r");
    let repos = [("pernix", main.as_path())];
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("proj", &["pernix"])]));
    let add = ProjectCommand::AddExpert {
        name: "PostgreSQL DBA".into(),
        description: "Schema design".into(),
        instructions: "You are a DBA.".into(),
        agent: None,
        reason: Some("design needs a DBA".into()),
        git: Some(true),
    };
    let dba = h(&mut core, "x1", add);
    env.tick();
    let edit = ProjectCommand::EditExpert {
        expert: dba.id,
        name: None,
        description: Some("Indexes".into()),
        instructions: None,
        agent: None,
        reason: Some("query plans too".into()),
    };
    write(&mut core, "proj", "x2", edit, &fm(), Channel::CliTerminal).unwrap();
    let e = v(&core);
    let x = &e["experts"][0];
    assert_eq!(x["by"]["agent"]["foreman"], true);
    assert_eq!(x["at"], 1_001_000);
    assert_eq!(x["reason"], "query plans too");
    assert_eq!(x["added"]["by"], "human");
    assert_eq!(x["added"]["at"], 1_000_000);
    assert_eq!(x["added"]["reason"], "design needs a DBA");
}

// ---- global experts ----

/// global experts R1.1, R1.3, R1.4, R1.6 (D1, D4): add, edit and remove an expert for all
/// projects, kept in `settings.json` with who and when, not in any project, read again after a
/// core reopen; a name is taken only among global experts.
#[test]
fn global_experts_add_edit_remove_survive_reopen() {
    use pernix_engine::settings;
    let env = Env::new();
    let main = env.s.repo("r");
    let repos = [("pernix", main.as_path())];
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("proj", &["pernix"])]));
    let add = |name: &str| ProjectCommand::AddExpert {
        name: name.into(),
        description: "Schema design".into(),
        instructions: "You are a DBA.".into(),
        agent: None,
        reason: None,
        git: Some(true),
    };
    // A new global expert is accepted on the web UI's channel only (R10.8).
    let g = |core: &mut Core, k: &str, c: ProjectCommand, a: &Actor| {
        let ch = match c {
            ProjectCommand::AddExpert { .. } => Channel::Ui,
            _ => Channel::CliTerminal,
        };
        core.global_expert_command(&c, parse_idem_key(k).unwrap(), a, ch)
    };
    let refused = core.global_expert_command(
        &add("Refused DBA"),
        parse_idem_key("r0").unwrap(),
        &Actor::Human,
        Channel::CliTerminal,
    );
    assert!(
        matches!(refused, Err(CoreError::ExpertSave(ref r)) if r.code == ExpertSaveCode::NoNewGlobal),
        "{refused:?}"
    );
    // A project expert of that name does not block a global one.
    h(&mut core, "p1", add("PostgreSQL DBA"));
    let dba = g(&mut core, "g1", add("PostgreSQL DBA"), &Actor::Human).unwrap();
    assert_eq!((dba.held, dba.repos, &*dba.summary), (0, 0, "Saved."));
    assert_eq!(
        g(&mut core, "g1", add("PostgreSQL DBA"), &Actor::Human)
            .unwrap()
            .id,
        dba.id,
        "repeat of the key"
    );
    env.tick();
    let gcp = g(&mut core, "g2", add("GCP"), &fm()).unwrap();
    assert!(matches!(
        g(&mut core, "g3", add("postgresql dba"), &Actor::Human),
        Err(CoreError::BadValue { field: "name", .. })
    ));
    env.tick();
    let edit = ProjectCommand::EditExpert {
        expert: dba.id,
        name: None,
        description: Some("Indexes".into()),
        instructions: None,
        agent: None,
        reason: Some("query plans too".into()),
    };
    g(&mut core, "g4", edit, &fm()).unwrap();
    let rm = ProjectCommand::RmExpert {
        expert: gcp.id,
        reason: Some("moved off GCP".into()),
    };
    g(&mut core, "g5", rm, &Actor::Human).unwrap();
    assert_eq!(kinds(&history(&core, "proj")), ["expert-added"]);
    drop(core);
    let mut core = env.core(&repos, "data", "alice");
    assert!(matches!(
        g(&mut core, "g6", add("PostgreSQL DBA"), &Actor::Human),
        Err(CoreError::BadValue { field: "name", .. })
    ));
    let s = settings::load(&DataDir(env.s.root.join("data")), Millis(0));
    let key = settings::global_key();
    let fold = pernix_rules::project::fold(s.experts.iter(), std::iter::empty(), &key);
    let live: Vec<_> = fold.live_experts().collect();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].id(), dba.id);
    assert_eq!(&*live[0].def().unwrap().description, "Indexes");
    assert_eq!(live[0].last.by, fm());
    assert_eq!(live[0].added.at, Millis(1_000_000));
    let gone = fold.experts.iter().find(|e| e.id() == gcp.id).unwrap();
    assert!(matches!(
        &gone.last.op,
        pernix_model::ProjectOp::Expert { def: None, reason: Some(r), .. } if &**r == "moved off GCP"
    ));
}

/// expert-projects D4, R2.5: an expert off in a project keeps its text out of every repo. The
/// second repo gets the `off` line and never the text; a ruling still goes to both.
#[test]
fn off_expert_text_stays_out_of_second_repo() {
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let mut core = env.core(&[("ra", &ma)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"])]));
    let dba = h(
        &mut core,
        "x1",
        ProjectCommand::AddExpert {
            name: "PostgreSQL DBA".into(),
            description: "Schema design".into(),
            instructions: "You are a DBA.".into(),
            agent: None,
            reason: None,
            git: Some(true),
        },
    );
    // Git off here, written after the text: the `off` line of this computer, no text.
    env.tick();
    let off = ProjectEvent {
        id: ProjectEventId::from_raw([9; 5]),
        k: parse_idem_key("off-1").unwrap(),
        at: env.clock.now(),
        by: Actor::Human,
        project: pk("proj"),
        op: ProjectOp::Expert {
            expert: Some(dba.id),
            def: None,
            reason: None,
        },
        origin: Some(r#"{"place":"off","machine":"m-7f3a"}"#.into()),
    };
    let line = serde_json::to_string(&pernix_store::expert_to_json(&off).unwrap()).unwrap();
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(expert_file(&core, 0))
        .unwrap();
    writeln!(f, "{line}").unwrap();
    drop(f);
    // The store resets uncommitted files on open, so the line is committed as a sync would.
    let data = core.slots()[0]
        .repo
        .as_ref()
        .unwrap()
        .data_dir()
        .to_path_buf();
    env.s.ok(&data, &["add", "-A"]);
    env.s.ok(&data, &["commit", "-q", "-m", "off line"]);
    drop(core);
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    assert_eq!(
        kinds(&history(&core, "proj")),
        ["expert-git-off", "expert-added"]
    );
    let text = |core: &Core, ix| {
        expert_lines(core, ix)
            .iter()
            .filter(|l| l.contains("You are a DBA."))
            .count()
    };
    assert_eq!(text(&core, 0), 1, "ra keeps its text");
    assert_eq!(text(&core, 1), 0, "rb gets no text");
    let rb = expert_lines(&core, 1);
    assert_eq!(rb.len(), 1, "rb gets the off line only: {rb:?}");
    assert!(rb[0].contains(&format!(r#""id":"{}""#, off.id)), "{rb:?}");
    let r = h(&mut core, "r1", ruling("both"));
    assert_eq!(r.held, 2);
    assert_eq!(count_id(&core, 0, r.id), 1);
    assert_eq!(count_id(&core, 1, r.id), 1);
    // Then X is removed: a repo that joins later gets the lines without text only.
    env.tick();
    let gone = ProjectEventId::from_raw([8; 5]);
    let at = env.clock.now().0;
    let removal = sync_line(gone, "gone-1", at, "proj", Some(dba.id), None, None);
    stored_expert(&env, &core, 0, &removal);
    drop(core);
    let mc = env.s.repo("c");
    let mut core = env.core(&[("ra", &ma), ("rb", &mb), ("rc", &mc)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra", "rb", "rc"])]));
    let rc = expert_lines(&core, 2);
    assert_eq!(rc.len(), 2, "rc gets the off and the removal line: {rc:?}");
    assert_eq!(text(&core, 2), 0, "rc gets no text");
}

/// expert-projects D3, task 5: a local add and a local edit whose `on` mark is this computer's
/// own copy read as added twice, not as git on.
#[test]
fn local_on_edit_reads_added_not_git_on() {
    use pernix_engine::settings;
    use pernix_model::{ExpertDef, ExpertMark, ExpertName, RoleAgent};
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&[("ra", &main)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"])]));
    let def = || ExpertDef {
        name: ExpertName::parse("PostgreSQL DBA").unwrap(),
        description: "Indexes".into(),
        persona: "You are a DBA.".into(),
        agent: RoleAgent::builtin(),
        reason: None,
    };
    let add_id = ProjectEventId::from_raw([7; 5]);
    let add = ProjectEvent {
        id: add_id,
        k: parse_idem_key("loc-add").unwrap(),
        at: env.clock.now(),
        by: Actor::Human,
        project: pk("proj"),
        op: ProjectOp::Expert {
            expert: None,
            def: Some(def()),
            reason: None,
        },
        origin: None,
    };
    env.tick();
    let on = ProjectEvent {
        id: ProjectEventId::from_raw([8; 5]),
        k: parse_idem_key("loc-on").unwrap(),
        at: env.clock.now(),
        by: Actor::Human,
        project: pk("proj"),
        op: ProjectOp::Expert {
            expert: Some(add_id),
            def: Some(def()),
            reason: None,
        },
        origin: Some(
            ExpertMark::On {
                rev: add_id,
                at: env.clock.now(),
                by: Actor::Human,
            }
            .to_string()
            .into(),
        ),
    };
    let data = DataDir(env.s.root.join("data"));
    let mut s = settings::load(&data, Millis(0));
    settings::push_local(&mut s, vec![add, on]).unwrap();
    settings::save(&data, &s).unwrap();
    drop(core);
    let mut core = env.core(&[("ra", &main)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"])]));
    assert_eq!(
        kinds(&history(&core, "proj")),
        ["expert-added", "expert-added"]
    );
}

// ---- one expert in several projects: sync (expert-projects D4, task 7) ----

fn sync_def(name: &str, persona: &str) -> pernix_model::ExpertDef {
    pernix_model::ExpertDef {
        name: pernix_model::ExpertName::parse(name).unwrap(),
        description: "Indexes".into(),
        persona: persona.into(),
        agent: pernix_model::RoleAgent::builtin(),
        reason: None,
    }
}

fn sync_add(name: &str, persona: &str) -> ProjectCommand {
    ProjectCommand::AddExpert {
        name: name.into(),
        description: "Indexes".into(),
        instructions: persona.into(),
        agent: None,
        reason: None,
        git: Some(true),
    }
}

fn sync_edit(expert: ProjectEventId, persona: &str) -> ProjectCommand {
    ProjectCommand::EditExpert {
        expert,
        name: None,
        description: None,
        instructions: Some(persona.into()),
        agent: None,
        reason: None,
    }
}

/// A stored expert line, as another computer or an older build wrote it.
fn sync_line(
    id: ProjectEventId,
    k: &str,
    at: i64,
    project: &str,
    expert: Option<ProjectEventId>,
    def: Option<pernix_model::ExpertDef>,
    origin: Option<&str>,
) -> ProjectEvent {
    ProjectEvent {
        id,
        k: parse_idem_key(k).unwrap(),
        at: Millis(at),
        by: Actor::Human,
        project: pk(project),
        op: ProjectOp::Expert {
            expert,
            def,
            reason: None,
        },
        origin: origin.map(Into::into),
    }
}

/// Appends `ev` to slot `ix`'s experts file and commits it, as a fetch brings a line.
fn stored_expert(env: &Env, core: &Core, ix: usize, ev: &ProjectEvent) {
    let line = serde_json::to_string(&pernix_store::expert_to_json(ev).unwrap()).unwrap();
    let f = expert_file(core, ix);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    let mut out = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&f)
        .unwrap();
    writeln!(out, "{line}").unwrap();
    drop(out);
    let data = core.slots()[ix]
        .repo
        .as_ref()
        .unwrap()
        .data_dir()
        .to_path_buf();
    env.s.ok(&data, &["add", "-A"]);
    env.s.ok(&data, &["commit", "-q", "-m", "expert line"]);
}

/// Stores `evs` as this computer's local copies in `<root>/<data>`; open cores must be dropped.
fn local_copies(env: &Env, data: &str, evs: Vec<ProjectEvent>) {
    use pernix_engine::settings;
    let data = DataDir(env.s.root.join(data));
    let mut s = settings::load(&data, Millis(0));
    settings::push_local(&mut s, evs).unwrap();
    settings::save(&data, &s).unwrap();
}

/// The settings file text of `<root>/<data>`: local copies are read from it.
fn settings_text(env: &Env, data: &str) -> String {
    std::fs::read_to_string(env.s.root.join(data).join("settings.json")).unwrap()
}

/// Two clones of one remote, login alice, repo `pernix` in project `proj`; B also knows
/// project `other`, which has no repo on B (its copies are local there).
fn sync_clones(env: &Env) -> (Core, Core, PathBuf, PathBuf) {
    let bare = env.s.bare("remote.git");
    let ma = env.s.repo("a");
    env.s
        .ok(&ma, &["remote", "add", "origin", bare.to_str().unwrap()]);
    env.s.ok(&ma, &["push", "-q", "origin", "main"]);
    let mb = env.s.clone(&bare, "b");
    let mut a = env.core(&[("pernix", &ma)], "data-a", "alice");
    let mut b = env.core(&[("pernix", &mb)], "data-b", "alice");
    assert!(a.set_push("pernix", true).unwrap());
    a.observe_projects(&snap(&[("proj", &["pernix"]), ("other", &[])]));
    b.observe_projects(&snap(&[("proj", &["pernix"]), ("other", &[])]));
    (a, b, ma, mb)
}

/// R1.2, R7.2, R7.3: an edit that arrives by git reaches the git copy and this computer's local
/// copy of another project; a second pass writes nothing.
#[test]
fn edit_by_git_reaches_git_and_local_copy() {
    let env = Env::new();
    let (mut a, mut b, _, mb) = sync_clones(&env);
    let t_add = env.clock.now().0;
    let x = write(
        &mut a,
        "proj",
        "x1",
        sync_add("PostgreSQL DBA", "persona v1"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    sync(&env, &mut a, &mut b);
    drop(b);
    local_copies(
        &env,
        "data-b",
        vec![sync_line(
            x.id,
            "loc-x",
            t_add,
            "other",
            None,
            Some(sync_def("PostgreSQL DBA", "persona v1")),
            None,
        )],
    );
    let mut b = env.core(&[("pernix", &mb)], "data-b", "alice");
    b.observe_projects(&snap(&[("proj", &["pernix"]), ("other", &[])]));
    assert!(!settings_text(&env, "data-b").contains("persona v2"));
    write(
        &mut a,
        "proj",
        "x2",
        sync_edit(x.id, "persona v2"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    env.tick();
    sync(&env, &mut a, &mut b);
    assert_eq!(
        expert_lines(&b, 0)
            .iter()
            .filter(|l| l.contains("persona v2"))
            .count(),
        1
    );
    assert_eq!(
        settings_text(&env, "data-b").matches("persona v2").count(),
        1
    );
    let before = (settings_text(&env, "data-b"), expert_lines(&b, 0));
    b.sync_experts();
    assert_eq!((settings_text(&env, "data-b"), expert_lines(&b, 0)), before);
}

/// R8.3, R8.4: an edit that takes a name held by another live expert of the local copy's project
/// waits; when that expert is removed the name is free and the copy follows.
#[test]
fn taken_name_waits_then_follows_when_freed() {
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"]), ("other", &["rb"])]));
    let t0 = env.clock.now().0;
    let x = write(
        &mut core,
        "proj",
        "x1",
        sync_add("Old", "persona v1"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    let y = ProjectEventId::from_raw([21; 5]);
    drop(core);
    let core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    stored_expert(
        &env,
        &core,
        1,
        &sync_line(
            y,
            "y-add",
            t0,
            "other",
            None,
            Some(sync_def("New", "persona y")),
            None,
        ),
    );
    drop(core);
    local_copies(
        &env,
        "data",
        vec![sync_line(
            x.id,
            "loc-x",
            t0,
            "other",
            None,
            Some(sync_def("Old", "persona v1")),
            None,
        )],
    );
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"]), ("other", &["rb"])]));
    // Another computer renames X in proj: a line of proj's repo, as sync brings it.
    let rename = sync_line(
        ProjectEventId::from_raw([10; 5]),
        "rename-2",
        t0 + 1,
        "proj",
        Some(x.id),
        Some(sync_def("New", "persona v2")),
        None,
    );
    stored_expert(&env, &core, 0, &rename);
    drop(core);
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"]), ("other", &["rb"])]));
    assert!(
        !settings_text(&env, "data").contains("persona v2"),
        "name taken"
    );
    drop(core);
    stored_expert(
        &env,
        &env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice"),
        1,
        &sync_line(
            ProjectEventId::from_raw([22; 5]),
            "y-rm",
            t0 + 5,
            "other",
            Some(y),
            None,
            None,
        ),
    );
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"]), ("other", &["rb"])]));
    assert!(
        settings_text(&env, "data").contains("persona v2"),
        "name freed"
    );
}

/// R7.2: a removal stays in its project; the copy in another project is not removed, and no
/// removal line is written there.
#[test]
fn removal_stays_in_its_project() {
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"]), ("other", &["rb"])]));
    let t0 = env.clock.now().0;
    let x = write(
        &mut core,
        "proj",
        "x1",
        sync_add("PostgreSQL DBA", "persona v1"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    stored_expert(
        &env,
        &core,
        1,
        &sync_line(
            x.id,
            "x1",
            t0,
            "other",
            None,
            Some(sync_def("PostgreSQL DBA", "persona v1")),
            None,
        ),
    );
    drop(core);
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"]), ("other", &["rb"])]));
    write(
        &mut core,
        "proj",
        "x2",
        ProjectCommand::RmExpert {
            expert: x.id,
            reason: None,
        },
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    drop(core);
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"]), ("other", &["rb"])]));
    assert_eq!(
        expert_lines(&core, 1).len(),
        1,
        "{:?}",
        expert_lines(&core, 1)
    );
    assert_eq!(
        expert_lines(&core, 0).len(),
        2,
        "{:?}",
        expert_lines(&core, 0)
    );
    assert!(
        expert_lines(&core, 0)
            .last()
            .is_some_and(|l| !l.contains("persona v1")),
        "{:?}",
        expert_lines(&core, 0)
    );
}

/// expert-projects D4, R2.5, R6.9: after git off, an unaware edit reaches the local copy; place
/// stays local and no line is written to the repo.
#[test]
fn unaware_edit_after_git_off_reaches_local_copy_place_stays_local() {
    let env = Env::new();
    let main = env.s.repo("a");
    let mut core = env.core(&[("ra", &main)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"])]));
    let t0 = env.clock.now().0;
    let x = write(
        &mut core,
        "proj",
        "x1",
        sync_add("PostgreSQL DBA", "persona v1"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    let off = sync_line(
        ProjectEventId::from_raw([9; 5]),
        "off-1",
        t0 + 10,
        "proj",
        Some(x.id),
        None,
        Some(r#"{"place":"off","machine":"m-7f3a"}"#),
    );
    stored_expert(&env, &core, 0, &off);
    drop(core);
    local_copies(
        &env,
        "data",
        vec![sync_line(
            x.id,
            "loc-x",
            t0 + 5,
            "proj",
            None,
            Some(sync_def("PostgreSQL DBA", "persona v1")),
            None,
        )],
    );
    let mut core = env.core(&[("ra", &main)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"])]));
    let edit = sync_line(
        ProjectEventId::from_raw([10; 5]),
        "unaware",
        t0 + 20,
        "proj",
        Some(x.id),
        Some(sync_def("PostgreSQL DBA", "persona v2")),
        None,
    );
    stored_expert(&env, &core, 0, &edit);
    drop(core);
    let mut core = env.core(&[("ra", &main)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"])]));
    assert!(settings_text(&env, "data").contains("persona v2"));
    assert_eq!(
        expert_lines(&core, 0).len(),
        3,
        "{:?}",
        expert_lines(&core, 0)
    );
    assert!(
        !expert_lines(&core, 0)
            .iter()
            .any(|l| l.contains(r#""place":"on""#))
    );
}

/// R7.6: while the settings write is denied, the old local copy is served; the next trigger with
/// writing allowed brings the new text.
#[cfg(unix)]
#[test]
fn denied_settings_write_keeps_old_copy_then_next_trigger_follows() {
    let env = Env::new();
    let (mut a, mut b, _, mb) = sync_clones(&env);
    let t_add = env.clock.now().0;
    let x = write(
        &mut a,
        "proj",
        "x1",
        sync_add("PostgreSQL DBA", "persona v1"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    sync(&env, &mut a, &mut b);
    drop(b);
    local_copies(
        &env,
        "data-b",
        vec![sync_line(
            x.id,
            "loc-x",
            t_add,
            "other",
            None,
            Some(sync_def("PostgreSQL DBA", "persona v1")),
            None,
        )],
    );
    let mut b = env.core(&[("pernix", &mb)], "data-b", "alice");
    b.observe_projects(&snap(&[("proj", &["pernix"]), ("other", &[])]));
    write(
        &mut a,
        "proj",
        "x2",
        sync_edit(x.id, "persona v2"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    deny_dir(&env.s.root.join("data-b"), true);
    env.tick();
    sync(&env, &mut a, &mut b);
    deny_dir(&env.s.root.join("data-b"), false);
    assert_eq!(
        expert_lines(&b, 0)
            .iter()
            .filter(|l| l.contains("persona v2"))
            .count(),
        1
    );
    assert!(
        !settings_text(&env, "data-b").contains("persona v2"),
        "old copy served"
    );
    b.observe_projects(&snap(&[("proj", &["pernix"]), ("other", &[])]));
    assert!(
        settings_text(&env, "data-b").contains("persona v2"),
        "next trigger"
    );
    // A stored line with the id of the next edit and an older time hides that edit: the copy
    // stays behind, but the edit is not stored again by each trigger.
    let v3 = sync_edit(x.id, "persona v3");
    let edit = write(&mut a, "proj", "x3", v3, &Actor::Human, Channel::Ui).unwrap();
    drop(b);
    let old = Some(sync_def("PostgreSQL DBA", "persona v0"));
    let hides = sync_line(edit.id, "x3", t_add - 1, "other", Some(x.id), old, None);
    local_copies(&env, "data-b", vec![hides]);
    let mut b = env.core(&[("pernix", &mb)], "data-b", "alice");
    env.tick();
    sync(&env, &mut a, &mut b);
    b.observe_projects(&snap(&[("proj", &["pernix"]), ("other", &[])]));
    let stored = settings_text(&env, "data-b").matches("persona v3").count();
    assert_eq!(stored, 1, "one line per edit");
}

/// The local copies of project `project` in `<root>/<data>/settings.json`, as JSON lines.
fn local_lines(env: &Env, data: &str, project: &str) -> Vec<Value> {
    let s: Value = serde_json::from_str(&settings_text(env, data)).unwrap();
    s["localExperts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["project"] == project)
        .cloned()
        .collect()
}

/// Rework of task 7: at an equal version the unmarked edit is the source, so the copy carried to
/// project `third` keeps its `k`, and the marked line with the larger id does not replace it.
#[test]
fn unmarked_edit_wins_over_marked_line_of_its_version() {
    use pernix_model::ExpertMark;
    let env = Env::new();
    let main = env.s.repo("a");
    let mut core = env.core(&[("ra", &main)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"]), ("other", &[]), ("third", &[])]));
    let t0 = env.clock.now().0;
    let e = ProjectEventId::from_raw([1; 5]);
    stored_expert(
        &env,
        &core,
        0,
        &sync_line(
            e,
            "e-k1",
            t0,
            "proj",
            None,
            Some(sync_def("PostgreSQL DBA", "persona v1")),
            None,
        ),
    );
    drop(core);
    let on = ExpertMark::On {
        rev: e,
        at: Millis(t0),
        by: Actor::Human,
    }
    .to_string();
    local_copies(
        &env,
        "data",
        vec![
            sync_line(
                ProjectEventId::from_raw([2; 5]),
                "mk-1",
                t0,
                "other",
                Some(e),
                Some(sync_def("PostgreSQL DBA", "persona v1")),
                Some(on.as_str()),
            ),
            sync_line(
                e,
                "loc-s",
                t0 - 10,
                "third",
                None,
                Some(sync_def("PostgreSQL DBA", "persona v0")),
                None,
            ),
        ],
    );
    let mut core = env.core(&[("ra", &main)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"]), ("other", &[]), ("third", &[])]));
    core.sync_experts();
    let third = local_lines(&env, "data", "third");
    assert!(
        third
            .iter()
            .any(|l| l["persona"] == "persona v1" && l["k"] == "e-k1"),
        "{third:?}"
    );
}

/// Rework of task 7: a line carried to another project names its expert, so it is an edit
/// there and not a place choice (an add line with no expert chooses a place).
#[test]
fn carried_add_line_names_its_expert() {
    let env = Env::new();
    let main = env.s.repo("a");
    let mut core = env.core(&[("ra", &main)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"]), ("other", &[])]));
    let t0 = env.clock.now().0;
    let e = ProjectEventId::from_raw([1; 5]);
    stored_expert(
        &env,
        &core,
        0,
        &sync_line(
            e,
            "e-k1",
            t0,
            "proj",
            None,
            Some(sync_def("PostgreSQL DBA", "persona v1")),
            None,
        ),
    );
    drop(core);
    local_copies(
        &env,
        "data",
        vec![sync_line(
            e,
            "loc-s",
            t0 - 10,
            "other",
            None,
            Some(sync_def("PostgreSQL DBA", "persona v0")),
            None,
        )],
    );
    let mut core = env.core(&[("ra", &main)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"]), ("other", &[])]));
    core.sync_experts();
    let other = local_lines(&env, "data", "other");
    let carried: Vec<&Value> = other
        .iter()
        .filter(|l| l["persona"] == "persona v1")
        .collect();
    assert_eq!(carried.len(), 1, "{other:?}");
    assert_eq!(carried[0]["expert"], e.to_string(), "{other:?}");
}

/// A charter migrated to `repo`: its repair writes the lines of the project there.
fn migrate_to(repo: &str) -> ProjectMigrateRequest {
    ProjectMigrateRequest {
        repo: parse_repo_key(repo).unwrap(),
        dry_run: false,
        part: ProjectMigratePart::Charter {
            text: "goal".into(),
            origin: "plan.md".into(),
        },
    }
}

/// As `deny`, for the experts file of slot `ix`.
#[cfg(unix)]
fn deny_experts(core: &Core, ix: usize, on: bool) {
    use std::os::unix::fs::PermissionsExt as _;
    let f = expert_file(core, ix);
    let mode = if on { 0o400 } else { 0o644 };
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(mode)).unwrap();
    deny_dir(f.parent().unwrap(), on);
}

/// Permissions of a settings dir: read-only with `on`, as `deny` does for a repo file.
#[cfg(unix)]
fn deny_dir(dir: &Path, on: bool) {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = if on { 0o500 } else { 0o755 };
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Rework of task 7 (expert-projects D4, R2.5): while a repo of `proj` can't be read, the text
/// of an expert held there stays out of the repos that can. Run 1: the closed repo `ra` has this
/// computer's `off` line. Run 2: no `off` line, and `ra` has a broken line, so it is unreadable.
#[test]
fn text_stays_out_of_git_while_a_repo_cannot_be_read() {
    use pernix_model::ExpertMark;
    for off_line in [true, false] {
        let env = Env::new();
        let (ma, mb, mc) = (env.s.repo("a"), env.s.repo("b"), env.s.repo("c"));
        let md = env.s.repo("d");
        let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
        core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
        let t_add = env.clock.now();
        let x = h(&mut core, "x1", sync_add("PostgreSQL DBA", "persona v1")).id;
        h(&mut core, "y1", sync_add("Redis Ops", "persona y"));
        env.tick();
        // This computer's own copy: an `on` line of v1 (the add line's edit), then an edit v2.
        let here = ProjectEventId::from_raw([8; 5]);
        let here_at = env.clock.now();
        let mark = ExpertMark::On {
            rev: x,
            at: t_add,
            by: Actor::Human,
        }
        .to_string();
        if off_line {
            // The same id, key and time as the local line: the `off` line of `ra`.
            let off = sync_line(
                here,
                "here-1",
                here_at.0,
                "proj",
                Some(x),
                None,
                Some(r#"{"place":"off","machine":"m-7f3a"}"#),
            );
            stored_expert(&env, &core, 0, &off);
        } else {
            let f = expert_file(&core, 0);
            let mut out = std::fs::OpenOptions::new().append(true).open(&f).unwrap();
            writeln!(out, "{{not json}}").unwrap();
            drop(out);
            let data = core.slots()[0]
                .repo
                .as_ref()
                .unwrap()
                .data_dir()
                .to_path_buf();
            env.s.ok(&data, &["add", "-A"]);
            env.s
                .ok(&data, &["commit", "-q", "-m", "broken expert line"]);
        }
        env.tick();
        let edit = ProjectEventId::from_raw([9; 5]);
        let edit_at = env.clock.now();
        drop(core);
        local_copies(
            &env,
            "data",
            vec![
                sync_line(
                    here,
                    "here-1",
                    here_at.0,
                    "proj",
                    Some(x),
                    Some(sync_def("PostgreSQL DBA", "persona v1")),
                    Some(&mark),
                ),
                sync_line(
                    edit,
                    "edit-2",
                    edit_at.0,
                    "proj",
                    Some(x),
                    Some(sync_def("PostgreSQL DBA", "persona v2")),
                    None,
                ),
            ],
        );
        // Restart with `ra` closed (run 1) or unreadable (run 2); `rc` joins `proj` after it.
        let moved = env.s.root.join("a-moved");
        if off_line {
            std::fs::rename(&ma, &moved).unwrap();
        }
        let repos: [(&str, &Path); 4] = [("ra", &ma), ("rb", &mb), ("rc", &mc), ("rd", &md)];
        let mut core = env.core_some_closed(&repos, "data", "alice");
        // Right after the start Orca has listed no repo of `proj`: that counts as not readable.
        core.observe_projects(&snap(&[("proj", &[])]));
        core.project_migrate(&pk("proj"), &migrate_to("rd"))
            .unwrap();
        assert!(
            expert_lines(&core, 3)
                .iter()
                .all(|l| !l.contains("persona v"))
        );
        core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
        core.observe_projects(&snap(&[("proj", &["ra", "rb", "rc"])]));
        let rows = |core: &Core, ix: usize, needle: &str| {
            expert_lines(core, ix)
                .iter()
                .filter(|l| l.contains(needle))
                .count()
        };
        // `ra` can't be read: `rb` keeps v1 and gets no v2, `rc` gets no text of X.
        assert_eq!(rows(&core, 1, "persona v2"), 0, "off_line={off_line}: rb");
        assert_eq!(rows(&core, 2, "persona v1"), 0, "off_line={off_line}: rc");
        assert_eq!(
            rows(&core, 2, "persona y"),
            1,
            "off_line={off_line}: rc has Y"
        );
        let r = h(&mut core, "r1", ruling("both"));
        assert_eq!(r.held, 2, "off_line={off_line}");
        assert_eq!(count_id(&core, 1, r.id), 1);
        assert_eq!(count_id(&core, 2, r.id), 1);
        // Orca lists only `ra`, and a migrate names `rd`, which has no Orca project.
        core.observe_projects(&snap(&[("proj", &["ra"])]));
        core.project_migrate(&pk("proj"), &migrate_to("rd"))
            .unwrap();
        assert_eq!(rows(&core, 3, "persona v"), 0, "off_line={off_line}: rd");
        assert_eq!(rows(&core, 3, "persona y"), 1, "off_line={off_line}: rd");
        // `ra` is readable again: its repair, then the core opened again.
        if !off_line {
            let f = expert_file(&core, 0);
            let text = std::fs::read_to_string(&f).unwrap();
            let kept: Vec<&str> = text.lines().filter(|l| *l != "{not json}").collect();
            std::fs::write(&f, kept.join("\n") + "\n").unwrap();
            let data = core.slots()[0]
                .repo
                .as_ref()
                .unwrap()
                .data_dir()
                .to_path_buf();
            env.s.ok(&data, &["add", "-A"]);
            env.s
                .ok(&data, &["commit", "-q", "-m", "repaired expert line"]);
        }
        drop(core);
        if off_line {
            std::fs::rename(&moved, &ma).unwrap();
        }
        let mut core = env.core(&[("ra", &ma), ("rb", &mb), ("rc", &mc)], "data", "alice");
        core.observe_projects(&snap(&[("proj", &["ra", "rb", "rc"])]));
        if off_line {
            // No repo has v2. `rb` and `rc` get the `off` line, and `rc` no text of X.
            for ix in 0..3 {
                assert_eq!(
                    rows(&core, ix, "persona v2"),
                    0,
                    "off_line={off_line}: {ix}"
                );
            }
            let needle = format!(r#""id":"{here}""#);
            assert_eq!(rows(&core, 1, &needle), 1, "rb gets the off line");
            assert_eq!(rows(&core, 2, &needle), 1, "rc gets the off line");
            assert_eq!(rows(&core, 2, "persona v1"), 0, "rc: no text of X");
        } else {
            // All three repos have v2 at once.
            for ix in 0..3 {
                assert_eq!(
                    rows(&core, ix, "persona v2"),
                    1,
                    "off_line={off_line}: {ix}"
                );
            }
        }
    }
}

/// expert-projects R5.3, D4: a rename waits for a local copy while the names of its project can't
/// be read. A folder has no names; no listed repo at all means that they are not known yet, and
/// a list cut short may lack a repo.
#[test]
fn rename_waits_while_names_cannot_be_read() {
    for (listed, cut, waits) in [
        (&["rb", "folder"][..], false, false),
        (&[], false, true),
        (&["rb", "no-slot"], false, true),
        (&["rb", "closed"], false, true),
        (&["rb"], true, true),
    ] {
        let env = Env::new();
        let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
        let (folder, closed) = (env.s.root.join("folder"), env.s.root.join("closed"));
        std::fs::create_dir(&folder).unwrap();
        let mut core = env.core(&[("ra", &ma)], "data", "alice");
        core.observe_projects(&snap(&[("proj", &["ra"])]));
        let t_add = env.clock.now().0;
        let x = h(&mut core, "x1", sync_add("DBA", "persona")).id;
        env.tick();
        let id = ProjectEventId::from_raw([9; 5]);
        let at = env.clock.now().0;
        let def = Some(sync_def("Renamed", "persona"));
        let rename = sync_line(id, "ren-1", at, "proj", Some(x), def, None);
        stored_expert(&env, &core, 0, &rename);
        drop(core);
        let def = Some(sync_def("DBA", "persona"));
        let copy = sync_line(x, "loc-x", t_add, "two", None, def, None);
        local_copies(&env, "data", vec![copy]);
        let repos: [(&str, &Path); 4] = [
            ("ra", &ma),
            ("rb", &mb),
            ("folder", &folder),
            ("closed", &closed),
        ];
        let mut core = env.core_some_closed(&repos, "data", "alice");
        let mut list = snap(&[("proj", &["ra"]), ("two", listed)]);
        if cut {
            Arc::make_mut(&mut list).projects.partial = Some(Partial {
                shown: 2,
                total: None,
                truncated: true,
                omitted_hosts: 0,
            });
        }
        core.observe_projects(&list);
        let renamed = settings_text(&env, "data").contains("Renamed");
        assert_eq!(renamed, !waits, "{listed:?} cut={cut}");
    }
}

#[derive(Clone, Copy, Debug)]
enum Past {
    Fresh,
    /// Added in git, then removed from git: absent here, no newer `on` line.
    Left,
    /// Added in git, then removed, then added in git again: the `on` line is newer.
    Removed,
    GitOff,
    InGit,
}

#[derive(Clone, Copy, Debug)]
enum Leaving {
    Leave,
    GitOff,
    AddOff,
}

#[derive(Clone, Copy, Debug)]
enum Answer {
    Refused(ExpertReason),
    NotIn,
    Saved(Did, Option<bool>),
}

/// expert-projects R5.1, D5: a removal, a git off or an add with git off of an expert that this
/// computer does not see in git in a project Orca lists is refused unless every repo of the
/// project can be read, because a closed or opening repo may hold a newer `on` line. A new
/// expert, and an expert an open repo shows in git, stay as they were.
#[test]
fn leaving_is_refused_while_a_repo_cannot_be_read() {
    use Answer::{NotIn, Refused, Saved};
    use ExpertReason::{RepoNotSetUp, RepoOpening};
    use Leaving::{AddOff, GitOff, Leave};
    use Past::{Fresh, GitOff as OffHere, InGit, Left, Removed};
    // (name, history, change, edit, closed repo, still opening, answer)
    let rows = [
        (
            "removal, edit",
            Removed,
            Leave,
            true,
            Some("rb"),
            false,
            Refused(RepoNotSetUp),
        ),
        (
            "removal, no edit",
            Removed,
            Leave,
            false,
            Some("rb"),
            false,
            Refused(RepoNotSetUp),
        ),
        (
            "git off, edit",
            OffHere,
            GitOff,
            true,
            Some("rb"),
            false,
            Refused(RepoNotSetUp),
        ),
        (
            "git off, no edit",
            OffHere,
            GitOff,
            false,
            Some("rb"),
            false,
            Refused(RepoNotSetUp),
        ),
        (
            "add with git off, edit",
            OffHere,
            AddOff,
            true,
            Some("rb"),
            false,
            Refused(RepoNotSetUp),
        ),
        (
            "removal of a local copy, edit",
            OffHere,
            Leave,
            true,
            Some("rb"),
            false,
            Refused(RepoNotSetUp),
        ),
        (
            "git off, repo still opening",
            OffHere,
            GitOff,
            true,
            Some("rb"),
            true,
            Refused(RepoOpening),
        ),
        (
            "git off of an absent expert, edit",
            Left,
            GitOff,
            true,
            Some("rb"),
            false,
            Refused(RepoNotSetUp),
        ),
        (
            "git off of an absent expert, all readable",
            Left,
            GitOff,
            true,
            None,
            false,
            NotIn,
        ),
        (
            "new expert, add with git off, closed repo",
            Fresh,
            AddOff,
            true,
            Some("rb"),
            false,
            Saved(Did::Added, Some(false)),
        ),
        (
            "in git in an open repo, add with git off, closed repo",
            InGit,
            AddOff,
            false,
            Some("rc"),
            false,
            Saved(Did::Unchanged, Some(true)),
        ),
    ];
    let mut red = Vec::new();
    for (name, past, change_kind, edit, closed, opening, want) in rows {
        let row = std::panic::AssertUnwindSafe(|| {
            leaving_row(name, past, change_kind, edit, closed, opening, want)
        });
        if std::panic::catch_unwind(row).is_err() {
            red.push(name);
        }
    }
    assert!(red.is_empty(), "rows that fail: {red:#?}");
}

fn leaving_row(
    name: &str,
    past: Past,
    kind: Leaving,
    edit: bool,
    closed: Option<&str>,
    opening: bool,
    want: Answer,
) {
    let env = Env::new();
    let settings = |env: &Env| {
        std::fs::read_to_string(env.s.root.join("data").join("settings.json")).unwrap_or_default()
    };
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    // A repo still opening has an origin and no local data yet: a clone of the remote, `rc`.
    let bare = env.s.bare("remote.git");
    if opening {
        env.s
            .ok(&ma, &["remote", "add", "origin", bare.to_str().unwrap()]);
        env.s.ok(&ma, &["push", "-q", "origin", "main"]);
    }
    let mc = if opening {
        env.s.clone(&bare, "c")
    } else {
        env.s.repo("c")
    };
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    let lists: [(&str, &[&str]); 2] = [("alpha", &["ra"]), ("beta", &["rb"])];
    core.observe_projects(&snap(&lists));
    let x = match past {
        Past::Fresh => None,
        Past::Left => {
            let x = save(
                &mut core,
                "a1",
                &change(
                    None,
                    Some("DBA"),
                    Some("v1"),
                    vec![put("alpha", false), put("beta", true)],
                ),
            )
            .unwrap()
            .expert;
            env.tick();
            save(
                &mut core,
                "a2",
                &change(Some(x), None, None, vec![leave("beta")]),
            )
            .unwrap();
            Some(x)
        }
        Past::Removed => {
            let x = save(
                &mut core,
                "a1",
                &change(
                    None,
                    Some("DBA"),
                    Some("v1"),
                    vec![put("alpha", false), put("beta", true)],
                ),
            )
            .unwrap()
            .expert;
            env.tick();
            save(
                &mut core,
                "a2",
                &change(Some(x), None, None, vec![leave("beta")]),
            )
            .unwrap();
            env.tick();
            save(
                &mut core,
                "a3",
                &change(Some(x), None, None, vec![put("beta", true)]),
            )
            .unwrap();
            Some(x)
        }
        Past::GitOff => {
            let x = save(
                &mut core,
                "a1",
                &change(
                    None,
                    Some("DBA"),
                    Some("v1"),
                    vec![put("alpha", false), put("beta", false)],
                ),
            )
            .unwrap()
            .expert;
            env.tick();
            save(
                &mut core,
                "a2",
                &change(Some(x), None, None, vec![git("beta", true)]),
            )
            .unwrap();
            Some(x)
        }
        Past::InGit => {
            let x = save(
                &mut core,
                "a1",
                &change(
                    None,
                    Some("DBA"),
                    Some("v1"),
                    vec![put("alpha", false), put("beta", true)],
                ),
            )
            .unwrap()
            .expert;
            Some(x)
        }
    };
    env.tick();
    drop(core);
    // The closed repo is gone for this start; `rc` joins `beta` now, still opening when asked.
    let moved = closed.map(|id| if id == "rb" { mb.clone() } else { mc.clone() });
    let gone = moved.as_ref().map(|m| m.with_extension("away"));
    if let (Some(m), Some(g)) = (&moved, &gone) {
        std::fs::rename(m, g).unwrap();
    }
    let repos: [(&str, &Path); 3] = [("ra", &ma), ("rb", &mb), ("rc", &mc)];
    let mut core = env.core_with(&repos, "data", "alice", opening.then_some("rc"));
    let lists: [(&str, &[&str]); 2] = [("alpha", &["ra"]), ("beta", &["rb", "rc"])];
    core.observe_projects(&snap(&lists));
    let open = |core: &Core| -> Vec<Vec<String>> {
        (0..core.slots().len())
            .filter(|&i| core.slots()[i].repo.is_some())
            .map(|i| expert_lines(core, i))
            .collect()
    };
    let before = (settings(&env), open(&core));
    let save_kind = match kind {
        Leaving::Leave => leave("beta"),
        Leaving::GitOff => git("beta", false),
        Leaving::AddOff => put("beta", false),
    };
    let text = edit.then_some("PRIVATE");
    let s = change(x, x.is_none().then_some("Auditor"), text, vec![save_kind]);
    let res = save(&mut core, "s4", &s);
    match (want, res) {
        (Answer::Refused(code), Err(CoreError::ExpertSave(r))) => {
            assert_eq!(r.code, ExpertSaveCode::NotWritable, "{name}");
            assert_eq!(reasons(&r), [("beta", Some(code))], "{name}");
            assert_eq!(
                before,
                (settings(&env), open(&core)),
                "{name}: nothing written"
            );
        }
        (Answer::NotIn, Err(CoreError::ExpertSave(r))) => {
            assert_eq!(r.code, ExpertSaveCode::NotInProject, "{name}");
            assert_eq!(reasons(&r), [("beta", None)], "{name}");
        }
        (Answer::Saved(did, git), Ok(s)) => {
            let b = s
                .projects
                .iter()
                .find(|p| p.project.as_str() == "beta")
                .unwrap();
            assert_eq!((b.did, b.git), (did, git), "{name}");
        }
        (want, res) => panic!("{name}: wanted {want:?}, got {res:?}"),
    }
    if !matches!(want, Answer::Refused(_)) {
        return;
    }
    // After the repo opens: the text is in no repo of the project, nor in local settings.
    drop(core);
    if let (Some(m), Some(g)) = (&moved, &gone) {
        std::fs::rename(g, m).unwrap();
    }
    let core = env.core(&repos, "data", "alice");
    for ix in 0..repos.len() {
        assert_eq!(hits(&core, ix, "PRIVATE"), 0, "{name}: repo {ix}");
    }
    assert!(!settings(&env).contains("PRIVATE"), "{name}");
}

// ---- one save over several projects (expert-projects D5, task 9) ----

fn change(
    expert: Option<ProjectEventId>,
    name: Option<&str>,
    persona: Option<&str>,
    projects: Vec<ProjectChange>,
) -> ExpertSave {
    ExpertSave::Save {
        expert,
        name: name.map(Into::into),
        description: expert.is_none().then(|| "Indexes".into()),
        instructions: persona.map(Into::into),
        agent: None,
        reason: None,
        projects,
    }
}

fn put(project: &str, git: bool) -> ProjectChange {
    ProjectChange::Add {
        project: pk(project),
        git: Some(git),
    }
}

fn git(project: &str, git: bool) -> ProjectChange {
    ProjectChange::Git {
        project: pk(project),
        git,
    }
}

fn leave(project: &str) -> ProjectChange {
    ProjectChange::Remove {
        project: pk(project),
    }
}

fn save(core: &mut Core, k: &str, s: &ExpertSave) -> Result<ExpertSaved, CoreError> {
    core.expert_save(s, parse_idem_key(k).unwrap(), &Actor::Human)
}

fn save_refused(core: &mut Core, k: &str, s: &ExpertSave) -> ExpertSaveRefusal {
    match save(core, k, s) {
        Err(CoreError::ExpertSave(r)) => r,
        other => panic!("{other:?}"),
    }
}

/// Project, what was done, code and reason code of each result.
fn results(s: &ExpertSaved) -> Vec<(&str, Did, SaveCode, Option<ExpertReason>)> {
    let row = |p| {
        let p: &pernix_model::wire::ProjectSaved = p;
        (
            p.project.as_str(),
            p.did,
            p.code,
            p.reason.as_ref().map(|r| r.code),
        )
    };
    s.projects.iter().map(row).collect()
}

/// Project and reason code of each project of a refusal.
fn reasons(r: &ExpertSaveRefusal) -> Vec<(&str, Option<ExpertReason>)> {
    let row = |p| {
        let p: &pernix_model::wire::ProjectRefusal = p;
        (p.project.as_str(), p.reason.as_ref().map(|r| r.code))
    };
    r.projects.iter().map(row).collect()
}

/// Expert lines of slot `ix` that contain `needle`.
fn hits(core: &Core, ix: usize, needle: &str) -> usize {
    let lines = expert_lines(core, ix);
    lines.iter().filter(|l| l.contains(needle)).count()
}

/// Persona of the live expert `x` in `project`, None when it is not live there.
fn persona(core: &Core, project: &str, x: ProjectEventId) -> Option<String> {
    let view = view(core, project, false).unwrap();
    let mut experts = view["experts"].as_array().unwrap().iter();
    let hit = experts.find(|e| e["id"] == x.to_string())?;
    Some(hit["instructions"].as_str().unwrap().to_owned())
}

/// R12.1, R12.4, R3.1, R3.4, R4.1: one save makes an expert in several projects, one edits, adds,
/// removes and switches at once. After git off the new text is in no file of that repo, and git
/// on writes only the text of now. What is refused is refused before the first write.
#[test]
fn one_save_edits_adds_removes_and_switches() {
    let env = Env::new();
    let names = ["alpha", "beta", "gamma", "delta"];
    let mains = names.map(|n| env.s.repo(n));
    let repos: Vec<(&str, &Path)> = names.into_iter().zip(mains.iter().map(|m| &**m)).collect();
    let mut core = env.core(&repos, "data", "alice");
    let own: Vec<[&str; 1]> = names.iter().map(|n| [*n]).collect();
    let list: Vec<(&str, &[&str])> = names.into_iter().zip(own.iter().map(|o| &o[..])).collect();
    core.observe_projects(&snap(&list));

    let first = vec![put("alpha", true), put("beta", false), put("gamma", true)];
    let new = change(None, Some("DBA"), Some("persona v1"), first);
    let made = save(&mut core, "s1", &new).unwrap();
    let x = made.expert;
    assert!(made.complete && made.edit_saved.is_none());
    assert_eq!([0, 1, 2].map(|ix| hits(&core, ix, "persona v1")), [1, 0, 1]);

    env.tick();
    let all = vec![
        git("alpha", false),
        git("beta", true),
        leave("gamma"),
        put("delta", true),
    ];
    let done = save(
        &mut core,
        "s2",
        &change(Some(x), None, Some("persona v2"), all),
    )
    .unwrap();
    assert_eq!(
        results(&done),
        [
            ("alpha", Did::GitOff, SaveCode::Done, None),
            ("beta", Did::GitOn, SaveCode::Done, None),
            ("gamma", Did::Removed, SaveCode::Done, None),
            ("delta", Did::Added, SaveCode::Done, None),
        ]
    );
    assert_eq!((done.complete, done.edit_saved), (true, Some(true)));
    let git_now: Vec<_> = done
        .projects
        .iter()
        .map(|p| (p.git, p.text_in_repo))
        .collect();
    let on = (Some(true), true);
    assert_eq!(git_now, [(Some(false), true), on, (None, true), on]);
    // The name is the one in the `off` line of alpha's repo; no other change names one (R3.6).
    let here = core.slots()[0].repo.as_ref().unwrap().machine().unwrap();
    let computers: Vec<_> = done.projects.iter().map(|p| p.computer.clone()).collect();
    assert_eq!(computers, [Some(here.as_str().into()), None, None, None]);
    let again = vec![
        git("alpha", false),
        git("beta", true),
        leave("gamma"),
        put("delta", true),
    ];
    let retry = save(
        &mut core,
        "s2",
        &change(Some(x), None, Some("persona v2"), again),
    )
    .unwrap();
    assert_eq!(
        retry.projects[0].computer, computers[0],
        "a repeated key names it too"
    );
    // The repos left have no new text, the others have only the new one.
    assert_eq!(
        [0, 1, 2, 3].map(|ix| hits(&core, ix, "persona v2")),
        [0, 1, 0, 1]
    );
    assert_eq!([1, 3].map(|ix| hits(&core, ix, "persona v1")), [0, 0]);
    let v2 = Some("persona v2".to_owned());
    let live = [v2.clone(), v2.clone(), None, v2];
    assert_eq!(names.map(|n| persona(&core, n, x)), live);

    // What is so already changes nothing, also with another git choice in an add.
    env.tick();
    let stores = |core: &Core| {
        let repos = [0, 1, 2, 3].map(|ix| expert_lines(core, ix));
        (settings_text(&env, "data"), repos)
    };
    let before = stores(&core);
    let same = vec![put("alpha", true), git("beta", true), leave("gamma")];
    let idle = save(&mut core, "s3", &change(Some(x), None, None, same)).unwrap();
    assert!(idle.complete && idle.edit_saved.is_none());
    assert!(idle.projects.iter().all(|p| p.did == Did::Unchanged));
    assert_eq!(stores(&core), before);

    // Refusals name every project and write nothing. No name for this computer: no git off.
    for (p, k) in [("gamma", "y1"), ("alpha", "y2")] {
        let other = sync_add("Other", "persona y");
        write(&mut core, p, k, other, &Actor::Human, Channel::Ui).unwrap();
    }
    let before = stores(&core);
    let code = |r: &ExpertSaveRefusal| r.code;
    let taken = change(Some(x), Some("other"), None, vec![put("gamma", false)]);
    let r = save_refused(&mut core, "s4", &taken);
    let name = Some(ExpertReason::NameTaken);
    assert_eq!(code(&r), ExpertSaveCode::NameTaken);
    assert_eq!(reasons(&r), [("gamma", name), ("alpha", name)]);
    assert_eq!(stores(&core), before, "a refused save writes nothing");
    let gone = change(Some(x), None, Some("persona v3"), vec![git("gamma", true)]);
    let r = save_refused(&mut core, "s5", &gone);
    assert_eq!(
        (code(&r), reasons(&r)),
        (ExpertSaveCode::NotInProject, vec![("gamma", None)])
    );
    let last = change(
        Some(x),
        None,
        None,
        vec![leave("alpha"), leave("beta"), leave("delta")],
    );
    assert_eq!(
        code(&save_refused(&mut core, "s6", &last)),
        ExpertSaveCode::NoProject
    );
    let none = change(None, Some("Lone"), Some("persona"), Vec::new());
    assert_eq!(
        code(&save_refused(&mut core, "s7", &none)),
        ExpertSaveCode::NoProject
    );
    let far = change(Some(x), None, None, vec![put("nowhere", false)]);
    let r = save_refused(&mut core, "s8", &far);
    assert_eq!(code(&r), ExpertSaveCode::NotWritable);
    assert_eq!(
        reasons(&r),
        [("nowhere", Some(ExpertReason::ProjectNotHere))]
    );
    drop(core);
    env.s
        .ok(&mains[1], &["config", "pernix.machine", "no valid name"]);
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&list));
    let off = change(Some(x), None, None, vec![git("beta", false)]);
    let r = save_refused(&mut core, "s9", &off);
    assert_eq!(code(&r), ExpertSaveCode::NotWritable);
    assert_eq!(
        reasons(&r),
        [("beta", Some(ExpertReason::ComputerNameMissing))]
    );
    assert_eq!(
        r.projects[0].reason.as_ref().map(|x| &*x.text),
        Some(
            "repo beta (beta) has no valid name for this computer (git setting pernix.machine). Set one with: pernix repo login beta --login <login> --machine <name>"
        )
    );
    assert_eq!(stores(&core), before);

    // The whole expert goes from every project.
    env.tick();
    let rm = ExpertSave::Remove {
        expert: x,
        project: None,
        reason: None,
    };
    let r = save(&mut core, "s10", &rm).unwrap();
    assert!(
        r.complete
            && r.projects
                .iter()
                .all(|p| p.did == Did::Removed && p.git.is_none())
    );
    assert_eq!(names.map(|n| persona(&core, n, x)), [const { None }; 4]);
}

/// R3.4, R5.4, R12.7: a save with an edit and a git off or a removal whose repo write is denied
/// saves the edit nowhere, also not in the copy that only waited for it. R3.9: without a stored
/// local copy no `off` line. R5.1, R12.5: a listed repo that is closed refuses such a save, also
/// when its first project is another one, and gives a held edit its reason.
#[cfg(unix)]
#[test]
fn edit_waits_for_git_off_and_removal() {
    for (what, did) in [(git("alpha", false), "off"), (leave("alpha"), "removal")] {
        let env = Env::new();
        let (ma, mb, mc) = (env.s.repo("a"), env.s.repo("b"), env.s.root.join("closed"));
        let repos: [(&str, &Path); 3] = [("ra", &ma), ("rb", &mb), ("rc", &mc)];
        let list = snap(&[("alpha", &["ra"]), ("beta", &["rb"])]);
        let mut core = env.core_some_closed(&repos, "data", "alice");
        core.observe_projects(&list);
        let first = vec![put("alpha", true), put("beta", false)];
        let new = change(None, Some("DBA"), Some("persona v1"), first);
        let x = save(&mut core, "s1", &new).unwrap().expert;
        env.tick();
        let stores = |core: &Core| {
            let repos = [0, 1].map(|ix| expert_lines(core, ix));
            (settings_text(&env, "data"), repos)
        };
        if did == "off" {
            let before = stores(&core);
            deny_dir(&env.s.root.join("data"), true);
            let off = change(Some(x), None, None, vec![git("alpha", false)]);
            let r = save_refused(&mut core, "s0", &off);
            deny_dir(&env.s.root.join("data"), false);
            assert_eq!(r.code, ExpertSaveCode::NothingSaved);
            assert_eq!(reasons(&r), [("alpha", Some(ExpertReason::LocalStore))]);
            assert_eq!(stores(&core), before, "no off line without a stored copy");
        }
        deny_experts(&core, 0, true);
        let edit = change(Some(x), None, Some("persona v2"), vec![what]);
        let r = save_refused(&mut core, "s2", &edit);
        assert_eq!(r.code, ExpertSaveCode::NothingSaved, "{did}");
        let failed = ("alpha", Some(ExpertReason::WriteFailed));
        let waits = ("beta", Some(ExpertReason::PlaceFirst));
        assert_eq!(reasons(&r), [failed, waits], "{did}");
        drop(core);
        let mut core = env.core_some_closed(&repos, "data", "alice");
        core.observe_projects(&list);
        assert!(!settings_text(&env, "data").contains("persona v2"), "{did}");
        assert_eq!(
            [0, 1].map(|ix| hits(&core, ix, "persona v2")),
            [0, 0],
            "{did}"
        );
        let v1 = Some("persona v1".to_owned());
        assert_eq!(
            ["alpha", "beta"].map(|p| persona(&core, p, x)),
            [v1.clone(), v1],
            "{did}"
        );
        deny_experts(&core, 0, false);

        let closed = Some(ExpertReason::RepoNotSetUp);
        let own: (&str, &[&str]) = ("alpha", &["ra", "rc"]);
        for list in [snap(&[own]), snap(&[("first", &["rc"]), own])] {
            core.observe_projects(&list);
            let before = stores(&core);
            let r = save_refused(&mut core, "s3", &edit);
            assert_eq!(r.code, ExpertSaveCode::NotWritable, "{did}");
            assert_eq!(reasons(&r), [("alpha", closed)], "{did}");
            let repo = r.projects[0].reason.as_ref().unwrap().repo.as_deref();
            assert_eq!(repo, Some("rc"), "{did}");
            assert_eq!(stores(&core), before, "{did}");
        }
        // The denied git off left a local copy, so the copy in git is held.
        if did == "off" {
            env.tick();
            let text = change(Some(x), None, Some("persona v3"), Vec::new());
            let r = save(&mut core, "s4", &text).unwrap();
            let alpha = ("alpha", Did::Edited, SaveCode::Later, closed);
            assert!(results(&r).contains(&alpha), "{:?}", results(&r));
            assert_eq!(hits(&core, 0, "persona v3"), 0);
        }
        // Writing is allowed: the same key finishes the save, git off first.
        core.observe_projects(&list);
        let r = save(&mut core, "s2", &edit).unwrap();
        assert_eq!((r.complete, r.edit_saved), (true, Some(true)), "{did}");
        assert_eq!(hits(&core, 0, "persona v2"), 0, "{did}");
        let v2 = Some("persona v2".to_owned());
        let alpha = if did == "off" { v2.clone() } else { None };
        assert_eq!(
            ["alpha", "beta"].map(|p| persona(&core, p, x)),
            [alpha, v2],
            "{did}"
        );
    }
}

/// R2.5, R4.4 (D4, D5): a removal that reached one of two repos is done, and its local line keeps
/// new text out of the other repo while the first can't be read. Then the first is back: the
/// expert is removed, or in git again when a person added it meanwhile.
#[cfg(unix)]
#[test]
fn removal_in_one_repo_keeps_text_out_of_the_other() {
    for added_again in [false, true] {
        let env = Env::new();
        let (ma, mb, mo) = (env.s.repo("a"), env.s.repo("b"), env.s.repo("o"));
        let repos: [(&str, &Path); 3] = [("ra", &ma), ("rb", &mb), ("ro", &mo)];
        let list = snap(&[("proj", &["ra", "rb"]), ("other", &["ro"])]);
        let mut core = env.core(&repos, "data", "alice");
        core.observe_projects(&list);
        let first = vec![put("proj", true), put("other", false)];
        let new = change(None, Some("DBA"), Some("persona v1"), first);
        let x = save(&mut core, "s1", &new).unwrap().expert;
        env.tick();
        deny_experts(&core, 1, true);
        let r = save(
            &mut core,
            "s2",
            &change(Some(x), None, None, vec![leave("proj")]),
        )
        .unwrap();
        deny_experts(&core, 1, false);
        assert_eq!(results(&r), [("proj", Did::Removed, SaveCode::Done, None)]);
        assert_eq!((r.projects[0].held, r.projects[0].repos), (1, 2));

        drop(core);
        let moved = env.s.root.join("a-moved");
        std::fs::rename(&ma, &moved).unwrap();
        let mut core = env.core_some_closed(&repos, "data", "alice");
        core.observe_projects(&list);
        env.tick();
        let edit = change(Some(x), None, Some("persona v2"), Vec::new());
        let r = save(&mut core, "s3", &edit).unwrap();
        let closed = Some(ExpertReason::RepoNotSetUp);
        assert_eq!(
            results(&r),
            [
                ("other", Did::Edited, SaveCode::Done, None),
                ("proj", Did::Edited, SaveCode::Later, closed),
            ]
        );
        assert_eq!((r.complete, r.edit_saved), (false, Some(true)));
        assert_eq!(hits(&core, 1, "persona v2"), 0);
        if added_again {
            env.tick();
            let on = change(Some(x), None, None, vec![put("proj", true)]);
            let r = save(&mut core, "s4", &on).unwrap();
            assert_eq!(results(&r), [("proj", Did::Added, SaveCode::Done, None)]);
        }
        drop(core);
        std::fs::rename(&moved, &ma).unwrap();
        let mut core = env.core(&repos, "data", "alice");
        core.observe_projects(&list);
        let texts = [0, 1].map(|ix| hits(&core, ix, "persona v2"));
        if added_again {
            assert_eq!(persona(&core, "proj", x).as_deref(), Some("persona v2"));
            assert_eq!(texts, [1, 1]);
        } else {
            assert_eq!(persona(&core, "proj", x), None);
            assert_eq!(texts, [0, 0]);
            let h = history(&core, "proj");
            let removed = kinds(&h).into_iter().filter(|k| *k == "expert-removed");
            assert_eq!(removed.count(), 1);
            assert_eq!(expert_lines(&core, 1), expert_lines(&core, 0));
        }
    }
}

/// One repo or settings file that is denied while the first try of a save runs.
#[cfg(unix)]
const SETTINGS: usize = 9;

#[cfg(unix)]
fn deny_step(env: &Env, core: &Core, at: &[usize], on: bool) {
    for &ix in at {
        if ix == SETTINGS {
            deny_dir(&env.s.root.join("data"), on);
        } else {
            deny_experts(core, ix, on);
        }
    }
}

/// R12.7-R12.10, R3.9: a write is denied at each step, pernixd starts again, and the same key
/// finishes the save: no second line, no second expert. Repeated once more it writes nothing.
#[cfg(unix)]
#[test]
fn same_key_finishes_a_save() {
    let (v1, v2) = (Some("persona v1"), Some("persona v2"));
    let off = || vec![git("alpha", false)];
    let gone = || vec![leave("alpha")];
    // beta in git, changes (none: remove everywhere), new text, denied, alpha and beta after the
    // first try and at the end.
    type Texts = [Option<&'static str>; 2];
    type Case = (
        &'static str,
        bool,
        Option<Vec<ProjectChange>>,
        bool,
        &'static [usize],
        Texts,
        Texts,
    );
    let cases: [Case; 9] = [
        (
            "edit, 1 of 2",
            false,
            Some(Vec::new()),
            true,
            &[1],
            [v2, v2],
            [v2, v2],
        ),
        (
            "local copy",
            false,
            Some(off()),
            true,
            &[SETTINGS],
            [v1, v1],
            [v2, v2],
        ),
        (
            "off line",
            false,
            Some(off()),
            false,
            &[0, 1],
            [v1, v1],
            [v1, v1],
        ),
        (
            "off, 1 of 2",
            false,
            Some(off()),
            true,
            &[1],
            [v1, v1],
            [v2, v2],
        ),
        (
            "local removal line",
            false,
            Some(gone()),
            false,
            &[SETTINGS],
            [None, v1],
            [None, v1],
        ),
        (
            "edit after removal",
            true,
            Some(gone()),
            true,
            &[2],
            [None, v1],
            [None, v2],
        ),
        (
            "git on",
            false,
            Some(vec![git("beta", true)]),
            true,
            &[2],
            [v2, v2],
            [v2, v2],
        ),
        (
            "whole removal",
            false,
            None,
            false,
            &[0, 1],
            [v1, None],
            [None, None],
        ),
        (
            "new expert",
            true,
            Some(vec![put("alpha", false), put("beta", true)]),
            true,
            &[2],
            [v2, None],
            [v2, v2],
        ),
    ];
    for (what, beta_git, changes, edits, denied, first, last) in cases {
        let env = Env::new();
        let (ma, mb, mc) = (env.s.repo("a"), env.s.repo("b"), env.s.repo("c"));
        let repos: [(&str, &Path); 3] = [("ra", &ma), ("rb", &mb), ("rc", &mc)];
        let list = snap(&[("alpha", &["ra", "rb"]), ("beta", &["rc"])]);
        let mut core = env.core(&repos, "data", "alice");
        core.observe_projects(&list);
        let made = vec![put("alpha", true), put("beta", beta_git)];
        let made = change(None, Some("DBA"), v1, made);
        let mut x = save(&mut core, "s1", &made).unwrap().expert;
        // Every repo has an experts file that can be denied.
        let other = sync_add("Other", "persona o");
        write(&mut core, "beta", "o1", other, &Actor::Human, Channel::Ui).unwrap();
        env.tick();
        let text = if edits { v2 } else { None };
        let req = match changes {
            Some(c) if what == "new expert" => change(None, Some("New"), text, c),
            Some(c) => change(Some(x), None, text, c),
            None => ExpertSave::Remove {
                expert: x,
                project: None,
                reason: None,
            },
        };
        deny_step(&env, &core, denied, true);
        let r = save(&mut core, "s2", &req);
        deny_step(&env, &core, denied, false);
        if what == "off, 1 of 2" {
            let r = r.as_ref().unwrap();
            assert_eq!((r.projects[0].held, r.projects[0].repos), (1, 2));
            assert_eq!((r.complete, r.edit_saved), (false, Some(false)));
        }
        if what == "new expert" {
            x = r.unwrap().expert;
        }
        // A restart repairs the other repo by itself, so this row goes on without one.
        if what != "edit, 1 of 2" {
            drop(core);
            core = env.core(&repos, "data", "alice");
            core.observe_projects(&list);
        }
        let texts = |core: &Core| ["alpha", "beta"].map(|p| persona(core, p, x));
        let want = |t: Texts| t.map(|p| p.map(str::to_owned));
        assert_eq!(texts(&core), want(first), "{what}: after the first try");

        env.tick();
        let r = save(&mut core, "s2", &req).unwrap();
        assert!(r.complete && r.expert == x, "{what}: {:?}", results(&r));
        assert_eq!(texts(&core), want(last), "{what}");
        if what == "git on" {
            assert_eq!(hits(&core, 2, "persona v2"), 1);
        }
        for p in r.projects.iter().filter(|p| p.repos > 0) {
            assert_eq!(p.held, p.repos, "{what}");
        }
        let stores = |core: &Core| {
            let repos = [0, 1, 2].map(|ix| expert_lines(core, ix));
            (settings_text(&env, "data"), repos)
        };
        let before = stores(&core);
        for lines in &before.1 {
            let mut one = lines.clone();
            one.sort_unstable();
            one.dedup();
            assert_eq!(one.len(), lines.len(), "{what}");
            let ours = lines.iter().filter(|l| l.contains(r#""k":"s2""#));
            assert!(ours.count() <= 1, "{what}: a second line");
        }
        if matches!(what, "local removal line" | "whole removal") {
            let own = local_lines(&env, "data", "alpha");
            assert_eq!(own.iter().filter(|l| l["k"] == "s2").count(), 1, "{what}");
        }
        env.tick();
        let again = save(&mut core, "s2", &req).unwrap();
        assert_eq!(results(&again), results(&r), "{what}");
        assert_eq!(stores(&core), before, "{what}: repeated");
    }

    // Add with git off for a held copy is a git off (D5). Its `off` line fails, and the local
    // line alone looks like a local add: the same key still writes the `off` line.
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let repos: [(&str, &Path); 2] = [("ra", &ma), ("rb", &mb)];
    let list = snap(&[("proj", &["ra", "rb"])]);
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&list);
    let new = change(None, Some("DBA"), v1, vec![put("proj", true)]);
    let x = save(&mut core, "s1", &new).unwrap().expert;
    env.tick();
    deny_experts(&core, 1, true);
    let off = change(Some(x), None, None, vec![git("proj", false)]);
    save(&mut core, "s2", &off).unwrap();
    deny_experts(&core, 1, false);
    drop(core);
    std::fs::rename(&ma, env.s.root.join("a-moved")).unwrap();
    let mut core = env.core_some_closed(&repos, "data", "alice");
    core.observe_projects(&list);
    env.tick();
    let add = change(Some(x), None, None, vec![put("proj", false)]);
    deny_experts(&core, 1, true);
    let r = save_refused(&mut core, "s3", &add);
    deny_experts(&core, 1, false);
    assert_eq!(r.code, ExpertSaveCode::NothingSaved);
    assert_eq!(hits(&core, 1, r#""k":"s3""#), 0);
    env.tick();
    let r = save(&mut core, "s3", &add).unwrap();
    assert_eq!(results(&r), [("proj", Did::GitOff, SaveCode::Done, None)]);
    assert_eq!(hits(&core, 1, r#""k":"s3""#), 1);
    assert_eq!(r.projects[0].git, Some(false));

    // A removal from git in 1 of 2 repos, and that repo is closed at the retry: the line in the
    // local store still goes to the other repo.
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let repos: [(&str, &Path); 2] = [("ra", &ma), ("rb", &mb)];
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&list);
    let x = save(&mut core, "s1", &new).unwrap().expert;
    env.tick();
    let rm = ExpertSave::Remove {
        expert: x,
        project: None,
        reason: None,
    };
    deny_experts(&core, 1, true);
    save(&mut core, "s2", &rm).unwrap();
    deny_experts(&core, 1, false);
    drop(core);
    std::fs::rename(&ma, env.s.root.join("a-moved")).unwrap();
    let mut core = env.core_some_closed(&repos, "data", "alice");
    core.observe_projects(&list);
    assert_eq!(hits(&core, 1, r#""k":"s2""#), 0);
    env.tick();
    let r = save(&mut core, "s2", &rm).unwrap();
    assert_eq!(results(&r), [("proj", Did::Removed, SaveCode::Done, None)]);
    assert_eq!(hits(&core, 1, r#""k":"s2""#), 1);
    assert_eq!(persona(&core, "proj", x), None);

    // Git on fails in beta, then somebody removes beta and adds it with git on: that `on` line
    // has the text of the edit, so its repo counts.
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let repos: [(&str, &Path); 2] = [("ra", &ma), ("rb", &mb)];
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["ra"]), ("beta", &["rb"])]));
    let first = vec![put("alpha", true), put("beta", false)];
    let new = change(None, Some("DBA"), v1, first);
    let x = save(&mut core, "s1", &new).unwrap().expert;
    let other = sync_add("Other", "persona o");
    write(&mut core, "beta", "o1", other, &Actor::Human, Channel::Ui).unwrap();
    env.tick();
    let on = change(Some(x), None, v2, vec![git("beta", true)]);
    deny_experts(&core, 1, true);
    assert!(!save(&mut core, "s2", &on).unwrap().complete);
    deny_experts(&core, 1, false);
    for (k, c) in [("s3", leave("beta")), ("s4", put("beta", true))] {
        env.tick();
        save(&mut core, k, &change(Some(x), None, None, vec![c])).unwrap();
    }
    env.tick();
    let r = save(&mut core, "s2", &on).unwrap();
    let beta = r.projects.iter().find(|p| p.project == pk("beta")).unwrap();
    assert_eq!(beta.code, SaveCode::Done);
    assert_eq!((beta.held, beta.repos), (1, 1));
}

/// R12.8: a used key with other content is refused, and so is a missing edit when somebody put a
/// project the save left in git again. A complete save says how things are now and undoes nothing.
/// A folder in the project does not block an edit with a git off; a whole removal needs no repo
/// for a local copy whose project is not here.
#[cfg(unix)]
#[test]
fn same_key_refuses_other_content_and_undoes_nothing() {
    let env = Env::new();
    let (ma, mb, mf) = (env.s.repo("a"), env.s.repo("b"), env.s.root.join("plain"));
    std::fs::create_dir_all(&mf).unwrap();
    let repos: [(&str, &Path); 3] = [("ra", &ma), ("rb", &mb), ("folder", &mf)];
    let list = snap(&[("alpha", &["ra", "folder"]), ("beta", &["rb"])]);
    let mut core = env.core_some_closed(&repos, "data", "alice");
    core.observe_projects(&list);
    let first = vec![put("alpha", true), put("beta", true)];
    let new = change(None, Some("DBA"), Some("persona v1"), first);
    let x = save(&mut core, "s1", &new).unwrap().expert;
    let stores = |core: &Core| {
        let repos = [0, 1].map(|ix| expert_lines(core, ix));
        (settings_text(&env, "data"), repos)
    };
    let refused = |core: &mut Core, k: &str, s: &ExpertSave| {
        let before = stores(core);
        let r = save(core, k, s);
        let conflict = CoreError::Rule(RuleError::IdempotencyConflict);
        assert!(
            matches!(&r, Err(e) if format!("{e:?}") == format!("{conflict:?}")),
            "{k} {r:?}"
        );
        assert_eq!(stores(core), before, "{k}");
    };

    // Git off is done, the edit is in no store, then somebody switches git on.
    env.tick();
    let edit = change(Some(x), None, Some("persona v2"), vec![leave("alpha")]);
    deny_experts(&core, 1, true);
    let r = save(&mut core, "s2", &edit).unwrap();
    deny_experts(&core, 1, false);
    assert_eq!(r.edit_saved, Some(false));
    env.tick();
    save(
        &mut core,
        "s3",
        &change(Some(x), None, None, vec![put("alpha", true)]),
    )
    .unwrap();
    refused(&mut core, "s2", &edit);

    env.tick();
    let off = change(Some(x), None, Some("persona v3"), vec![git("alpha", false)]);
    assert!(
        save(&mut core, "s4", &off).unwrap().complete,
        "a folder blocks nothing"
    );
    for other in [
        change(Some(x), None, Some("persona v4"), vec![git("alpha", false)]),
        change(Some(x), None, Some("persona v3"), vec![git("alpha", true)]),
        change(Some(x), None, Some("persona v3"), Vec::new()),
        change(Some(x), None, None, vec![git("alpha", false)]),
    ] {
        refused(&mut core, "s4", &other);
    }
    // A key of another command.
    write(
        &mut core,
        "beta",
        "r1",
        ruling("q"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    refused(&mut core, "r1", &off);

    // Somebody edits and switches git on: the old key changes nothing.
    env.tick();
    let on = change(Some(x), None, Some("persona v5"), vec![git("alpha", true)]);
    save(&mut core, "s5", &on).unwrap();
    env.tick();
    let before = stores(&core);
    let r = save(&mut core, "s4", &off).unwrap();
    assert!(r.complete && r.edit_saved == Some(true));
    assert_eq!(
        (r.projects[0].did, r.projects[0].git),
        (Did::GitOff, Some(true))
    );
    assert_eq!(stores(&core), before);
    assert_eq!(persona(&core, "beta", x).as_deref(), Some("persona v5"));

    // alpha is local, then Orca here no longer lists it.
    env.tick();
    save(
        &mut core,
        "s6",
        &change(Some(x), None, None, vec![git("alpha", false)]),
    )
    .unwrap();
    core.observe_projects(&snap(&[("beta", &["rb"])]));
    let rm = ExpertSave::Remove {
        expert: x,
        project: None,
        reason: None,
    };
    assert!(save(&mut core, "s7", &rm).unwrap().complete);
    drop(core);

    // A complete save, then an older `on` line of another computer arrives in beta (None), or
    // somebody chooses otherwise where the save left no line: the same key writes nothing.
    // Row: what, where the expert is at first, the save (none: whole removal), what comes after.
    type Row = (
        &'static str,
        Vec<ProjectChange>,
        Option<Vec<ProjectChange>>,
        Option<ProjectChange>,
    );
    let rows: [Row; 6] = [
        (
            "late line, local add",
            vec![put("alpha", true)],
            Some(vec![put("beta", false)]),
            None,
        ),
        (
            "late line, local removal",
            vec![put("alpha", true), put("beta", false)],
            Some(vec![leave("beta")]),
            None,
        ),
        (
            "add where it is, then removed",
            vec![put("alpha", true)],
            Some(vec![put("alpha", true), put("beta", true)]),
            Some(leave("alpha")),
        ),
        (
            "git on where it is on, then off",
            vec![put("alpha", true)],
            Some(vec![git("alpha", true), put("beta", true)]),
            Some(git("alpha", false)),
        ),
        (
            "removal where it is not, then added",
            vec![put("alpha", true)],
            Some(vec![leave("gamma"), put("beta", true)]),
            Some(put("gamma", true)),
        ),
        (
            "whole removal, then added",
            vec![put("alpha", true)],
            None,
            Some(put("gamma", true)),
        ),
    ];
    for (what, first, changes, then) in rows {
        let env = Env::new();
        let (ma, mb, mc) = (env.s.repo("a"), env.s.repo("b"), env.s.repo("c"));
        let repos: [(&str, &Path); 3] = [("ra", &ma), ("rb", &mb), ("rc", &mc)];
        let list = snap(&[("alpha", &["ra"]), ("beta", &["rb"]), ("gamma", &["rc"])]);
        let mut core = env.core(&repos, "data", "alice");
        core.observe_projects(&list);
        let new = change(None, Some("DBA"), Some("persona v1"), first);
        let x = save(&mut core, "s1", &new).unwrap().expert;
        // After the first save, before the next one.
        let made = core.line_time(x);
        env.tick();
        env.tick();
        let req = match changes {
            Some(c) => change(Some(x), None, None, c),
            None => ExpertSave::Remove {
                expert: x,
                project: None,
                reason: None,
            },
        };
        assert!(save(&mut core, "s2", &req).unwrap().complete, "{what}");
        env.tick();
        if let Some(c) = then {
            let c = change(Some(x), None, None, vec![c]);
            assert!(save(&mut core, "s3", &c).unwrap().complete, "{what}");
        } else {
            let mark = ExpertMark::On {
                rev: x,
                at: Millis(made.0 - 1),
                by: Actor::Human,
            };
            let def = Some(sync_def("DBA", "persona v1"));
            let id = ProjectEventId::from_raw([7; 5]);
            let mark = mark.to_string();
            let on = sync_line(id, "far", made.0, "beta", Some(x), def, Some(&mark));
            stored_expert(&env, &core, 1, &on);
            drop(core);
            core = env.core(&repos, "data", "alice");
            core.observe_projects(&list);
            assert!(persona(&core, "beta", x).is_some(), "{what}: in git");
        }
        let now = |core: &Core| {
            let texts = ["alpha", "beta", "gamma"].map(|p| persona(core, p, x));
            let repos = [0, 1, 2].map(|ix| expert_lines(core, ix));
            // Absent until the first local copy.
            let own = std::fs::read_to_string(env.s.root.join("data").join("settings.json"));
            (texts, repos, own.ok())
        };
        let before = now(&core);
        env.tick();
        let r = save(&mut core, "s2", &req).unwrap();
        assert!(r.complete, "{what}: {:?}", results(&r));
        assert_eq!(now(&core), before, "{what}");
        for p in &r.projects {
            let live = persona(&core, p.project.as_str(), x).is_some();
            assert_eq!(p.git.is_some(), live, "{what}: the state now");
        }
    }

    // The edit is in no store and alpha has no line of the save. Somebody put alpha in git
    // again since: the new text must not go there.
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let repos: [(&str, &Path); 2] = [("ra", &ma), ("rb", &mb)];
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["ra"]), ("beta", &["rb"])]));
    let first = vec![put("alpha", true), put("beta", true)];
    let new = change(None, Some("DBA"), Some("persona v1"), first);
    let x = save(&mut core, "s1", &new).unwrap().expert;
    env.tick();
    let leaving = vec![git("alpha", false), leave("beta")];
    let edit = change(Some(x), None, Some("persona v2"), leaving);
    deny_step(&env, &core, &[SETTINGS], true);
    let r = save(&mut core, "s2", &edit).unwrap();
    deny_step(&env, &core, &[SETTINGS], false);
    assert_eq!(r.edit_saved, Some(false));
    for (k, on) in [("s3", false), ("s4", true)] {
        env.tick();
        let c = change(Some(x), None, None, vec![git("alpha", on)]);
        assert!(save(&mut core, k, &c).unwrap().complete);
    }
    let before = expert_lines(&core, 0);
    let r = save(&mut core, "s2", &edit);
    assert!(
        matches!(r, Err(CoreError::Rule(RuleError::IdempotencyConflict))),
        "{r:?}"
    );
    assert_eq!(expert_lines(&core, 0), before);

    // The removal is in ra only and the edit in no store, then repos of alpha are closed: the
    // new text waits. Row: git was off and on again before, slots closed at the retry, and
    // whether ra comes back or Orca no longer lists it.
    let rows: [(bool, &[usize], bool); 4] = [
        (true, &[0], false),
        (true, &[0], true),
        (true, &[0, 1], false),
        (false, &[0, 1], false),
    ];
    for (switched, closed, back) in rows {
        let what = format!("switched {switched}, closed {closed:?}, back {back}");
        let env = Env::new();
        let (ma, mb, mc) = (env.s.repo("a"), env.s.repo("b"), env.s.repo("c"));
        let repos: [(&str, &Path); 3] = [("ra", &ma), ("rb", &mb), ("rc", &mc)];
        let list = snap(&[("alpha", &["ra", "rb"]), ("beta", &["rc"])]);
        let mut core = env.core(&repos, "data", "alice");
        core.observe_projects(&list);
        let first = vec![put("alpha", true), put("beta", true)];
        let new = change(None, Some("DBA"), Some("persona v1"), first);
        let x = save(&mut core, "s1", &new).unwrap().expert;
        for (k, on) in [("off", false), ("on", true)] {
            if switched {
                env.tick();
                let c = change(Some(x), None, None, vec![git("alpha", on)]);
                assert!(save(&mut core, k, &c).unwrap().complete, "{what}");
            }
        }
        env.tick();
        let edit = change(Some(x), None, Some("persona v2"), vec![leave("alpha")]);
        deny_experts(&core, 1, true);
        let r = save(&mut core, "s2", &edit).unwrap();
        deny_experts(&core, 1, false);
        assert_eq!((r.projects[0].held, r.edit_saved), (1, Some(false)));
        drop(core);
        let moved = |ix: usize| env.s.root.join(format!("moved-{ix}"));
        for &ix in closed {
            std::fs::rename(repos[ix].1, moved(ix)).unwrap();
        }
        let mut core = env.core_some_closed(&repos, "data", "alice");
        core.observe_projects(&list);
        env.tick();
        let own = settings_text(&env, "data");
        let r = save_refused(&mut core, "s2", &edit);
        assert_eq!(r.code, ExpertSaveCode::NotWritable, "{what}");
        let want = [("alpha", Some(ExpertReason::RepoNotSetUp))];
        assert_eq!(reasons(&r), want, "{what}");
        assert_eq!(settings_text(&env, "data"), own, "{what}");
        assert_eq!(hits(&core, 2, "persona v2"), 0, "{what}");

        drop(core);
        for &ix in closed.iter().filter(|ix| back || **ix != 0) {
            std::fs::rename(moved(ix), repos[ix].1).unwrap();
        }
        let mut core = env.core_some_closed(&repos, "data", "alice");
        core.observe_projects(&if back {
            list
        } else {
            snap(&[("alpha", &["rb"]), ("beta", &["rc"])])
        });
        let r = save(&mut core, "s2", &edit);
        // Only the older local copy leaves open whether the removal was one from git.
        let unsure = switched && !back;
        if unsure {
            assert!(
                matches!(r, Err(CoreError::Rule(RuleError::IdempotencyConflict))),
                "{what}: {r:?}"
            );
        } else {
            assert!(r.unwrap().complete, "{what}");
            assert_eq!(persona(&core, "alpha", x), None, "{what}");
        }
        core.sync_experts();
        for ix in if back { 0..2 } else { 1..2 } {
            assert_eq!(hits(&core, ix, "persona v2"), 0, "{what}");
        }
        assert_eq!(hits(&core, 2, "persona v2"), usize::from(!unsure), "{what}");
    }
}

// ---- one read of all experts (expert-projects D9, task 12) ----

/// R4.6, R3.10, R14.1, R14.2, R7.5: `experts_all` lists an expert once with each live copy (git,
/// state, author of the text), the project it left with `text_in_repo`, and the offers with their
/// reasons. Facts are the fixed five and the git-off record.
#[test]
fn experts_all_copies_left_and_offers() {
    let env = Env::new();
    let names = ["alpha", "beta", "gamma"];
    let mains = names.map(|n| env.s.repo(n));
    let repos: Vec<(&str, &Path)> = names.into_iter().zip(mains.iter().map(|m| &**m)).collect();
    let mut core = env.core(&repos, "data", "alice");
    let own: Vec<[&str; 1]> = names.iter().map(|n| [*n]).collect();
    let mut list: Vec<(&str, &[&str])> =
        names.into_iter().zip(own.iter().map(|o| &o[..])).collect();
    list.push(("nowhere", &[]));
    core.observe_projects(&snap(&list));
    let read = |core: &mut Core| -> Value {
        let mut out = Vec::new();
        core.experts_all(false, &mut out);
        serde_json::from_slice(&out).unwrap()
    };

    let first = vec![put("alpha", true), put("beta", false)];
    let made = save(
        &mut core,
        "s1",
        &change(None, Some("DBA"), Some("persona v1"), first),
    )
    .unwrap();
    let x = made.expert;
    let all = read(&mut core);
    let e = &all["experts"];
    assert_eq!(e.as_array().unwrap().len(), 1, "{all}");
    assert_eq!(rev(&e[0]["id"]), x);
    assert_eq!(e[0]["name"], "DBA");
    assert_eq!(e[0]["instructionsHidden"], true);
    assert_eq!(e[0]["global"], false);
    let copies = |v: &Value| -> Vec<(String, bool, String)> {
        let row = |c: &Value| {
            let project = c["project"].as_str().unwrap().to_owned();
            let git = c["git"].as_bool().unwrap();
            (project, git, c["state"].as_str().unwrap().to_owned())
        };
        v.as_array().unwrap().iter().map(row).collect()
    };
    let in_step = |a: &str, git: bool| (a.to_owned(), git, "in-step".to_owned());
    assert_eq!(
        copies(&e[0]["copies"]),
        [in_step("alpha", true), in_step("beta", false)]
    );
    assert_eq!(e[0]["copies"][1]["by"], serde_json::json!("human"));

    env.tick();
    let gone = change(Some(x), None, None, vec![leave("alpha")]);
    let left = save(&mut core, "s2", &gone).unwrap();
    assert_eq!(results(&left)[0].0, "alpha");
    let all = read(&mut core);
    let e = &all["experts"][0];
    assert_eq!(copies(&e["copies"]), [in_step("beta", false)]);
    assert_eq!(
        e["left"],
        serde_json::json!([{"project": "alpha", "place": "removed", "textInRepo": true}]),
        "{all}"
    );

    let offers: Vec<(&str, Option<&str>)> = all["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["project"].as_str().unwrap(), p["reason"]["code"].as_str()))
        .collect();
    assert_eq!(
        offers,
        [
            ("alpha", None),
            ("beta", None),
            ("gamma", None),
            ("nowhere", Some("no-repo")),
        ]
    );
    assert_eq!(all["unreadable"], serde_json::json!([]));
    assert_eq!(all["defaultGit"], false);
    assert_eq!(
        all["facts"]["itemRecords"],
        serde_json::json!(["name", "agent", "computer", "questions", "answers"])
    );
    assert_eq!(
        all["facts"]["gitOffRecords"],
        serde_json::json!(["computer"])
    );
}

/// it_4a2bdfb43f: a project without a login, with a gone folder, still opening or with a real open
/// failure each has its own answer by code. A repo Pernix has not scanned yet is not set up. A
/// plain folder is not either, and is never unreadable. Of two closed repos the failed one is named.
/// A project whose only repo belongs to an earlier project gets the reason of that repo, if it has one.
#[test]
fn experts_all_tells_a_repo_not_set_up_from_a_failed_one() {
    let env = Env::new();
    let names = [
        "no-login", "gone", "opening", "broken", "folder", "no-slot", "mixed",
    ];
    let roots: Vec<Root> = ["no-login", "gone", "opening", "broken", "folder", "open"]
        .into_iter()
        .map(|n| {
            let path = match n {
                "gone" => env.s.root.join(n),
                // A remote: its first fetch never runs here.
                "opening" => env.s.clone(&env.s.bare("remote.git"), n),
                _ => env.s.repo(n),
            };
            if ["broken", "opening", "open"].contains(&n) {
                env.s
                    .ok(&path, &["config", "--local", "pernix.user", "alice"]);
            }
            Root {
                orca_id: n.into(),
                name: "".into(),
                path,
                folder: n == "folder",
                remote: None,
            }
        })
        .collect();
    // A non-empty directory at `refs/heads/pernix` fails the open.
    let block = roots[3].path.join(".git/refs/heads/pernix");
    std::fs::create_dir_all(&block).unwrap();
    std::fs::write(block.join("x"), "0".repeat(40)).unwrap();
    let mut core = Core::open(env.config(&env.s.root.join("data")), &roots, 7);
    let own: Vec<[&str; 1]> = names.iter().map(|n| [*n]).collect();
    let mut list: Vec<(&str, &[&str])> =
        names.into_iter().zip(own.iter().map(|o| &o[..])).collect();
    list[6].1 = &["no-login", "broken"];
    // First in the list: the two repos belong to it.
    list.rotate_right(1);
    list.extend([("open", &["open"][..]), ("shared", &["open"])]);
    core.observe_projects(&snap(&list));

    let all = all_experts(&mut core);
    let codes = |k: &str| -> Vec<(String, String)> {
        let row = |p: &Value| {
            let code = p["reason"]["code"].as_str().unwrap_or_default();
            (p["project"].as_str().unwrap().to_owned(), code.to_owned())
        };
        all[k].as_array().unwrap().iter().map(row).collect()
    };
    let unreadable = codes("unreadable");
    for (project, want) in [
        ("no-login", &["repo-not-set-up"][..]),
        ("gone", &["repo-not-set-up"]),
        ("opening", &["repo-opening"]),
        ("broken", &["repo-closed"]),
        ("folder", &[]),
        ("no-slot", &["repo-not-set-up"]),
        ("mixed", &["repo-not-set-up", "repo-closed"]),
    ] {
        let got = unreadable.iter().filter(|(p, _)| p == project);
        let got: Vec<&str> = got.map(|(_, c)| &**c).collect();
        assert_eq!(got, want, "{project}: {all}");
    }
    let offers = codes("projects");
    for (project, want) in [
        ("folder", "repo-not-set-up"),
        ("mixed", "repo-closed"),
        ("no-login", "repo-not-set-up"),
        ("shared", "no-repo"),
    ] {
        let want = (project.to_owned(), want.to_owned());
        assert!(offers.contains(&want), "{want:?}: {all}");
    }
}

/// it_4a2bdfb43f: open pages read again when a repo starts to open after its login is chosen, when
/// it is open and when the open failed: no project or item event says so.
#[test]
fn a_repo_that_starts_or_ends_opening_resyncs_open_pages() {
    for fails in [false, true] {
        let env = Env::new();
        let main = env.s.clone(&env.s.bare("remote.git"), "r");
        let root = Root {
            orca_id: "r".into(),
            name: "".into(),
            path: main.clone(),
            folder: false,
            remote: None,
        };
        let mut core = Core::open(env.config(&env.s.root.join("data")), &[root], 7);
        core.observe_projects(&snap(&[("proj", &["r"])]));
        let mut live = core.log().subscribe();
        let mut told = || {
            let n = std::iter::from_fn(|| live.try_recv().ok());
            n.filter(|e| e.frame.starts_with(b"event: resync")).count()
        };
        core.bind_login("r", "alice", None).unwrap();
        assert_eq!(told(), 1, "opening");

        let (job, key) = core.first_jobs().pop().unwrap();
        let r = job.run();
        if fails {
            // A non-empty directory at `refs/heads/pernix` fails the open.
            let block = main.join(".git/refs/heads/pernix");
            std::fs::create_dir_all(&block).unwrap();
            std::fs::write(block.join("x"), "0".repeat(40)).unwrap();
        }
        core.fold_first(&key, r, env.clock.now());
        let want = if fails {
            "repo-closed".into()
        } else {
            Value::Null
        };
        assert_eq!(
            all_experts(&mut core)["projects"][0]["reason"]["code"],
            want
        );
        assert_eq!(told(), 1, "fails: {fails}");
    }
}

// ---- the read of all experts: later, names, held copies, left places and text (task 12) ----

/// Calls `experts_all` and parses its JSON.
fn all_experts(core: &mut Core) -> Value {
    let mut out = Vec::new();
    core.experts_all(false, &mut out);
    serde_json::from_slice(&out).unwrap()
}

/// The row of expert `x` in `all`, Null when it is not listed.
fn row_of(all: &Value, x: ProjectEventId) -> Value {
    let mut rows = all["experts"].as_array().unwrap().iter();
    rows.find(|e| rev(&e["id"]) == x)
        .cloned()
        .unwrap_or(Value::Null)
}

/// Each copy of `row` as "project state git|local", in the order `experts_all` gives.
fn copies_of(row: &Value) -> Vec<String> {
    let copy = |c: &Value| {
        let git = if c["git"] == true { "git" } else { "local" };
        let project = c["project"].as_str().unwrap();
        format!("{project} {} {git}", c["state"].as_str().unwrap())
    };
    row["copies"].as_array().unwrap().iter().map(copy).collect()
}

/// Repos `a` (`ra`) and `b` (`rb`) of `proj`, with `DBA` in git in both and this computer's `on`
/// line of it and its edit v2 in the local store. Nothing is written after the local copy: the
/// place line here is newer than the repos', so git is held while a repo can't be read.
fn held_setup(env: &Env) -> (PathBuf, PathBuf, ProjectEventId) {
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    let t_add = env.clock.now();
    let x = h(&mut core, "x1", sync_add("PostgreSQL DBA", "persona v1")).id;
    env.tick();
    let here = ProjectEventId::from_raw([8; 5]);
    let here_at = env.clock.now();
    let mark = ExpertMark::On {
        rev: x,
        at: t_add,
        by: Actor::Human,
    }
    .to_string();
    env.tick();
    let edit = ProjectEventId::from_raw([9; 5]);
    let edit_at = env.clock.now();
    drop(core);
    let def = |persona| Some(sync_def("PostgreSQL DBA", persona));
    local_copies(
        env,
        "data",
        vec![
            sync_line(
                here,
                "here-1",
                here_at.0,
                "proj",
                Some(x),
                def("persona v1"),
                Some(&mark),
            ),
            sync_line(
                edit,
                "edit-2",
                edit_at.0,
                "proj",
                Some(x),
                def("persona v2"),
                None,
            ),
        ],
    );
    (ma, mb, x)
}

/// expert-projects D9, R9.7: a copy in git whose repo refuses the edit is behind with the code of
/// the failure; the local copy of another project takes the edit and is in step.
#[cfg(unix)]
#[test]
fn experts_all_later_when_a_git_repo_refuses_the_edit() {
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["ra"]), ("beta", &["rb"])]));
    let made = change(
        None,
        Some("DBA"),
        Some("persona v1"),
        vec![put("alpha", true), put("beta", false)],
    );
    let x = save(&mut core, "s1", &made).unwrap().expert;
    env.tick();
    deny_experts(&core, 0, true);
    let edit = change(Some(x), None, Some("persona v2"), vec![]);
    let saved = save(&mut core, "s2", &edit).unwrap();
    assert!(!saved.complete, "alpha's repo refused the edit");
    let all = all_experts(&mut core);
    let row = row_of(&all, x);
    assert_eq!(
        copies_of(&row),
        ["alpha later git", "beta in-step local"],
        "{all}"
    );
    assert_eq!(row["copies"][0]["reason"]["code"], "write-failed", "{all}");
    deny_experts(&core, 0, false);
}

/// expert-projects D4, R2.5: a held copy in git, while one repo can't be read, is behind with the
/// code of that repo and never in step.
#[test]
fn experts_all_held_copy_reads_later_with_the_closed_repo_code() {
    let env = Env::new();
    let (ma, mb, x) = held_setup(&env);
    std::fs::rename(&ma, env.s.root.join("a-moved")).unwrap();
    let mut core = env.core_some_closed(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    let all = all_experts(&mut core);
    let row = row_of(&all, x);
    assert_eq!(copies_of(&row), ["proj later git"], "{all}");
    assert_eq!(
        row["copies"][0]["reason"]["code"], "repo-not-set-up",
        "{all}"
    );
    assert_eq!(row["copies"][0]["reason"]["repo"], "ra", "{all}");
}

/// expert-projects D4, R5.3: the same hold with every repo open, but the project list Orca gave is
/// incomplete: the copy is behind with `repo-list-incomplete`.
#[test]
fn experts_all_held_copy_with_incomplete_list_reads_repo_list_incomplete() {
    let env = Env::new();
    let (ma, mb, x) = held_setup(&env);
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    let mut list = snap(&[("proj", &["ra", "rb"])]);
    Arc::make_mut(&mut list).projects.partial = Some(Partial {
        shown: 1,
        total: None,
        truncated: true,
        omitted_hosts: 0,
    });
    core.observe_projects(&list);
    let all = all_experts(&mut core);
    let row = row_of(&all, x);
    assert_eq!(copies_of(&row), ["proj later git"], "{all}");
    assert_eq!(
        row["copies"][0]["reason"]["code"], "repo-list-incomplete",
        "{all}"
    );
}

/// expert-projects D9, R8.1, R8.3: a copy whose project already has another live expert of the
/// new name is `name-taken` with that reason, and keeps its old text.
#[test]
fn experts_all_name_taken_copy_reads_name_taken() {
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["ra"]), ("beta", &["rb"])]));
    let made = change(
        None,
        Some("DBA"),
        Some("persona v1"),
        vec![put("alpha", true), put("beta", true)],
    );
    let x = save(&mut core, "s1", &made).unwrap().expert;
    let other = change(
        None,
        Some("Rename"),
        Some("persona y"),
        vec![put("beta", true)],
    );
    save(&mut core, "s2", &other).unwrap();
    env.tick();
    // Another computer renames X to the name beta already has: a line of alpha's repo.
    let rename = sync_line(
        ProjectEventId::from_raw([9; 5]),
        "rename-1",
        env.clock.now().0,
        "alpha",
        Some(x),
        Some(sync_def("Rename", "persona v2")),
        None,
    );
    stored_expert(&env, &core, 0, &rename);
    drop(core);
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["ra"]), ("beta", &["rb"])]));
    let all = all_experts(&mut core);
    let row = row_of(&all, x);
    assert_eq!(
        copies_of(&row),
        ["alpha in-step git", "beta name-taken git"],
        "{all}"
    );
    assert_eq!(row["copies"][1]["reason"]["code"], "name-taken", "{all}");
    assert_eq!(
        row["copies"][1]["reason"]["text"], "another expert there is already named \"Rename\"",
        "{all}"
    );
}

/// expert-projects D9, R5.7, R5.8: a local copy of a project Orca does not list is here false,
/// in step after the repair, and takes an edit like any local copy.
#[test]
fn experts_all_local_copy_of_a_project_not_listed_is_not_here() {
    let env = Env::new();
    let ma = env.s.repo("a");
    let mut core = env.core(&[("ra", &ma)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"])]));
    let made = change(
        None,
        Some("DBA"),
        Some("persona v1"),
        vec![put("proj", true)],
    );
    let x = save(&mut core, "s1", &made).unwrap().expert;
    let at = env.clock.now().0;
    drop(core);
    // This computer also keeps X in `ghost`, which Orca does not list.
    let ghost = sync_line(
        x,
        "ghost-1",
        at,
        "ghost",
        None,
        Some(sync_def("DBA", "persona v1")),
        None,
    );
    local_copies(&env, "data", vec![ghost]);
    let mut core = env.core(&[("ra", &ma)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"])]));
    let all = all_experts(&mut core);
    let row = row_of(&all, x);
    assert_eq!(
        copies_of(&row),
        ["ghost in-step local", "proj in-step git"],
        "{all}"
    );
    assert_eq!(row["copies"][0]["here"], false, "{all}");
    assert!(row["copies"][0]["reason"].is_null(), "{all}");
    // The edit reaches the local copy of `ghost`: local copies are not written through Orca.
    let edit = change(Some(x), None, Some("persona v2"), vec![]);
    save(&mut core, "s2", &edit).unwrap();
    let all = all_experts(&mut core);
    let row = row_of(&all, x);
    assert_eq!(
        copies_of(&row),
        ["ghost in-step local", "proj in-step git"],
        "{all}"
    );
}

/// expert-projects R3.10, R12.12: an expert left `off` in a project names the computer, and
/// `textInRepo` is false where no repo here has its text.
#[test]
fn experts_all_left_off_names_the_computer_without_text_in_repo() {
    let env = Env::new();
    let (ma, mb) = (env.s.repo("a"), env.s.repo("b"));
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["ra"]), ("beta", &["rb"])]));
    let made = change(
        None,
        Some("DBA"),
        Some("persona v1"),
        vec![put("alpha", false), put("beta", false)],
    );
    let x = save(&mut core, "s1", &made).unwrap().expert;
    env.tick();
    // This computer removes its local copy in alpha; another computer then switches git off there.
    let removed = sync_line(x, "rm-1", env.clock.now().0, "alpha", Some(x), None, None);
    local_copies(&env, "data", vec![removed]);
    env.tick();
    let off = sync_line(
        ProjectEventId::from_raw([7; 5]),
        "off-1",
        env.clock.now().0,
        "alpha",
        Some(x),
        None,
        Some(r#"{"place":"off","machine":"m-7f3a"}"#),
    );
    stored_expert(&env, &core, 0, &off);
    drop(core);
    let mut core = env.core(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["ra"]), ("beta", &["rb"])]));
    let all = all_experts(&mut core);
    let row = row_of(&all, x);
    assert_eq!(copies_of(&row), ["beta in-step local"], "{all}");
    assert_eq!(
        row["left"],
        serde_json::json!([{
            "project": "alpha",
            "place": "off",
            "computer": "m-7f3a",
            "textInRepo": false,
        }]),
        "{all}"
    );
}

/// expert-projects R5.7, R5.8: a left place only in a project Orca lists here. A removed and an
/// off copy in projects known only from lines are left out; the live copy elsewhere stays.
#[test]
fn experts_all_left_rows_only_in_listed_projects() {
    let env = Env::new();
    let ma = env.s.repo("a");
    let mut core = env.core(&[("ra", &ma)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"])]));
    let made = change(
        None,
        Some("DBA"),
        Some("persona v1"),
        vec![put("proj", true)],
    );
    let x = save(&mut core, "s1", &made).unwrap().expert;
    let at = env.clock.now().0;
    let off = r#"{"place":"off","machine":"m-7f3a"}"#;
    let off_line = sync_line(
        ProjectEventId::from_raw([6; 5]),
        "off-1",
        at,
        "ghost2",
        Some(x),
        None,
        Some(off),
    );
    stored_expert(&env, &core, 0, &off_line);
    drop(core);
    let removed = sync_line(
        ProjectEventId::from_raw([5; 5]),
        "gone-1",
        at,
        "ghost",
        Some(x),
        None,
        None,
    );
    local_copies(&env, "data", vec![removed]);
    let mut core = env.core(&[("ra", &ma)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra"])]));
    let all = all_experts(&mut core);
    let row = row_of(&all, x);
    assert_eq!(copies_of(&row), ["proj in-step git"], "{all}");
    assert_eq!(row["left"], serde_json::json!([]), "{all}");
}

/// expert-projects R3.10, D8 "Row": a left place names the newest computer that is not this one.
/// Off by this computer alone, nobody has the expert there: the place is removed, no computer.
#[test]
fn experts_all_left_names_the_other_computer_or_removed() {
    let env = Env::new();
    let (ma, mb, mc) = (env.s.repo("a"), env.s.repo("b"), env.s.repo("c"));
    let repos = [("ra", &*ma), ("rb", &*mb), ("rc", &*mc)];
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[
        ("alpha", &["ra"]),
        ("beta", &["rb"]),
        ("gamma", &["rc"]),
    ]));
    let made = change(
        None,
        Some("DBA"),
        Some("persona v1"),
        vec![put("alpha", true), put("beta", true), put("gamma", true)],
    );
    let x = save(&mut core, "s1", &made).unwrap().expert;
    let here = core.slots()[0].repo.as_ref().unwrap().machine().unwrap();
    env.tick();
    let off = |id: u8, project: &str, machine: &str| {
        let origin = format!(r#"{{"place":"off","machine":"{machine}"}}"#);
        let at = env.clock.now().0;
        sync_line(
            ProjectEventId::from_raw([id; 5]),
            &format!("off-{id}"),
            at,
            project,
            Some(x),
            None,
            Some(&origin),
        )
    };
    // Gamma stays in git, so the expert is listed. Alpha: another computer switched off first,
    // then this one; beta: this one alone.
    stored_expert(&env, &core, 0, &off(1, "alpha", "m-7f3a"));
    env.tick();
    stored_expert(&env, &core, 0, &off(2, "alpha", here.as_str()));
    env.tick();
    stored_expert(&env, &core, 1, &off(3, "beta", here.as_str()));
    drop(core);
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[
        ("alpha", &["ra"]),
        ("beta", &["rb"]),
        ("gamma", &["rc"]),
    ]));
    let all = all_experts(&mut core);
    let row = row_of(&all, x);
    assert_eq!(copies_of(&row), ["gamma in-step git"], "{all}");
    let left = |project: &str| -> Value {
        let rows = row["left"].as_array().unwrap();
        rows.iter()
            .find(|l| l["project"] == project)
            .cloned()
            .unwrap_or(Value::Null)
    };
    assert_eq!(left("alpha")["place"], "off", "{all}");
    assert_eq!(left("alpha")["computer"], "m-7f3a", "{all}");
    assert_eq!(left("beta")["place"], "removed", "{all}");
    assert!(left("beta")["computer"].is_null(), "{all}");
}

/// expert-projects D2, R6.1, R7.5: after git on by another actor, `by` and `at` of the copy and of
/// the GET row are the author and the time of the text, not of the git on line.
#[test]
fn experts_all_text_by_and_at_stay_after_git_on_by_another_actor() {
    let env = Env::new();
    let ma = env.s.repo("a");
    let mut core = env.core(&[("ra", &ma)], "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["ra"])]));
    let added_at = env.clock.now().0;
    let made = change(
        None,
        Some("DBA"),
        Some("persona v1"),
        vec![put("alpha", false)],
    );
    let x = save(&mut core, "s1", &made).unwrap().expert;
    env.tick();
    let git_on = change(Some(x), None, None, vec![git("alpha", true)]);
    let key = parse_idem_key("s2").unwrap();
    let foreman = Actor::Agent(AgentActor {
        foreman: true,
        ..agent_actor()
    });
    core.expert_save(&git_on, key, &foreman).unwrap();
    let all = all_experts(&mut core);
    let row = row_of(&all, x);
    assert_eq!(copies_of(&row), ["alpha in-step git"], "{all}");
    assert_eq!(row["copies"][0]["by"], "human", "{all}");
    assert_eq!(row["copies"][0]["at"], added_at, "{all}");
    assert_eq!(row["by"], "human", "{all}");
    assert_eq!(row["at"], added_at, "{all}");
    let mut out = Vec::new();
    let scope = pernix_engine::project::ExpertScope::Project(pk("alpha"));
    core.experts_lookup(&scope, false, &mut out).unwrap();
    let rows: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(rows[0]["by"], "human", "{rows}");
    assert_eq!(rows[0]["at"], added_at, "{rows}");
}

/// expert-projects D9, R12.12: an expert with no live copy here is not listed.
#[test]
fn experts_all_does_not_list_an_expert_without_a_live_copy() {
    let env = Env::new();
    let ma = env.s.repo("a");
    let mut core = env.core(&[("ra", &ma)], "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["ra"])]));
    let made = change(
        None,
        Some("DBA"),
        Some("persona v1"),
        vec![put("alpha", false)],
    );
    let x = save(&mut core, "s1", &made).unwrap().expert;
    drop(core);
    let removal = sync_line(
        x,
        "gone-1",
        env.clock.now().0 + 1_000,
        "alpha",
        Some(x),
        None,
        None,
    );
    local_copies(&env, "data", vec![removal]);
    let mut core = env.core(&[("ra", &ma)], "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["ra"])]));
    let all = all_experts(&mut core);
    assert_eq!(all["experts"], serde_json::json!([]), "{all}");
}

/// expert-projects R14.1, R14.2, R12.13: a project with one good repo and one closed repo is
/// offered, with no reason, and its closed repo is named as unreadable.
#[test]
fn experts_all_offers_a_project_with_one_bad_repo_and_names_it() {
    let env = Env::new();
    let ma = env.s.repo("a");
    let mb = env.s.root.join("missing-b");
    let mut core = env.core_some_closed(&[("ra", &ma), ("rb", &mb)], "data", "alice");
    core.observe_projects(&snap(&[("proj", &["ra", "rb"])]));
    let all = all_experts(&mut core);
    assert_eq!(
        all["projects"],
        serde_json::json!([{"project": "proj", "reason": null}]),
        "{all}"
    );
    let bad = &all["unreadable"];
    assert_eq!(bad.as_array().unwrap().len(), 1, "{all}");
    assert_eq!(bad[0]["project"], "proj", "{all}");
    assert_eq!(bad[0]["reason"]["code"], "repo-not-set-up", "{all}");
    assert_eq!(bad[0]["reason"]["repo"], "rb", "{all}");
}

// ---- rework of task 13: ids of repeated keys, reasons of edits ----

/// expert-projects D5 (rework 13): the old route answers with the id of the line that has its
/// key, also for a repeated key: the add, an edit and a removal.
#[test]
fn old_route_answers_with_the_line_of_its_key() {
    let env = Env::new();
    let main = env.s.repo("r");
    let repos = [("pernix", main.as_path())];
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("proj", &["pernix"])]));
    let add = ProjectCommand::AddExpert {
        name: "PostgreSQL DBA".into(),
        description: "Schema design".into(),
        instructions: "You are a DBA.".into(),
        agent: None,
        reason: None,
        git: Some(true),
    };
    let edit = |expert: ProjectEventId, description: &str| ProjectCommand::EditExpert {
        expert,
        name: None,
        description: Some(description.into()),
        instructions: None,
        agent: None,
        reason: None,
    };
    let a1 = h(&mut core, "x1", add.clone());
    env.tick();
    let e2 = h(&mut core, "x2", edit(a1.id, "Indexes"));
    env.tick();
    h(&mut core, "x3", edit(a1.id, "Plans"));
    // A repeat answers with the line of its key, not with the newest text.
    assert_eq!(h(&mut core, "x1", add).id, a1.id);
    assert_eq!(h(&mut core, "x2", edit(a1.id, "Indexes")).id, e2.id);
    env.tick();
    let rm = ProjectCommand::RmExpert {
        expert: a1.id,
        reason: None,
    };
    let r4 = h(&mut core, "x4", rm.clone());
    assert_ne!(
        r4.id, a1.id,
        "the answer is the removal line, not the expert"
    );
    assert_eq!(h(&mut core, "x4", rm).id, r4.id);
}

/// expert-projects D1 (rework 13): an edit without a reason has none, in its line and in the
/// history. The reason of the add stays with the add.
#[test]
fn old_route_edit_without_reason_has_none() {
    let env = Env::new();
    let main = env.s.repo("r");
    let repos = [("pernix", main.as_path())];
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[("proj", &["pernix"])]));
    let add = ProjectCommand::AddExpert {
        name: "PostgreSQL DBA".into(),
        description: "Schema design".into(),
        instructions: "You are a DBA.".into(),
        agent: None,
        reason: Some("design needs a DBA".into()),
        git: Some(true),
    };
    let a1 = h(&mut core, "x1", add);
    env.tick();
    let edit = ProjectCommand::EditExpert {
        expert: a1.id,
        name: None,
        description: Some("Indexes".into()),
        instructions: None,
        agent: None,
        reason: None,
    };
    h(&mut core, "x2", edit);
    let state = v(&core);
    let x = &state["experts"][0];
    assert!(x["reason"].is_null(), "{x}");
    assert_eq!(x["added"]["reason"], "design needs a DBA", "{x}");
    let hist = history(&core, "proj");
    assert!(hist[0]["expert"]["reason"].is_null(), "{hist}");
    assert_eq!(hist[1]["expert"]["reason"], "design needs a DBA", "{hist}");
}

/// expert-projects D1, D5 (rework 13): the same on the save route. A repeat of the edit keeps
/// its answer and writes no reason.
#[test]
fn save_route_edit_without_reason_has_none() {
    let env = Env::new();
    let main = env.s.repo("alpha");
    let mut core = env.core(&[("alpha", main.as_path())], "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["alpha"])]));
    let add = ExpertSave::Save {
        expert: None,
        name: Some("DBA".into()),
        description: Some("Indexes".into()),
        instructions: Some("persona v1".into()),
        agent: None,
        reason: Some("design needs a DBA".into()),
        projects: vec![put("alpha", true)],
    };
    let x = save(&mut core, "s1", &add).unwrap().expert;
    env.tick();
    let edit = change(Some(x), None, Some("persona v2"), vec![]);
    save(&mut core, "s2", &edit).unwrap();
    let state = view(&core, "alpha", false).unwrap();
    let e = &state["experts"][0];
    assert!(e["reason"].is_null(), "{e}");
    assert_eq!(e["added"]["reason"], "design needs a DBA", "{e}");
    let hist = history(&core, "alpha");
    assert!(hist[0]["expert"]["reason"].is_null(), "{hist}");
    assert_eq!(hist[1]["expert"]["reason"], "design needs a DBA", "{hist}");
}

/// expert-projects D1, D2 (rework 13): a git on whose text is an older edit shows no reason in
/// the history. The expert keeps the reason of its text in the list.
#[test]
fn history_hides_reason_of_place_line_with_older_text() {
    let env = Env::new();
    let main = env.s.repo("alpha");
    let mut core = env.core(&[("alpha", main.as_path())], "data", "alice");
    core.observe_projects(&snap(&[("alpha", &["alpha"])]));
    let add = ExpertSave::Save {
        expert: None,
        name: Some("DBA".into()),
        description: Some("Indexes".into()),
        instructions: Some("persona v1".into()),
        agent: None,
        reason: Some("design needs a DBA".into()),
        projects: vec![put("alpha", true)],
    };
    let x = save(&mut core, "s1", &add).unwrap().expert;
    env.tick();
    save(
        &mut core,
        "s2",
        &change(Some(x), None, None, vec![git("alpha", false)]),
    )
    .unwrap();
    env.tick();
    save(
        &mut core,
        "s3",
        &change(Some(x), None, None, vec![git("alpha", true)]),
    )
    .unwrap();
    let hist = history(&core, "alpha");
    assert!(hist[0]["expert"]["reason"].is_null(), "{hist}");
    let state = view(&core, "alpha", false).unwrap();
    assert_eq!(
        state["experts"][0]["reason"], "design needs a DBA",
        "{state}"
    );
    let last = hist.as_array().unwrap().last().unwrap();
    assert_eq!(last["expert"]["reason"], "design needs a DBA", "{hist}");
}

// ---- a global expert goes into projects (expert-projects D7, task 14) ----

#[cfg(unix)]
fn global(core: &mut Core, k: &str, c: &ProjectCommand) -> Result<ProjectEventId, CoreError> {
    let k = parse_idem_key(k).unwrap();
    core.global_expert_command(c, k, &Actor::Human, Channel::Ui)
        .map(|r| r.id)
}

/// Instructions of the live global expert `x` in the stored settings, None when it is not live.
#[cfg(unix)]
fn global_persona(env: &Env, x: ProjectEventId) -> Option<String> {
    use pernix_engine::settings;
    let s = settings::load(&DataDir(env.s.root.join("data")), Millis(0));
    let key = settings::global_key();
    let fold = pernix_rules::project::fold(s.experts.iter(), std::iter::empty(), &key);
    let hit = fold.live_experts().find(|e| e.id() == x)?;
    Some(hit.def().unwrap().persona.to_string())
}

/// Projects `alpha`, `beta` and `gamma` with a repo each, expert "Seed" in git in all of them, and
/// the global expert "DBA".
#[cfg(unix)]
fn global_world(env: &Env) -> (Vec<PathBuf>, Core, ProjectEventId) {
    let mains: Vec<PathBuf> = ["alpha", "beta", "gamma"].map(|n| env.s.repo(n)).into();
    let mut core = global_core(env, &mains);
    let seed = ["alpha", "beta", "gamma"].map(|p| put(p, true)).to_vec();
    save(
        &mut core,
        "s0",
        &change(None, Some("Seed"), Some("seed"), seed),
    )
    .unwrap();
    env.tick();
    let x = global(&mut core, "g1", &sync_add("DBA", "persona v1")).unwrap();
    env.tick();
    (mains, core, x)
}

#[cfg(unix)]
fn global_core(env: &Env, mains: &[PathBuf]) -> Core {
    let names = ["alpha", "beta", "gamma"];
    let repos: Vec<(&str, &Path)> = names.into_iter().zip(mains.iter().map(|m| &**m)).collect();
    let mut core = env.core(&repos, "data", "alice");
    core.observe_projects(&snap(&[
        ("alpha", &["alpha"]),
        ("beta", &["beta"]),
        ("gamma", &["gamma"]),
    ]));
    core
}

#[cfg(unix)]
fn remove(x: ProjectEventId, project: Option<&str>) -> ExpertSave {
    ExpertSave::Remove {
        expert: x,
        project: project.map(pk),
        reason: None,
    }
}

/// R10.5, R10.6: one save with an edit, one project denied. The global expert stays with the edit,
/// a later global edit reaches the copy, and the same key finishes with the newest text.
#[cfg(unix)]
#[test]
fn global_expert_goes_into_projects_and_ends_with_the_last_one() {
    let env = Env::new();
    let (mains, mut core, x) = global_world(&env);
    let adds = vec![put("alpha", true), put("beta", true)];
    let into = change(Some(x), None, Some("persona v2"), adds);
    deny_experts(&core, 1, true);
    let r = save(&mut core, "s1", &into).unwrap();
    assert_eq!((r.expert, r.complete, r.edit_saved), (x, false, Some(true)));
    assert_eq!(
        results(&r),
        [
            ("alpha", Did::Added, SaveCode::Done, None),
            (
                "beta",
                Did::Added,
                SaveCode::Failed,
                Some(ExpertReason::WriteFailed)
            ),
        ]
    );
    assert_eq!(global_persona(&env, x).as_deref(), Some("persona v2"));
    env.tick();

    // Another computer edits the copy in alpha (beta is still denied). The old route edits only
    // the description: the newest instructions stay, and reach the copy (R12.2, R6.1).
    drop(core);
    let mut bob = env.core(&[("alpha", &mains[0])], "data-b", "bob");
    bob.observe_projects(&snap(&[("alpha", &["alpha"])]));
    write(
        &mut bob,
        "alpha",
        "late1",
        sync_edit(x, "persona late"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    drop(bob);
    env.tick();
    let mut core = global_core(&env, &mains);
    let desc = ProjectCommand::EditExpert {
        expert: x,
        name: None,
        description: Some("Indexes, reviewed".into()),
        instructions: None,
        agent: None,
        reason: None,
    };
    global(&mut core, "g1b", &desc).unwrap();
    assert_eq!(global_persona(&env, x).as_deref(), Some("persona late"));
    assert_eq!(persona(&core, "alpha", x).as_deref(), Some("persona late"));
    env.tick();

    // Both exist: an edit through either route reaches the other.
    global(&mut core, "g2", &sync_edit(x, "persona v3")).unwrap();
    assert_eq!(persona(&core, "alpha", x).as_deref(), Some("persona v3"));
    let edit = change(Some(x), None, Some("persona v4"), Vec::new());
    assert!(save(&mut core, "s2", &edit).unwrap().complete);
    assert_eq!(global_persona(&env, x).as_deref(), Some("persona v4"));
    // The clock stands still: the global edit is still the newer one.
    global(&mut core, "g3", &sync_edit(x, "persona v5")).unwrap();
    assert_eq!(persona(&core, "alpha", x).as_deref(), Some("persona v5"));
    // A key of another global command is not the save's own.
    assert!(matches!(
        save(&mut core, "g1", &into),
        Err(CoreError::Rule(RuleError::IdempotencyConflict))
    ));

    deny_experts(&core, 1, false);
    let r = save(&mut core, "s1", &into).unwrap();
    assert!(r.complete, "{r:?}");
    assert_eq!(global_persona(&env, x), None);
    for p in ["alpha", "beta"] {
        assert_eq!(persona(&core, p, x).as_deref(), Some("persona v5"), "{p}");
    }
    // Nothing went to a project nobody chose.
    assert_eq!(
        (persona(&core, "gamma", x), hits(&core, 2, "persona v")),
        (None, 0)
    );
    let before = (settings_text(&env, "data"), expert_lines(&core, 1));
    assert!(save(&mut core, "s1", &into).unwrap().complete);
    assert_eq!(
        (settings_text(&env, "data"), expert_lines(&core, 1)),
        before
    );
}

/// R10.6, R12.8: the last step, the end of the global expert, fails. The answer is not complete
/// and says why, and the same key ends it after a restart. The same for a whole removal.
#[cfg(unix)]
#[test]
fn same_key_ends_the_global_expert_after_a_stop() {
    let env = Env::new();
    let (mains, mut core, x) = global_world(&env);
    let into = change(
        Some(x),
        None,
        None,
        vec![put("alpha", true), put("beta", true)],
    );
    for (k, s, did, copy) in [
        ("s1", &into, Did::Added, Some("persona v1")),
        ("s2", &remove(x, None), Did::Removed, None),
    ] {
        deny_step(&env, &core, &[SETTINGS], true);
        let r = save(&mut core, k, s).unwrap();
        let why = Some(ExpertReason::LocalStore);
        assert_eq!(
            results(&r),
            [
                ("alpha", did, SaveCode::Done, why),
                ("beta", did, SaveCode::Done, why)
            ]
        );
        assert!(!r.complete);
        assert_eq!(
            global_persona(&env, x).as_deref(),
            Some("persona v1"),
            "{k}"
        );
        for p in ["alpha", "beta"] {
            assert_eq!(persona(&core, p, x).as_deref(), copy, "{k} {p}");
        }
    }
    // Only global now: another key does not find it on this route (D7).
    deny_step(&env, &core, &[SETTINGS], false);
    drop(core);
    let mut core = global_core(&env, &mains);
    assert!(matches!(
        save(&mut core, "s3", &remove(x, None)),
        Err(CoreError::NoEntry("expert"))
    ));
    // The move was undone by a person since: its key does not take the expert away.
    assert!(save(&mut core, "s1", &into).unwrap().projects.len() == 2);
    assert!(global_persona(&env, x).is_some());
    assert!(save(&mut core, "s2", &remove(x, None)).unwrap().complete);
    assert_eq!(global_persona(&env, x), None);

    // The move alone, ended by its key.
    env.tick();
    let y = global(&mut core, "g2", &sync_add("GCP", "gcp v1")).unwrap();
    let into = change(Some(y), None, None, vec![put("alpha", true)]);
    deny_step(&env, &core, &[SETTINGS], true);
    assert!(!save(&mut core, "s4", &into).unwrap().complete);
    deny_step(&env, &core, &[SETTINGS], false);
    drop(core);
    let mut core = global_core(&env, &mains);
    assert!(global_persona(&env, y).is_some());
    assert!(save(&mut core, "s4", &into).unwrap().complete);
    assert_eq!(global_persona(&env, y), None);
    assert_eq!(persona(&core, "alpha", y).as_deref(), Some("gcp v1"));
}

/// R8.1, R10.3, R10.4, R4.6: what is refused writes nothing, a restart changes no global expert,
/// and a removal from the last project leaves the global one.
#[cfg(unix)]
#[test]
fn global_expert_refusals_write_nothing() {
    let env = Env::new();
    let (mains, mut core, x) = global_world(&env);
    save(
        &mut core,
        "b1",
        &change(None, Some("dba"), Some("other"), vec![put("beta", false)]),
    )
    .unwrap();
    let state = |core: &Core| {
        let lines = [0, 1, 2].map(|ix| expert_lines(core, ix));
        (settings_text(&env, "data"), lines)
    };
    let before = state(&core);
    let both = vec![put("alpha", true), put("beta", false)];
    let r = save_refused(&mut core, "s1", &change(Some(x), None, None, both));
    assert_eq!(r.code, ExpertSaveCode::NameTaken);
    assert_eq!(reasons(&r), [("beta", Some(ExpertReason::NameTaken))]);
    let r = save_refused(
        &mut core,
        "s2",
        &change(Some(x), None, None, vec![git("alpha", true)]),
    );
    assert_eq!(r.code, ExpertSaveCode::NotInProject);
    for s in [
        change(Some(x), None, Some("persona v2"), Vec::new()),
        remove(x, None),
        remove(x, Some("alpha")),
    ] {
        assert!(matches!(
            save(&mut core, "s3", &s),
            Err(CoreError::NoEntry("expert"))
        ));
    }
    core.sync_experts();
    assert_eq!(state(&core), before);
    drop(core);
    let mut core = global_core(&env, &mains);
    assert_eq!(state(&core), before);

    let into = change(Some(x), None, None, vec![put("alpha", true)]);
    deny_step(&env, &core, &[SETTINGS], true);
    save(&mut core, "s4", &into).unwrap();
    deny_step(&env, &core, &[SETTINGS], false);
    assert!(
        save(&mut core, "s5", &remove(x, Some("alpha")))
            .unwrap()
            .complete
    );
    assert_eq!(global_persona(&env, x).as_deref(), Some("persona v1"));

    // `experts` is no array: refused before any write.
    drop(core);
    let file = env.s.root.join("data/settings.json");
    let mut v: Value = serde_json::from_str(&settings_text(&env, "data")).unwrap();
    v["experts"] = serde_json::json!("broken");
    std::fs::write(&file, v.to_string()).unwrap();
    let mut core = global_core(&env, &mains);
    let before = state(&core);
    let into = change(Some(x), None, None, vec![put("gamma", true)]);
    assert!(matches!(
        save(&mut core, "s6", &into),
        Err(CoreError::Unavailable("experts"))
    ));
    assert_eq!(state(&core), before);
}

/// Review 2 N1 (expert-projects R3.1, D4): git on of a copy that is behind writes the newest
/// text, never the text it held. `gamma` has two repos; `rd` is closed (the names can't be read)
/// or holds another expert of the new name (the name is taken).
#[test]
fn git_on_of_a_copy_that_is_behind_writes_only_the_newest_text() {
    for (what, taken) in [("names can't be read", false), ("name taken", true)] {
        let env = Env::new();
        let mains: Vec<PathBuf> = ["a", "d", "e"].iter().map(|n| env.s.repo(n)).collect();
        let repos: Vec<(&str, &Path)> = ["ra", "rd", "re"]
            .into_iter()
            .zip(mains.iter().map(PathBuf::as_path))
            .collect();
        let lists: [(&str, &[&str]); 2] = [("alpha", &["ra"]), ("gamma", &["rd", "re"])];
        let shut = |i: usize, on: bool| {
            let away = mains[i].with_extension("away");
            if on {
                std::fs::rename(&mains[i], away).unwrap();
            } else {
                std::fs::rename(away, &mains[i]).unwrap();
            }
        };
        let open = || {
            let mut c = env.core_some_closed(&repos, "data", "alice");
            c.observe_projects(&snap(&lists));
            env.tick();
            c
        };
        let mut core = open();
        let x = save(
            &mut core,
            "n1-a",
            &change(
                None,
                Some("DBA"),
                Some("OLDTEXT password"),
                vec![put("alpha", false), put("gamma", false)],
            ),
        )
        .unwrap()
        .expert;
        drop(core);
        let mut other = None;
        if taken {
            shut(2, true);
            let mut core = open();
            let add = change(
                None,
                Some("Auditor"),
                Some("other"),
                vec![put("gamma", true)],
            );
            other = Some(save(&mut core, "n1-b", &add).unwrap().expert);
            drop(core);
            shut(2, false);
        }
        shut(1, true);
        let mut core = open();
        let rename = change(Some(x), Some("Auditor"), Some("NEWTEXT"), vec![]);
        save(&mut core, "n1-c", &rename).unwrap();
        if taken {
            drop(core);
            shut(1, false);
            core = open();
        }
        let git_on = change(Some(x), None, None, vec![git("gamma", true)]);
        if taken {
            let r = save_refused(&mut core, "n1-d", &git_on);
            assert_eq!(
                reasons(&r),
                [("gamma", Some(ExpertReason::NameTaken))],
                "{what}"
            );
            let text = &r.projects[0].reason.as_ref().unwrap().text;
            let other = other.unwrap().to_string();
            assert!(
                text.contains("Auditor") && text.contains(&other),
                "{what}: {text}"
            );
        } else {
            let saved = save(&mut core, "n1-d", &git_on).unwrap();
            let gamma = saved
                .projects
                .iter()
                .find(|p| p.project.as_str() == "gamma");
            assert_eq!(gamma.map(|p| p.did), Some(Did::GitOn), "{what}");
            assert!(hits(&core, 2, "NEWTEXT") > 0, "{what}");
        }
        assert_eq!(
            hits(&core, 2, "OLDTEXT"),
            0,
            "{what}: the old text reached the repo"
        );
    }
}

/// Review 2 N5 (expert-projects R4.5, D5): a whole removal of an expert whose local copy is in a
/// listed project with a repo that can't be read is done, and the result says which repo.
#[test]
fn whole_removal_of_a_local_copy_names_the_unread_repo() {
    let env = Env::new();
    let mains: Vec<PathBuf> = ["a", "d", "e"].iter().map(|n| env.s.repo(n)).collect();
    let repos: Vec<(&str, &Path)> = ["ra", "rd", "re"]
        .into_iter()
        .zip(mains.iter().map(PathBuf::as_path))
        .collect();
    let lists: [(&str, &[&str]); 2] = [("alpha", &["ra"]), ("gamma", &["rd", "re"])];
    let mut core = env.core_some_closed(&repos, "data", "alice");
    core.observe_projects(&snap(&lists));
    env.tick();
    let made = change(
        None,
        Some("DBA"),
        Some("persona"),
        vec![put("alpha", false), put("gamma", false)],
    );
    let x = save(&mut core, "w5-a", &made).unwrap().expert;
    drop(core);
    let away = mains[1].with_extension("away");
    std::fs::rename(&mains[1], &away).unwrap();
    let mut core = env.core_some_closed(&repos, "data", "alice");
    core.observe_projects(&snap(&lists));
    env.tick();
    let whole = ExpertSave::Remove {
        expert: x,
        project: None,
        reason: None,
    };
    let removed = save(&mut core, "w5-b", &whole).unwrap();
    let row = |key: &str| {
        removed
            .projects
            .iter()
            .find(|p| p.project.as_str() == key)
            .unwrap()
    };
    assert_eq!(
        (row("gamma").did, row("gamma").code),
        (Did::Removed, SaveCode::Done)
    );
    let reason = row("gamma").reason.as_ref().expect("the unread repo");
    assert_eq!(reason.repo.as_deref(), Some("rd"), "{reason:?}");
    assert_eq!(row("alpha").reason, None);
    assert!(removed.complete);
}

/// One round of sync of repo `ix` both ways: each computer commits, pushes and fetches it.
fn sync_repo(env: &Env, a: &mut Core, b: &mut Core, ix: u16) {
    env.tick();
    let now = env.clock.now();
    a.commit_due(now, true);
    b.commit_due(now, true);
    if let Some((job, key)) = a.push_job(ix) {
        a.fold_push(&key, job.run(), now);
    }
    if let Some((job, key)) = b.fetch_job(ix) {
        b.fold_fetch(&key, job.run(), now);
    }
    if let Some((job, key)) = b.push_job(ix) {
        b.fold_push(&key, job.run(), now);
    }
    if let Some((job, key)) = a.fetch_job(ix) {
        a.fold_fetch(&key, job.run(), now);
    }
}

/// Two computers, no repo closed. B has gamma, where its copy of X is local and behind: its
/// rename to Rita is refused there by B's own Rita. The form of gamma then edits only the
/// description, so the clean text stays everywhere and nothing private reaches beta's repo.
/// Sending all fields broke this: the copy's old name and private text went to every copy.
#[test]
fn two_computers_edit_of_a_copy_behind_keeps_the_clean_text() {
    let env = Env::new();
    let (ra, rb) = (env.s.bare("ra.git"), env.s.bare("rb.git"));
    let (ma, mb) = (env.s.repo("a-ra"), env.s.repo("a-rb"));
    for (m, bare) in [(&ma, &ra), (&mb, &rb)] {
        env.s
            .ok(m, &["remote", "add", "origin", bare.to_str().unwrap()]);
        env.s.ok(m, &["push", "-q", "origin", "main"]);
    }
    let (ba, bb) = (env.s.clone(&ra, "b-ra"), env.s.clone(&rb, "b-rb"));
    let bg = env.s.repo("b-rg");
    let mut a = env.core(&[("ra", &ma), ("rb", &mb)], "data-a", "alice");
    let mut b = env.core(&[("ra", &ba), ("rb", &bb), ("rg", &bg)], "data-b", "alice");
    for c in [&mut a, &mut b] {
        assert!(c.set_push("ra", true).unwrap());
        assert!(c.set_push("rb", true).unwrap());
    }
    a.observe_projects(&snap(&[("alpha", &["ra"]), ("beta", &["rb"])]));
    b.observe_projects(&snap(&[
        ("alpha", &["ra"]),
        ("beta", &["rb"]),
        ("gamma", &["rg"]),
    ]));
    save(
        &mut b,
        "k-r",
        &change(None, Some("Rita"), Some("r"), vec![put("gamma", true)]),
    )
    .unwrap();
    let x = save(
        &mut b,
        "k-a",
        &change(
            None,
            Some("DBA"),
            Some("TOKprivate"),
            vec![put("alpha", true), put("gamma", false)],
        ),
    )
    .unwrap()
    .expert;
    for ix in [0, 1] {
        sync_repo(&env, &mut a, &mut b, ix);
    }
    save(
        &mut a,
        "k-b",
        &change(
            Some(x),
            Some("Rita"),
            Some("TOKclean"),
            vec![put("beta", true)],
        ),
    )
    .unwrap();
    for ix in [0, 1] {
        sync_repo(&env, &mut a, &mut b, ix);
        sync_repo(&env, &mut a, &mut b, ix);
    }
    let edit = ProjectCommand::EditExpert {
        expert: x,
        name: None,
        description: Some("fixed typo".into()),
        instructions: None,
        agent: None,
        reason: None,
    };
    write(&mut b, "gamma", "k-w", edit, &Actor::Human, Channel::Ui).unwrap();
    for ix in [0, 1] {
        sync_repo(&env, &mut a, &mut b, ix);
        sync_repo(&env, &mut a, &mut b, ix);
    }
    for c in [&mut a, &mut b] {
        let mut out = Vec::new();
        c.experts_all(true, &mut out);
        let row = row_of(&serde_json::from_slice(&out).unwrap(), x);
        assert_eq!(row["name"], "Rita", "{row}");
        assert_eq!(row["instructions"], "TOKclean", "{row}");
        assert_eq!(row["description"], "fixed typo", "{row}");
    }
    assert!(
        !env.s
            .ok(&rb, &["log", "--all", "-p"])
            .contains("TOKprivate"),
        "the private text is in the repo of beta"
    );
}
