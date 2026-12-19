//! Human read marks over scratch repos and a scratch data dir (R2.1-R2.3, R2.9-R2.11,
//! R2.13-R2.15, R2.17; design DS4-DS7).

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use pernix_engine::core::{CoreError, RepoState};
use pernix_engine::roots::Root;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
    parse_repo_key,
};
use pernix_model::{
    Actor, AgentActor, Channel, Command, CommandKind, CreateItem, ItemId, ItemType, Millis,
    NewPost, PostId, Status, ThreadId,
};
use pernix_store::GitEnv;
use serde_json::Value;
use testutil::Scratch;

const REPO: &str = "pernix";
const START: i64 = 1_000_000;

struct TestClock(AtomicI64);
impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(self.0.load(Ordering::Relaxed))
    }
    fn mono_ms(&self) -> u64 {
        0
    }
}

#[derive(Default)]
struct TestEntropy(AtomicU64);
impl Entropy for TestEntropy {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(5) {
            let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&[n[0], n[1], n[2], n[3], 0x55][..chunk.len()]);
        }
    }
}

struct Env {
    s: Scratch,
    main: PathBuf,
    data: PathBuf,
    clock: Arc<TestClock>,
    ent: Arc<TestEntropy>,
    keys: AtomicU64,
}

impl Env {
    fn new() -> Env {
        let s = Scratch::new();
        let main = s.repo("r");
        let data = s.root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        Env {
            s,
            main,
            data,
            clock: Arc::new(TestClock(AtomicI64::new(START))),
            ent: Arc::new(TestEntropy::default()),
            keys: AtomicU64::new(0),
        }
    }

    fn core(&self) -> Core {
        let (clear, set) = self.s.env();
        let cfg = Config {
            data: DataDir(self.data.clone()),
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
        };
        let root = Root {
            orca_id: REPO.into(),
            name: "".into(),
            path: self.main.clone(),
            folder: false,
            remote: None,
        };
        let mut core = Core::open(cfg, &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login(REPO, "alice", None).unwrap();
        }
        assert!(core.slots()[0].repo.is_some());
        core
    }

    fn tick(&self) {
        self.clock.0.fetch_add(1_000, Ordering::Relaxed);
    }

    fn now(&self) -> i64 {
        self.clock.0.load(Ordering::Relaxed)
    }

    fn run(&self, core: &mut Core, id: ItemId, kind: CommandKind, actor: &Actor) -> Value {
        self.tick();
        let k = format!("k{}", self.keys.fetch_add(1, Ordering::Relaxed));
        let ch = match actor {
            Actor::Human => Channel::Ui,
            _ => Channel::CliTerminal,
        };
        let mut out = Vec::new();
        core.command(
            id,
            Command {
                key: parse_idem_key(&k).unwrap(),
                kind,
            },
            actor,
            ch,
            &mut render(),
            &mut out,
        )
        .unwrap();
        serde_json::from_slice(&out).unwrap()
    }

    fn item(&self, core: &mut Core) -> ItemId {
        let c = CreateItem {
            priority: None,
            size: None,
            category: None,
            ty: ItemType::Task,
            needs_qa: Some(true),
            status: Status::Draft,
            title: "Reads".into(),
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
        };
        let mut out = Vec::new();
        core.create(
            c,
            parse_idem_key("c1").unwrap(),
            &Actor::Human,
            Channel::Ui,
            &mut render(),
            &mut out,
        )
        .unwrap()
    }

    /// Opens a thread by `by`; its id.
    fn open(&self, core: &mut Core, id: ItemId, by: &Actor) -> ThreadId {
        let a = self.run(core, id, CommandKind::OpenThread(post("q")), by);
        let ths = a["itemView"]["threads"].as_array().unwrap();
        ThreadId::parse(ths.last().unwrap()["id"].as_str().unwrap()).unwrap()
    }

    fn reply(&self, core: &mut Core, id: ItemId, th: ThreadId, by: &Actor) {
        let kind = CommandKind::Reply {
            thread: th,
            post: post("a"),
        };
        self.run(core, id, kind, by);
    }

    fn reads_file(&self) -> PathBuf {
        self.data.join("reads.json")
    }
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    |s: &str, _| Arc::from(format!("<p>{s}</p>"))
}

fn post(body: &str) -> NewPost {
    NewPost {
        body: body.into(),
        needs_reply: false,
        images: Box::new([]),
        cites: Box::new([]),
        title: None,
    }
}

fn bot() -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle("term_a1").unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman: false,
    })
}

fn view(core: &mut Core, id: ItemId, viewer: &Actor) -> Value {
    let mut out = Vec::new();
    core.item(id, viewer, Channel::CliHuman, &mut render(), &mut out)
        .unwrap();
    serde_json::from_slice(&out).unwrap()
}

/// Thread 0: (`unread`, per-post `unread`).
fn unread(v: &Value) -> (Value, Vec<Value>) {
    let th = &v["threads"][0];
    let posts = th["posts"].as_array().unwrap();
    (
        th["unread"].clone(),
        posts.iter().map(|p| p["unread"].clone()).collect(),
    )
}

fn post_id(v: &Value, ix: usize) -> PostId {
    PostId::parse(v["threads"][0]["posts"][ix]["id"].as_str().unwrap()).unwrap()
}

fn mark(core: &mut Core, id: ItemId, th: ThreadId, up_to: Option<PostId>) -> PostId {
    core.mark_read(id, th, up_to, &Actor::Human).unwrap().up_to
}

fn files_named(dir: &Path, name: &str, hits: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files_named(&p, name, hits);
        } else if p.file_name().unwrap().to_string_lossy().starts_with(name) {
            hits.push(p);
        }
    }
}

#[test]
fn thread_unread_for_human_viewer() {
    let env = Env::new();
    let mut core = env.core();
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    let (t, p) = unread(&view(&mut core, id, &Actor::Human));
    assert_eq!((t, p), (Value::Bool(true), vec![Value::Bool(true)]));
    mark(&mut core, id, th, None);
    let (t, p) = unread(&view(&mut core, id, &Actor::Human));
    assert_eq!((t, p), (Value::Bool(false), vec![Value::Bool(false)]));
}

#[test]
fn post_unread_per_post() {
    let env = Env::new();
    let mut core = env.core();
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    mark(&mut core, id, th, None);
    env.reply(&mut core, id, th, &Actor::Human);
    env.reply(&mut core, id, th, &bot());
    let (t, p) = unread(&view(&mut core, id, &Actor::Human));
    assert_eq!(t, true);
    // Marked, own post never unread, new agent post unread.
    assert_eq!(p, [false, false, true]);
}

#[test]
fn marks_are_per_viewer() {
    let env = Env::new();
    let mut core = env.core();
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    env.reply(&mut core, id, th, &bot());
    let before = view(&mut core, id, &bot())["threads"].to_string();
    assert!(!before.contains("unread"), "{before}");
    assert_eq!(
        mark(&mut core, id, th, None),
        post_id(&view(&mut core, id, &bot()), 1)
    );
    assert_eq!(unread(&view(&mut core, id, &Actor::Human)).0, false);
    assert_eq!(view(&mut core, id, &bot())["threads"].to_string(), before);
    let e = core.mark_read(id, th, None, &bot()).unwrap_err();
    assert!(matches!(e, CoreError::BadRequest("viewer")), "{e:?}");
}

#[test]
fn own_post_marks_thread_read() {
    let env = Env::new();
    let mut core = env.core();
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    env.reply(&mut core, id, th, &bot());
    let a = env.run(
        &mut core,
        id,
        CommandKind::Reply {
            thread: th,
            post: post("a"),
        },
        &Actor::Human,
    );
    // Applied view already carries the moved mark.
    assert_eq!(a["itemView"]["threads"][0]["unread"], false);
    let v = view(&mut core, id, &Actor::Human);
    assert_eq!(unread(&v).1, [false, false, false]);
    let text = std::fs::read_to_string(env.reads_file()).unwrap();
    assert!(text.contains(&post_id(&v, 2).to_string()), "{text}");
    env.reply(&mut core, id, th, &bot());
    assert_eq!(
        unread(&view(&mut core, id, &Actor::Human)).1,
        [false, false, false, true]
    );
    // A thread the human opens is marked at the opening post; agent posts move nothing.
    env.open(&mut core, id, &Actor::Human);
    env.open(&mut core, id, &bot());
    let v = view(&mut core, id, &Actor::Human);
    let opening = v["threads"][1]["posts"][0]["id"].as_str().unwrap();
    let text = std::fs::read_to_string(env.reads_file()).unwrap();
    assert!(text.contains(opening), "{text}");
    assert_eq!(v["threads"][2]["unread"], true);
}

#[test]
fn marks_written_atomically_in_data_dir() {
    let env = Env::new();
    let tmp = env.data.join("reads.json.tmp");
    std::fs::write(&tmp, "partial").unwrap();
    let mut core = env.core();
    assert!(!tmp.exists(), "tmp at open deleted");
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    let p = mark(&mut core, id, th, None);
    let text = std::fs::read_to_string(env.reads_file()).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["baseline"], START);
    assert_eq!(v["marks"][0], serde_json::json!([id, th, p]));
    let mut hits = Vec::new();
    files_named(&env.s.root, "reads.json", &mut hits);
    assert_eq!(hits, [env.reads_file()]);
}

/// The save buffer fits a 13-digit baseline without growing (`Reads::save` debug check).
#[test]
fn marks_save_fits_13_digit_baseline() {
    let env = Env::new();
    std::fs::write(
        env.reads_file(),
        "{\"baseline\":1700000000000,\"marks\":[]}\n",
    )
    .unwrap();
    let mut core = env.core();
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    let p = mark(&mut core, id, th, None);
    let v: Value = serde_json::from_slice(&std::fs::read(env.reads_file()).unwrap()).unwrap();
    assert_eq!(v["baseline"], 1_700_000_000_000_i64);
    assert_eq!(v["marks"][0], serde_json::json!([id, th, p]));
}

#[test]
fn damaged_marks_moved_aside_and_reported() {
    let env = Env::new();
    std::fs::write(env.reads_file(), "{not json").unwrap();
    let core = env.core();
    assert_eq!(core.read_marks_damage(), Some((Millis(START), 9)));
    let bad = env.data.join(format!("reads.json.bad-{START}"));
    assert_eq!(std::fs::read_to_string(bad).unwrap(), "{not json");
    let v: Value = serde_json::from_slice(&std::fs::read(env.reads_file()).unwrap()).unwrap();
    assert_eq!(v["baseline"], START);
    assert_eq!(v["marks"], serde_json::json!([]));
}

#[test]
fn upgrade_baseline_reads_existing_posts() {
    let env = Env::new();
    let mut core = env.core();
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    env.reply(&mut core, id, th, &bot());
    drop(core);
    // Build without marks: no file yet.
    std::fs::remove_file(env.reads_file()).unwrap();
    env.tick();
    let mut core = env.core();
    let v: Value = serde_json::from_slice(&std::fs::read(env.reads_file()).unwrap()).unwrap();
    assert_eq!(v["baseline"], env.now());
    assert_eq!(
        unread(&view(&mut core, id, &Actor::Human)),
        (Value::Bool(false), vec![Value::Bool(false); 2])
    );
    env.reply(&mut core, id, th, &bot());
    let (t, p) = unread(&view(&mut core, id, &Actor::Human));
    assert_eq!(
        (t, p),
        (
            Value::Bool(true),
            vec![false.into(), false.into(), true.into()]
        )
    );
}

#[test]
fn never_opened_thread_shows_other_posts_unread() {
    let env = Env::new();
    let mut core = env.core();
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    env.reply(&mut core, id, th, &bot());
    let (t, p) = unread(&view(&mut core, id, &Actor::Human));
    assert_eq!((t, p), (Value::Bool(true), vec![Value::Bool(true); 2]));
}

#[test]
fn up_to_moves_mark_to_post() {
    let env = Env::new();
    let mut core = env.core();
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    env.reply(&mut core, id, th, &bot());
    env.reply(&mut core, id, th, &bot());
    let p1 = post_id(&view(&mut core, id, &Actor::Human), 1);
    assert_eq!(mark(&mut core, id, th, Some(p1)), p1);
    assert_eq!(
        unread(&view(&mut core, id, &Actor::Human)).1,
        [false, false, true]
    );
}

#[test]
fn up_to_never_moves_back() {
    let env = Env::new();
    let mut core = env.core();
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    env.reply(&mut core, id, th, &bot());
    let v = view(&mut core, id, &Actor::Human);
    let (p0, p1) = (post_id(&v, 0), post_id(&v, 1));
    assert_eq!(mark(&mut core, id, th, Some(p1)), p1);
    let file = std::fs::read(env.reads_file()).unwrap();
    assert_eq!(mark(&mut core, id, th, Some(p0)), p1);
    assert_eq!(std::fs::read(env.reads_file()).unwrap(), file);
    assert_eq!(
        unread(&view(&mut core, id, &Actor::Human)).1,
        [false, false]
    );
}

#[test]
fn damaged_marks_never_block_reads_or_posts() {
    let env = Env::new();
    std::fs::create_dir(env.reads_file()).unwrap(); // unreadable as a file
    let mut core = env.core();
    assert!(core.read_marks_damage().is_some());
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    env.reply(&mut core, id, th, &Actor::Human);
    // Own post marks the thread read (R2.6).
    assert_eq!(
        unread(&view(&mut core, id, &Actor::Human)).1,
        [false, false]
    );
    drop(core);
    std::fs::write(env.reads_file(), "[]").unwrap();
    let mut core = env.core();
    assert!(core.read_marks_damage().is_some());
    env.reply(&mut core, id, th, &bot());
    assert_eq!(
        view(&mut core, id, &bot())["threads"][0]["posts"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    mark(&mut core, id, th, None);
}

#[test]
fn failed_marks_write_reverts_mark_read_and_keeps_own_post_mark() {
    let env = Env::new();
    let mut core = env.core();
    let id = env.item(&mut core);
    let th = env.open(&mut core, id, &bot());
    env.reply(&mut core, id, th, &bot());
    let th2 = env.open(&mut core, id, &bot());
    let p0 = post_id(&view(&mut core, id, &Actor::Human), 0);
    assert_eq!(mark(&mut core, id, th, Some(p0)), p0);
    let file = std::fs::read(env.reads_file()).unwrap();
    // A directory at the tmp path makes `File::create` fail, so every save fails.
    let tmp = env.data.join("reads.json.tmp");
    std::fs::create_dir(&tmp).unwrap();
    assert!(matches!(
        core.mark_read(id, th, None, &Actor::Human),
        Err(CoreError::Unavailable("read-marks"))
    ));
    assert_eq!(std::fs::read(env.reads_file()).unwrap(), file);
    assert_eq!(unread(&view(&mut core, id, &Actor::Human)).1, [false, true]);
    // R2.17: the own post commits and marks its thread read in memory.
    env.reply(&mut core, id, th, &Actor::Human);
    assert_eq!(
        unread(&view(&mut core, id, &Actor::Human)).1,
        [false, false, false]
    );
    assert_eq!(std::fs::read(env.reads_file()).unwrap(), file);
    std::fs::remove_dir(&tmp).unwrap();
    mark(&mut core, id, th2, None);
    let v: Value = serde_json::from_slice(&std::fs::read(env.reads_file()).unwrap()).unwrap();
    let last = post_id(&view(&mut core, id, &Actor::Human), 2);
    let marks = v["marks"].as_array().unwrap();
    assert_eq!(marks.len(), 2, "{v}");
    assert!(
        marks
            .iter()
            .any(|m| m[1] == th.to_string() && m[2] == last.to_string()),
        "{v}"
    );
}
