//! `Core` over scratch git repos: command path order, failures, idempotency, merge events,
//! notes and Request Changes (R1, R2, R3.1-R3.4, R3.9, R4.12, R9.3, R9.5, R10).

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use pernix_engine::ci::GitHub;
use pernix_engine::ci::testing::Scripted;
use pernix_engine::core::{CoreError, RepoState};
use pernix_engine::events::{ActorKey, Audience, Ev, Since};
use pernix_engine::roots::Root;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
    parse_repo_key,
};
use pernix_model::wire::BoardQuery;
use pernix_model::{
    Actor, AgentActor, AttachmentId, Channel, Command, CommandKind, CreateItem, DocKind, ItemId,
    ItemType, LineRange, MediaType, Millis, MoveArgs, NewAttachment, NewPost, RuleError, Status,
    Until, Via,
};
use pernix_store::{GitEnv, StoreError};
use serde_json::Value;
use testutil::Scratch;

const REPO: &str = "pernix";

struct TestClock(AtomicI64, AtomicU64);
impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(self.0.load(Ordering::Relaxed))
    }
    fn mono_ms(&self) -> u64 {
        self.1.load(Ordering::Relaxed)
    }
}

/// Scripted first 5 bytes per fill (item ids), then a counter (unique scoped ids).
#[derive(Default)]
struct TestEntropy {
    script: Mutex<VecDeque<[u8; 5]>>,
    n: AtomicU64,
}
impl Entropy for TestEntropy {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(5) {
            let n = self.n.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&[n[0], n[1], n[2], n[3], 0x77][..chunk.len()]);
        }
        if let Some(first) = self.script.lock().unwrap().pop_front() {
            buf[..5].copy_from_slice(&first);
        }
    }
}

struct Env {
    s: Scratch,
    clock: Arc<TestClock>,
    ent: Arc<TestEntropy>,
}

impl Env {
    fn new() -> Env {
        Env {
            s: Scratch::new(),
            clock: Arc::new(TestClock(AtomicI64::new(1_000_000), AtomicU64::new(0))),
            ent: Arc::new(TestEntropy::default()),
        }
    }

    fn config(&self, data: &Path) -> Config {
        std::fs::create_dir_all(data).unwrap();
        let (clear, set) = self.s.env();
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
            github: Arc::new(Scripted::default()),
        }
    }

    /// Core over `main` with data dir `<root>/<data>`, bound to `login`.
    fn core(&self, main: &Path, data: &str, login: &str) -> Core {
        let root = Root {
            orca_id: REPO.into(),
            name: "".into(),
            path: main.to_path_buf(),
            folder: false,
            remote: None,
        };
        let mut core = Core::open(self.config(&self.s.root.join(data)), &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login(REPO, login, None).unwrap();
        }
        first_fetches(&mut core, self.clock.now());
        assert!(
            core.slots()[0].repo.is_some(),
            "{:?}",
            core.slots()[0].state
        );
        core
    }

    fn tick(&self) {
        self.clock.0.fetch_add(1_000, Ordering::Relaxed);
    }

    /// A copy of `t`'s files, clock and entropy counter, so new ids never collide with its items.
    fn copy_of(t: &Env) -> Env {
        let (now, mono) = (
            t.clock.0.load(Ordering::Relaxed),
            t.clock.1.load(Ordering::Relaxed),
        );
        Env {
            s: Scratch::copy_of(&t.s),
            clock: Arc::new(TestClock(AtomicI64::new(now), AtomicU64::new(mono))),
            ent: Arc::new(TestEntropy {
                script: Mutex::default(),
                n: AtomicU64::new(t.ent.n.load(Ordering::Relaxed)),
            }),
        }
    }
}

/// Runs every pending first fetch inline, as `pernix-net` would, and folds it.
fn first_fetches(core: &mut Core, now: Millis) {
    for (job, key) in core.first_jobs() {
        core.fold_first(&key, job.run(), now);
    }
}

/// Runs every open due at `now` inline, as `pernix-open` would, and folds it; how many ran.
fn opens(core: &mut Core, now: Millis) -> usize {
    let (jobs, _) = core.open_jobs(now);
    for j in &jobs {
        core.fold_open(&j.key, j.id, j.run(), now);
    }
    jobs.len()
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    |s: &str, _| Arc::from(format!("<p>{s}</p>"))
}

fn key(s: &str) -> pernix_model::IdemKey {
    parse_idem_key(s).unwrap()
}

fn agent(h: &str) -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(h).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman: false,
    })
}

fn new_item(ty: ItemType, title: &str) -> CreateItem {
    CreateItem {
        priority: None,
        size: None,
        category: None,
        ty,
        needs_qa: None,
        status: Status::Draft,
        title: title.into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key(REPO).unwrap(),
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

fn create(core: &mut Core, k: &str, c: CreateItem) -> (ItemId, Value) {
    let mut out = Vec::new();
    let id = core
        .create(
            c,
            key(k),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut out,
        )
        .unwrap();
    (id, serde_json::from_slice(&out).unwrap())
}

fn run(
    core: &mut Core,
    id: ItemId,
    k: &str,
    kind: CommandKind,
    actor: &Actor,
    ch: Channel,
) -> Result<Value, CoreError> {
    let mut out = Vec::new();
    core.command(
        id,
        Command { key: key(k), kind },
        actor,
        ch,
        &mut render(),
        &mut out,
    )?;
    Ok(serde_json::from_slice(&out).unwrap())
}

fn human(core: &mut Core, id: ItemId, k: &str, kind: CommandKind) -> Result<Value, CoreError> {
    run(core, id, k, kind, &Actor::Human, Channel::Ui)
}

fn log_len(core: &Core) -> usize {
    match core.log().since(core.log().boot(), 0) {
        Since::Replay(it) => it.count(),
        Since::Resync => 0,
    }
}

fn log_frames(core: &Core) -> Vec<String> {
    match core.log().since(core.log().boot(), 0) {
        Since::Replay(it) => it
            .map(|e| String::from_utf8(e.frame.to_vec()).unwrap())
            .collect(),
        Since::Resync => Vec::new(),
    }
}

fn board(core: &Core) -> Value {
    let mut out = Vec::new();
    core.board(&BoardQuery::default(), &Actor::Human, &mut out)
        .unwrap();
    serde_json::from_slice(&out).unwrap()
}

fn item(core: &mut Core, id: ItemId, viewer: &Actor) -> Value {
    let mut out = Vec::new();
    core.item(id, viewer, Channel::CliHuman, &mut render(), &mut out)
        .unwrap();
    serde_json::from_slice(&out).unwrap()
}

fn kinds(applied: &Value) -> Vec<String> {
    applied["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap().to_owned())
        .collect()
}

fn title(k: &str) -> CommandKind {
    CommandKind::EditTitle { title: k.into() }
}

#[test]
fn apply_save_then_events_in_order() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, a) = create(&mut core, "c1", new_item(ItemType::Task, "First"));
    assert_eq!(a["replayed"], false);
    assert_eq!(kinds(&a), ["created"]);
    assert_eq!(a["events"][0]["pos"], 1);
    assert_eq!(log_len(&core), 1);

    env.tick();
    let a = run(
        &mut core,
        id,
        "t1",
        title("Second"),
        &Actor::Human,
        Channel::CliHuman,
    )
    .unwrap();
    assert_eq!(kinds(&a), ["field"]);
    assert_eq!(a["events"][0]["pos"], 2);
    assert_eq!(a["events"][0]["channel"], "cli-human");
    assert_eq!(a["events"][0]["id"]["key"], "t1");
    assert_eq!(a["events"][0]["id"]["group"], 0);
    assert!(
        a["events"][0]["summary"]
            .as_str()
            .unwrap()
            .starts_with("Second: ")
    );
    assert_eq!(a["itemView"]["title"], "Second");
    // Saved before published: the history line on disk carries the channel (R4.12).
    let dir = core.slots()[0].repo.as_ref().unwrap().item_dir(id).unwrap();
    let hist = std::fs::read_to_string(dir.join("history.jsonl")).unwrap();
    assert!(hist.contains(r#""ch":"cli-human""#), "{hist}");
    assert!(hist.contains(r#""ch":"ui""#), "{hist}");
    let frames = log_frames(&core);
    assert_eq!(frames.len(), 2);
    assert!(frames[1].starts_with("id: 0000000000000007-2\nevent: ev\ndata: "));
    assert_eq!(board(&core)["entries"][0]["title"], "Second");
    assert_eq!(board(&core)["entries"][0]["writable"], true);

    // Same key and command: replay, no event (R1.6, R1.8).
    let a = run(
        &mut core,
        id,
        "t1",
        title("Second"),
        &Actor::Human,
        Channel::Ui,
    )
    .unwrap();
    assert_eq!(a["replayed"], true);
    assert_eq!(kinds(&a), ["field"]);
    assert_eq!(log_len(&core), 2);
    // Same key, other command.
    let e = human(&mut core, id, "t1", title("Third")).unwrap_err();
    assert!(
        matches!(e, CoreError::Rule(RuleError::IdempotencyConflict)),
        "{e:?}"
    );

    // History view is ordered by `at`.
    let v = item(&mut core, id, &Actor::Human);
    let ats: Vec<i64> = v["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["at"].as_i64().unwrap())
        .collect();
    assert!(ats.is_sorted() && ats.len() == 2, "{ats:?}");
    assert_eq!(v["login"], "alice");
}

/// E3: the dependency events name the edge, its target and until-stage (engine-api R3.2).
#[test]
fn dependency_summary_names_target_and_until() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (x, _) = create(&mut core, "c1", new_item(ItemType::Task, "Dep"));
    let (y, _) = create(&mut core, "c2", new_item(ItemType::Task, "Waits"));
    let add = CommandKind::AddDependency {
        target: x,
        until: Until::Merge,
    };
    let a = human(&mut core, y, "d1", add).unwrap();
    assert_eq!(
        a["events"][0]["summary"],
        format!("Waits: dependency added: {x} until merge")
    );
    let rm = CommandKind::RemoveDependency { target: x };
    let r = human(&mut core, y, "d2", rm).unwrap();
    assert_eq!(
        r["events"][0]["summary"],
        format!("Waits: dependency removed: {x} until merge")
    );
}

#[test]
fn rejected_and_unknown_leave_state_unchanged() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, _) = create(&mut core, "c1", new_item(ItemType::Task, "Keep"));
    let before = board(&core);
    let e = human(&mut core, id, "t1", title("")).unwrap_err();
    assert!(matches!(e, CoreError::Rule(_)), "{e:?}");
    assert_eq!(board(&core), before);
    assert_eq!(log_len(&core), 1);
    let ghost = ItemId::from_raw([9; 5]);
    let e = human(&mut core, ghost, "t2", title("x")).unwrap_err();
    assert!(matches!(e, CoreError::NotFound(i) if i == ghost));
    let mut c = new_item(ItemType::Task, "Elsewhere");
    c.repo = parse_repo_key("other").unwrap();
    let e = core
        .create(
            c,
            key("c9"),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut Vec::new(),
        )
        .unwrap_err();
    assert!(matches!(e, CoreError::NoRepo(_)));
}

#[cfg(unix)]
#[test]
fn save_failure_publishes_nothing() {
    use std::os::unix::fs::PermissionsExt as _;
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, _) = create(&mut core, "c1", new_item(ItemType::Task, "Keep"));
    let dir = core.slots()[0].repo.as_ref().unwrap().item_dir(id).unwrap();
    let set = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode));
    set(0o500).unwrap();
    let before = board(&core);
    let e = human(&mut core, id, "t1", title("Changed"));
    set(0o755).unwrap();
    assert!(matches!(e, Err(CoreError::Store(_))), "{e:?}");
    assert_eq!(board(&core), before);
    assert_eq!(log_len(&core), 1);
    assert_eq!(item(&mut core, id, &Actor::Human)["title"], "Keep");
}

#[test]
fn id_collision_retries_then_fails() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let x = [1, 2, 3, 4, 5];
    env.ent.script.lock().unwrap().push_back(x);
    let (a, _) = create(&mut core, "c1", new_item(ItemType::Task, "A"));
    assert_eq!(a, ItemId::from_raw(x));
    env.ent
        .script
        .lock()
        .unwrap()
        .extend([x, x, [6, 7, 8, 9, 10]]);
    let (b, _) = create(&mut core, "c2", new_item(ItemType::Task, "B"));
    assert_eq!(b, ItemId::from_raw([6, 7, 8, 9, 10]));
    env.ent.script.lock().unwrap().extend([x; 4]);
    let e = core
        .create(
            new_item(ItemType::Task, "C"),
            key("c3"),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut Vec::new(),
        )
        .unwrap_err();
    assert!(
        matches!(e, CoreError::Rule(RuleError::IdCollision)),
        "{e:?}"
    );
    assert_eq!(core.index().len(), 2);
}

#[test]
fn create_replays_after_restart() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, _) = create(&mut core, "c1", new_item(ItemType::Task, "Once"));
    drop(core);
    let mut core = env.core(&main, "data", "alice");
    assert_eq!(core.slots()[0].repo.as_ref().unwrap().login(), "alice");
    let (again, a) = create(&mut core, "c1", new_item(ItemType::Task, "Once"));
    assert_eq!(again, id);
    assert_eq!(a["replayed"], true);
    assert_eq!(kinds(&a), ["created"]);
    assert_eq!(core.index().len(), 1);
    assert_eq!(log_len(&core), 0);
    let e = core
        .create(
            new_item(ItemType::Task, "Other"),
            key("c1"),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut Vec::new(),
        )
        .unwrap_err();
    assert!(matches!(e, CoreError::Rule(RuleError::IdempotencyConflict)));
}

/// Pushes A's commits and fetches them into B; returns B's new log frames.
fn sync(env: &Env, a: &mut Core, b: &mut Core) -> Vec<String> {
    let before = log_len(b);
    env.tick();
    let now = env.clock.now();
    a.commit_due(now, true);
    if let Some((job, key)) = a.push_job(0) {
        a.fold_push(&key, job.run(), now);
    }
    assert_eq!(a.slots()[0].state, RepoState::InSync);
    let (job, key) = b.fetch_job(0).unwrap();
    assert!(b.fetch_job(0).is_none(), "single flight");
    b.fold_fetch(&key, job.run(), now);
    log_frames(b).split_off(before)
}

#[test]
fn push_success_keeps_a_fetch_failure() {
    let env = Env::new();
    let bare = env.s.bare("remote.git");
    let main = env.s.repo("r");
    env.s
        .ok(&main, &["remote", "add", "origin", bare.to_str().unwrap()]);
    let mut core = env.core(&main, "data", "alice");
    assert!(core.set_push(REPO, true).unwrap());
    create(&mut core, "c1", new_item(ItemType::Task, "Once"));
    let now = env.clock.now();
    core.commit_due(now, true);
    let (fetch, fk) = core.fetch_job(0).unwrap();
    let gone = env.s.root.join("gone.git");
    std::fs::rename(&bare, &gone).unwrap();
    core.fold_fetch(&fk, fetch.run(), now);
    std::fs::rename(&gone, &bare).unwrap();
    assert!(
        matches!(core.slots()[0].state, RepoState::FetchFailing { .. }),
        "{:?}",
        core.slots()[0].state
    );
    let (push, pk) = core.push_job(0).unwrap();
    core.fold_push(&pk, push.run(), now);
    assert!(core.slots()[0].last.push.is_some());
    assert!(
        matches!(core.slots()[0].state, RepoState::FetchFailing { .. }),
        "{:?}",
        core.slots()[0].state
    );
}

#[test]
fn merge_arrived_events_once_per_identity() {
    let env = Env::new();
    let bare = env.s.bare("remote.git");
    let ma = env.s.repo("a");
    env.s
        .ok(&ma, &["remote", "add", "origin", bare.to_str().unwrap()]);
    env.s.ok(&ma, &["push", "-q", "origin", "main"]);
    let mb = env.s.clone(&bare, "b");
    let mut a = env.core(&ma, "data-a", "alice");
    let mut b = env.core(&mb, "data-b", "bob");
    assert!(a.set_push(REPO, true).unwrap());
    let (id, _) = create(&mut a, "c1", new_item(ItemType::Task, "Shared"));
    human(&mut a, id, "t1", title("Shared 2")).unwrap();

    let got = sync(&env, &mut a, &mut b);
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got[0].contains(r#""kind":"created""#) && got[1].contains(r#""kind":"field""#));
    let e = &board(&b)["entries"][0];
    assert_eq!(e["title"], "Shared 2");
    assert_eq!(e["login"], "alice");
    assert_eq!(e["writable"], false);
    // Nothing new: no duplicate.
    assert!(sync(&env, &mut a, &mut b).is_empty());
    // A fast-forward that appends one event to a known history: exactly that one.
    human(&mut a, id, "t2", title("Shared 3")).unwrap();
    let got = sync(&env, &mut a, &mut b);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains(r#""key":"t2""#));
    assert!(sync(&env, &mut a, &mut b).is_empty());
    // Foreign login: reads work, writes refused (R2.7).
    let e = human(&mut b, id, "t3", title("Mine"));
    assert!(matches!(e, Err(CoreError::Store(_))), "{e:?}");
}

#[test]
fn merged_status_change_refreshes_dependents() {
    let env = Env::new();
    let bare = env.s.bare("remote.git");
    let ma = env.s.repo("a");
    env.s
        .ok(&ma, &["remote", "add", "origin", bare.to_str().unwrap()]);
    env.s.ok(&ma, &["push", "-q", "origin", "main"]);
    let mb = env.s.clone(&bare, "b");
    let mut a = env.core(&ma, "data-a", "alice");
    let mut b = env.core(&mb, "data-b", "bob");
    assert!(a.set_push(REPO, true).unwrap());
    let (x, _) = create(&mut a, "c1", new_item(ItemType::Task, "Dep"));
    let (y, _) = create(&mut a, "c2", new_item(ItemType::Task, "Waits"));
    let dep = CommandKind::AddDependency {
        target: x,
        until: Until::Start,
    };
    human(&mut a, y, "d1", dep).unwrap();
    sync(&env, &mut a, &mut b);
    let flags = |core: &mut Core| item(core, y, &Actor::Human)["flags"].to_string();
    assert!(!flags(&mut b).contains("true"), "{}", flags(&mut b));
    let abandon = CommandKind::Move(MoveArgs {
        to: Status::Abandoned,
        reason: Some("gone".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    human(&mut a, x, "m1", abandon).unwrap();
    sync(&env, &mut a, &mut b);
    // Y was not in the merge; only the dependent refresh can update its flag.
    assert_eq!(flags(&mut b), flags(&mut a));
    assert!(flags(&mut b).contains("true"), "{}", flags(&mut b));
}

#[test]
fn merged_deleted_draft_events_reach_author_only() {
    let env = Env::new();
    let bare = env.s.bare("remote.git");
    let ma = env.s.repo("a");
    env.s
        .ok(&ma, &["remote", "add", "origin", bare.to_str().unwrap()]);
    env.s.ok(&ma, &["push", "-q", "origin", "main"]);
    let mb = env.s.clone(&bare, "b");
    let mut a = env.core(&ma, "data-a", "alice");
    let mut b = env.core(&mb, "data-b", "bob");
    assert!(a.set_push(REPO, true).unwrap());
    let (id, _) = create(&mut a, "c1", new_item(ItemType::Spec, "Spec"));
    let file = staged_md(&mut a, id, "requirements.md", "l1\nl2\n");
    let up = CommandKind::UploadDoc {
        cases: None,
        doc: DocKind::Requirements,
        file,
    };
    let v1 = last_attachment(&human(&mut a, id, "u1", up).unwrap());
    let submit = CommandKind::SubmitDoc {
        doc: DocKind::Requirements,
    };
    human(&mut a, id, "s1", submit).unwrap();
    let bot = agent("term_a1");
    let ch = Channel::CliTerminal;
    run(&mut a, id, "n1", note(v1, 1, 1, "draft"), &bot, ch).unwrap();
    let n = notes(&mut a, id, v1, &bot)["notes"][0]["id"].clone();
    let n = pernix_model::NoteId::parse(n.as_str().unwrap()).unwrap();
    let edit = CommandKind::EditNote {
        note: n,
        body: "draft 2".into(),
    };
    run(&mut a, id, "e1", edit, &bot, ch).unwrap();
    run(
        &mut a,
        id,
        "d1",
        CommandKind::DeleteNote { note: n },
        &bot,
        ch,
    )
    .unwrap();

    let mut rx = b.log().subscribe();
    let got = sync(&env, &mut a, &mut b);
    let evs = drain(&mut rx);
    let author = Audience::Author(ActorKey::Agent(parse_handle("term_a1").unwrap()));
    let note_evs: Vec<_> = got
        .iter()
        .zip(&evs)
        .filter(|(f, _)| {
            f.contains(r#""key":"n1""#)
                || f.contains(r#""key":"e1""#)
                || f.contains(r#""key":"d1""#)
        })
        .map(|(_, e)| &e.audience)
        .collect();
    assert_eq!(note_evs, [&author, &author, &author], "{got:?}");
}

/// R5.1, R7.1: a test-cases upload carries the ids parsed from the staged bytes; bad grammar
/// is refused with its line before the rules run, a client value is overwritten, a replay
/// after the bytes were taken still replays, and a new key on missing bytes is refused.
#[test]
fn test_cases_upload_parses_staged_ids() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let mut c = new_item(ItemType::Task, "QA task");
    c.needs_qa = Some(true);
    let (id, _) = create(&mut core, "c1", c);
    let up = |file, cases: Option<&[&str]>| CommandKind::UploadDoc {
        doc: DocKind::TestCases,
        file,
        cases: cases.map(|c| c.iter().map(|x| Box::from(*x)).collect()),
    };
    let bad = staged_md(
        &mut core,
        id,
        "test-cases.md",
        "# T\n\n### TC1 One\nno covers\n",
    );
    let e = human(&mut core, id, "u1", up(bad, Some(&["TC1"]))).unwrap_err();
    assert!(
        matches!(e, CoreError::Rule(RuleError::CasesInvalid { line: 3 })),
        "{e:?}"
    );
    let text = "### TC1 One\nCovers: R1.1\n\n### TC2 Two\nCovers: R1.2-R1.3\n";
    let good = staged_md(&mut core, id, "test-cases.md", text);
    let cmd = up(good, Some(&["TC9"]));
    let v = human(&mut core, id, "u2", cmd.clone()).unwrap();
    assert_eq!(
        v["itemView"]["docs"][2]["cases"],
        serde_json::json!(["TC1", "TC2"]),
        "{v}"
    );
    human(&mut core, id, "u2", cmd.clone()).unwrap();
    // The same taken bytes under a new key are the attachment refusal, not a grammar one.
    let e = human(&mut core, id, "u3", cmd).unwrap_err();
    assert!(matches!(e, CoreError::BadRequest("attachment")), "{e:?}");
}

/// R8-1: a Task with QA declared no shows QA skipped, not the `cases` phase its coordinator read as declared.
#[test]
fn qa_declared_no_shows_phase_skipped() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    for (k, needs, want) in [("c1", false, "skipped"), ("c2", true, "cases")] {
        let mut c = new_item(ItemType::Task, "QA task");
        c.needs_qa = Some(needs);
        let (id, _) = create(&mut core, k, c);
        let v = item(&mut core, id, &Actor::Human);
        assert_eq!(v["qa"]["phase"], want, "{v}");
    }
}

#[test]
fn approve_via_must_match_channel() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, _) = create(&mut core, "c1", new_item(ItemType::Spec, "Spec"));
    let file = staged_md(&mut core, id, "requirements.md", "l1\n");
    let hash = file.hash;
    let up = CommandKind::UploadDoc {
        cases: None,
        doc: DocKind::Requirements,
        file,
    };
    human(&mut core, id, "u1", up).unwrap();
    let submit = CommandKind::SubmitDoc {
        doc: DocKind::Requirements,
    };
    human(&mut core, id, "s1", submit).unwrap();
    let approve = |via| CommandKind::ApproveDoc {
        doc: DocKind::Requirements,
        hash,
        via,
        quote: None,
    };
    let before = log_len(&core);
    let e = human(&mut core, id, "a1", approve(Via::Cli)).unwrap_err();
    assert!(matches!(e, CoreError::BadRequest("via")), "{e:?}");
    assert_eq!(log_len(&core), before);
    let a = human(&mut core, id, "a2", approve(Via::Ui)).unwrap();
    assert!(!kinds(&a).is_empty());
}

fn staged_md(core: &mut Core, id: ItemId, name: &str, text: &str) -> NewAttachment {
    let s = core
        .stage(id, text.as_bytes(), &MediaType::Markdown)
        .unwrap();
    NewAttachment {
        name: name.into(),
        media: MediaType::Markdown,
        size: s.size,
        hash: s.hash,
        lines: s.lines,
    }
}

fn last_attachment(v: &Value) -> AttachmentId {
    let list = v["itemView"]["attachments"].as_array().unwrap();
    AttachmentId::parse(list.last().unwrap()["id"].as_str().unwrap()).unwrap()
}

fn notes(core: &mut Core, id: ItemId, at: AttachmentId, viewer: &Actor) -> Value {
    let mut out = Vec::new();
    core.notes(id, Some(at), viewer, &mut render(), &mut out)
        .unwrap();
    serde_json::from_slice(&out).unwrap()
}

fn note(target: AttachmentId, start: u32, end: u32, body: &str) -> CommandKind {
    CommandKind::AddNote {
        target: Some(target),
        lines: LineRange { start, end },
        body: body.into(),
        quote: None,
    }
}

fn drain(rx: &mut tokio::sync::broadcast::Receiver<Ev>) -> Vec<Ev> {
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

#[test]
fn notes_and_request_changes() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, _) = create(&mut core, "c1", new_item(ItemType::Spec, "Spec"));
    let file = staged_md(&mut core, id, "requirements.md", "l1\nl2\nl3\nl4\n");
    let up = CommandKind::UploadDoc {
        cases: None,
        doc: DocKind::Requirements,
        file,
    };
    let v1 = last_attachment(&human(&mut core, id, "u1", up).unwrap());
    human(
        &mut core,
        id,
        "s1",
        CommandKind::SubmitDoc {
            doc: DocKind::Requirements,
        },
    )
    .unwrap();

    let mut rx = core.log().subscribe();
    let bot = agent("term_a1");
    human(&mut core, id, "n1", note(v1, 2, 3, "fix")).unwrap();
    run(
        &mut core,
        id,
        "n2",
        note(v1, 1, 1, "agent"),
        &bot,
        Channel::CliTerminal,
    )
    .unwrap();
    let evs = drain(&mut rx);
    assert_eq!(evs.len(), 2);
    assert_eq!(evs[0].audience, Audience::Author(ActorKey::Human));
    assert_eq!(
        evs[1].audience,
        Audience::Author(ActorKey::Agent(parse_handle("term_a1").unwrap()))
    );

    // Drafts only to their author (R10.2).
    let mine = notes(&mut core, id, v1, &Actor::Human);
    assert_eq!(mine["file"], "requirements.md");
    let list = mine["notes"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    let n = &list[0];
    assert_eq!(
        (n["number"].as_u64(), n["excerpt"].as_str()),
        (Some(1), Some("l2\nl3"))
    );
    assert_eq!(n["lines"]["start"], 2);
    assert_eq!(n["author"], "human");
    assert_eq!(n["body"], "fix");
    assert_eq!(n["bodyHtml"], "<p>fix</p>");
    assert_eq!(n["state"], "draft");
    assert_eq!(n["submission"], Value::Null);
    let theirs = notes(&mut core, id, v1, &bot);
    assert_eq!(theirs["notes"].as_array().unwrap().len(), 1);
    assert_eq!(theirs["notes"][0]["body"], "agent");

    // Edit and delete drafts through the command path.
    let agent_note = theirs["notes"][0]["id"].as_str().unwrap();
    let agent_note = pernix_model::NoteId::parse(agent_note).unwrap();
    let edit = CommandKind::EditNote {
        note: agent_note,
        body: "agent 2".into(),
    };
    run(&mut core, id, "e1", edit, &bot, Channel::CliTerminal).unwrap();
    assert_eq!(
        notes(&mut core, id, v1, &bot)["notes"][0]["body"],
        "agent 2"
    );
    let del = CommandKind::DeleteNote { note: agent_note };
    run(&mut core, id, "d1", del, &bot, Channel::CliTerminal).unwrap();
    assert!(
        notes(&mut core, id, v1, &bot)["notes"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let evs = drain(&mut rx);
    assert!(
        evs.iter()
            .all(|e| matches!(e.audience, Audience::Author(ActorKey::Agent(_))))
    );

    // Request Changes on a Spec doc: one changes-requested event, gate change in the same Applied.
    let a = human(
        &mut core,
        id,
        "r1",
        CommandKind::RequestChanges {
            target: Some(v1),
            note: None,
        },
    )
    .unwrap();
    let cr: Vec<&Value> = a["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "changes-requested")
        .collect();
    assert_eq!(cr.len(), 1, "{a}");
    let d = &cr[0]["detail"]["changes-requested"];
    assert_eq!(d["file"], "requirements.md");
    assert_eq!(d["attachment"], v1.to_string());
    assert_eq!(d["notes"], 1);
    assert_eq!(d["read"], format!("pernix item notes {id} requirements.md"));
    assert!(d["submission"].is_string());
    assert_eq!(cr[0]["id"]["item"], id.to_string());
    assert_eq!(a["itemView"]["docs"][0]["gate"], "changes-requested");
    let evs = drain(&mut rx);
    assert!(evs.iter().all(|e| e.audience == Audience::All));
    let frame = String::from_utf8(evs.last().unwrap().frame.to_vec()).unwrap();
    assert!(frame.contains("pernix item notes"), "{frame}");
    // Sent notes are visible to everyone.
    let sent = notes(&mut core, id, v1, &bot);
    assert_eq!(sent["notes"][0]["state"], "sent");
    assert!(sent["notes"][0]["submission"].is_string());

    // Custom markdown file: notes sent, no gate change (R10.4).
    let custom = staged_md(&mut core, id, "notes.md", "a\nb\n");
    let f =
        last_attachment(&human(&mut core, id, "f1", CommandKind::AddAttachment(custom)).unwrap());
    human(&mut core, id, "n3", note(f, 1, 2, "both")).unwrap();
    let a = human(
        &mut core,
        id,
        "r2",
        CommandKind::RequestChanges {
            target: Some(f),
            note: None,
        },
    )
    .unwrap();
    assert_eq!(kinds(&a), ["changes-requested"]);
    assert_eq!(
        a["events"][0]["detail"]["changes-requested"]["op"]["changes-requested"]["doc"],
        Value::Null
    );
    assert_eq!(a["itemView"]["docs"][0]["gate"], "changes-requested");

    // New version: notes of the old version stay readable by its id (R10.5).
    let file = staged_md(&mut core, id, "requirements.md", "new\n");
    let up = CommandKind::UploadDoc {
        cases: None,
        doc: DocKind::Requirements,
        file,
    };
    let v2 = last_attachment(&human(&mut core, id, "u2", up).unwrap());
    assert_ne!(v1, v2);
    assert_eq!(
        notes(&mut core, id, v1, &Actor::Human)["notes"][0]["excerpt"],
        "l2\nl3"
    );

    // Terminal item: note routes refused, reads work (R10.6).
    let abandon = CommandKind::Move(MoveArgs {
        to: Status::Abandoned,
        reason: Some("done here".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    human(&mut core, id, "m1", abandon).unwrap();
    let e = human(&mut core, id, "n4", note(v2, 1, 1, "late")).unwrap_err();
    assert!(
        matches!(e, CoreError::Rule(RuleError::ItemTerminal)),
        "{e:?}"
    );
    let e = human(
        &mut core,
        id,
        "r3",
        CommandKind::RequestChanges {
            target: Some(v2),
            note: None,
        },
    )
    .unwrap_err();
    assert!(
        matches!(e, CoreError::Rule(RuleError::ItemTerminal)),
        "{e:?}"
    );
    assert_eq!(
        notes(&mut core, id, v1, &Actor::Human)["notes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn post_images_and_files_share_one_list() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, _) = create(&mut core, "c1", new_item(ItemType::Task, "Pics"));
    let png = b"\x89PNG\r\n\x1a\n0000";
    let s = core.stage(id, png, &MediaType::Png).unwrap();
    let img = NewAttachment {
        name: "shot.png".into(),
        media: MediaType::Png,
        size: s.size,
        hash: s.hash,
        lines: None,
    };
    let post = NewPost {
        body: "see".into(),
        needs_reply: false,
        images: Box::new([img]),
        cites: Box::new([]),
        title: None,
    };
    let a = human(&mut core, id, "p1", CommandKind::OpenThread(post)).unwrap();
    let thread = a["itemView"]["threads"][0].clone();
    let file = staged_md(&mut core, id, "readme.md", "x\n");
    let a = human(&mut core, id, "f1", CommandKind::AddAttachment(file)).unwrap();
    let list = a["itemView"]["attachments"].as_array().unwrap();
    assert_eq!(list.len(), 2, "{list:?}");
    let origin = &list[0]["origin"]["post"];
    assert_eq!(origin["thread"], thread["id"]);
    assert_eq!(origin["post"], thread["posts"][0]["id"]);
    assert_eq!(thread["posts"][0]["images"][0], list[0]["id"]);
    assert_eq!(thread["posts"][0]["bodyHtml"], "<p>see</p>");
    assert_eq!(list[1]["origin"], "item");
    let at = AttachmentId::parse(list[0]["id"].as_str().unwrap()).unwrap();
    let (mut f, media) = core.attachment(id, at).unwrap();
    assert_eq!(media, MediaType::Png);
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut f, &mut bytes).unwrap();
    assert_eq!(bytes, png);
}

#[test]
fn logins_files_and_routes() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    assert_eq!(core.own_logins(), [Box::from("alice")]);
    core.set_logins(&["Bob".into()]).unwrap();
    assert_eq!(core.own_logins(), [Box::from("alice"), Box::from("bob")]);
    assert!(matches!(
        core.set_logins(&["bad login".into()]),
        Err(CoreError::BadRequest(_))
    ));
    assert!(core.slots()[0].repo.is_some());
    let data: PathBuf = env.s.root.join("data");
    assert_eq!(
        std::fs::read_to_string(data.join("logins")).unwrap(),
        "bob\n"
    );
    assert!(
        std::fs::read_to_string(data.join("repos"))
            .unwrap()
            .starts_with("pernix\t")
    );
    assert!(!core.set_push(REPO, true).unwrap(), "no origin: no push");
}

#[test]
fn status_counts_commits_waiting_and_reads_fresh_ages() {
    use pernix_engine::orca::Published;
    use pernix_model::wire::{DaemonInfo, UiState};

    let env = Env::new();
    let bare = env.s.bare("remote.git");
    let main = env.s.repo("r");
    env.s
        .ok(&main, &["remote", "add", "origin", bare.to_str().unwrap()]);
    let mut core = env.core(&main, "data", "alice");
    let reader = pernix_orca::Reader::new(env.config(&env.s.root.join("data")).orca);
    let orca = Published::of(&reader, pernix_orca::Sections::EMPTY, None, 0);
    let status = |core: &Core| {
        let daemon = DaemonInfo {
            version: "0",
            build: "dev",
            uptime_ms: 0,
            ui_addr: "127.0.0.1:0",
            ui: UiState::Ok,
            cli_socket: "s",
            starts_at_login: None,
            orca_install_dir: None,
            watch_journal: None,
            read_marks: None,
            web: None,
            host: None,
            listen: Vec::new(),
        };
        let mut buf = String::new();
        serde_json::to_value(pernix_engine::status::build(
            core, &orca, daemon, None, &mut buf,
        ))
        .unwrap()
    };
    let waiting = |v: &Value| v["sync"]["commitsWaiting"].as_u64().unwrap();
    let before = waiting(&status(&core));
    assert_eq!(
        before,
        u64::from(core.slots()[0].repo.as_ref().unwrap().ahead())
    );
    // Push off by default: commits still count as waiting (R15.1).
    create(&mut core, "c1", new_item(ItemType::Task, "One"));
    env.tick();
    core.commit_due(env.clock.now(), true);
    assert!(core.push_job(0).is_none());
    assert_eq!(waiting(&status(&core)), before + 1);

    // Section ages come from the shared last-read times, not the publish.
    assert_eq!(status(&core)["orca"]["sections"][1]["ageMs"], Value::Null);
    orca.fresh[1].store(0, Ordering::Relaxed);
    assert_eq!(status(&core)["orca"]["sections"][1]["ageMs"], 0);
}

#[test]
fn item_history_hides_other_authors_drafts() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, _) = create(&mut core, "c1", new_item(ItemType::Spec, "Spec"));
    let file = staged_md(&mut core, id, "requirements.md", "l1\nl2\n");
    let up = CommandKind::UploadDoc {
        cases: None,
        doc: DocKind::Requirements,
        file,
    };
    let v1 = last_attachment(&human(&mut core, id, "u1", up).unwrap());
    let submit = CommandKind::SubmitDoc {
        doc: DocKind::Requirements,
    };
    human(&mut core, id, "s1", submit).unwrap();
    let bot = agent("term_a1");
    run(
        &mut core,
        id,
        "n1",
        note(v1, 1, 1, "secret one"),
        &bot,
        Channel::CliTerminal,
    )
    .unwrap();
    let n = notes(&mut core, id, v1, &bot)["notes"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let n = pernix_model::NoteId::parse(&n).unwrap();
    let edit = CommandKind::EditNote {
        note: n,
        body: "secret two".into(),
    };
    run(&mut core, id, "e1", edit, &bot, Channel::CliTerminal).unwrap();
    let theirs = item(&mut core, id, &bot)["history"].to_string();
    assert!(theirs.contains("secret two"), "{theirs}");
    run(
        &mut core,
        id,
        "d1",
        CommandKind::DeleteNote { note: n },
        &bot,
        Channel::CliTerminal,
    )
    .unwrap();
    let mine = item(&mut core, id, &Actor::Human)["history"].to_string();
    assert!(!mine.contains("secret"), "{mine}");
    assert!(!mine.contains("note-"), "{mine}");
    assert!(
        item(&mut core, id, &bot)["history"]
            .to_string()
            .contains("note-deleted")
    );
}

#[test]
fn sent_note_keeps_its_draft_edits_private() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, _) = create(&mut core, "c1", new_item(ItemType::Spec, "Spec"));
    let file = staged_md(&mut core, id, "requirements.md", "l1\nl2\n");
    let up = CommandKind::UploadDoc {
        cases: None,
        doc: DocKind::Requirements,
        file,
    };
    let v1 = last_attachment(&human(&mut core, id, "u1", up).unwrap());
    let submit = CommandKind::SubmitDoc {
        doc: DocKind::Requirements,
    };
    human(&mut core, id, "s1", submit).unwrap();
    human(&mut core, id, "n1", note(v1, 1, 1, "secret one")).unwrap();
    let me = Actor::Human;
    let n = notes(&mut core, id, v1, &me)["notes"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let n = pernix_model::NoteId::parse(&n).unwrap();
    let edit = CommandKind::EditNote {
        note: n,
        body: "final".into(),
    };
    human(&mut core, id, "e1", edit).unwrap();
    let rc = CommandKind::RequestChanges {
        target: Some(v1),
        note: None,
    };
    human(&mut core, id, "r1", rc).unwrap();
    let h = item(&mut core, id, &agent("term_a1"))["history"].to_string();
    assert!(!h.contains("secret one"), "{h}");
    assert!(h.contains("changes-requested"), "{h}");
}

#[test]
fn attachment_must_match_its_staged_upload() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, _) = create(&mut core, "c1", new_item(ItemType::Task, "Att"));
    let bin = MediaType::Other("application/octet-stream".into());
    let s = core.stage(id, b"<svg/>", &bin).unwrap();
    let add = |media, size, lines| {
        CommandKind::AddAttachment(NewAttachment {
            name: "x".into(),
            media,
            size,
            hash: s.hash,
            lines,
        })
    };
    let md = core.stage(id, b"a\nb\n", &MediaType::Markdown).unwrap();
    let add_md = |size, lines| {
        CommandKind::AddAttachment(NewAttachment {
            name: "m.md".into(),
            media: MediaType::Markdown,
            size,
            hash: md.hash,
            lines,
        })
    };
    for (k, kind) in [
        ("a1", add(MediaType::Png, s.size, None)),
        ("a2", add(bin.clone(), 1, None)),
        ("a3", add_md(md.size, Some(9))),
        ("a4", add_md(1, md.lines)),
    ] {
        let e = human(&mut core, id, k, kind).unwrap_err();
        assert!(
            matches!(e, CoreError::BadRequest("attachment")),
            "{k}: {e:?}"
        );
    }
    human(&mut core, id, "a5", add(bin, s.size, None)).unwrap();
    human(&mut core, id, "a6", add_md(md.size, md.lines)).unwrap();
}

#[test]
fn set_logins_keeps_staged_uploads() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, _) = create(&mut core, "c1", new_item(ItemType::Task, "Up"));
    let file = staged_md(&mut core, id, "a.md", "a\n");
    core.set_logins(&["bob".into()]).unwrap();
    human(&mut core, id, "a1", CommandKind::AddAttachment(file)).unwrap();
}

#[test]
fn net_folds_follow_their_repo_across_reorder_and_reopen() {
    let env = Env::new();
    let mk = |n: &str| {
        let bare = env.s.bare(&format!("{n}.git"));
        let m = env.s.repo(n);
        env.s
            .ok(&m, &["remote", "add", "origin", bare.to_str().unwrap()]);
        env.s.ok(&m, &["push", "-q", "origin", "main"]);
        Root {
            orca_id: n.into(),
            name: "".into(),
            path: m,
            folder: false,
            remote: None,
        }
    };
    let (ra, rb) = (mk("ra"), mk("rb"));
    let roots = [ra.clone(), rb.clone()];
    let mut core = Core::open(env.config(&env.s.root.join("data")), &roots, 7);
    for r in &roots {
        core.bind_login(&r.orca_id, "alice", None).unwrap();
    }
    first_fetches(&mut core, env.clock.now());
    let (job, key) = core.fetch_job(0).unwrap();
    core.set_logins(&["bob".into()]).unwrap();
    assert!(core.fetch_job(0).is_none(), "single flight across reopen");
    core.set_roots(&[rb, ra]);
    core.fold_fetch(&key, job.run(), env.clock.now());
    let s = core.slots();
    assert_eq!(&*s[1].orca_id, "ra");
    assert!(s[1].last.fetch.is_some() && s[0].last.fetch.is_none());
    assert!(core.fetch_job(1).is_some(), "flight cleared on ra");
    // Sync state and last times survive a logins save (review N2).
    core.set_logins(&["carol".into()]).unwrap();
    assert!(core.slots()[1].last.fetch.is_some());
}

#[test]
fn sync_job_finds_its_repo_after_reorder() {
    let env = Env::new();
    let mk = |name: &str| {
        let m = env.s.repo(name);
        let bare = env.s.bare(&format!("{name}.git"));
        env.s
            .ok(&m, &["remote", "add", "origin", bare.to_str().unwrap()]);
        Root {
            orca_id: name.into(),
            name: "".into(),
            path: m,
            folder: false,
            remote: None,
        }
    };
    let (ra, rb) = (mk("ra"), mk("rb"));
    let mut core = Core::open(
        env.config(&env.s.root.join("data")),
        &[ra.clone(), rb.clone()],
        7,
    );
    for r in ["ra", "rb"] {
        core.bind_login(r, "alice", None).unwrap();
    }
    first_fetches(&mut core, env.clock.now());
    // Retry asked for rb at position 1; Orca reorders before the scheduler reads it (review N6).
    core.set_roots(&[rb, ra]);
    let (_, key) = core.sync_job("rb", env.clock.now()).unwrap();
    assert_eq!(&*key.0, "rb");
    assert!(core.fetch_job(0).is_none(), "rb in flight");
    assert!(core.fetch_job(1).is_some(), "ra untouched");
    assert!(core.sync_job("gone", env.clock.now()).is_none());
}

/// Bare remote whose `pernix` branch holds one item, pushed by a seed core.
fn seeded_remote(env: &Env) -> PathBuf {
    let bare = env.s.bare("remote.git");
    let seed = env.s.repo("seed");
    env.s
        .ok(&seed, &["remote", "add", "origin", bare.to_str().unwrap()]);
    env.s.ok(&seed, &["push", "-q", "origin", "main"]);
    let mut core = env.core(&seed, "seed-data", "alice");
    assert!(core.set_push(REPO, true).unwrap());
    create(&mut core, "s1", new_item(ItemType::Task, "Seeded"));
    let now = env.clock.now();
    core.commit_due(now, true);
    let (job, key) = core.push_job(0).unwrap();
    core.fold_push(&key, job.run(), now);
    assert!(core.slots()[0].last.push.is_some());
    bare
}

/// Bound clone of `bare` without a local `pernix` branch: opens pending.
fn pending_root(env: &Env, bare: &Path, id: &str) -> Root {
    let path = env.s.clone(bare, id);
    env.s.ok(&path, &["config", "pernix.user", "alice"]);
    Root {
        orca_id: id.into(),
        name: "".into(),
        path,
        folder: false,
        remote: None,
    }
}

/// E5: a slot removed and re-added at the same key folds its first fetch once.
#[test]
fn first_fetch_folds_once_across_remove_and_readd() {
    let env = Env::new();
    let bare = seeded_remote(&env);
    let r3 = pending_root(&env, &bare, "r3");
    let mut core = Core::open(
        env.config(&env.s.root.join("data")),
        std::slice::from_ref(&r3),
        7,
    );
    let mut a = core.first_jobs();
    assert_eq!(a.len(), 1);
    core.set_roots(&[]);
    core.set_roots(&[r3]);
    assert!(core.slots()[0].opening.is_some());
    let mut b = core.first_jobs();
    assert_eq!(b.len(), 1);
    let ((ja, ka), (jb, kb)) = (a.pop().unwrap(), b.pop().unwrap());
    let now = env.clock.now();
    core.fold_first(&ka, ja.run(), now);
    let s = &core.slots()[0];
    assert!(s.repo.is_some() && s.opening.is_none(), "{:?}", s.state);
    assert_eq!(s.state, RepoState::InSync);
    assert!(s.last.fetch.is_none());
    let entries = |c: &Core| board(c)["entries"].as_array().map(Vec::len);
    assert_eq!(entries(&core), Some(1), "{}", board(&core));
    core.fold_first(&kb, jb.run(), now);
    let s = &core.slots()[0];
    assert!(s.repo.is_some() && s.opening.is_none());
    assert_eq!(s.state, RepoState::InSync);
    assert!(!s.flight.fetch);
    assert_eq!(entries(&core), Some(1));
}

/// R5.1, R2.3: a pending bind without a machine sets and reports the default; the fold keeps it.
#[test]
fn pending_bind_reports_the_default_machine() {
    let env = Env::new();
    let bare = seeded_remote(&env);
    let path = env.s.clone(&bare, REPO);
    let root = Root {
        orca_id: REPO.into(),
        name: "".into(),
        path: path.clone(),
        folder: false,
        remote: None,
    };
    let mut core = Core::open(env.config(&env.s.root.join("data")), &[root], 7);
    assert_eq!(core.slots()[0].state, RepoState::NeedsLogin);
    core.bind_login(REPO, "alice", None).unwrap();
    let s = &core.slots()[0];
    assert!(s.repo.is_none() && s.opening.is_some());
    let m = s.machine().expect("default machine while pending");
    let os = if cfg!(target_os = "macos") {
        "mac-"
    } else if cfg!(target_os = "windows") {
        "win-"
    } else {
        "linux-"
    };
    assert!(m.as_str().starts_with(os), "{}", m.as_str());
    let cfg = env.s.ok(&path, &["config", "--local", "pernix.machine"]);
    assert_eq!(cfg.trim(), m.as_str());
    first_fetches(&mut core, env.clock.now());
    let s = &core.slots()[0];
    assert!(s.repo.is_some(), "{:?}", s.state);
    assert_eq!(s.machine(), Some(m), "the fold keeps the pending default");
}

/// R1.5, D1, R3.2, D5: one job per pending slot; pending rows and writes.
#[test]
fn pending_slot_queues_once_and_refuses_writes() {
    let env = Env::new();
    let bare = seeded_remote(&env);
    let root = pending_root(&env, &bare, REPO);
    let mut core = Core::open(env.config(&env.s.root.join("data")), &[root], 7);
    let s = &core.slots()[0];
    assert!(s.repo.is_none() && s.opening.is_some());
    assert_eq!(s.state, RepoState::LocalCommitsOnly);
    assert_eq!(s.login(), Some("alice"));
    assert_eq!(core.first_jobs().len(), 1);
    assert!(core.first_jobs().is_empty(), "single flight");
    let e = core
        .create(
            new_item(ItemType::Task, "Early"),
            key("c1"),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut Vec::new(),
        )
        .unwrap_err();
    let CoreError::Pending(reason) = e else {
        panic!("{e:?}")
    };
    assert_eq!(&*reason, "repo pernix: first fetch pending");
}

/// Project writes to a repo still opening name the pending first fetch, as item writes do.
#[test]
fn pending_slot_refuses_project_writes_as_pending() {
    use pernix_model::wire::{ProjectCommand, ProjectMigratePart, ProjectMigrateRequest};
    let env = Env::new();
    let bare = seeded_remote(&env);
    let root = pending_root(&env, &bare, REPO);
    let mut core = Core::open(env.config(&env.s.root.join("data")), &[root], 7);
    let mut snap = pernix_orca::Snapshot::empty();
    snap.projects.rows = vec![pernix_orca::Project {
        id: "p1".into(),
        name: "proj".into(),
        repo_ids: Box::new([REPO.into()]),
    }]
    .into();
    core.observe_projects(&Arc::new(snap));
    let proj = parse_project_key("proj").unwrap();
    let migrate = core
        .project_migrate(
            &proj,
            &ProjectMigrateRequest {
                repo: parse_repo_key(REPO).unwrap(),
                dry_run: true,
                part: ProjectMigratePart::Charter {
                    text: "# C".into(),
                    origin: "plan.md:1-1".into(),
                },
            },
        )
        .unwrap_err();
    let command = core
        .project_command(
            &proj,
            &ProjectCommand::SaveCharter {
                base: None,
                text: "# C".into(),
                resolves: None,
            },
            key("p1"),
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap_err();
    for e in [migrate, command] {
        assert!(
            matches!(&e, CoreError::Pending(r) if **r == *"repo pernix: first fetch pending"),
            "{e:?}"
        );
    }
}

/// it_dd45ee26dc: a closed repo listed before a still-opening one of the same project does not
/// hide it; the write is refused as pending, so the caller retries.
#[test]
fn pending_repo_wins_over_a_closed_one_of_the_project() {
    use pernix_model::wire::ProjectCommand;
    let env = Env::new();
    let bare = seeded_remote(&env);
    let closed = Root {
        orca_id: "closed".into(),
        name: "".into(),
        path: env.s.clone(&bare, "closed"),
        folder: false,
        remote: None,
    };
    let pending = pending_root(&env, &bare, REPO);
    let mut core = Core::open(env.config(&env.s.root.join("data")), &[closed, pending], 7);
    assert_eq!(core.slots()[0].state, RepoState::NeedsLogin);
    let mut snap = pernix_orca::Snapshot::empty();
    snap.projects.rows = vec![pernix_orca::Project {
        id: "p1".into(),
        name: "proj".into(),
        repo_ids: Box::new(["closed".into(), REPO.into()]),
    }]
    .into();
    core.observe_projects(&Arc::new(snap));
    let e = core
        .project_command(
            &parse_project_key("proj").unwrap(),
            &ProjectCommand::SaveCharter {
                base: None,
                text: "# C".into(),
                resolves: None,
            },
            key("p1"),
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap_err();
    assert!(
        matches!(&e, CoreError::Pending(r) if **r == *"repo pernix: first fetch pending"),
        "{e:?}"
    );
}

/// it_dd45ee26dc: a folder that is not git listed before a repo that needs a login does not hide
/// the login step.
#[test]
fn folder_not_git_does_not_hide_a_closed_repo_with_a_next_step() {
    use pernix_model::wire::ProjectCommand;
    let env = Env::new();
    let bare = seeded_remote(&env);
    let folder = Root {
        orca_id: "notes".into(),
        name: "".into(),
        path: env.s.root.join("notes"),
        folder: true,
        remote: None,
    };
    std::fs::create_dir_all(&folder.path).unwrap();
    let closed = Root {
        orca_id: "closed".into(),
        name: "".into(),
        path: env.s.clone(&bare, "closed"),
        folder: false,
        remote: None,
    };
    let mut core = Core::open(env.config(&env.s.root.join("data")), &[folder, closed], 7);
    assert_eq!(core.slots()[0].state, RepoState::SkippedNotGit);
    assert_eq!(core.slots()[1].state, RepoState::NeedsLogin);
    let mut snap = pernix_orca::Snapshot::empty();
    snap.projects.rows = vec![pernix_orca::Project {
        id: "p1".into(),
        name: "proj".into(),
        repo_ids: Box::new(["notes".into(), "closed".into()]),
    }]
    .into();
    core.observe_projects(&Arc::new(snap));
    let e = core
        .project_command(
            &parse_project_key("proj").unwrap(),
            &ProjectCommand::SaveCharter {
                base: None,
                text: "# C".into(),
                resolves: None,
            },
            key("p1"),
            &Actor::Human,
            Channel::Ui,
        )
        .unwrap_err();
    assert!(
        matches!(&e, CoreError::Closed(r) if **r == *"repo closed: needs a login: run `pernix repo login closed --login <login>`"),
        "{e:?}"
    );
}

/// Commits, fetches, merges and pushes slot 0.
fn full_sync(core: &mut Core, now: Millis) {
    core.commit_due(now, true);
    let (job, key) = core.fetch_job(0).unwrap();
    core.fold_fetch(&key, job.run(), now);
    core.commit_due(now, true);
    if let Some((job, key)) = core.push_job(0) {
        core.fold_push(&key, job.run(), now);
    }
}

/// Sorted item titles on the board.
fn titles(core: &Core) -> Vec<String> {
    let mut t: Vec<String> = board(core)["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["title"].as_str().unwrap().to_owned())
        .collect();
    t.sort();
    t
}

/// The loose object file of `spec` in the clone at `main`.
fn object(env: &Env, main: &Path, spec: &str) -> PathBuf {
    let oid = env.s.ok(main, &["rev-parse", spec]);
    let (dir, file) = oid.trim_end().split_at(2);
    main.join(".git/objects").join(dir).join(file)
}

/// Moves the object file of `spec` to `<main>/saved`; `<main>/saved-from` names its place.
fn lose_object(env: &Env, main: &Path, spec: &str) -> PathBuf {
    let file = object(env, main, spec);
    std::fs::write(main.join("saved-from"), file.to_str().unwrap()).unwrap();
    std::fs::rename(&file, main.join("saved")).unwrap();
    file
}

/// The index of the data worktree.
fn data_index(env: &Env, main: &Path) -> PathBuf {
    let args = ["rev-parse", "--path-format=absolute", "--git-path", "index"];
    env.s.ok(&main.join(".pernix"), &args).trim_end().into()
}

/// it_dd45ee26dc: the step a closed repo names works and loses nothing. Per cause: the text ends
/// with the step and the login, the login alone changes neither the state nor the data branch,
/// and the step plus `repo sync` open it, also after a restart. A board opened before holds an
/// unpushed item, one not committed yet and one its clone has not fetched: all three are there
/// after the next sync, here and on origin.
#[test]
fn closed_repo_step_then_sync_reopens_it() {
    type Act = fn(&Env, &Path, &Path);
    const USER: &str = "run `git config --local --replace-all pernix.user <login>` in this repo";
    const MARKER: &str =
        "restore its last good version from the pernix branch history and commit it in .pernix";
    const GIT: &str = "copy the repo folder with its .git, then repair the repo or restore the file permission, as git reports";
    const FOREIGN: &str = "if it holds a board, restore pernix.toml from its history and commit it there, else rename that branch";
    let set_user: Act = |env, main, _| {
        let args = ["config", "--local", "--replace-all", "pernix.user", "alice"];
        env.s.ok(main, &args);
    };
    let good_marker: Act = |env, main, _| {
        let dir = main.join(".pernix");
        let args = ["checkout", "pernix~1", "--", "pernix.toml"];
        env.s.ok(&dir, &args);
        env.s.ok(&dir, &["commit", "-qm", "good marker"]);
    };
    let put_back: Act = |_, main, _| {
        let to = std::fs::read_to_string(main.join("saved-from")).unwrap();
        let _ = std::fs::remove_file(&to); // the empty one
        std::fs::rename(main.join("saved"), to).unwrap();
    };
    // (cause, opened once before, cause it, step in the text, follow it)
    let mut cases: Vec<(&str, bool, Act, &str, Act)> = vec![
        (
            "bad pernix.user",
            false,
            |env, main, _| {
                let args = ["config", "--local", "pernix.user", "bad user"];
                env.s.ok(main, &args);
            },
            USER,
            set_user,
        ),
        (
            "two pernix.user values, the last one bad",
            true,
            |env, main, _| {
                let args = ["config", "--local", "--add", "pernix.user", "bad user"];
                env.s.ok(main, &args);
            },
            USER,
            set_user,
        ),
        (
            "git busy",
            false,
            |_, main, _| {
                let f = std::fs::File::create(main.join(".git/refs/heads/pernix.lock")).unwrap();
                // Never old enough for the store to delete it as stale.
                let later = std::time::SystemTime::now() + std::time::Duration::from_secs(86_400);
                f.set_modified(later).unwrap();
            },
            "Pernix tries again by itself. If this stays, delete the lock file, but only if no git process runs in this repo",
            |_, main, _| {
                std::fs::remove_file(main.join(".git/refs/heads/pernix.lock")).unwrap();
            },
        ),
        (
            "git fails",
            true,
            |_, main, _| {
                let cfg = main.join(".git/config");
                let text = std::fs::read_to_string(&cfg).unwrap();
                std::fs::write(&cfg, text + "[bad\n").unwrap();
            },
            GIT,
            |_, main, _| {
                let cfg = main.join(".git/config");
                let text = std::fs::read_to_string(&cfg).unwrap();
                std::fs::write(&cfg, text.replace("[bad\n", "")).unwrap();
            },
        ),
        (
            "data folder on another branch",
            true,
            |env, main, _| {
                let dir = main.join(".pernix");
                env.s.ok(&dir, &["switch", "-q", "-c", "other"]);
            },
            "run `git switch pernix` in it, and if that branch was renamed, rename it back first",
            |env, main, _| {
                env.s.ok(&main.join(".pernix"), &["switch", "-q", "pernix"]);
            },
        ),
        (
            "data branch renamed",
            true,
            |env, main, _| {
                env.s.ok(main, &["branch", "-m", "pernix", "other"]);
            },
            "run `git switch pernix` in it, and if that branch was renamed, rename it back first",
            |env, main, _| {
                env.s.ok(main, &["branch", "-m", "other", "pernix"]);
                env.s.ok(&main.join(".pernix"), &["switch", "-q", "pernix"]);
            },
        ),
        (
            "data folder without its git link",
            true,
            |_, main, _| std::fs::remove_file(main.join(".pernix/.git")).unwrap(),
            "move it away",
            |_, main, _| std::fs::rename(main.join(".pernix"), main.join("moved")).unwrap(),
        ),
        (
            "foreign local branch",
            false,
            |env, main, _| {
                env.s.ok(main, &["branch", "pernix"]);
            },
            FOREIGN,
            |env, main, _| {
                env.s.ok(main, &["branch", "-m", "pernix", "moved"]);
            },
        ),
        (
            "board whose marker was deleted",
            true,
            |env, main, _| {
                let dir = main.join(".pernix");
                env.s.ok(&dir, &["rm", "-q", "pernix.toml"]);
                env.s.ok(&dir, &["commit", "-qm", "no marker"]);
            },
            FOREIGN,
            good_marker,
        ),
        (
            "tip commit empty",
            true,
            |env, main, _| {
                std::fs::write(lose_object(env, main, "pernix"), "").unwrap();
            },
            GIT,
            put_back,
        ),
        (
            "tip commit missing",
            true,
            |env, main, _| {
                lose_object(env, main, "pernix");
            },
            GIT,
            put_back,
        ),
        (
            "root tree empty",
            true,
            |env, main, _| {
                std::fs::write(lose_object(env, main, "pernix^{tree}"), "").unwrap();
            },
            GIT,
            put_back,
        ),
        (
            "data index broken, data folder gone",
            true,
            |env, main, _| {
                std::fs::write(data_index(env, main), "junk").unwrap();
                std::fs::rename(main.join(".pernix"), main.join("../away")).unwrap();
            },
            "keep that index file, uncommitted changes may exist only in git objects that it names. Put the data folder back from the trash or a copy, and Pernix repairs the index",
            |_, main, _| std::fs::rename(main.join("../away"), main.join(".pernix")).unwrap(),
        ),
        (
            "merge-intent unreadable, branch moved",
            true,
            |env, main, _| {
                // A kill after the merge moved the branch, before the index followed.
                env.s.ok(main, &["fetch", "-q", "origin", "pernix"]);
                let args = ["worktree", "add", "-q", "--detach", "../merge", "pernix"];
                env.s.ok(main, &args);
                let dir = main.join("../merge");
                env.s.ok(&dir, &["merge", "-q", "-m", "m", "origin/pernix"]);
                let new = env.s.ok(&dir, &["rev-parse", "HEAD"]);
                env.s
                    .ok(main, &["update-ref", "refs/heads/pernix", new.trim_end()]);
                std::fs::write(main.join(".git/pernix/merge-intent"), b"\xff").unwrap();
            },
            "move it away",
            |_, main, _| {
                std::fs::remove_file(main.join(".git/pernix/merge-intent")).unwrap();
            },
        ),
        (
            "foreign branch on origin",
            false,
            |env, _, bare| {
                env.s.ok(bare, &["branch", "pernix", "main"]);
            },
            "if it holds a board, restore pernix.toml from its history and push it, else rename it on origin and run `git branch -dr origin/pernix` in this repo",
            |env, main, bare| {
                env.s.ok(bare, &["branch", "-m", "pernix", "moved"]);
                env.s.ok(main, &["branch", "-dr", "origin/pernix"]);
            },
        ),
        (
            "checked out elsewhere",
            true,
            |env, main, _| {
                env.s.ok(main, &["worktree", "move", ".pernix", "../other"]);
            },
            "commit its changes, then switch that worktree to another branch or remove it",
            |env, main, _| {
                env.s
                    .ok(&main.join("../other"), &["commit", "-qm", "changes"]);
                env.s.ok(main, &["worktree", "remove", "../other"]);
            },
        ),
        (
            "checked out elsewhere, locked, its folder gone",
            true,
            |env, main, _| {
                env.s.ok(main, &["worktree", "move", ".pernix", "../other"]);
                env.s.ok(main, &["worktree", "lock", "../other"]);
                std::fs::remove_dir_all(main.join("../other")).unwrap();
            },
            "run `git worktree unlock \"<path>\"` in this repo",
            |env, main, _| {
                env.s.ok(main, &["worktree", "unlock", "../other"]);
            },
        ),
        (
            "checked out in the main checkout",
            true,
            |env, main, _| {
                let dir = main.join(".pernix");
                env.s.ok(&dir, &["commit", "-qm", "changes"]);
                env.s.ok(main, &["worktree", "remove", ".pernix"]);
                env.s.ok(main, &["switch", "-q", "pernix"]);
            },
            "switch it to another branch",
            |env, main, _| {
                env.s.ok(main, &["switch", "-q", "main"]);
            },
        ),
        (
            "no identity",
            false,
            |env, main, _| {
                env.s
                    .ok(main, &["config", "--local", "--unset", "user.name"]);
            },
            "set both, pending writes are kept",
            |env, main, _| {
                env.s.ok(main, &["config", "--local", "user.name", "S"]);
                let args = ["config", "--local", "user.email", "s@example.invalid"];
                env.s.ok(main, &args);
            },
        ),
        (
            "bad schema marker, committed",
            true,
            |env, main, _| {
                let dir = main.join(".pernix");
                std::fs::write(dir.join("pernix.toml"), "junk\n").unwrap();
                env.s
                    .ok(&dir, &["commit", "-qm", "junk", "--", "pernix.toml"]);
            },
            MARKER,
            good_marker,
        ),
        (
            "schema marker gone",
            true,
            |_, main, _| std::fs::remove_file(main.join(".pernix/pernix.toml")).unwrap(),
            "restore it from the pernix branch",
            |env, main, _| {
                let args = ["checkout", "pernix", "--", "pernix.toml"];
                env.s.ok(&main.join(".pernix"), &args);
            },
        ),
    ];
    #[cfg(not(unix))]
    let _ = &mut cases; // only unix adds a case
    // File modes stop neither Windows nor root.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fn mode(file: &Path, mode: u32) {
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        let probe = Env::new();
        let file = probe.s.root.join("probe");
        std::fs::write(&file, "x").unwrap();
        mode(&file, 0);
        if std::fs::read(&file).is_err() {
            cases.push((
                "tip commit without permission",
                true,
                |env, main, _| mode(&object(env, main, "pernix"), 0),
                GIT,
                |env, main, _| mode(&object(env, main, "pernix"), 0o444),
            ));
            cases.push((
                "lock file without permission",
                false,
                |_, main, _| mode(&main.join(".git/refs/heads"), 0o555),
                GIT,
                |_, main, _| mode(&main.join(".git/refs/heads"), 0o755),
            ));
        }
    }
    // Each case starts from a copy of one of these two worlds (R7).
    let template = |opened: bool| {
        let env = Env::new();
        let bare = env.s.bare("remote.git");
        let seed = env.s.repo("seed");
        let url = bare.to_str().unwrap();
        env.s.ok(&seed, &["remote", "add", "origin", url]);
        env.s.ok(&seed, &["push", "-q", "origin", "main"]);
        let main = pending_root(&env, &bare, REPO).path;
        let now = env.clock.now();
        let task = |title| new_item(ItemType::Task, title);
        if opened {
            let mut a = env.core(&main, "data", "alice");
            a.set_push(REPO, true).unwrap();
            create(&mut a, "k1", task("pushed"));
            full_sync(&mut a, now);
            let mut b = env.core(&env.s.clone(&bare, "b"), "b-data", "alice");
            b.set_push(REPO, true).unwrap();
            create(&mut b, "k2", task("not fetched"));
            full_sync(&mut b, now);
            create(&mut a, "k3", task("not pushed"));
            a.commit_due(now, true);
            create(&mut a, "k4", task("not committed"));
        }
        env
    };
    let templates = [template(false), template(true)];
    let check = |&(cause, opened, break_it, step, follow): &(&str, bool, Act, &str, Act)| {
        let env = Env::copy_of(&templates[usize::from(opened)]);
        let bare = env.s.root.join("remote.git");
        let root = Root {
            orca_id: REPO.into(),
            name: "".into(),
            path: env.s.root.join(REPO),
            folder: false,
            remote: None,
        };
        let main = root.path.clone();
        let now = env.clock.now();
        let branch = || env.s.git(&main, &["rev-parse", "pernix"]).stdout;
        let open = || {
            let cfg = env.config(&env.s.root.join("data"));
            let mut core = Core::open(cfg, std::slice::from_ref(&root), 7);
            first_fetches(&mut core, env.clock.now());
            core
        };
        break_it(&env, &main, &bare);
        let tip = branch();
        let mut core = open();
        let closed = |core: &Core| match core.slots()[0].refusal() {
            CoreError::Closed(t) => t,
            e => panic!("{cause}: {e:?}"),
        };
        let why = closed(&core);
        // `<path>` in a step stands for the path the reason names.
        let path = why
            .split_once(" is checked out at ")
            .and_then(|(_, t)| t.split_once(" — "))
            .map_or("", |(p, _)| p);
        let step = step.replace("<path>", path);
        let end = match cause {
            "git busy" => format!(" — {step}"),
            _ => format!(" — {step}, then run `pernix repo sync {REPO}`"),
        };
        assert!(
            why.ends_with(&end) && !why.contains("retry"),
            "{cause}: {why}"
        );
        // The login alone changes nothing, and answers with the same text when it fails at once.
        if let Err(e) = core.bind_login(REPO, "alice", None) {
            assert!(
                matches!(&e, CoreError::StillClosed(_, t) if *t == why),
                "{cause}: {e:?}"
            );
        }
        first_fetches(&mut core, env.clock.now());
        assert_eq!(closed(&core), why, "{cause}");
        assert_eq!(branch(), tip, "{cause}: the login moved the data branch");
        follow(&env, &main, &bare);
        core.sync_job(REPO, now);
        assert_eq!(opens(&mut core, now), 1, "{cause}");
        let s = &core.slots()[0];
        assert!(s.repo.is_some(), "{cause}: {:?}", s.state);
        drop(core);
        let mut core = open();
        let s = &core.slots()[0];
        assert!(s.repo.is_some(), "{cause}, restarted: {:?}", s.state);
        if opened {
            full_sync(&mut core, now);
            let want = ["not committed", "not fetched", "not pushed", "pushed"];
            assert_eq!(titles(&core), want, "{cause}: board");
            let c = env.core(&env.s.clone(&bare, "c"), "c-data", "alice");
            assert_eq!(titles(&c), want, "{cause}: origin");
        }
    };
    for four in cases.chunks(4) {
        std::thread::scope(|s| {
            for case in four {
                s.spawn(|| check(case));
            }
        });
    }
}

/// Holds the store lock of the clone at `main`, as another pernixd would. `lock` waits for, and
/// `unlock` frees it despite, a git child of another test that inherited the file at its start.
fn hold_lock(main: &Path) -> std::fs::File {
    let dir = main.join(".git/pernix");
    std::fs::create_dir_all(&dir).unwrap();
    let f = std::fs::File::create(dir.join("lock")).unwrap();
    f.lock().unwrap();
    // Another pernixd writes its own pid: an own pid here would be waited for as a child's copy.
    std::fs::write(dir.join("lock.holder"), "pid=0 at=2026-01-01T00:00:00Z").unwrap();
    f
}

/// Every file under `dir` with its bytes.
fn files(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(files(&p));
        } else {
            out.insert(p.clone(), std::fs::read(&p).unwrap());
        }
    }
    out
}

/// it_432d0be173: the pauses between tries grow; a try that meets a lasting failure writes
/// nothing to the repo and is the last one; a late result changes nothing.
#[test]
fn lasting_failure_ends_the_tries_and_writes_nothing() {
    let env = Env::new();
    let root = named_root(&env, REPO, "", None);
    let main = root.path.clone();
    drop(env.core(&main, "data", "alice"));
    let lock = hold_lock(&main);
    let mut core = Core::open(env.config(&env.s.root.join("data")), &[root], 7);
    let mut now = env.clock.now();
    for pause in [5, 10, 20, 40, 80, 160, 300, 300] {
        let next = Millis(now.0 + pause * 1_000);
        assert_eq!(core.open_jobs(now).1, Some(next));
        now = next;
        assert_eq!(opens(&mut core, now), 1);
    }
    let reason = |core: &Core| match &core.slots()[0].state {
        RepoState::Unreadable { reason } => reason.clone(),
        s => panic!("{s:?}"),
    };
    assert!(reason(&core).contains("tries again by itself"));

    lock.unlock().unwrap();
    env.s
        .ok(&main, &["worktree", "move", ".pernix", "../other"]);
    let before = files(&main);
    now.0 += 300_000;
    let job = core.open_jobs(now).0.pop().unwrap();
    core.sync_job(REPO, now);
    assert!(core.open_jobs(now).0.is_empty(), "one open at a time");
    let e = core.bind_login(REPO, "bob", None).unwrap_err();
    assert!(matches!(e, CoreError::Pending(_)), "{e:?}");
    core.fold_open(&job.key, job.id, job.run(), now);
    assert_eq!(files(&main), before);
    let why = reason(&core);
    assert!(
        why.contains("is checked out at") && !why.contains("tries again by itself"),
        "{why}"
    );
    assert_eq!(opens(&mut core, now), 1, "asked for during the failed try");
    let (jobs, next) = core.open_jobs(Millis(i64::MAX));
    assert!(jobs.is_empty() && next.is_none());

    env.s
        .ok(&main, &["worktree", "move", "../other", ".pernix"]);
    core.fold_open(&job.key, job.id, job.run(), now);
    assert!(core.slots()[0].repo.is_none(), "late result");
    core.sync_job(REPO, now);
    let job = core.open_jobs(now).0.pop().unwrap();
    core.sync_job(REPO, now);
    core.fold_open(&job.key, job.id, job.run(), now);
    assert_eq!(core.slots()[0].login(), Some("alice"));
    assert_eq!(opens(&mut core, Millis(i64::MAX)), 0, "it is open");
}

/// it_432d0be173: a new try binds the login as the open that failed would have: by owner match
/// with the push held, or the login of `repo login`.
#[test]
fn new_try_keeps_the_kind_of_bind() {
    let env = Env::new();
    let data = env.s.root.join("data");
    let roots = owned_roots(&env, &data, &["auto", "hand"]);
    let locks: Vec<_> = roots.iter().map(|r| hold_lock(&r.path)).collect();
    let mut core = Core::open(env.config(&data), &roots, 7);
    let e = core
        .bind_login("hand", "dave", Some("mac-00ff"))
        .unwrap_err();
    assert!(
        matches!(&e, CoreError::StillClosed(_, t) if t.contains("tries again by itself")),
        "{e:?}"
    );
    locks.iter().for_each(|l| l.unlock().unwrap());
    let later = Millis(env.clock.now().0 + 5_000);
    assert_eq!(opens(&mut core, later), 2);
    let s = core.slots();
    assert_eq!((s[0].login(), s[1].login()), (Some("alice"), Some("dave")));
    assert_eq!(s[1].machine().unwrap().as_str(), "mac-00ff");
    assert!(s[0].repo.as_ref().unwrap().push_held());
    assert_eq!(git_cfg(&env, &roots[0].path, "pernix.bind"), "auto");
    assert_eq!(git_cfg(&env, &roots[1].path, "pernix.bind"), "manual");
}

/// it_dd45ee26dc: `repo login` on a folder says it is not a git checkout, not that a login is
/// missing.
#[test]
fn login_on_a_folder_says_it_is_not_git() {
    let env = Env::new();
    let root = Root {
        orca_id: "notes".into(),
        name: "".into(),
        path: env.s.root.join("notes"),
        folder: true,
        remote: None,
    };
    std::fs::create_dir_all(&root.path).unwrap();
    let mut core = Core::open(env.config(&env.s.root.join("data")), &[root], 7);
    let e = core.bind_login("notes", "alice", None).unwrap_err();
    assert!(
        matches!(&e, CoreError::StillClosed(StoreError::NotARepo { .. }, t)
            if **t == *"repo notes: is not a git checkout, so pernix does not open it"),
        "{e:?}"
    );
}

/// R4.1: a failed first fetch opens the repo as `fetch-failing`.
#[test]
fn failed_first_fetch_opens_fetch_failing() {
    let env = Env::new();
    let bare = seeded_remote(&env);
    let root = pending_root(&env, &bare, REPO);
    let mut core = Core::open(env.config(&env.s.root.join("data")), &[root], 7);
    let (job, key) = core.first_jobs().pop().unwrap();
    std::fs::remove_dir_all(&bare).unwrap();
    core.fold_first(&key, job.run(), env.clock.now());
    let s = &core.slots()[0];
    assert!(s.repo.is_some() && s.opening.is_none());
    assert!(
        matches!(s.state, RepoState::FetchFailing { .. }),
        "{:?}",
        s.state
    );
    assert!(!s.flight.fetch);
    create(&mut core, "c1", new_item(ItemType::Task, "Offline"));
}

/// R4.4: a failed first fetch whose finish also fails is `unreadable` and reports both errors.
#[test]
fn failed_first_fetch_and_finish_reports_both() {
    let env = Env::new();
    let bare = seeded_remote(&env);
    let root = pending_root(&env, &bare, REPO);
    let main = root.path.clone();
    let mut core = Core::open(env.config(&env.s.root.join("data")), &[root], 7);
    let (job, key) = core.first_jobs().pop().unwrap();
    std::fs::remove_dir_all(&bare).unwrap();
    let r = job.run();
    // A non-empty directory at `refs/heads/pernix` fails the branch write in `finish`.
    let block = main.join(".git/refs/heads/pernix");
    std::fs::create_dir_all(&block).unwrap();
    std::fs::write(
        block.join("x"),
        "0000000000000000000000000000000000000000\n",
    )
    .unwrap();
    assert_eq!(core.own_logins(), [Box::from("alice")]);
    core.fold_first(&key, r, env.clock.now());
    let s = &core.slots()[0];
    assert!(s.repo.is_none() && s.opening.is_none());
    assert!(
        matches!(s.state, RepoState::Unreadable { .. }),
        "{:?}",
        s.state
    );
    assert_eq!(s.reports.iter().count(), 2, "{:?}", s.reports);
    assert!(!s.flight.fetch);
    assert!(
        !core.own_logins().iter().any(|l| &**l == "alice"),
        "{:?}",
        core.own_logins()
    );
}

#[test]
fn rescan_keeps_seals_verified() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (id, _) = create(&mut core, "c1", new_item(ItemType::Task, "Gone"));
    let abandon = CommandKind::Move(MoveArgs {
        to: Status::Abandoned,
        reason: Some("not needed".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    human(&mut core, id, "m1", abandon).unwrap();
    core.commit_due(env.clock.now(), true);
    core.verify_seals();
    assert_eq!(item(&mut core, id, &Actor::Human)["seal"], "match");
    core.set_logins(&["bob".into()]).unwrap();
    assert_eq!(item(&mut core, id, &Actor::Human)["seal"], "match");
}

#[test]
fn set_push_reports_effective_policy() {
    let env = Env::new();
    let main = env.s.repo("r");
    let url = "https://github.com/alice/r.git";
    env.s.ok(&main, &["remote", "add", "origin", url]);
    let mut core = env.core(&main, "data", "alice");
    // DefaultPolicy: a GitHub remote the login owns pushes; `off` wins (2026-12-05 ruling).
    assert!(core.slots()[0].repo.as_ref().unwrap().push_ok());
    assert!(!core.set_push(REPO, false).unwrap());
    assert!(core.set_push(REPO, true).unwrap());
}

#[test]
fn status_orca_times_are_epoch_ms() {
    use pernix_engine::orca::Published;
    use pernix_model::wire::{DaemonInfo, UiState};

    let env = Env::new();
    let main = env.s.repo("r");
    let core = env.core(&main, "data", "alice");
    let reader = pernix_orca::Reader::new(env.config(&env.s.root.join("data")).orca);
    let mut orca = Published::of(&reader, pernix_orca::Sections::EMPTY, None, 0);
    // TestClock: mono 0 is now.
    orca.state = pernix_orca::OrcaState::Unavailable {
        reason: pernix_orca::Reason::Unreachable,
        since: 0,
        last_good_read: Some(0),
    };
    let daemon = DaemonInfo {
        version: "0",
        build: "dev",
        uptime_ms: 0,
        ui_addr: "127.0.0.1:0",
        ui: UiState::Ok,
        cli_socket: "s",
        starts_at_login: None,
        orca_install_dir: None,
        watch_journal: None,
        read_marks: None,
        web: None,
        host: None,
        listen: Vec::new(),
    };
    let mut buf = String::new();
    let v = serde_json::to_value(pernix_engine::status::build(
        &core, &orca, daemon, None, &mut buf,
    ))
    .unwrap();
    let now = env.clock.now().0;
    assert_eq!(v["orca"]["lastGoodRead"], now, "{v}");
    assert_eq!(v["orca"]["state"]["unavailable"]["since"], now, "{v}");
}

/// The state's read time moves only when the state changes; the newest section read is the real
/// last good read, and the wire's `lastRead` / `lastGoodRead` follow it.
#[test]
fn status_orca_last_read_is_the_newest_section_read() {
    use pernix_engine::orca::Published;
    use pernix_model::wire::{DaemonInfo, UiState};

    let env = Env::new();
    let main = env.s.repo("r");
    let core = env.core(&main, "data", "alice");
    let reader = pernix_orca::Reader::new(env.config(&env.s.root.join("data")).orca);
    let mut orca = Published::of(&reader, pernix_orca::Sections::EMPTY, None, 0);
    env.clock.1.store(600_000, Ordering::Relaxed);
    // Derived at mono 0, sections read since; the terminals section 1 s ago.
    orca.state = pernix_orca::OrcaState::Degraded {
        app_version: "1.4.285".into(),
        protocol: Some(3),
        cli: Box::new([]),
        off: Box::new([]),
        partial: Box::new([(
            pernix_orca::Method::TerminalList,
            pernix_orca::Partial {
                shown: 5,
                total: Some(40),
                truncated: true,
                omitted_hosts: 2,
            },
        )]),
        unread_hosts: 2,
        last_read: 0,
    };
    orca.fresh[1].store(599_000, Ordering::Release);
    let daemon = DaemonInfo {
        version: "0",
        build: "dev",
        uptime_ms: 0,
        ui_addr: "127.0.0.1:0",
        ui: UiState::Ok,
        cli_socket: "s",
        starts_at_login: None,
        orca_install_dir: None,
        watch_journal: None,
        read_marks: None,
        web: None,
        host: None,
        listen: Vec::new(),
    };
    let mut buf = String::new();
    let v = serde_json::to_value(pernix_engine::status::build(
        &core, &orca, daemon, None, &mut buf,
    ))
    .unwrap();
    let want = env.clock.now().0 - 1_000;
    assert_eq!(v["orca"]["lastGoodRead"], want, "{v}");
    assert_eq!(v["orca"]["state"]["degraded"]["lastRead"], want, "{v}");
    // R8.4: a cut list carries `shown` and `total`; hosts not read are counted.
    assert_eq!(
        v["orca"]["state"]["degraded"]["partial"],
        serde_json::json!([{ "method": "terminal-list", "reason": "partial", "shown": 5, "total": 40 }]),
        "{v}"
    );
    assert_eq!(v["orca"]["state"]["degraded"]["unreadHosts"], 2, "{v}");
}

#[test]
fn sched_next_skips_parked_ops() {
    use pernix_engine::sched::next;
    let env = Env::new();
    let main = env.s.repo("r");
    let core = env.core(&main, "data", "alice");
    let now = env.clock.now();
    let first = next(core.slots(), now, &[]).unwrap();
    let second = next(core.slots(), now, &[first]).unwrap();
    assert_ne!(first, second);
    // No origin, nothing to commit: fetch and sweep were all that was due.
    assert_eq!(next(core.slots(), now, &[first, second]), None);
}

#[test]
fn bind_login_rescans_when_the_machine_write_fails() {
    pernix_store::seam_short_busy_ladder();
    let env = Env::new();
    let main = env.s.repo("r");
    let mut first = env.core(&main, "data1", "alice");
    create(&mut first, "c1", new_item(ItemType::Task, "Kept"));
    drop(first);
    // Unreadable at open, so `bind_login` reopens the slot.
    let away = env.s.root.join("away");
    std::fs::rename(&main, &away).unwrap();
    let root = Root {
        orca_id: REPO.into(),
        name: "".into(),
        path: main.clone(),
        folder: false,
        remote: None,
    };
    let mut core = Core::open(env.config(&env.s.root.join("data2")), &[root], 7);
    assert!(core.slots()[0].repo.is_none());
    std::fs::rename(&away, &main).unwrap();
    // A held config lock fails only the `pernix.machine` write (`pernix.user` is already set).
    std::fs::write(main.join(".git/config.lock"), "").unwrap();
    assert!(core.bind_login(REPO, "alice", Some("mac-00ff")).is_err());
    assert!(core.slots()[0].repo.is_some());
    let b = board(&core);
    assert_eq!(b["entries"].as_array().map(Vec::len), Some(1), "{b}");
}

/// Review 2 F1: restoring a tampered status refreshes dependents like a merged status change.
#[test]
fn restore_refreshes_dependents() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let (x, _) = create(&mut core, "c1", new_item(ItemType::Task, "Dep"));
    let (y, _) = create(&mut core, "c2", new_item(ItemType::Task, "Waits"));
    let dep = CommandKind::AddDependency {
        target: x,
        until: Until::Start,
    };
    human(&mut core, y, "d1", dep).unwrap();
    let abandon = CommandKind::Move(MoveArgs {
        to: Status::Abandoned,
        reason: Some("gone".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    human(&mut core, x, "m1", abandon).unwrap();
    core.commit_due(env.clock.now(), true);
    let flags = |core: &mut Core| item(core, y, &Actor::Human)["flags"].to_string();
    let sealed = flags(&mut core);
    assert!(sealed.contains("true"), "{sealed}");
    drop(core);
    // A hand commit moves X back to draft; Y no longer waits on an abandoned dep.
    let data = main.join(".pernix");
    let md = data.join(format!("alice/items/{x}/item.md"));
    let text = std::fs::read_to_string(&md).unwrap();
    assert!(text.contains("\nstatus: abandoned\n"), "{text}");
    std::fs::write(
        &md,
        text.replace("\nstatus: abandoned\n", "\nstatus: draft\n"),
    )
    .unwrap();
    env.s.ok(&data, &["commit", "-qam", "tamper"]);
    let mut core = env.core(&main, "data", "alice");
    assert!(!flags(&mut core).contains("true"), "{}", flags(&mut core));
    core.restore(x).unwrap();
    assert_eq!(flags(&mut core), sealed);
}

const HEAD: &str = "0404040404040404040404040404040404040404";

/// Core over a `github.com/o/r` repo with `gh` as the CI port, one item taken to PR #7 at `HEAD`.
fn ci_core(env: &Env, gh: &Arc<Scripted>) -> (Core, ItemId) {
    let main = env.s.repo("r");
    let mut cfg = env.config(&env.s.root.join("data"));
    cfg.github = Arc::clone(gh) as Arc<dyn GitHub>;
    let root = Root {
        orca_id: REPO.into(),
        name: "".into(),
        path: main,
        folder: false,
        remote: Some("github.com/o/r".into()),
    };
    let mut core = Core::open(cfg, &[root], 7);
    if core.slots()[0].state == RepoState::NeedsLogin {
        core.bind_login(REPO, "alice", None).unwrap();
    }
    // QA is skipped by declaration, so `set-skips` below leaves the Qa bit as it is (R4.4).
    let mut c = new_item(ItemType::Task, "CI");
    c.needs_qa = Some(false);
    let (id, _) = create(&mut core, "c1", c);
    let h = "term_a1";
    let steps = [
        (
            false,
            serde_json::json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        (
            false,
            serde_json::json!({"kind": "set-skips", "skips": ["code-review", "qa"], "reason": "test"}),
        ),
        (
            false,
            serde_json::json!({"kind": "move", "to": "planned", "reason": null, "quote": null, "supersededBy": null, "pr": null}),
        ),
        (
            false,
            serde_json::json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
            "dispatch": "ctx_00000000000a", "task": "task_00000000000a", "worktree": "/wt/a1",
            "actor": {"handle": h, "agent": "claude", "model": "opus-5", "foreman": false}}}}),
        ),
        (
            true,
            serde_json::json!({"kind": "record-branch", "branch": "feat/ci"}),
        ),
        (
            true,
            serde_json::json!({"kind": "record-push", "sha": HEAD}),
        ),
        (
            true,
            serde_json::json!({"kind": "move", "to": "pr", "reason": null, "quote": null, "supersededBy": null, "pr": 7}),
        ),
    ];
    for (n, (by_agent, kind)) in steps.into_iter().enumerate() {
        let (who, ch) = if by_agent {
            (agent(h), Channel::CliTerminal)
        } else {
            (Actor::Human, Channel::Ui)
        };
        let kind = serde_json::from_value(kind).unwrap();
        run(&mut core, id, &format!("p{n}"), kind, &who, ch)
            .unwrap_or_else(|e| panic!("to pr step {n}: {e:?}"));
    }
    (core, id)
}

/// One completed required check `build` with `conclusion` on `HEAD`.
fn gh_reply(conclusion: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"data": {
        "rateLimit": {"limit": 5000, "remaining": 4990, "resetAt": "2026-11-25T16:00:00Z"},
        "i0": {
            "pullRequest": {"state": "OPEN", "headRefOid": HEAD},
            "object": {"statusCheckRollup": {"contexts": {"nodes": [{
                "__typename": "CheckRun", "name": "build", "status": "COMPLETED",
                "conclusion": conclusion,
                "detailsUrl": "https://github.com/o/r/actions/runs/1/job/11",
                "startedAt": "2026-11-25T15:00:00Z", "completedAt": "2026-11-25T15:05:00Z",
                "isRequired": true,
                "checkSuite": {"workflowRun": {"url": "https://github.com/o/r/actions/runs/1"}}
            }]}}}
        }
    }}))
    .unwrap()
}

/// Advances past the next due CI round and folds `conclusion` for it.
fn ci_round(env: &Env, core: &mut Core, gh: &Scripted, conclusion: &str) {
    let due = core.ci_due().expect("a round is due");
    env.clock
        .0
        .store(due.0.max(env.clock.now().0), Ordering::Relaxed);
    let now = env.clock.now();
    let job = core.ci_job(now).expect("ci job");
    gh.push("alice", Ok(gh_reply(conclusion)));
    core.fold_ci(job.run(&AtomicBool::new(false)), now);
}

/// Idem keys of the recorder's `pr-ci` events, in order.
fn ci_keys(core: &Core) -> Vec<String> {
    log_frames(core)
        .iter()
        .filter_map(|f| {
            let at = f.find(r#""key":"ci-"#)? + r#""key":""#.len();
            Some(f[at..].split('"').next()?.to_owned())
        })
        .collect()
}

#[test]
fn fresh_idem_key_per_record() {
    let env = Env::new();
    let gh = Arc::new(Scripted::default());
    let (mut core, _) = ci_core(&env, &gh);
    assert!(ci_keys(&core).is_empty());
    ci_round(&env, &mut core, &gh, "FAILURE");
    ci_round(&env, &mut core, &gh, "SUCCESS");
    let keys = ci_keys(&core);
    assert_eq!(keys.len(), 2, "{keys:?}");
    for k in &keys {
        let hex = k.strip_prefix("ci-").unwrap();
        assert!(
            hex.len() == 16 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            "{k}"
        );
    }
    assert_ne!(keys[0], keys[1]);
    assert_eq!(gh.calls().len(), 2);
}

#[test]
fn fold_refused_record_dropped() {
    let env = Env::new();
    let gh = Arc::new(Scripted::default());
    let (mut core, id) = ci_core(&env, &gh);
    let due = core.ci_due().unwrap();
    env.clock.0.store(due.0, Ordering::Relaxed);
    let now = env.clock.now();
    let job = core.ci_job(now).unwrap();
    gh.push("alice", Ok(gh_reply("FAILURE")));
    let done = job.run(&AtomicBool::new(false));
    // The head moves on disk behind Core's back after the round's plan is fixed: the record is stale-head.
    let new = "0505050505050505050505050505050505050505";
    let md = core.slots()[0]
        .path
        .join(format!(".pernix/alice/items/{id}/item.md"));
    let text = std::fs::read_to_string(&md).unwrap();
    assert!(text.contains(HEAD), "{text}");
    std::fs::write(&md, text.replace(HEAD, new)).unwrap();
    let draws = env.ent.n.load(Ordering::Relaxed);
    let before = log_len(&core);
    core.fold_ci(done, now);
    // Refused by the rules, not skipped: the jitter draws 1 chunk and `ci_key` 2; only `command` reaching the rules draws more.
    assert!(env.ent.n.load(Ordering::Relaxed) - draws > 3);
    // Dropped: nothing written, no retry before the next D6 poll.
    assert_eq!(log_len(&core), before);
    assert!(ci_keys(&core).is_empty());
    assert!(core.ci_due().unwrap() > now);
    assert!(core.ci_job(now).is_none());
}

#[test]
fn ci_targets_follow_roots_and_logins() {
    let env = Env::new();
    let gh = Arc::new(Scripted::default());
    let (mut core, _) = ci_core(&env, &gh);
    let r = core.slots()[0].path.clone();
    let root = |orca_id: &str, path: PathBuf, remote: Option<&str>| Root {
        orca_id: orca_id.into(),
        name: "".into(),
        path,
        folder: false,
        remote: remote.map(Into::into),
    };
    let ci = root(REPO, r.clone(), Some("github.com/o/r"));
    let other = root("o2", env.s.repo("r2"), None);
    assert!(core.ci_status(0).is_some());
    // Reordered: the item's slot moves to 1 and its round reads slot 1's remote.
    core.set_roots(&[other, ci.clone()]);
    assert!(core.ci_status(0).is_none());
    assert!(core.ci_status(1).is_some());
    // Read live: the new roots resync, so `ci_keys` has no replay from before them.
    let mut live = core.log().subscribe();
    ci_round(&env, &mut core, &gh, "FAILURE");
    let frame = String::from_utf8(live.try_recv().unwrap().frame.to_vec()).unwrap();
    assert!(frame.contains(r#""key":"ci-"#), "{frame}");
    // The first slot removed: back to slot 0.
    core.set_roots(std::slice::from_ref(&ci));
    assert!(core.ci_status(0).is_some());
    drop(core);
    // The clone rebound to bob with a fresh data dir: alice's item is not own until alice is listed.
    env.s.ok(&r, &["config", "pernix.user", "bob"]);
    let mut cfg = env.config(&env.s.root.join("data2"));
    cfg.github = Arc::clone(&gh) as Arc<dyn GitHub>;
    let mut core = Core::open(cfg, &[ci], 7);
    assert_eq!(core.own_logins(), [Box::from("bob")]);
    assert!(core.ci_due().is_none());
    core.set_logins(&["alice".into()]).unwrap();
    assert!(core.ci_due().is_some());
    assert!(core.ci_status(0).is_some());
    core.set_logins(&[]).unwrap();
    assert!(core.ci_due().is_none());
    assert!(core.ci_status(0).is_none());
}

// ---- start lease (D12, R5.5, R5.8, R5.9) and identity fill (C7) ----

fn foreman(h: &str) -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle(h).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5.5").unwrap()),
        foreman: true,
    })
}

/// A Planned one-off with a matrix agent and model.
fn planned(core: &mut Core, k: &str) -> ItemId {
    let mut c = new_item(ItemType::Task, "Lease");
    c.needs_qa = Some(true);
    let (id, _) = create(core, k, c);
    for (n, kind) in [
        serde_json::json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        serde_json::json!({"kind": "move", "to": "planned", "reason": null, "quote": null, "supersededBy": null, "pr": null}),
    ]
    .into_iter()
    .enumerate()
    {
        human(core, id, &format!("{k}p{n}"), serde_json::from_value(kind).unwrap()).unwrap();
    }
    id
}

fn start_cmd(k: &str, dispatch: &str, worker: &str) -> Command {
    start_cmd_model(k, dispatch, worker, "opus-5.5")
}

fn start_cmd_model(k: &str, dispatch: &str, worker: &str, model: &str) -> Command {
    let kind = serde_json::json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": dispatch, "task": "task_00000000000a", "worktree": "/wt/a1",
        "actor": {"handle": worker, "agent": "claude", "model": model, "foreman": false}}}});
    Command {
        key: key(k),
        kind: serde_json::from_value(kind).unwrap(),
    }
}

fn leased(
    core: &mut Core,
    id: ItemId,
    cmd: Command,
    actor: &Actor,
    lease: Option<&str>,
) -> Result<(), CoreError> {
    let mut out = Vec::new();
    core.command_leased(
        id,
        cmd,
        actor,
        Channel::CliTerminal,
        lease,
        &mut render(),
        &mut out,
    )
}

fn assignment_open<T: std::fmt::Debug>(r: &Result<T, CoreError>) {
    assert!(
        matches!(r, Err(CoreError::Rule(RuleError::AssignmentOpen))),
        "{r:?}"
    );
}

#[test]
fn start_lease_blocks_second_start() {
    let env = Env::new();
    let mut core = env.core(&env.s.repo("r"), "data", "alice");
    let id = planned(&mut core, "l1");
    let (f, g) = (foreman("term_f1"), foreman("term_b2"));
    let hf = parse_handle("term_f1").unwrap();
    let token = core.lease_take(id, &hf).unwrap();
    assert_eq!(token.len(), 16);
    // A second check and a commands-route Start by another caller are both refused.
    assignment_open(&core.lease_take(id, &parse_handle("term_b2").unwrap()));
    let mut out = Vec::new();
    assignment_open(&core.command(
        id,
        start_cmd("s1", "ctx_00000000000b", "term_c2"),
        &g,
        Channel::CliTerminal,
        &mut render(),
        &mut out,
    ));
    assignment_open(&leased(
        &mut core,
        id,
        start_cmd("s2", "ctx_00000000000b", "term_c2"),
        &g,
        Some("0000000000000000"),
    ));
    // The holder records with its token; the lease is released after the command.
    leased(
        &mut core,
        id,
        start_cmd("s3", "ctx_00000000000a", "term_c1"),
        &f,
        Some(&token),
    )
    .unwrap();
    assert_eq!(item(&mut core, id, &Actor::Human)["status"], "in-progress");
    core.lease_take(id, &parse_handle("term_b2").unwrap())
        .unwrap();
}

#[test]
fn start_lease_expires() {
    let env = Env::new();
    let mut core = env.core(&env.s.repo("r"), "data", "alice");
    let id = planned(&mut core, "l1");
    let (hf, hg) = (
        parse_handle("term_f1").unwrap(),
        parse_handle("term_b2").unwrap(),
    );
    core.lease_take(id, &hf).unwrap();
    env.clock.0.fetch_add(
        i64::try_from(pernix_engine::lease::START_LEASE.as_millis()).unwrap() - 1,
        Ordering::Relaxed,
    );
    assignment_open(&core.lease_take(id, &hg));
    env.clock.0.fetch_add(1, Ordering::Relaxed);
    core.lease_take(id, &hg).unwrap();
    // Release by holder and by token; an unknown or expired lease is a no-op.
    core.lease_release(id, pernix_engine::lease::LeaseRef::Holder(&hf));
    assignment_open(&core.lease_take(id, &hf));
    core.lease_release(id, pernix_engine::lease::LeaseRef::Holder(&hg));
    let t = core.lease_take(id, &hf).unwrap();
    core.lease_release(
        id,
        pernix_engine::lease::LeaseRef::Token("ffffffffffffffff"),
    );
    assignment_open(&core.lease_take(id, &hg));
    core.lease_release(id, pernix_engine::lease::LeaseRef::Token(&t));
    core.lease_take(id, &hg).unwrap();
}

#[test]
fn lease_freed_after_holder_crash() {
    let env = Env::new();
    let mut core = env.core(&env.s.repo("r"), "data", "alice");
    let id = planned(&mut core, "l1");
    let g = foreman("term_b2");
    // The holder's CLI dies after the check: no record, no abort.
    core.lease_take(id, &parse_handle("term_f1").unwrap())
        .unwrap();
    assignment_open(&leased(
        &mut core,
        id,
        start_cmd("s1", "ctx_00000000000b", "term_c2"),
        &g,
        None,
    ));
    assert_eq!(item(&mut core, id, &Actor::Human)["status"], "planned");
    env.clock.0.fetch_add(
        i64::try_from(pernix_engine::lease::START_LEASE.as_millis()).unwrap(),
        Ordering::Relaxed,
    );
    leased(
        &mut core,
        id,
        start_cmd("s2", "ctx_00000000000b", "term_c2"),
        &g,
        None,
    )
    .unwrap();
    assert_eq!(item(&mut core, id, &Actor::Human)["status"], "in-progress");
}

#[test]
fn identity_from_open_record() {
    let env = Env::new();
    let mut core = env.core(&env.s.repo("r"), "data", "alice");
    let id = planned(&mut core, "l1");
    assert_eq!(core.assignee_identity("term_c1"), None);
    // A commands-route Start may name a model other than the item's: the record wins.
    leased(
        &mut core,
        id,
        start_cmd_model("s1", "ctx_00000000000a", "term_c1", "sonnet-5.5"),
        &foreman("term_f1"),
        None,
    )
    .unwrap();
    assert_eq!(item(&mut core, id, &Actor::Human)["model"], "opus-5.5");
    let (a, m) = core.assignee_identity("term_c1").unwrap();
    assert_eq!((a.as_str(), m.unwrap().as_str()), ("claude", "sonnet-5.5"));
    assert_eq!(core.assignee_identity("term_f1"), None);
    // Ended: no longer the assignee.
    human(
        &mut core,
        id,
        "e1",
        serde_json::from_value(
            serde_json::json!({"kind": "end-assignment", "reason": "done", "cause": null}),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(core.assignee_identity("term_c1"), None);
}

#[test]
fn start_commit_releases_lease_on_any_path() {
    let env = Env::new();
    let mut core = env.core(&env.s.repo("r"), "data", "alice");
    let id = planned(&mut core, "l1");
    let f = foreman("term_f1");
    core.lease_take(id, &parse_handle("term_f1").unwrap())
        .unwrap();
    // The holder starts through the plain commands route, not `command_leased`.
    let mut out = Vec::new();
    core.command(
        id,
        start_cmd("s1", "ctx_00000000000a", "term_c1"),
        &f,
        Channel::CliTerminal,
        &mut render(),
        &mut out,
    )
    .unwrap();
    core.lease_take(id, &parse_handle("term_b2").unwrap())
        .unwrap();
}

/// R3.8: a pending request shows in the item view and raises `waiting: foreman`; cancel clears both.
#[test]
fn pending_request_in_view_and_flags() {
    let env = Env::new();
    let mut core = env.core(&env.s.repo("r"), "data", "alice");
    let id = planned(&mut core, "q1");
    env.tick();
    let at = env.clock.now().0;
    run(
        &mut core,
        id,
        "rq",
        CommandKind::RequestStart,
        &foreman("term_f1"),
        Channel::CliTerminal,
    )
    .unwrap();
    let foreman_flag = |v: &Value| {
        v["flags"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["kind"] == "waiting-foreman")
            .cloned()
    };
    let v = item(&mut core, id, &Actor::Human);
    let by = v["history"].as_array().unwrap().last().unwrap()["actor"].clone();
    assert_eq!(
        v["startRequest"],
        serde_json::json!({"by": by, "at": at, "restart": false})
    );
    assert_eq!(
        foreman_flag(&v),
        Some(
            serde_json::json!({"kind": "waiting-foreman", "reason": "start-requested", "raisedAt": at})
        )
    );
    env.tick();
    human(
        &mut core,
        id,
        "cx",
        CommandKind::CancelStartRequest { reason: None },
    )
    .unwrap();
    let v = item(&mut core, id, &Actor::Human);
    assert_eq!(v.get("startRequest"), None);
    assert_eq!(foreman_flag(&v), None);
}

/// Planned item whose open record is held by `h` (dispatch `ctx`).
fn held(core: &mut Core, k: &str, h: &str, ctx: &str) -> ItemId {
    let mut c = new_item(ItemType::Task, "Held");
    c.needs_qa = Some(true);
    let (id, _) = create(core, k, c);
    let steps = [
        serde_json::json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        serde_json::json!({"kind": "move", "to": "planned", "reason": null, "quote": null, "supersededBy": null, "pr": null}),
        serde_json::json!({"kind": "start", "capacityOverride": "test", "assignee": {"agent": {
            "dispatch": ctx, "task": "task_00000000000a", "worktree": "/wt/a1",
            "actor": {"handle": h, "agent": "claude", "model": "opus-5", "foreman": false}}}}),
    ];
    for (n, kind) in steps.into_iter().enumerate() {
        human(
            core,
            id,
            &format!("{k}h{n}"),
            serde_json::from_value(kind).unwrap(),
        )
        .unwrap_or_else(|e| panic!("held step {n}: {e:?}"));
    }
    id
}

fn status_json(core: &Core, orca: &pernix_engine::orca::Published) -> Value {
    let daemon = pernix_model::wire::DaemonInfo {
        version: "0",
        build: "dev",
        uptime_ms: 0,
        ui_addr: "127.0.0.1:0",
        ui: pernix_model::wire::UiState::Ok,
        cli_socket: "s",
        starts_at_login: None,
        orca_install_dir: None,
        watch_journal: None,
        read_marks: None,
        web: None,
        host: None,
        listen: Vec::new(),
    };
    let mut buf = String::new();
    serde_json::to_value(pernix_engine::status::build(
        core, orca, daemon, None, &mut buf,
    ))
    .unwrap()
}

/// R8.3: distinct open-record handles Orca lists; absent when Orca is unavailable.
#[test]
fn terminals_with_items_counts_open_handles() {
    use pernix_engine::orca::Published;
    use pernix_engine::verify::TermIndex;
    use pernix_orca::snapshot::Terminal;

    let env = Env::new();
    let mut core = env.core(&env.s.repo("r"), "data", "alice");
    held(&mut core, "t1", "term_a1", "ctx_00000000000a");
    held(&mut core, "t2", "term_a1", "ctx_00000000000b");
    held(&mut core, "t3", "term_b2", "ctx_00000000000c");
    held(&mut core, "t4", "term_c3", "ctx_00000000000d");
    let reader = pernix_orca::Reader::new(env.config(&env.s.root.join("data")).orca);
    let mut orca = Published::of(&reader, pernix_orca::Sections::EMPTY, None, 0);
    assert!(
        status_json(&core, &orca)["orca"]
            .get("terminalsWithItems")
            .is_none()
    );
    let term = |h: &str| Terminal {
        handle: h.into(),
        tab_id: "tab".into(),
        leaf_id: "leaf".into(),
        pane_key: format!("pane-{h}").into(),
        pty_id: None,
        recorded_pane_key: None,
        worktree_id: "wt1".into(),
        agent_identity: None,
        connected: true,
        writable: true,
        orphaned: false,
        last_output_at: None,
        incarnation: None,
    };
    // term_c3 holds an item but Orca does not list it; term_z9 is listed but holds nothing.
    let mut snap = pernix_orca::Snapshot::empty();
    snap.terminals.rows = vec![term("term_a1"), term("term_b2"), term("term_z9")].into();
    orca.terms = Arc::new(TermIndex::build(&snap.terminals.rows, &[], &[]));
    orca.snap = Arc::new(snap);
    orca.state = pernix_orca::OrcaState::Connected {
        app_version: "1.4.278".into(),
        runtime_id: "rt".into(),
        protocol: Some(1),
        unread_hosts: 0,
        last_read: 0,
    };
    let v = status_json(&core, &orca);
    assert_eq!(v["orca"]["terminalsWithItems"], 2, "{v}");
    assert_eq!(v["orca"]["terminals"], 3, "{v}");
}

/// R8.4: `pushedAt` is the latest push of `lastPushed` in the record, not the first.
#[test]
fn pushed_at_from_history() {
    let env = Env::new();
    let mut core = env.core(&env.s.repo("r"), "data", "alice");
    let h = "term_a1";
    let id = held(&mut core, "p", h, "ctx_00000000000a");
    let a = |core: &mut Core| item(core, id, &Actor::Human)["assignments"][0].clone();
    assert!(a(&mut core).get("pushedAt").is_none(), "{}", a(&mut core));
    let by = |core: &mut Core, k: &str, kind: Value| {
        let kind = serde_json::from_value(kind).unwrap();
        run(core, id, k, kind, &agent(h), Channel::CliTerminal).unwrap();
    };
    by(
        &mut core,
        "b",
        serde_json::json!({"kind": "record-branch", "branch": "feat/p"}),
    );
    let other = "0505050505050505050505050505050505050505";
    let mut at = Vec::new();
    for (n, sha) in [HEAD, other, HEAD].into_iter().enumerate() {
        env.tick();
        at.push(env.clock.now().0);
        by(
            &mut core,
            &format!("s{n}"),
            serde_json::json!({"kind": "record-push", "sha": sha}),
        );
    }
    let v = a(&mut core);
    assert_eq!(v["lastPushed"], HEAD, "{v}");
    assert_eq!(v["pushedAt"], at[2], "{v}");
    assert_ne!(at[0], at[2]);
}

// ---- repo names and automatic login binding (2026-12-04 ruling) ----

fn named_root(env: &Env, id: &str, name: &str, remote: Option<&str>) -> Root {
    Root {
        orca_id: id.into(),
        name: name.into(),
        path: env.s.repo(id),
        folder: false,
        remote: remote.map(Into::into),
    }
}

/// A repo argument is the Orca id, else the one repo with that name.
#[test]
fn repo_args_accept_a_unique_name() {
    let env = Env::new();
    let roots = [
        named_root(&env, "ra", "alpha", None),
        named_root(&env, "rb", "dup", None),
        named_root(&env, "rc", "dup", None),
        named_root(&env, "rd", "ra", None),
    ];
    let mut core = Core::open(env.config(&env.s.root.join("data")), &roots, 7);
    for r in ["alpha", "rb", "rc", "rd"] {
        core.bind_login(r, "alice", None).unwrap();
    }
    assert_eq!(core.repo_slot("alpha").unwrap(), 0);
    // Ids still work, and an id wins over another repo's equal name.
    assert_eq!(core.repo_slot("rb").unwrap(), 1);
    assert_eq!(core.repo_slot("ra").unwrap(), 0);
    match core.repo_slot("dup") {
        Err(CoreError::AmbiguousRepo(m)) => assert!(m.contains("rb, rc"), "{m}"),
        r => panic!("{r:?}"),
    }
    assert!(matches!(core.repo_slot("nope"), Err(CoreError::NoRepo(_))));
    assert!(matches!(
        core.bind_login("dup", "alice", None),
        Err(CoreError::AmbiguousRepo(_))
    ));
    assert!(matches!(
        core.set_push("nope", true),
        Err(CoreError::NoRepo(_))
    ));
    assert_eq!(core.slot_ix("alpha"), Some(0));
    assert_eq!(core.slot_ix("dup"), None);
    // Create by name stores the id; a board filter by name finds it.
    let mut c = new_item(ItemType::Task, "Named");
    c.repo = parse_repo_key("alpha").unwrap();
    let (id, _) = create(&mut core, "n1", c.clone());
    let (again, a) = create(&mut core, "n1", c);
    assert_eq!((again, a["replayed"].clone()), (id, Value::Bool(true)));
    let mut ambiguous = new_item(ItemType::Task, "Dup");
    ambiguous.repo = parse_repo_key("dup").unwrap();
    let mut out = Vec::new();
    let r = core.create(
        ambiguous,
        key("n2"),
        &Actor::Human,
        Channel::Ui,
        &mut render(),
        &mut out,
    );
    assert!(matches!(r, Err(CoreError::AmbiguousRepo(_))), "{r:?}");
    let filtered = |repo: &str| {
        let mut q = BoardQuery {
            project: None,
            repo: Some(parse_repo_key(repo).unwrap()),
        };
        core.repo_query(&mut q).map(|()| {
            let mut out = Vec::new();
            core.board(&q, &Actor::Human, &mut out).unwrap();
            let v: Value = serde_json::from_slice(&out).unwrap();
            v["entries"].as_array().unwrap().len()
        })
    };
    assert_eq!(filtered("alpha").unwrap(), 1);
    assert_eq!(filtered("ra").unwrap(), 1);
    assert_eq!(filtered("nope").unwrap(), 0);
    assert!(matches!(filtered("dup"), Err(CoreError::AmbiguousRepo(_))));
}

fn user_of(env: &Env, path: &Path) -> String {
    let o = env
        .s
        .git(path, &["config", "--local", "--get", "pernix.user"]);
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

/// An unbound clone binds the one own login that owns its GitHub remote, on open and after
/// a logins save; none or several stay needs-login; an existing `pernix.user` is never changed.
#[test]
fn unbound_clone_binds_the_one_owning_login() {
    let env = Env::new();
    let data = env.s.root.join("data");
    let mut core = Core::open(env.config(&data), &[], 7);
    core.set_logins(&["alice".into(), "bob".into()]).unwrap();
    drop(core);
    let one = named_root(&env, "one", "one", Some("github.com/ALICE/one"));
    let none = named_root(&env, "none", "none", Some("github.com/carol/none"));
    let other = named_root(&env, "other", "other", Some("gitlab.com/alice/other"));
    let bound = named_root(&env, "bound", "bound", Some("github.com/alice/bound"));
    env.s.ok(&bound.path, &["config", "pernix.user", "bob"]);
    let roots = [one.clone(), none.clone(), other, bound.clone()];
    // On open: owner `ALICE` matches own login `alice` (any case).
    let mut core = Core::open(env.config(&data), &roots, 7);
    let s = core.slots();
    assert_eq!(s[0].login(), Some("alice"), "{:?}", s[0].state);
    assert_eq!(user_of(&env, &one.path), "alice");
    assert_eq!(s[1].state, RepoState::NeedsLogin);
    assert_eq!(s[2].state, RepoState::NeedsLogin, "not github.com");
    assert_eq!(s[3].login(), Some("bob"), "existing pernix.user kept");
    // After a logins save: `carol` now owns `none`. Two matches: `owner_login` unit test (own
    // logins are lowercased and deduped, so a save cannot hold two).
    core.set_roots(&[none.clone(), bound.clone()]);
    core.set_logins(&["carol".into(), "alice".into()]).unwrap();
    assert_eq!(core.slots()[0].login(), Some("carol"));
    assert_eq!(user_of(&env, &none.path), "carol");
    assert_eq!(core.slots()[1].login(), Some("bob"));
    assert_eq!(user_of(&env, &bound.path), "bob");
    // An explicit `repo login` wins over the owner match and stays across later saves.
    let explicit = named_root(
        &env,
        "explicit",
        "explicit",
        Some("github.com/alice/explicit"),
    );
    core.set_logins(&["dave".into()]).unwrap();
    core.set_roots(std::slice::from_ref(&explicit));
    assert_eq!(core.slots()[0].state, RepoState::NeedsLogin);
    core.bind_login("explicit", "dave", None).unwrap();
    core.set_logins(&["dave".into(), "alice".into()]).unwrap();
    assert_eq!(core.slots()[0].login(), Some("dave"));
    assert_eq!(user_of(&env, &explicit.path), "dave");
}

// ---- automatic binds do not push until a trigger (2026-12-05 ruling) ----

fn git_cfg(env: &Env, path: &Path, key: &str) -> String {
    let o = env.s.git(path, &["config", "--local", "--get", key]);
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

/// Unbound clones with a local data branch and an `origin` on `github.com/alice/<id>`, so
/// they open without a first fetch (no network).
fn owned_roots(env: &Env, data: &Path, ids: &[&str]) -> Vec<Root> {
    let roots: Vec<Root> = ids
        .iter()
        .map(|id| named_root(env, id, id, Some(&format!("github.com/alice/{id}"))))
        .collect();
    let mut core = Core::open(env.config(data), &roots, 7);
    for id in ids {
        core.bind_login(id, "alice", None).unwrap();
    }
    drop(core);
    for r in &roots {
        env.s.ok(&r.path, &["config", "--unset-all", "pernix.user"]);
        env.s
            .git(&r.path, &["config", "--unset-all", "pernix.bind"]);
        let url = format!("https://github.com/alice/{}.git", r.orca_id);
        env.s.ok(&r.path, &["remote", "add", "origin", &url]);
    }
    let mut core = Core::open(env.config(data), &[], 7);
    core.set_logins(&["alice".into(), "dave".into()]).unwrap();
    roots
}

fn push_ok(core: &Core, ix: usize) -> bool {
    core.slots()[ix].repo.as_ref().unwrap().push_ok()
}

/// Auto bind: fetch yes, push no, until a manual `repo login`, `repo push on` or the first
/// item created; the trigger persists. `repo push off` stops every one of them.
#[test]
fn auto_bind_holds_push_until_a_trigger() {
    let env = Env::new();
    let data = env.s.root.join("data");
    let roots = owned_roots(&env, &data, &["held", "created", "pushon", "manual"]);
    let mut core = Core::open(env.config(&data), &roots, 7);
    for (ix, r) in roots.iter().enumerate() {
        assert_eq!(core.slots()[ix].login(), Some("alice"));
        assert_eq!(git_cfg(&env, &r.path, "pernix.bind"), "auto");
        assert!(
            !push_ok(&core, ix),
            "{}: auto bind must not push",
            r.orca_id
        );
    }
    assert!(core.slots()[0].repo.as_ref().unwrap().fetch_job().is_some());
    let mut c = new_item(ItemType::Task, "First");
    c.repo = parse_repo_key("created").unwrap();
    create(&mut core, "f1", c);
    assert!(push_ok(&core, 1));
    assert_eq!(git_cfg(&env, &roots[1].path, "pernix.bind"), "manual");
    assert!(core.set_push("pushon", true).unwrap());
    core.bind_login("manual", "alice", None).unwrap();
    assert!(push_ok(&core, 3), "manual login: DefaultPolicy as today");
    assert_eq!(git_cfg(&env, &roots[3].path, "pernix.bind"), "manual");
    // Restart keeps each state.
    drop(core);
    let mut core = Core::open(env.config(&data), &roots, 7);
    let state: Vec<bool> = (0..4).map(|i| push_ok(&core, i)).collect();
    assert_eq!(state, [false, true, true, true]);
    for id in ["held", "created", "pushon", "manual"] {
        assert!(!core.set_push(id, false).unwrap(), "{id}: off wins");
    }
    drop(core);
    let core = Core::open(env.config(&data), &roots, 7);
    assert_eq!(
        (0..4).map(|i| push_ok(&core, i)).collect::<Vec<_>>(),
        [false; 4]
    );
}

/// A manual `repo login` replaces an automatic bind; a manual bind stays (R6.7).
#[test]
fn manual_login_replaces_an_auto_bind() {
    let env = Env::new();
    let data = env.s.root.join("data");
    let roots = owned_roots(&env, &data, &["x"]);
    let mut core = Core::open(env.config(&data), &roots, 7);
    assert_eq!(core.slots()[0].login(), Some("alice"));
    core.bind_login("x", "dave", None).unwrap();
    assert_eq!(core.slots()[0].login(), Some("dave"));
    assert_eq!(git_cfg(&env, &roots[0].path, "pernix.user"), "dave");
    assert_eq!(git_cfg(&env, &roots[0].path, "pernix.bind"), "manual");
    core.bind_login("x", "alice", None).unwrap();
    assert_eq!(core.slots()[0].login(), Some("dave"));
    drop(core);
    let core = Core::open(env.config(&data), &roots, 7);
    assert_eq!(core.slots()[0].login(), Some("dave"));
}

/// A create retry replays by the item's repo even when its name has become ambiguous.
#[test]
fn create_replays_when_the_name_became_ambiguous() {
    let env = Env::new();
    let data = env.s.root.join("data");
    let a = named_root(&env, "ra", "alpha", None);
    let mut core = Core::open(env.config(&data), std::slice::from_ref(&a), 7);
    core.bind_login("ra", "alice", None).unwrap();
    let mut c = new_item(ItemType::Task, "Named");
    c.repo = parse_repo_key("alpha").unwrap();
    let (id, _) = create(&mut core, "n1", c.clone());
    let b = named_root(&env, "rb", "alpha", None);
    core.set_roots(&[a, b]);
    let (again, v) = create(&mut core, "n1", c);
    assert_eq!((again, v["replayed"].clone()), (id, Value::Bool(true)));
}

/// The first item releases the hold without the explicit opt-in: the clone then follows the
/// owner match on `origin`, not on Orca's remote key (2026-12-05 ruling).
#[test]
fn first_item_pushes_only_to_an_origin_the_login_owns() {
    let env = Env::new();
    let data = env.s.root.join("data");
    let roots = owned_roots(&env, &data, &["mine", "theirs"]);
    let url = "https://github.com/bob/theirs.git";
    env.s
        .ok(&roots[1].path, &["remote", "set-url", "origin", url]);
    let mut core = Core::open(env.config(&data), &roots, 7);
    for (ix, id) in ["mine", "theirs"].iter().enumerate() {
        assert_eq!(core.slots()[ix].login(), Some("alice"), "{id}");
        assert!(!push_ok(&core, ix), "{id}: held");
        let mut c = new_item(ItemType::Task, "First");
        c.repo = parse_repo_key(id).unwrap();
        create(&mut core, &format!("first-{id}"), c);
        assert_eq!(git_cfg(&env, &roots[ix].path, "pernix.push"), "", "{id}");
    }
    assert!(push_ok(&core, 0), "origin owned by alice pushes");
    assert!(!push_ok(&core, 1), "origin owned by bob does not push");
    drop(core);
    let core = Core::open(env.config(&data), &roots, 7);
    assert_eq!((push_ok(&core, 0), push_ok(&core, 1)), (true, false));
}

/// A failed automatic bind reports once, not on every later try.
#[test]
fn failed_auto_bind_reports_once() {
    pernix_store::seam_short_busy_ladder();
    let env = Env::new();
    let data = env.s.root.join("data");
    let mut core = Core::open(env.config(&data), &[], 7);
    core.set_logins(&["alice".into()]).unwrap();
    drop(core);
    let r = named_root(&env, "lock", "lock", Some("github.com/alice/lock"));
    // A held config lock makes every `git config` write fail.
    let lock = r.path.join(".git/config.lock");
    std::fs::write(&lock, "").unwrap();
    let mut core = Core::open(env.config(&data), std::slice::from_ref(&r), 7);
    let later = Millis(i64::MAX);
    for _ in 0..2 {
        assert_eq!(opens(&mut core, later), 1);
    }
    let s = &core.slots()[0];
    assert!(
        matches!(&s.state, RepoState::Unreadable { reason } if reason.contains("tries again by itself")),
        "{:?}",
        s.state
    );
    let locks = s
        .reports
        .iter()
        .filter(|e| matches!(e, StoreError::GitBusy { .. }))
        .count();
    assert_eq!(locks, 1, "{:?}", s.reports);
    std::fs::remove_file(&lock).unwrap();
    assert_eq!(opens(&mut core, later), 1);
    assert_eq!(core.slots()[0].login(), Some("alice"));
}

// ---- a child's copy of the store lock never closes a repo (it_031bc6caa3) ----

/// A child process holding a copy of slot `ix`'s store lock, as a git child of another
/// thread does between its fork and its exec, until `free`.
#[cfg(unix)]
struct Held(std::process::Child);

#[cfg(unix)]
impl Held {
    fn new(core: &Core, ix: usize) -> Held {
        use std::process::{Command, Stdio};
        let repo = core.slots()[ix].repo.as_ref().expect("open repo");
        let lock = repo.seam_lock_clone().unwrap();
        let child = Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(lock)
            .spawn()
            .unwrap();
        Held(child)
    }

    fn free(mut self) {
        drop(self.0.stdin.take());
        self.0.wait().unwrap();
    }
}

#[cfg(unix)]
#[test]
fn set_logins_keeps_the_lock_while_a_child_holds_a_copy() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let held = Held::new(&core, 0);
    core.set_logins(&["bob".into()]).unwrap();
    assert!(
        core.slots()[0].repo.is_some(),
        "{:?}",
        core.slots()[0].state
    );
    assert_eq!(core.own_logins(), [Box::from("alice"), Box::from("bob")]);
    held.free();
}

#[cfg(unix)]
#[test]
fn bind_login_keeps_the_lock_while_a_child_holds_a_copy() {
    let env = Env::new();
    let data = env.s.root.join("data");
    let roots = owned_roots(&env, &data, &["auto"]);
    let mut core = Core::open(env.config(&data), &roots, 7);
    assert_eq!(git_cfg(&env, &roots[0].path, "pernix.bind"), "auto");
    let held = Held::new(&core, 0);
    core.bind_login("auto", "alice", None).unwrap();
    assert!(
        core.slots()[0].repo.is_some(),
        "{:?}",
        core.slots()[0].state
    );
    assert_eq!(git_cfg(&env, &roots[0].path, "pernix.bind"), "manual");
    held.free();
}

/// A new Orca id on the same path: the old slot's lock moves to the new one.
#[cfg(unix)]
#[test]
fn set_roots_moves_the_lock_to_a_renamed_root() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let held = Held::new(&core, 0);
    let renamed = Root {
        orca_id: "renamed".into(),
        name: "".into(),
        path: main,
        folder: false,
        remote: None,
    };
    core.set_roots(std::slice::from_ref(&renamed));
    let s = &core.slots()[0];
    assert_eq!(&*s.orca_id, "renamed");
    assert!(s.repo.is_some(), "{:?}", s.state);
    held.free();
}

/// A removed and added repo takes its lock again: it waits for its own child's copy.
#[cfg(unix)]
#[test]
fn readded_root_waits_for_its_own_childs_copy() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    let root = Root {
        orca_id: REPO.into(),
        name: "".into(),
        path: main,
        folder: false,
        remote: None,
    };
    let held = Held::new(&core, 0);
    core.set_roots(&[]);
    pernix_store::seam_on_lock_wait(move || held.free());
    core.set_roots(std::slice::from_ref(&root));
    assert!(
        core.slots()[0].repo.is_some(),
        "{:?}",
        core.slots()[0].state
    );
}

/// A core opened again in the same process (as `spacing_60s_across_restart` does) waits for
/// its own child's copy.
#[cfg(unix)]
#[test]
fn reopened_core_waits_for_its_own_childs_copy() {
    let env = Env::new();
    let main = env.s.repo("r");
    let core = env.core(&main, "data", "alice");
    let held = Held::new(&core, 0);
    drop(core);
    pernix_store::seam_on_lock_wait(move || held.free());
    // `core` asserts the repo is open.
    drop(env.core(&main, "data", "alice"));
}

/// `set_logins` answers an error when its reopen leaves a repo closed.
#[test]
fn set_logins_reports_a_repo_it_closed() {
    let env = Env::new();
    let main = env.s.repo("r");
    let mut core = env.core(&main, "data", "alice");
    env.s.ok(&main, &["config", "--unset-all", "pernix.user"]);
    let r = core.set_logins(&["bob".into()]);
    assert!(matches!(r, Err(CoreError::StillClosed(..))), "{r:?}");
    assert_eq!(core.slots()[0].state, RepoState::NeedsLogin);
}
