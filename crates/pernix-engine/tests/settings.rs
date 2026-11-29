//! Auto Merge default (auto-merge-default R2, R3.1, R3.2, R3.5, R3.6; D7, D8, D10, D11):
//! stored in `<data>/settings.json`, H only, resolved reads, rederive without item writes,
//! and no stale derive when the default flips during a command.

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use pernix_engine::board::IndexBoard;
use pernix_engine::core::{CoreError, RepoState};
use pernix_engine::roots::Root;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
    parse_repo_key,
};
use pernix_model::{
    Action, Actor, AgentActor, Channel, Ci, Command, CommandKind, CreateItem, FlagReason, GitSha,
    ItemId, ItemType, Millis, MoveArgs, PrState, PrVerdict, RuleError, Skips, Stage, Status,
};
use pernix_store::GitEnv;
use testutil::Scratch;

const NOW: i64 = 1_000_000;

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
    clock: Arc<TestClock>,
    ent: Arc<TestEntropy>,
    repo: std::path::PathBuf,
}

impl Env {
    fn new() -> Env {
        let s = Scratch::new();
        let repo = s.repo("r");
        Env {
            s,
            clock: Arc::new(TestClock(AtomicI64::new(NOW))),
            ent: Arc::new(TestEntropy::default()),
            repo,
        }
    }

    fn data(&self) -> std::path::PathBuf {
        self.s.root.join("data")
    }

    fn git(&self) -> GitEnv {
        let (clear, set) = self.s.env();
        GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        }
    }

    fn core(&self) -> Core {
        let data = self.data();
        std::fs::create_dir_all(&data).unwrap();
        let cfg = Config {
            data: DataDir(data),
            cap: 3,
            git: self.git(),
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
            orca_id: "r".into(),
            path: self.repo.clone(),
            folder: false,
            remote: None,
        };
        let mut core = Core::open(cfg, &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login("r", "alice", None).unwrap();
        }
        assert!(core.slots()[0].repo.is_some());
        core
    }

    /// The store directly (fixture writes while no core is open).
    fn repo(&self) -> pernix_store::Repo {
        struct NoPush;
        impl pernix_store::PushPolicy for NoPush {
            fn allows(&self, _r: &pernix_store::RemoteInfo<'_>) -> bool {
                false
            }
        }
        let own = ["alice"];
        let o = pernix_store::RepoOpts {
            path: &self.repo,
            login: Some("alice"),
            own_logins: &own,
            policy: &NoPush,
            git: self.git(),
            crash_at: None,
        };
        pernix_store::Repo::open(&o, self.clock.now()).unwrap().0
    }

    fn settings(&self) -> Option<String> {
        std::fs::read_to_string(self.data().join("settings.json")).ok()
    }

    fn write_settings(&self, s: &str) {
        std::fs::create_dir_all(self.data()).unwrap();
        std::fs::write(self.data().join("settings.json"), s).unwrap();
    }

    fn bad_files(&self) -> usize {
        std::fs::read_dir(self.data())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains(".bad-")
            })
            .count()
    }
}

fn render() -> impl FnMut(&str, ItemId) -> Arc<str> {
    |s: &str, _| Arc::from(s)
}

fn agent() -> Actor {
    Actor::Agent(AgentActor {
        handle: parse_handle("term_00000000-0000-4000-8000-0000000000f0").unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: parse_model_name("opus-5").unwrap(),
        foreman: true,
    })
}

fn create(core: &mut Core, k: &str, ty: ItemType, own: Option<bool>) -> ItemId {
    let c = CreateItem {
        ty,
        status: Status::Planned,
        title: k.into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key("r").unwrap(),
        agent: parse_agent_name("claude").ok(),
        model: parse_model_name("opus-5.5").ok(),
        effort: None,
        auto_approve: None,
        auto_merge: own,
        relates_to: Box::new([]),
        quote: None,
        deps: None,
        skips: None,
        skips_reason: None,
    };
    core.create(
        c,
        parse_idem_key(k).unwrap(),
        &Actor::Human,
        Channel::Ui,
        &mut render(),
        &mut Vec::new(),
    )
    .unwrap_or_else(|e| panic!("{k}: {e:?}"))
}

fn run(core: &mut Core, id: ItemId, k: &str, kind: CommandKind) {
    let cmd = Command {
        key: parse_idem_key(k).unwrap(),
        kind,
    };
    core.command(
        id,
        cmd,
        &Actor::Human,
        Channel::Ui,
        &mut render(),
        &mut Vec::new(),
    )
    .unwrap_or_else(|e| panic!("{k}: {e:?}"));
}

fn view(core: &mut Core, id: ItemId, ch: Channel) -> serde_json::Value {
    let mut out = Vec::new();
    core.item(id, &Actor::Human, ch, &mut render(), &mut out)
        .unwrap();
    serde_json::from_slice(&out).unwrap()
}

fn merge_flag(core: &Core, id: ItemId) -> bool {
    core.derived(id)
        .unwrap()
        .flags
        .iter()
        .any(|f| f.reason == FlagReason::MergePermission)
}

fn item_files(core: &Core, id: ItemId) -> Vec<(String, Vec<u8>)> {
    let dir = core.item_path(id).unwrap();
    let mut v: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| {
            let p = e.unwrap().path();
            let bytes = std::fs::read(&p).unwrap_or_default();
            (p.file_name().unwrap().to_string_lossy().into_owned(), bytes)
        })
        .collect();
    v.sort();
    v
}

fn history_len(core: &mut Core, id: ItemId) -> usize {
    view(core, id, Channel::Ui)["history"]
        .as_array()
        .unwrap()
        .len()
}

/// R2.1, R2.2: no stored default = off; H sets it, stored at once, survives restart.
/// The file keeps `inProgressLimit` in today's form beside it (D7).
#[test]
fn auto_merge_default_off_set_and_restart() {
    let env = Env::new();
    let mut core = env.core();
    assert!(!core.auto_merge_default());
    let v = core.auto_merge_default_view();
    assert!(!v.on);
    assert_eq!((v.changed_at, v.changed_by), (None, None));
    assert_eq!(env.settings(), None);

    let d = core
        .set_auto_merge_default(true, &Actor::Human, Channel::Ui)
        .unwrap();
    assert!(d.on && core.auto_merge_default());
    assert_eq!(core.auto_merge_default_view(), d);
    let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
    assert_eq!(
        file,
        serde_json::json!({"autoMergeDefault": {"on": true, "changedAt": NOW, "changedBy": "ui"}})
    );
    core.set_limit(5, &Actor::Human).unwrap();
    let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
    assert_eq!(file["inProgressLimit"], 5);
    assert_eq!(file["autoMergeDefault"]["on"], true);
    drop(core);

    let mut core = env.core();
    assert!(core.auto_merge_default(), "survives restart");
    assert_eq!(core.limit(), 5);
    core.set_auto_merge_default(false, &Actor::Human, Channel::CliHuman)
        .unwrap();
    drop(core);
    let core = env.core();
    assert!(!core.auto_merge_default());
    assert_eq!(core.limit(), 5);
    drop(core);

    // No `inProgressLimit` key: limit default, no rename (DQ5).
    env.write_settings(r#"{"autoMergeDefault":{"on":true}}"#);
    let core = env.core();
    assert_eq!(core.limit(), 3);
    assert!(core.auto_merge_default());
    assert_eq!(env.bad_files(), 0);
    drop(core);

    // G10: an unreadable limit reads as absent; the file and its default stay.
    for bad in [
        r#"{"inProgressLimit":0,"autoMergeDefault":{"on":true}}"#,
        r#"{"inProgressLimit":100,"autoMergeDefault":{"on":true}}"#,
        r#"{"inProgressLimit":"4","autoMergeDefault":{"on":true}}"#,
    ] {
        env.write_settings(bad);
        let core = env.core();
        assert_eq!(core.limit(), 3, "{bad}");
        assert!(core.auto_merge_default(), "{bad}");
        assert_eq!(
            env.settings().as_deref(),
            Some(bad),
            "{bad}: file unchanged"
        );
        assert_eq!(env.bad_files(), 0, "{bad}");
    }
}

/// R2.5, DQ1: a bad `autoMergeDefault` reads off and the file stays as it is; a file that
/// is not JSON keeps the limit's rename rule.
#[test]
fn auto_merge_default_unreadable_is_off_file_kept() {
    let env = Env::new();
    for bad in [
        r#"{"inProgressLimit":5,"autoMergeDefault":{"on":"yes"}}"#,
        r#"{"inProgressLimit":5,"autoMergeDefault":7}"#,
        r#"{"inProgressLimit":5,"autoMergeDefault":{}}"#,
    ] {
        env.write_settings(bad);
        let core = env.core();
        assert!(!core.auto_merge_default(), "{bad}");
        assert_eq!(core.limit(), 5, "{bad}: limit still read");
        assert_eq!(env.settings().as_deref(), Some(bad), "file unchanged");
        assert_eq!(env.bad_files(), 0, "{bad}");
        drop(core);
    }
    env.write_settings("not json");
    let core = env.core();
    assert!(!core.auto_merge_default());
    assert_eq!(env.settings(), None, "renamed away");
    assert_eq!(env.bad_files(), 1);
}

/// R2.3, R2.6, D8, D11: only H sets; `changedAt`/`changedBy` stamped per channel; no item
/// history written; a refusal changes nothing.
#[test]
fn default_change_logged_and_stamped() {
    let env = Env::new();
    let mut core = env.core();
    let id = create(&mut core, "s", ItemType::Spec, None);
    let before = history_len(&mut core, id);
    for actor in [agent(), Actor::System] {
        assert!(
            matches!(
                core.set_auto_merge_default(true, &actor, Channel::CliTerminal),
                Err(CoreError::Rule(RuleError::HumanOnly {
                    action: Action::SetAutoMerge
                }))
            ),
            "{actor:?}"
        );
    }
    assert_eq!(env.settings(), None);
    assert!(!core.auto_merge_default());

    env.clock.0.store(NOW + 5, Ordering::Relaxed);
    let d = core
        .set_auto_merge_default(true, &Actor::Human, Channel::CliHuman)
        .unwrap();
    assert_eq!(d.changed_at, Some(Millis(NOW + 5)));
    assert_eq!(d.changed_by, Some(Channel::CliHuman));
    let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
    assert_eq!(file["autoMergeDefault"]["changedBy"], "cli-human");
    assert_eq!(file["autoMergeDefault"]["changedAt"], NOW + 5);
    assert_eq!(history_len(&mut core, id), before, "no item history");
}

/// R3.1, R3.2: `autoMerge` = own ?? default on Spec items, false on One-Off, on every
/// listener; the UI listener alone carries own value and default.
#[test]
fn resolved_read_every_combination() {
    let env = Env::new();
    let mut core = env.core();
    let mut items = Vec::new();
    for (n, ty) in [ItemType::Spec, ItemType::OneOff].into_iter().enumerate() {
        for (m, own) in [None, Some(true), Some(false)].into_iter().enumerate() {
            items.push((ty, own, create(&mut core, &format!("i{n}{m}"), ty, own)));
        }
    }
    for default in [false, true, false] {
        core.set_auto_merge_default(default, &Actor::Human, Channel::Ui)
            .unwrap();
        for &(ty, own, id) in &items {
            let want = ty == ItemType::Spec && own.unwrap_or(default);
            for ch in [Channel::Ui, Channel::CliHuman, Channel::CliTerminal] {
                let v = view(&mut core, id, ch);
                assert_eq!(v["autoMerge"], want, "{ty:?} {own:?} {default} {ch:?}");
                let setting = &v["autoMergeSetting"];
                if ch == Channel::Ui && ty == ItemType::Spec {
                    assert_eq!(
                        *setting,
                        serde_json::json!({"own": own, "default": default})
                    );
                } else {
                    assert!(setting.is_null(), "{ty:?} {ch:?}: {setting}");
                }
            }
        }
    }
}

/// R3.6, K8: a sealed item's files stay byte-identical whatever the default; its read value
/// follows R3.1.
#[test]
fn sealed_bytes_unchanged_on_default_change() {
    let env = Env::new();
    let mut core = env.core();
    let id = create(&mut core, "s", ItemType::Spec, None);
    let abandon = CommandKind::Move(MoveArgs {
        to: Status::Abandoned,
        reason: Some("not needed".into()),
        quote: None,
        superseded_by: None,
        pr: None,
    });
    run(&mut core, id, "m1", abandon);
    core.commit_due(env.clock.now(), true);
    core.verify_seals();
    assert_eq!(view(&mut core, id, Channel::Ui)["seal"], "match");
    let before = item_files(&core, id);
    for on in [true, false, true] {
        core.set_auto_merge_default(on, &Actor::Human, Channel::Ui)
            .unwrap();
        assert_eq!(item_files(&core, id), before, "default {on}");
        assert_eq!(view(&mut core, id, Channel::Ui)["autoMerge"], on);
    }
    core.verify_seals();
    assert_eq!(view(&mut core, id, Channel::Ui)["seal"], "match");
}

/// An unset Spec item in PR, CI green, verdict approved, no grant: waits on the human's merge
/// permission while the default is off. Written through the store (fixture).
fn pr_ready(env: &Env, k: &str, own: Option<bool>) -> ItemId {
    let mut core = env.core();
    let id = create(&mut core, k, ItemType::Spec, own);
    drop(core);
    let mut repo = env.repo();
    let mut item = repo.load(id).unwrap();
    item.status = Status::Pr;
    item.skips = Skips::NONE.with(Stage::Qa);
    item.pr = Some(PrState {
        number: 7,
        head: GitSha::parse(&"ab".repeat(20)).unwrap(),
        ci: Ci::Green,
        ci_at: Millis(NOW),
        conflict: false,
        verdict: PrVerdict::Approved,
        verdict_at: Some(Millis(NOW)),
        permission: None,
        merged: None,
        cleanup_done: false,
        checks: None,
        run_url: None,
    });
    repo.save(&item, env.clock.now()).unwrap();
    id
}

/// The end state of R3.5 ruling point 2: no MergePermission flag, `autoMerge` true,
/// `merge_ready` passes permission, `item.md` has no `autoMerge` key.
fn assert_fresh(core: &mut Core, id: ItemId) {
    assert!(!merge_flag(core, id), "stale MergePermission flag");
    assert_eq!(view(core, id, Channel::Ui)["autoMerge"], true);
    let dir = core.item_path(id).unwrap();
    let item = pernix_store::testing::load_dir(&dir, &mut Vec::new())
        .unwrap()
        .0;
    let board = IndexBoard {
        index: core.index(),
        matrix: core.matrix(),
        in_progress: core.in_progress(),
        auto_merge_default: core.auto_merge_default(),
        auto_approve_default: true,
    };
    pernix_rules::merge_ready(&item, &board).expect("merge ready");
    let md = std::fs::read_to_string(dir.join("item.md")).unwrap();
    assert!(!md.contains("autoMerge"), "{md}");
}

fn edit_title(t: &str) -> CommandKind {
    CommandKind::EditTitle { title: t.into() }
}

/// R3.5 (D10): a default flip that arrives while a command holds the core (after its save,
/// before its derive) runs after the command and leaves no stale derive; the reverse order
/// ends in the same state. Std channels only, no sleep.
#[test]
fn default_flip_during_command_never_stale() {
    // Flip during the command.
    let env = Env::new();
    let id = pr_ready(&env, "s", None);
    let mut core = env.core();
    assert!(merge_flag(&core, id), "fixture waits on permission");
    let (saved_tx, saved) = mpsc::channel();
    let (go, go_rx) = mpsc::channel::<()>();
    core.seam_after_save(Some(Box::new(move || {
        let _ = saved_tx.send(());
        let _ = go_rx.recv();
    })));
    let core = Arc::new(Mutex::new(core));
    let order = Arc::new(Mutex::new(Vec::new()));
    let a = {
        let (core, order) = (Arc::clone(&core), Arc::clone(&order));
        std::thread::spawn(move || {
            let mut c = core.lock().unwrap();
            run(&mut c, id, "t1", edit_title("Renamed"));
            order.lock().unwrap().push("command");
        })
    };
    saved.recv().unwrap();
    // A holds the core between its save and its derive (`command` takes `&mut self`), so B's
    // flip can only run after A's derive (review F10).
    assert!(
        core.try_lock().is_err(),
        "core held at the save-to-derive point"
    );
    let b = {
        let (core, order) = (Arc::clone(&core), Arc::clone(&order));
        std::thread::spawn(move || {
            let mut c = core.lock().unwrap();
            c.set_auto_merge_default(true, &Actor::Human, Channel::Ui)
                .unwrap();
            order.lock().unwrap().push("flip");
        })
    };
    go.send(()).unwrap();
    a.join().unwrap();
    b.join().unwrap();
    assert_eq!(*order.lock().unwrap(), ["command", "flip"]);
    let mut c = core.lock().unwrap();
    c.seam_after_save(None);
    assert_fresh(&mut c, id);
    drop(c);

    // Flip, then the command.
    let env = Env::new();
    let id = pr_ready(&env, "s", None);
    let mut core = env.core();
    core.set_auto_merge_default(true, &Actor::Human, Channel::Ui)
        .unwrap();
    run(&mut core, id, "t1", edit_title("Renamed"));
    assert_fresh(&mut core, id);
}

/// Review F3 (NFR "Default change: no item file I/O"): unset Spec items' flags follow the default
/// without an item read; own-valued items keep theirs. Item files are gone, so a recompute that
/// loads would keep the old flags.
#[test]
fn default_change_reads_no_item_file() {
    let env = Env::new();
    let unset = pr_ready(&env, "s", None);
    let off = pr_ready(&env, "o", Some(false));
    let mut core = env.core();
    assert!(merge_flag(&core, unset) && merge_flag(&core, off));
    for id in [unset, off] {
        std::fs::remove_file(core.item_path(id).unwrap().join("item.md")).unwrap();
    }
    core.set_auto_merge_default(true, &Actor::Human, Channel::Ui)
        .unwrap();
    assert!(!merge_flag(&core, unset), "unset follows the default");
    assert!(merge_flag(&core, off), "own Off untouched");
    core.set_auto_merge_default(false, &Actor::Human, Channel::Ui)
        .unwrap();
    assert!(merge_flag(&core, unset) && merge_flag(&core, off));
}

/// Review F6 (R2.6): setting the stored value again changes nothing: no write, no restamp. An
/// unstored default set to off is stored, since the human chose it.
#[test]
fn same_default_is_a_no_op() {
    let env = Env::new();
    let mut core = env.core();
    let d = core
        .set_auto_merge_default(false, &Actor::Human, Channel::Ui)
        .unwrap();
    assert_eq!(
        (d.changed_at, d.changed_by),
        (Some(Millis(NOW)), Some(Channel::Ui))
    );
    let file = env.settings();
    assert!(file.is_some(), "stored");
    env.clock.0.store(NOW + 5, Ordering::Relaxed);
    let again = core
        .set_auto_merge_default(false, &Actor::Human, Channel::CliHuman)
        .unwrap();
    assert_eq!(again, d);
    assert_eq!(env.settings(), file, "file unchanged");
    let on = core
        .set_auto_merge_default(true, &Actor::Human, Channel::CliHuman)
        .unwrap();
    assert_eq!(on.changed_at, Some(Millis(NOW + 5)));
}

/// Review F13: a save keeps what this daemon does not own: an unreadable `autoMergeDefault`
/// (R2.5) and a key a newer daemon added.
#[test]
fn save_keeps_unowned_keys() {
    let env = Env::new();
    env.write_settings(r#"{"inProgressLimit":5,"autoMergeDefault":{"on":"yes"},"later":[1]}"#);
    let mut core = env.core();
    core.set_limit(4, &Actor::Human).unwrap();
    let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
    assert_eq!(
        file,
        serde_json::json!({"inProgressLimit": 4, "autoMergeDefault": {"on": "yes"}, "later": [1]})
    );
    core.set_auto_merge_default(true, &Actor::Human, Channel::Ui)
        .unwrap();
    let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
    assert_eq!(
        file,
        serde_json::json!({
            "inProgressLimit": 4,
            "autoMergeDefault": {"on": true, "changedAt": NOW, "changedBy": "ui"},
            "later": [1]
        })
    );
}
