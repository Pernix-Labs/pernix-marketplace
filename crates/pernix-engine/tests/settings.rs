//! Auto Merge default (auto-merge-default R2, R3.1, R3.2, R3.5, R3.6; D7, D8, D10, D11):
//! stored in `<data>/settings.json`, H only, resolved reads, rederive without item writes,
//! and no stale derive when the default flips during a command.
//! Auto Approve default (auto-approve-default R2, R3.1, R3.2, R3.5-R3.7, R5.2; D7, D8, D10):
//! the same, plus both defaults flipping over the four precomputed flag sets.
//! Listen addresses (listen-addresses C2, C3; R1.8, R1.10, R2.5, R2.6): `listenAddrs` key, H only.

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use pernix_engine::board::IndexBoard;
use pernix_engine::core::{CoreError, RepoState};
use pernix_engine::roots::Root;
use pernix_engine::settings;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
    parse_repo_key,
};
use pernix_model::wire::{AddListenAddr, ListenAddr, ListenRefusal, SetAiHelp};
use pernix_model::{
    Action, Actor, AgentActor, AiHelpRefusal, AiHelpSet, Channel, Ci, Command, CommandKind,
    CreateItem, DocGate, DocKind, DocSet, Effort, FlagKind, FlagReason, GitSha, ItemId, ItemType,
    MediaType, Millis, MoveArgs, NewAttachment, Observations, PrState, PrVerdict, ProjectEvent,
    RoleAgent, RuleError, Skips, Stage, Status, Via,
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
            name: "".into(),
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

    /// The file without `upgradeNews`, which every first start writes; `None` = nothing else.
    fn settings(&self) -> Option<String> {
        let mut s = std::fs::read_to_string(self.data().join("settings.json")).ok()?;
        if let Some(i) = s.find(r#""upgradeNews":{"#) {
            let end = i + s[i..].find('}').unwrap() + 1;
            s.replace_range(i..end, "");
            s = s.replace(",,", ",").replace("{,", "{").replace(",}", "}");
        }
        (s != "{}").then_some(s)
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
        model: Some(parse_model_name("opus-5").unwrap()),
        foreman: true,
    })
}

fn create(core: &mut Core, k: &str, ty: ItemType, own: Option<bool>) -> ItemId {
    let c = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty,
        needs_qa: (ty == ItemType::Task).then_some(true),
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
        r#"{"autoMergeDefault":{"on":true},"inProgressLimit":0}"#,
        r#"{"autoMergeDefault":{"on":true},"inProgressLimit":100}"#,
        r#"{"autoMergeDefault":{"on":true},"inProgressLimit":"4"}"#,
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
        r#"{"autoMergeDefault":{"on":"yes"},"inProgressLimit":5}"#,
        r#"{"autoMergeDefault":7,"inProgressLimit":5}"#,
        r#"{"autoMergeDefault":{},"inProgressLimit":5}"#,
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
    assert_eq!(
        env.settings().as_deref(),
        Some(r#"{"autoApproveDefault":{"on":false}}"#),
        "renamed away, Auto Approve off kept (R2.5)"
    );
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

/// R3.1, R9.1, R9.7: `autoMerge` = own ?? default on Spec and One-Off items, on every
/// listener; the UI listener alone carries own value and default.
#[test]
fn resolved_read_every_combination() {
    let env = Env::new();
    let mut core = env.core();
    let mut items = Vec::new();
    for (n, ty) in [ItemType::Spec, ItemType::Task].into_iter().enumerate() {
        for (m, own) in [None, Some(true), Some(false)].into_iter().enumerate() {
            items.push((ty, own, create(&mut core, &format!("i{n}{m}"), ty, own)));
        }
    }
    for default in [false, true, false] {
        core.set_auto_merge_default(default, &Actor::Human, Channel::Ui)
            .unwrap();
        for &(ty, own, id) in &items {
            let want = own.unwrap_or(default);
            for ch in [Channel::Ui, Channel::CliHuman, Channel::CliTerminal] {
                let v = view(&mut core, id, ch);
                assert_eq!(v["autoMerge"], want, "{ty:?} {own:?} {default} {ch:?}");
                let setting = &v["autoMergeSetting"];
                if ch == Channel::Ui {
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
    let head = GitSha::parse(&"ab".repeat(20)).unwrap();
    // P3 merge pres: the verdict is on the item's head and a merge was requested.
    item.head = Some(head);
    item.pr = Some(PrState {
        number: 7,
        head,
        ci: Ci::Green,
        ci_at: Millis(NOW),
        conflict: false,
        verdict: PrVerdict::Approved,
        verdict_at: Some(Millis(NOW)),
        permission: None,
        merged: None,
        closed_at: None,
        cleanup_done: false,
        checks: Some(Box::new([pernix_model::Check {
            name: "build".into(),
            state: pernix_model::CheckState::Pass,
            url: None,
            at: Millis(NOW),
        }])),
        run_url: None,
        verdict_head: Some(head),
        merge_request: Some(pernix_model::MergeRequest {
            by: pernix_model::ActorRef::Human,
            at: Millis(NOW),
        }),
        merge_refused: None,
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
        ci: &pernix_engine::ci::Recorder::default(),
        in_progress: core.in_progress(),
        auto_merge_default: core.auto_merge_default(),
        auto_approve_default: true,
        roles: Default::default(),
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
    // auto-approve-default R2.7: the Auto Approve save keeps the other keys, and the other
    // saves keep it.
    core.set_auto_approve_default(false, &Actor::Human, Channel::CliHuman)
        .unwrap();
    core.set_limit(6, &Actor::Human).unwrap();
    core.set_auto_merge_default(false, &Actor::Human, Channel::Ui)
        .unwrap();
    let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
    assert_eq!(
        file,
        serde_json::json!({
            "inProgressLimit": 6,
            "autoMergeDefault": {"on": false, "changedAt": NOW, "changedBy": "ui"},
            "autoApproveDefault": {"on": false, "changedAt": NOW, "changedBy": "cli-human"},
            "later": [1]
        })
    );
}

// ---- Auto Approve default (auto-approve-default) ----

/// A H create with both own values (`None` = Use default).
fn create_own(
    core: &mut Core,
    k: &str,
    ty: ItemType,
    approve: Option<DocSet>,
    merge: Option<bool>,
) -> ItemId {
    let c = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty,
        needs_qa: (ty == ItemType::Task).then_some(true),
        status: Status::Planned,
        title: k.into(),
        description: "Body".into(),
        project: parse_project_key("proj").unwrap(),
        repo: parse_repo_key("r").unwrap(),
        agent: parse_agent_name("claude").ok(),
        model: parse_model_name("opus-5.5").ok(),
        effort: None,
        auto_approve: approve,
        auto_merge: merge,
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

fn run_as(
    core: &mut Core,
    id: ItemId,
    k: &str,
    kind: CommandKind,
    actor: &Actor,
    ch: Channel,
) -> Result<(), CoreError> {
    let cmd = Command {
        key: parse_idem_key(k).unwrap(),
        kind,
    };
    core.command(id, cmd, actor, ch, &mut render(), &mut Vec::new())
}

/// Uploads and submits `doc` as H; returns the hash an approval names.
fn submit_doc(core: &mut Core, id: ItemId, doc: DocKind) -> pernix_model::ContentHash {
    let stem = serde_json::to_value(doc).unwrap();
    let stem = stem.as_str().unwrap();
    let name = format!("{stem}.md");
    let st = core.stage(id, b"doc text\n", &MediaType::Markdown).unwrap();
    let file = NewAttachment {
        name: name.as_str().into(),
        media: MediaType::Markdown,
        size: st.size,
        hash: st.hash,
        lines: st.lines,
    };
    run(
        core,
        id,
        &format!("u-{stem}"),
        CommandKind::UploadDoc {
            doc,
            file,
            cases: None,
        },
    );
    run(
        core,
        id,
        &format!("s-{stem}"),
        CommandKind::SubmitDoc { doc },
    );
    st.hash
}

fn approve(doc: DocKind, hash: pernix_model::ContentHash, via: Via) -> CommandKind {
    CommandKind::ApproveDoc {
        doc,
        hash,
        via,
        quote: None,
    }
}

/// `Some(true)` = a WaitingForeman doc flag, `Some(false)` = WaitingHuman, `None` = no doc flag.
fn doc_flag(core: &Core, id: ItemId) -> Option<bool> {
    core.derived(id)
        .unwrap()
        .flags
        .iter()
        .find(|f| matches!(f.reason, FlagReason::DocApproval(_)))
        .map(|f| f.kind == FlagKind::WaitingForeman)
}

/// The four flag sets of `id` equal a fresh `flag_sets` of the item as stored, under the
/// current defaults (D10).
fn assert_sets_fresh(env: &Env, core: &Core, id: ItemId, at: &str) {
    let dir = core.item_path(id).unwrap();
    let item = pernix_store::testing::load_dir(&dir, &mut Vec::new())
        .unwrap()
        .0;
    let board = IndexBoard {
        index: core.index(),
        matrix: core.matrix(),
        ci: &pernix_engine::ci::Recorder::default(),
        in_progress: core.in_progress(),
        auto_merge_default: core.auto_merge_default(),
        auto_approve_default: core.auto_approve_default(),
        roles: Default::default(),
    };
    let obs = Observations::default();
    let fresh =
        pernix_engine::derived::flag_sets(&item, &board, &obs, core.limit(), env.clock.now());
    let d = core.derived(id).unwrap();
    let got = (d.flags, d.other, d.other_approve, d.other_both);
    assert_eq!(got, fresh, "{at}: {:?}", item.title);
    let direct = pernix_rules::flags(&item, &board, &obs, core.limit(), env.clock.now());
    assert_eq!(d.flags, direct, "{at}: {:?} flags", item.title);
}

/// A Spec item with its requirements pending review and a green, approved PR without a grant:
/// both defaults change its flags while it follows them.
fn both_ready(env: &Env, k: &str, approve: Option<DocSet>, merge: Option<bool>) -> ItemId {
    let mut core = env.core();
    let id = create_own(&mut core, k, ItemType::Spec, approve, merge);
    submit_doc(&mut core, id, DocKind::Requirements);
    drop(core);
    let mut repo = env.repo();
    let mut item = repo.load(id).unwrap();
    item.status = Status::Pr;
    item.skips = Skips::NONE.with(Stage::Qa);
    let head = GitSha::parse(&"ab".repeat(20)).unwrap();
    // P3 merge pres: the verdict is on the item's head and a merge was requested.
    item.head = Some(head);
    item.pr = Some(PrState {
        number: 7,
        head,
        ci: Ci::Green,
        ci_at: Millis(NOW),
        conflict: false,
        verdict: PrVerdict::Approved,
        verdict_at: Some(Millis(NOW)),
        permission: None,
        merged: None,
        closed_at: None,
        cleanup_done: false,
        checks: Some(Box::new([pernix_model::Check {
            name: "build".into(),
            state: pernix_model::CheckState::Pass,
            url: None,
            at: Millis(NOW),
        }])),
        run_url: None,
        verdict_head: Some(head),
        merge_request: Some(pernix_model::MergeRequest {
            by: pernix_model::ActorRef::Human,
            at: Millis(NOW),
        }),
        merge_refused: None,
    });
    repo.save(&item, env.clock.now()).unwrap();
    id
}

/// Spec following both defaults, only Auto Merge, only Auto Approve, neither; a One-Off.
fn mixed(env: &Env) -> Vec<ItemId> {
    let mut v = vec![
        both_ready(env, "both", None, None),
        both_ready(env, "merge", Some(DocSet::NONE.with(DocKind::Design)), None),
        both_ready(env, "approve", None, Some(false)),
        both_ready(env, "neither", Some(DocSet::NONE), Some(true)),
    ];
    let mut core = env.core();
    v.push(create_own(&mut core, "one", ItemType::Task, None, None));
    v
}

/// R2.1, R2.2: no stored default = On; H sets it, stored at once, survives restart, beside
/// `inProgressLimit` and `autoMergeDefault` in their forms (D7).
#[test]
fn auto_approve_default_on_set_and_restart() {
    let env = Env::new();
    let mut core = env.core();
    assert!(core.auto_approve_default());
    let v = core.auto_approve_default_view();
    assert!(v.on);
    assert_eq!((v.changed_at, v.changed_by), (None, None));
    assert_eq!(env.settings(), None);

    let d = core
        .set_auto_approve_default(false, &Actor::Human, Channel::Ui)
        .unwrap();
    assert!(!d.on && !core.auto_approve_default());
    assert_eq!(core.auto_approve_default_view(), d);
    let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
    assert_eq!(
        file,
        serde_json::json!({"autoApproveDefault": {"on": false, "changedAt": NOW, "changedBy": "ui"}})
    );
    core.set_limit(5, &Actor::Human).unwrap();
    core.set_auto_merge_default(true, &Actor::Human, Channel::Ui)
        .unwrap();
    let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
    assert_eq!(file["inProgressLimit"], 5);
    assert_eq!(file["autoMergeDefault"]["on"], true);
    assert_eq!(file["autoApproveDefault"]["on"], false);
    drop(core);

    let mut core = env.core();
    assert!(!core.auto_approve_default(), "survives restart");
    assert!(core.auto_merge_default());
    assert_eq!(core.limit(), 5);
    core.set_auto_approve_default(true, &Actor::Human, Channel::CliHuman)
        .unwrap();
    drop(core);
    let core = env.core();
    assert!(core.auto_approve_default());
    assert_eq!(
        core.auto_approve_default_view().changed_by,
        Some(Channel::CliHuman)
    );
}

/// R2.5, R2.7, DF9: a bad `autoApproveDefault` reads off, the file stays, and limit and Auto
/// Merge saves keep its bytes; a set then replaces it.
#[test]
fn auto_approve_default_unreadable_is_off_file_kept() {
    let env = Env::new();
    for bad in [
        r#"{"inProgressLimit":5,"autoApproveDefault":{"on":"yes"}}"#,
        r#"{"inProgressLimit":5,"autoApproveDefault":7}"#,
        r#"{"inProgressLimit":5,"autoApproveDefault":{}}"#,
    ] {
        env.write_settings(bad);
        let mut core = env.core();
        assert!(!core.auto_approve_default(), "{bad}");
        assert!(!core.auto_approve_default_view().on, "{bad}");
        assert_eq!(core.limit(), 5, "{bad}: limit still read");
        assert_eq!(env.settings().as_deref(), Some(bad), "file unchanged");
        assert_eq!(env.bad_files(), 0, "{bad}");
        let raw: serde_json::Value = serde_json::from_str(bad).unwrap();
        core.set_limit(4, &Actor::Human).unwrap();
        core.set_auto_merge_default(true, &Actor::Human, Channel::Ui)
            .unwrap();
        let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
        assert_eq!(
            file["autoApproveDefault"], raw["autoApproveDefault"],
            "{bad}"
        );
        assert!(!core.auto_approve_default(), "{bad}: still off");
        drop(core);
        let mut core = env.core();
        assert!(!core.auto_approve_default(), "{bad}: off after restart");
        let d = core
            .set_auto_approve_default(true, &Actor::Human, Channel::Ui)
            .unwrap();
        assert!(d.on && core.auto_approve_default(), "{bad}");
        let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
        assert_eq!(file["autoApproveDefault"]["on"], true, "{bad}");
        drop(core);
        std::fs::remove_file(env.data().join("settings.json")).unwrap();
    }
}

/// R2.5, DF9: a whole file that is not an object is copied to `.bad-<ms>` and the Auto Approve
/// default reads off, through a later limit save and a restart; a file that cannot be read
/// stays as it is and reads off across restarts.
#[test]
fn auto_approve_default_off_when_file_unreadable() {
    let env = Env::new();
    env.write_settings("[1,2]");
    let mut core = env.core();
    assert!(!core.auto_approve_default());
    assert!(!core.auto_approve_default_view().on);
    assert!(!core.auto_merge_default());
    assert_eq!(env.bad_files(), 1, "bad bytes copied");
    core.set_limit(4, &Actor::Human).unwrap();
    drop(core);
    let core = env.core();
    assert!(!core.auto_approve_default(), "off after save and restart");
    assert_eq!(core.limit(), 4);
    drop(core);
    std::fs::remove_file(env.data().join("settings.json")).unwrap();

    let dir = env.data().join("settings.json");
    std::fs::create_dir_all(&dir).unwrap();
    for _ in 0..2 {
        let core = env.core();
        assert!(!core.auto_approve_default(), "unreadable");
        assert!(!core.auto_approve_default_view().on, "unreadable");
        assert!(dir.is_dir(), "unreadable file kept");
        assert_eq!(env.bad_files(), 1, "unreadable: nothing copied");
        drop(core);
    }
}

/// Global-experts D2: a `settings.json` that exists but cannot be read is never saved over, so
/// the global experts only it holds stay.
#[cfg(unix)]
#[test]
fn unreadable_file_is_never_saved_over() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new();
    let bytes = r#"{"inProgressLimit":3,"experts":[]}"#;
    env.write_settings(bytes);
    let path = env.data().join("settings.json");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o200)).unwrap();
    let mut core = env.core();
    assert!(core.set_limit(4, &Actor::Human).is_err(), "save refused");
    drop(core);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(env.settings().as_deref(), Some(bytes), "bytes kept");
}

/// R2.5, DF9: when the Off marker cannot be written the bad file stays, so restarts keep
/// reading Off, and a human set then saves (Off included).
#[test]
fn auto_approve_default_off_when_marker_write_fails() {
    let env = Env::new();
    env.write_settings("[1,2]");
    // A directory at the atomic write's temp path makes the marker write fail.
    let tmp = env.data().join("settings.json.tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let core = env.core();
    assert!(!core.auto_approve_default());
    assert!(!core.auto_approve_default_view().on);
    assert_eq!(env.settings().as_deref(), Some("[1,2]"), "bad file kept");
    assert_eq!(env.bad_files(), 1, "bad bytes copied");
    drop(core);
    let core = env.core();
    assert!(!core.auto_approve_default(), "off after restart");
    drop(core);
    let mut core = env.core();
    std::fs::remove_dir(&tmp).unwrap();
    let d = core
        .set_auto_approve_default(false, &Actor::Human, Channel::Ui)
        .unwrap();
    assert!(!d.on && d.changed_by == Some(Channel::Ui));
    let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
    assert_eq!(
        file["autoApproveDefault"]["changedBy"], "ui",
        "Off set saved"
    );
    core.set_auto_approve_default(true, &Actor::Human, Channel::Ui)
        .unwrap();
    drop(core);
    assert!(env.core().auto_approve_default(), "On set saved");
}

/// R2.3, R2.6, D11: only H sets; `changedAt`/`changedBy` per channel; no item history.
#[test]
fn approve_default_change_logged_and_stamped() {
    let env = Env::new();
    let mut core = env.core();
    let id = create_own(&mut core, "s", ItemType::Spec, None, None);
    let before = history_len(&mut core, id);
    for actor in [agent(), Actor::System] {
        assert!(
            matches!(
                core.set_auto_approve_default(false, &actor, Channel::CliTerminal),
                Err(CoreError::Rule(RuleError::HumanOnly {
                    action: Action::SetAutoApprove
                }))
            ),
            "{actor:?}"
        );
    }
    assert_eq!(env.settings(), None);
    assert!(core.auto_approve_default());

    env.clock.0.store(NOW + 5, Ordering::Relaxed);
    let d = core
        .set_auto_approve_default(false, &Actor::Human, Channel::CliHuman)
        .unwrap();
    assert_eq!(d.changed_at, Some(Millis(NOW + 5)));
    assert_eq!(d.changed_by, Some(Channel::CliHuman));
    let file: serde_json::Value = serde_json::from_str(&env.settings().unwrap()).unwrap();
    assert_eq!(file["autoApproveDefault"]["changedBy"], "cli-human");
    assert_eq!(file["autoApproveDefault"]["changedAt"], NOW + 5);
    assert_eq!(history_len(&mut core, id), before, "no item history");
}

/// R2.6: the stored value again changes nothing; an unstored default set to On is stored.
#[test]
fn same_approve_default_is_a_no_op() {
    let env = Env::new();
    let mut core = env.core();
    let d = core
        .set_auto_approve_default(true, &Actor::Human, Channel::Ui)
        .unwrap();
    assert_eq!(
        (d.changed_at, d.changed_by),
        (Some(Millis(NOW)), Some(Channel::Ui))
    );
    let file = env.settings();
    assert!(file.is_some(), "stored");
    env.clock.0.store(NOW + 5, Ordering::Relaxed);
    let again = core
        .set_auto_approve_default(true, &Actor::Human, Channel::CliHuman)
        .unwrap();
    assert_eq!(again, d);
    assert_eq!(env.settings(), file, "file unchanged");
    let off = core
        .set_auto_approve_default(false, &Actor::Human, Channel::CliHuman)
        .unwrap();
    assert_eq!(off.changed_at, Some(Millis(NOW + 5)));
}

/// R3.1, R3.2, R3.3: `autoApprove` = own ?? default set on Spec items, `[]` on One-Off, on
/// every listener; the UI listener alone carries own value and default.
#[test]
fn approve_resolved_every_combination() {
    let env = Env::new();
    let mut core = env.core();
    let one = DocSet::NONE.with(DocKind::Design);
    let tc = DocSet::NONE.with(DocKind::TestCases);
    let mut items = Vec::new();
    // R3.6: a Task's own set is test cases or none.
    for (n, (ty, owns)) in [
        (
            ItemType::Spec,
            &[None, Some(DocSet::ALL), Some(DocSet::NONE), Some(one)][..],
        ),
        (ItemType::Task, &[None, Some(DocSet::NONE), Some(tc)][..]),
    ]
    .into_iter()
    .enumerate()
    {
        for (m, &own) in owns.iter().enumerate() {
            let id = create_own(&mut core, &format!("i{n}{m}"), ty, own, None);
            items.push((ty, own, id));
        }
    }
    for default in [true, false, true] {
        core.set_auto_approve_default(default, &Actor::Human, Channel::Ui)
            .unwrap();
        for &(ty, own, id) in &items {
            let all = if ty == ItemType::Spec {
                DocSet::ALL
            } else {
                tc
            };
            let want = own.unwrap_or(if default { all } else { DocSet::NONE });
            let want = serde_json::to_value(want).unwrap();
            for ch in [Channel::Ui, Channel::CliHuman, Channel::CliTerminal] {
                let v = view(&mut core, id, ch);
                assert_eq!(v["autoApprove"], want, "{ty:?} {own:?} {default} {ch:?}");
                let setting = &v["autoApproveSetting"];
                if ch == Channel::Ui {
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

/// R3.5 (NFR "no item file I/O"): unset Spec items' doc flags follow the default without an
/// item read; own-valued items keep theirs. Item files are gone, so a load would fail.
#[test]
fn approve_default_change_reads_no_item_file() {
    let env = Env::new();
    let mut core = env.core();
    let unset = create_own(&mut core, "s", ItemType::Spec, None, None);
    let own = create_own(&mut core, "o", ItemType::Spec, Some(DocSet::ALL), None);
    for id in [unset, own] {
        submit_doc(&mut core, id, DocKind::Requirements);
    }
    assert_eq!(doc_flag(&core, unset), Some(true));
    assert_eq!(doc_flag(&core, own), Some(true));
    for id in [unset, own] {
        std::fs::remove_file(core.item_path(id).unwrap().join("item.md")).unwrap();
    }
    core.set_auto_approve_default(false, &Actor::Human, Channel::Ui)
        .unwrap();
    assert_eq!(
        doc_flag(&core, unset),
        Some(false),
        "unset follows the default"
    );
    assert_eq!(doc_flag(&core, own), Some(true), "own set untouched");
    core.set_auto_approve_default(true, &Actor::Human, Channel::Ui)
        .unwrap();
    assert_eq!(doc_flag(&core, unset), Some(true));
    assert_eq!(doc_flag(&core, own), Some(true));
}

/// R3.5, D10: every flip sequence over both defaults leaves all four precomputed sets equal to
/// a fresh `flag_sets` (and `flags` equal to a fresh `flags()`), for Specs following both,
/// one or neither default and a One-Off.
#[test]
fn flag_sets_two_defaults_match_fresh_derive() {
    let env = Env::new();
    let ids = mixed(&env);
    let mut core = env.core();
    for &id in &ids {
        assert_sets_fresh(&env, &core, id, "start");
    }
    assert_eq!(doc_flag(&core, ids[0]), Some(true), "fixture: foreman doc");
    assert!(merge_flag(&core, ids[0]), "fixture: waits on permission");
    // Visits all four (merge, approve) states and returns to each through both paths.
    let seq = ["m", "a", "m", "a", "a", "m", "m", "a", "m", "m"];
    for (n, f) in seq.iter().enumerate() {
        if *f == "m" {
            let on = !core.auto_merge_default();
            core.set_auto_merge_default(on, &Actor::Human, Channel::Ui)
                .unwrap();
        } else {
            let on = !core.auto_approve_default();
            core.set_auto_approve_default(on, &Actor::Human, Channel::Ui)
                .unwrap();
        }
        let at = format!("step {n} {f}");
        for &id in &ids {
            assert_sets_fresh(&env, &core, id, &at);
        }
        let (m, a) = (core.auto_merge_default(), core.auto_approve_default());
        assert_eq!(doc_flag(&core, ids[0]), Some(a), "{at}");
        assert_eq!(
            doc_flag(&core, ids[1]),
            Some(false),
            "{at}: own set without the doc"
        );
        assert_eq!(doc_flag(&core, ids[2]), Some(a), "{at}");
        assert_eq!(doc_flag(&core, ids[3]), Some(false), "{at}: own none");
        // One flag per kind, oldest wins: a WaitingHuman doc flag hides MergePermission.
        if a {
            assert_eq!(merge_flag(&core, ids[0]), !m, "{at}");
            assert!(merge_flag(&core, ids[2]), "{at}: own Off");
        }
    }
}

/// D10 proof (b): on one `&mut Core` with no command between the calls (one `with_core` hold),
/// flip Auto Merge then Auto Approve, and in a second run the reverse; after each flip every
/// item's four sets equal a fresh `flag_sets` under the current defaults.
#[test]
fn both_defaults_flip_in_one_hold_match_fresh_derive() {
    for merge_first in [true, false] {
        let env = Env::new();
        let ids = mixed(&env);
        let mut core = env.core();
        let c = &mut core;
        let flips: [&dyn Fn(&mut Core); 2] = if merge_first {
            [
                &|c| {
                    c.set_auto_merge_default(true, &Actor::Human, Channel::Ui)
                        .unwrap();
                },
                &|c| {
                    c.set_auto_approve_default(false, &Actor::Human, Channel::Ui)
                        .unwrap();
                },
            ]
        } else {
            [
                &|c| {
                    c.set_auto_approve_default(false, &Actor::Human, Channel::Ui)
                        .unwrap();
                },
                &|c| {
                    c.set_auto_merge_default(true, &Actor::Human, Channel::Ui)
                        .unwrap();
                },
            ]
        };
        for (n, flip) in flips.iter().enumerate() {
            flip(c);
            for &id in &ids {
                assert_sets_fresh(&env, c, id, &format!("merge_first {merge_first} flip {n}"));
            }
        }
        assert!(c.auto_merge_default() && !c.auto_approve_default());
        assert!(!merge_flag(c, ids[0]), "{merge_first}");
        assert_eq!(doc_flag(c, ids[0]), Some(false), "{merge_first}");
    }
}

/// R3.6, K8: a sealed item's files stay byte-identical whatever the default; its read value
/// follows R3.1.
#[test]
fn sealed_bytes_unchanged_on_approve_default_change() {
    let env = Env::new();
    let mut core = env.core();
    let id = create_own(&mut core, "s", ItemType::Spec, None, None);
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
    for on in [false, true, false] {
        core.set_auto_approve_default(on, &Actor::Human, Channel::Ui)
            .unwrap();
        assert_eq!(item_files(&core, id), before, "default {on}");
        let want = serde_json::to_value(if on { DocSet::ALL } else { DocSet::NONE }).unwrap();
        assert_eq!(view(&mut core, id, Channel::Ui)["autoApprove"], want);
    }
    core.verify_seals();
    assert_eq!(view(&mut core, id, Channel::Ui)["seal"], "match");
}

/// R5.2: a default change is never refused for an item with an approved doc; the item's
/// resolved set follows the new default and its files stay unchanged.
#[test]
fn approve_default_change_ignores_lock() {
    let env = Env::new();
    let mut core = env.core();
    let id = create_own(&mut core, "s", ItemType::Spec, None, None);
    let hash = submit_doc(&mut core, id, DocKind::Requirements);
    run(
        &mut core,
        id,
        "a1",
        approve(DocKind::Requirements, hash, Via::Ui),
    );
    assert_eq!(
        core.derived(id).unwrap().gates.unwrap()[0],
        DocGate::Approved
    );
    let before = item_files(&core, id);
    for on in [false, true, false] {
        core.set_auto_approve_default(on, &Actor::Human, Channel::Ui)
            .unwrap();
        let want = serde_json::to_value(if on { DocSet::ALL } else { DocSet::NONE }).unwrap();
        assert_eq!(
            view(&mut core, id, Channel::Ui)["autoApprove"],
            want,
            "{on}"
        );
        assert_eq!(item_files(&core, id), before, "{on}");
    }
}

/// R3.7 (D10): a flip to off arriving while FM's `ApproveDoc --via auto-approve` holds the core
/// (after its save, before its derive) runs after it; the approval checked before the flip
/// stands, one checked after it is refused `HumanOnly`. The reverse order refuses at once.
/// Std channels only, no sleep.
#[test]
fn approve_default_flip_during_command_never_stale() {
    let refused = |r: Result<(), CoreError>| {
        matches!(
            r,
            Err(CoreError::Rule(RuleError::HumanOnly {
                action: Action::ApproveDoc
            }))
        )
    };
    // Flip during the command.
    let env = Env::new();
    let mut core = env.core();
    let id = create_own(&mut core, "s", ItemType::Spec, None, None);
    let req = submit_doc(&mut core, id, DocKind::Requirements);
    let des = submit_doc(&mut core, id, DocKind::Design);
    assert_eq!(doc_flag(&core, id), Some(true));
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
            let kind = approve(DocKind::Requirements, req, Via::AutoApprove);
            run_as(&mut c, id, "fa1", kind, &agent(), Channel::CliTerminal).unwrap();
            order.lock().unwrap().push("command");
        })
    };
    saved.recv().unwrap();
    assert!(
        core.try_lock().is_err(),
        "core held at the save-to-derive point"
    );
    let b = {
        let (core, order) = (Arc::clone(&core), Arc::clone(&order));
        std::thread::spawn(move || {
            let mut c = core.lock().unwrap();
            c.set_auto_approve_default(false, &Actor::Human, Channel::Ui)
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
    let gates = c.derived(id).unwrap().gates.unwrap();
    assert_eq!(
        (gates[0], gates[1]),
        (DocGate::Approved, DocGate::PendingReview)
    );
    assert_eq!(doc_flag(&c, id), Some(false), "design waits on the human");
    assert_sets_fresh(&env, &c, id, "flip during");
    let kind = approve(DocKind::Design, des, Via::AutoApprove);
    assert!(refused(run_as(
        &mut c,
        id,
        "fa2",
        kind,
        &agent(),
        Channel::CliTerminal
    )));
    assert_sets_fresh(&env, &c, id, "after refusal");
    drop(c);

    // Flip, then the command.
    let env = Env::new();
    let mut core = env.core();
    let id = create_own(&mut core, "s", ItemType::Spec, None, None);
    let req = submit_doc(&mut core, id, DocKind::Requirements);
    core.set_auto_approve_default(false, &Actor::Human, Channel::Ui)
        .unwrap();
    let kind = approve(DocKind::Requirements, req, Via::AutoApprove);
    assert!(refused(run_as(
        &mut core,
        id,
        "fa1",
        kind,
        &agent(),
        Channel::CliTerminal
    )));
    assert_eq!(
        core.derived(id).unwrap().gates.unwrap()[0],
        DocGate::PendingReview
    );
    assert_eq!(doc_flag(&core, id), Some(false));
    assert_sets_fresh(&env, &core, id, "flip then command");
}

// ---- Listen addresses (listen-addresses C2, C3) ----

fn add(core: &mut Core, addr: &str, allow: bool) -> Result<ListenAddr, CoreError> {
    let req = AddListenAddr {
        addr: addr.into(),
        allow_unencrypted: allow,
    };
    core.add_listen_addr(&req, true, &Actor::Human, Channel::Ui)
}

fn listen_err(code: ListenRefusal) -> RuleError {
    RuleError::Listen { code }
}

fn file(env: &Env) -> serde_json::Value {
    serde_json::from_str(&env.settings().unwrap()).unwrap()
}

/// R1.1, R1.2, R2.6: add and remove write `listenAddrs`, unknown keys survive, a restart reads
/// the list back, a refusal writes nothing.
#[test]
fn listen_addrs_round_trip_keeps_unknown_keys() {
    let env = Env::new();
    env.write_settings(r#"{"inProgressLimit":5,"later":[1]}"#);
    let mut core = env.core();
    assert!(core.listen_addrs().is_empty());
    let a = add(&mut core, "100.101.102.103", true).unwrap();
    assert!(
        !a.allow_unencrypted,
        "Tailscale never stores the permission"
    );
    add(&mut core, "192.168.1.20", true).unwrap();
    let want = serde_json::json!({
        "inProgressLimit": 5,
        "later": [1],
        "listenAddrs": [
            {"addr": "100.101.102.103"},
            {"addr": "192.168.1.20", "allowUnencrypted": true}
        ]
    });
    assert_eq!(file(&env), want);
    let before = env.settings();
    for (text, allow, code) in [
        ("10.0.0.5", false, ListenRefusal::UnencryptedNotAllowed),
        ("192.168.1.20", true, ListenRefusal::Duplicate),
        ("localhost", true, ListenRefusal::AlreadyOn),
    ] {
        let e = add(&mut core, text, allow).unwrap_err();
        assert!(
            matches!(e, CoreError::Rule(ref r) if *r == listen_err(code)),
            "{e:?}"
        );
    }
    assert_eq!(env.settings(), before, "refusals write nothing");
    drop(core);

    let mut core = env.core();
    assert_eq!(core.limit(), 5);
    let kept: Vec<_> = core
        .listen_addrs()
        .iter()
        .map(|a| a.addr.to_string())
        .collect();
    assert_eq!(kept, ["100.101.102.103", "192.168.1.20"]);
    let ip = core
        .remove_listen_addr("100.101.102.103", &Actor::Human, Channel::CliHuman)
        .unwrap();
    assert_eq!(ip.to_string(), "100.101.102.103");
    let e = core
        .remove_listen_addr("100.101.102.103", &Actor::Human, Channel::CliHuman)
        .unwrap_err();
    assert!(
        matches!(e, CoreError::Rule(ref r) if *r == listen_err(ListenRefusal::NotConfigured)),
        "{e:?}"
    );
    let e = core
        .remove_listen_addr("127.0.0.1", &Actor::Human, Channel::CliHuman)
        .unwrap_err();
    assert!(
        matches!(e, CoreError::Rule(ref r) if *r == listen_err(ListenRefusal::LoopbackFixed)),
        "{e:?}"
    );
    core.remove_listen_addr("192.168.1.20", &Actor::Human, Channel::Ui)
        .unwrap();
    assert_eq!(
        file(&env),
        serde_json::json!({"inProgressLimit": 5, "later": [1], "listenAddrs": []})
    );
}

/// R2.5: each stored entry is checked alone; bad ones are dropped from the effective list and
/// the file stays until the next listen write, which writes the effective list.
#[test]
fn bad_listen_entry_dropped_others_kept() {
    let env = Env::new();
    let mut entries = vec![
        serde_json::json!({"addr": "100.101.102.103"}),
        serde_json::json!({"addr": "nope"}),
        serde_json::json!({"addr": "0.0.0.0", "allowUnencrypted": true}),
        serde_json::json!({"addr": "127.0.0.1", "allowUnencrypted": true}),
        serde_json::json!({"addr": "192.168.1.30"}),
        serde_json::json!({"addr": "fd7a:115c:a1e0::1"}),
        serde_json::json!({"addr": "fd7a:115c:a1e0:0:0:0:0:1"}),
        serde_json::json!({"addr": "192.168.1.20", "allowUnencrypted": true}),
        serde_json::json!({"addr": "100.64.0.9", "allowUnencrypted": true}),
        serde_json::json!({"x": 1}),
        serde_json::json!(7),
    ];
    // 4 good so far; 12 more fill to 16, the last two are dropped (`too-many`).
    entries.extend((1..=14).map(|i| serde_json::json!({"addr": format!("100.64.1.{i}")})));
    let text = serde_json::json!({"listenAddrs": entries, "later": true}).to_string();
    env.write_settings(&text);
    let mut core = env.core();
    let kept: Vec<_> = core
        .listen_addrs()
        .iter()
        .map(|a| a.addr.to_string())
        .collect();
    let mut want = vec![
        "100.101.102.103",
        "fd7a:115c:a1e0::1",
        "192.168.1.20",
        "100.64.0.9",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    want.extend((1..=12).map(|i| format!("100.64.1.{i}")));
    assert_eq!(kept, want);
    assert!(core.listen_addrs()[2].allow_unencrypted);
    assert!(
        core.listen_addrs()[3].allow_unencrypted,
        "stored permission kept: CGNAT off Tailscale needs it (RL14)"
    );
    let raw = std::fs::read_to_string(env.data().join("settings.json")).unwrap();
    assert_eq!(raw, text, "file kept");
    assert_eq!(env.bad_files(), 0);

    core.remove_listen_addr("100.64.1.12", &Actor::Human, Channel::Ui)
        .unwrap();
    let f = file(&env);
    assert_eq!(f["later"], true);
    assert_eq!(f["listenAddrs"].as_array().unwrap().len(), 15);
    assert_eq!(
        f["listenAddrs"][1],
        serde_json::json!({"addr": "fd7a:115c:a1e0::1"})
    );
}

/// R2.5, R2.6: a `listenAddrs` that is not an array reads as none and survives other saves;
/// a listen write replaces it.
#[test]
fn non_array_listen_key_kept_on_other_save() {
    let env = Env::new();
    env.write_settings(r#"{"listenAddrs":{"addr":"100.101.102.103"}}"#);
    let mut core = env.core();
    assert!(core.listen_addrs().is_empty());
    core.set_limit(4, &Actor::Human).unwrap();
    assert_eq!(
        file(&env),
        serde_json::json!({"inProgressLimit": 4, "listenAddrs": {"addr": "100.101.102.103"}})
    );
    add(&mut core, "100.101.102.103", false).unwrap();
    assert_eq!(
        file(&env),
        serde_json::json!({"inProgressLimit": 4, "listenAddrs": [{"addr": "100.101.102.103"}]})
    );
}

/// R1.8: only the human adds or removes, as `SetAutoMerge`; nothing is written.
#[test]
fn listen_addrs_human_only() {
    let env = Env::new();
    let mut core = env.core();
    let req = AddListenAddr {
        addr: "100.101.102.103".into(),
        allow_unencrypted: false,
    };
    let want = RuleError::HumanOnly {
        action: Action::SetListenAddrs,
    };
    for actor in [agent(), Actor::System] {
        let e = core.add_listen_addr(&req, true, &actor, Channel::CliTerminal);
        assert!(
            matches!(e, Err(CoreError::Rule(ref r)) if *r == want),
            "{e:?}"
        );
        let e = core.remove_listen_addr("100.101.102.103", &actor, Channel::CliTerminal);
        assert!(
            matches!(e, Err(CoreError::Rule(ref r)) if *r == want),
            "{e:?}"
        );
    }
    assert_eq!(env.settings(), None);
    assert!(core.listen_addrs().is_empty());
}

/// R1.10: a failed `settings.json` write changes nothing.
#[test]
fn listen_save_failure_changes_nothing() {
    let env = Env::new();
    let mut core = env.core();
    add(&mut core, "100.101.102.103", false).unwrap();
    let path = env.data().join("settings.json");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let e = add(&mut core, "100.101.102.104", false);
    assert!(matches!(e, Err(CoreError::Store(_))), "{e:?}");
    let e = core.remove_listen_addr("100.101.102.103", &Actor::Human, Channel::Ui);
    assert!(matches!(e, Err(CoreError::Store(_))), "{e:?}");
    let kept: Vec<_> = core
        .listen_addrs()
        .iter()
        .map(|a| a.addr.to_string())
        .collect();
    assert_eq!(kept, ["100.101.102.103"]);
}

/// Cards per column (cards-per-column C2, R2.1-R2.4): unset reads 7; a whole number 1..=99 is
/// stored in `settings.json` and survives a restart; a value outside the range changes nothing.
#[test]
fn cards_per_column_default_set_and_restart() {
    let env = Env::new();
    let mut core = env.core();
    assert_eq!(core.cards_per_column(), 7);
    assert_eq!(env.settings(), None);
    assert_eq!(
        core.set_cards_per_column(30, &Actor::Human, None).unwrap(),
        30
    );
    assert_eq!(file(&env)["cardsPerColumn"], 30);
    drop(core);
    let mut core = env.core();
    assert_eq!(core.cards_per_column(), 30);
    for n in [0, 100] {
        let e = core.set_cards_per_column(n, &Actor::Human, None);
        assert!(
            matches!(e, Err(CoreError::BadRequest("cardsPerColumn"))),
            "{e:?}"
        );
    }
    assert_eq!(core.cards_per_column(), 30);
    assert_eq!(file(&env)["cardsPerColumn"], 30);
    assert_eq!(
        core.set_cards_per_column(1, &Actor::Human, None).unwrap(),
        1
    );
    assert_eq!(
        core.set_cards_per_column(99, &Actor::Human, None).unwrap(),
        99
    );
}

/// Cards per column (R2.5): a damaged stored value reads as 7 and the daemon opens; saving another
/// setting keeps the damaged key as read.
#[test]
fn cards_per_column_damaged_reads_seven_file_kept() {
    for bad in [
        r#"{"cardsPerColumn":0}"#,
        r#"{"cardsPerColumn":100}"#,
        r#"{"cardsPerColumn":7.5}"#,
        r#"{"cardsPerColumn":"7"}"#,
        r#"{"cardsPerColumn":true}"#,
        r#"{"cardsPerColumn":-1}"#,
        r#"{"cardsPerColumn":null}"#,
    ] {
        let env = Env::new();
        env.write_settings(bad);
        let mut core = env.core();
        assert_eq!(core.cards_per_column(), 7, "{bad}");
        core.set_auto_merge_default(true, &Actor::Human, Channel::Ui)
            .unwrap();
        let want: serde_json::Value = serde_json::from_str(bad).unwrap();
        assert_eq!(
            file(&env)["cardsPerColumn"],
            want["cardsPerColumn"],
            "{bad}"
        );
    }
}

/// Cards per column (R2.2, foreman-messages R7.5, R7.8): the human, or the foreman with the human's
/// words. Everyone else is refused and nothing is written. The words survive a restart.
#[test]
fn cards_per_column_who_may_set() {
    let env = Env::new();
    let mut core = env.core();
    let worker = match agent() {
        Actor::Agent(a) => Actor::Agent(AgentActor {
            foreman: false,
            ..a
        }),
        _ => unreachable!(),
    };
    let human_only = RuleError::HumanOnly {
        action: Action::SetCardsPerColumn,
    };
    let text = |q: &str| RuleError::Text(pernix_model::text::check_quote(q).unwrap_err());
    let long = "x".repeat(8193);
    for (actor, quote, want) in [
        (worker, None, human_only.clone()),
        (worker, Some("Nine cards."), human_only.clone()),
        (Actor::System, None, human_only),
        (agent(), None, RuleError::HumanWordRequired),
        (agent(), Some(" "), text(" ")),
        (agent(), Some(&*long), text(&long)),
    ] {
        match core.set_cards_per_column(9, &actor, quote.map(Into::into)) {
            Err(CoreError::Rule(e)) => assert_eq!(e, want),
            r => panic!("{actor:?}: {r:?}"),
        }
    }
    assert_eq!(env.settings(), None);
    assert_eq!(core.cards_per_column(), 7);

    let set = core.set_cards_per_column(9, &agent(), Some("Nine cards.".into()));
    assert_eq!(set.unwrap(), 9);
    let check = |core: Core| {
        let v = core.cards_per_column_view();
        assert_eq!(v.cards_per_column, 9);
        let [h] = &v.history[..] else {
            panic!("{:?}", v.history)
        };
        assert_eq!(
            (h.cards_per_column, h.by, &*h.quote),
            (9, agent(), "Nine cards.")
        );
    };
    check(core);
    check(env.core());
}

/// pause-agents C1: `projectPauses` reads back, the last change of a project decides, an
/// unreadable entry is dropped, a save keeps the other keys.
#[test]
fn project_pauses_round_trip_drops_bad_entry_keeps_other_keys() {
    let env = Env::new();
    env.write_settings(
        r#"{"inProgressLimit":5,"later":[1],"upgradeNews":{"1":7,"2":9},"projectPauses":[
            {"project":"pernix","paused":true,"reason":"Orca Restart","at":10,"by":"human","quote":"stop it"},
            {"bogus":true},
            {"project":"api","paused":true,"at":11,"by":"human"},
            {"project":"api","paused":false,"at":12,"by":"human"}
        ]}"#,
    );
    let data = DataDir(env.data());
    let s = settings::load(&data, Millis(0));
    assert_eq!(s.pauses.len(), 3);
    let paused: Vec<_> = s.paused().map(|(k, c)| (k.to_owned(), c.at)).collect();
    assert_eq!(paused, [("pernix".to_owned(), Millis(10))]);
    let news: Vec<_> = s.upgrade_news.iter().map(|(n, at)| (*n, at.0)).collect();
    assert_eq!(news, [(1, 7), (2, 9)]);
    settings::save(&data, &s).unwrap();
    let text = std::fs::read_to_string(env.data().join("settings.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&text).unwrap(),
        serde_json::json!({
            "inProgressLimit": 5,
            "later": [1],
            "upgradeNews": {"1": 7, "2": 9},
            "projectPauses": [
                {"project": "pernix", "paused": true, "reason": "Orca Restart", "at": 10, "by": "human", "quote": "stop it"},
                {"project": "api", "paused": true, "at": 11, "by": "human"},
                {"project": "api", "paused": false, "at": 12, "by": "human"}
            ]
        })
    );
}

// ---- global experts (global experts D2) ----

fn add_global(
    core: &mut Core,
    k: &str,
) -> Result<pernix_model::wire::ProjectWriteResult, CoreError> {
    let c = pernix_model::wire::ProjectCommand::AddExpert {
        name: "PostgreSQL DBA".into(),
        description: "Schema design".into(),
        instructions: "You are a DBA.".into(),
        agent: None,
        reason: None,
        git: Some(true),
    };
    core.global_expert_command(&c, parse_idem_key(k).unwrap(), &Actor::Human, Channel::Ui)
}

/// global experts R1.7 (D2): an unreadable `experts` entry is left out, and a later write
/// keeps it in the file.
#[test]
fn global_expert_bad_entry_survives_write() {
    let env = Env::new();
    env.write_settings(r#"{"experts":[{"bogus":true}]}"#);
    let mut core = env.core();
    add_global(&mut core, "g1").unwrap();
    let f = file(&env);
    let list = f["experts"].as_array().unwrap();
    assert_eq!(list.len(), 2, "{f}");
    assert_eq!(list[0], serde_json::json!({"bogus": true}));
    assert_eq!(list[1]["name"], "PostgreSQL DBA");
    assert_eq!(list[1]["project"], settings::GLOBAL);
    assert_eq!(
        settings::load(&DataDir(env.data()), Millis(0))
            .experts
            .len(),
        1
    );
    // An entry of another project (a pasted `experts.jsonl` line) is unreadable too.
    let mut other = list[1].clone();
    other["project"] = "api".into();
    env.write_settings(&serde_json::json!({ "experts": [list[1].clone(), other] }).to_string());
    assert_eq!(
        settings::load(&DataDir(env.data()), Millis(0))
            .experts
            .len(),
        1
    );
}

/// global experts D2: `experts` that is no array: no global experts, writes refused, the value
/// stays.
#[test]
fn global_experts_no_array_refuses_write() {
    let env = Env::new();
    let bad = r#"{"experts":{"x":1}}"#;
    env.write_settings(bad);
    let mut core = env.core();
    assert!(matches!(
        add_global(&mut core, "g1"),
        Err(CoreError::Unavailable("experts"))
    ));
    assert_eq!(env.settings().as_deref(), Some(bad), "file unchanged");
    let s = settings::load(&DataDir(env.data()), Millis(0));
    assert!(s.experts.is_empty() && s.experts_bad);
}

/// one expert in several projects D3: an unreadable `localExperts` entry survives a write, the
/// lines pushed after it are served after a reload in their order, and an entry of a project
/// nobody knows stays.
#[test]
fn local_expert_bad_entry_survives_write() {
    let env = Env::new();
    let mut core = env.core();
    add_global(&mut core, "g1").unwrap();
    let ev = settings::load(&DataDir(env.data()), Millis(0)).experts[0].clone();
    env.write_settings(r#"{"localExperts":[{"bogus":true}]}"#);
    let mut s = settings::load(&DataDir(env.data()), Millis(0));
    let api = ProjectEvent {
        project: parse_project_key("api").unwrap(),
        ..ev.clone()
    };
    let ghost = ProjectEvent {
        project: parse_project_key("ghost").unwrap(),
        ..ev
    };
    settings::push_local(&mut s, vec![api, ghost]).unwrap();
    settings::save(&DataDir(env.data()), &s).unwrap();
    let f = file(&env);
    let list = f["localExperts"].as_array().unwrap();
    assert_eq!(list.len(), 3, "{f}");
    assert_eq!(list[0], serde_json::json!({"bogus": true}));
    assert_eq!(list[1]["project"], "api");
    assert_eq!(list[2]["project"], "ghost");
    let r = settings::load(&DataDir(env.data()), Millis(0));
    let projects: Vec<&str> = r.local_experts.iter().map(|e| e.project.as_str()).collect();
    assert_eq!(projects, ["api", "ghost"]);
    assert!(!r.local_experts_bad);
}

/// Agent matrix of the Form help tests: claude offers haiku (low, medium) and opus (high), codex
/// lists no model.
const AI_MATRIX: &str = r#"{"source":"stale","readAt":null,"reason":null,"agents":[{"name":"claude","label":"claude","isDefault":true,"models":[{"id":"haiku","label":"haiku","isDefault":true,"efforts":["low","medium"],"recommended":false},{"id":"opus","label":"opus","isDefault":false,"efforts":["high"],"recommended":true}]},{"name":"codex","label":"codex","isDefault":false,"models":[]}]}"#;

/// Same as `AI_MATRIX`, but claude lacks haiku.
const AI_MATRIX_NO_HAIKU: &str = r#"{"source":"stale","readAt":null,"reason":null,"agents":[{"name":"claude","label":"claude","isDefault":true,"models":[{"id":"opus","label":"opus","isDefault":true,"efforts":["high"],"recommended":true}]}]}"#;

fn ai(agent: &str, model: Option<&str>, effort: Option<&str>) -> RoleAgent {
    RoleAgent {
        agent: parse_agent_name(agent).unwrap(),
        model: model.map(|m| parse_model_name(m).unwrap()),
        effort: effort.map(|e| Effort::parse(e).unwrap()),
    }
}

fn write_agents(env: &Env, matrix: &str) {
    std::fs::create_dir_all(env.data()).unwrap();
    std::fs::write(env.data().join("agents.json"), matrix).unwrap();
}

/// assist-agent R1.7, D5: an unreadable last change is the default, an older change does not
/// count again, and a save keeps the raw entries.
#[test]
fn ai_help_bad_last_change_is_default_and_survives_save() {
    let env = Env::new();
    let good = AiHelpSet {
        entry: Some(ai("codex", None, None)),
        at: Millis(1),
        by: Actor::Human,
        quote: None,
    };
    let raw = serde_json::json!({ "aiHelp": [good, { "at": 2 }] });
    env.write_settings(&raw.to_string());
    let mut core = env.core();
    assert_eq!(core.ai_help_entry(), RoleAgent::ai_help_builtin());
    assert_eq!(core.ai_help_view().entry, None);
    core.set_cards_per_column(9, &agent(), Some("Nine cards.".into()))
        .unwrap();
    assert_eq!(file(&env)["aiHelp"], raw["aiHelp"]);
    drop(core);
    assert_eq!(env.core().ai_help_entry(), RoleAgent::ai_help_builtin());
}

/// Help chats 1: an unreadable last `helpChats` change is the default, and a save keeps the raw
/// entries.
#[test]
fn help_chats_bad_last_change_is_default_and_survives_save() {
    let env = Env::new();
    let good = AiHelpSet {
        entry: Some(ai("opencode", None, None)),
        at: Millis(1),
        by: Actor::Human,
        quote: None,
    };
    let raw = serde_json::json!({ "helpChats": [good, { "at": 2 }] });
    env.write_settings(&raw.to_string());
    let mut core = env.core();
    assert_eq!(core.help_chats_entry(), RoleAgent::builtin());
    assert_eq!(core.help_chats_view().entry, None);
    core.set_cards_per_column(9, &agent(), Some("Nine cards.".into()))
        .unwrap();
    assert_eq!(file(&env)["helpChats"], raw["helpChats"]);
    drop(core);
    assert_eq!(env.core().help_chats_entry(), RoleAgent::builtin());
}

/// `settings.json` with `upgradeNews`, which `Env::settings` leaves out.
fn on_disk(env: &Env) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(env.data().join("settings.json")).unwrap()).unwrap()
}

/// Help chats 1: the start that first writes `upgradeNews` changes no other key. `helpChats` keeps
/// its history, an unreadable entry of it too, and the setting still applies.
#[test]
fn upgrade_news_keeps_help_chats_and_its_history() {
    let env = Env::new();
    let set = |agent: &str, at: i64| AiHelpSet {
        entry: Some(ai(agent, None, None)),
        at: Millis(at),
        by: Actor::Human,
        quote: Some("Use it.".into()),
    };
    let mut want = serde_json::json!({
        "helpChats": [set("claude", 1), { "at": 2 }, set("opencode", 3)],
        "later": [1],
    });
    env.write_settings(&want.to_string());
    for _ in 0..2 {
        let view = env.core().help_chats_view();
        assert_eq!(view.entry, Some(ai("opencode", None, None)));
        assert_eq!(view.history.len(), 2);
        want["upgradeNews"] = serde_json::json!({ "1": NOW, "2": NOW });
        assert_eq!(on_disk(&env), want);
    }
}

/// Help chats 1: an unreadable `helpChats` value stays in the file through the start that writes
/// `upgradeNews`. A start that has to leave the file alone writes neither.
#[test]
fn upgrade_news_keeps_unreadable_help_chats() {
    for bad in [
        serde_json::json!({ "x": 1 }),
        serde_json::json!("opencode"),
        serde_json::json!([{ "at": 2 }]),
    ] {
        let env = Env::new();
        env.write_settings(&serde_json::json!({ "helpChats": bad }).to_string());
        assert_eq!(env.core().help_chats_entry(), RoleAgent::builtin());
        let f = on_disk(&env);
        assert_eq!(f["helpChats"], bad);
        assert_eq!(f["upgradeNews"], serde_json::json!({ "1": NOW, "2": NOW }));

        for (key, value) in [
            ("autoApproveDefault", serde_json::json!(7)),
            ("listenAddrs", serde_json::json!("x")),
        ] {
            let env = Env::new();
            let raw = serde_json::json!({ "helpChats": bad, key: value });
            env.write_settings(&raw.to_string());
            drop(env.core());
            assert_eq!(on_disk(&env), raw, "{key}: the file stays");
        }
    }
}

/// assist-agent D5: `aiHelp` present but no array: default, writes refused, the value stays.
#[test]
fn ai_help_no_array_refuses_write() {
    let env = Env::new();
    env.write_settings(r#"{"aiHelp":"nope"}"#);
    let mut core = env.core();
    let set = SetAiHelp {
        entry: Some(ai("codex", None, None)),
        quote: Some("Use codex.".into()),
    };
    assert!(matches!(
        core.set_ai_help(set, &agent()),
        Err(CoreError::Unavailable("aiHelp"))
    ));
    assert_eq!(file(&env)["aiHelp"], "nope");
    assert_eq!(core.ai_help_entry(), RoleAgent::ai_help_builtin());
}

/// Help chats 1, R12.1, R12.3, R12.10: `helpChats` is its own key and its default is
/// `claude`, `opus`, `medium`. Codex is refused by the gate, and an unknown agent is refused with
/// the Help chats agents. Form help's key stays unchanged.
#[test]
fn help_chats_own_key_default_and_agents() {
    let env = Env::new();
    let mut core = env.core();
    assert_eq!(core.help_chats_entry(), RoleAgent::builtin());
    let set = |agent: &str| SetAiHelp {
        entry: Some(ai(agent, None, None)),
        quote: Some("Use it.".into()),
    };
    core.set_help_chats(set("opencode"), &agent()).unwrap();
    assert_eq!(
        core.help_chats_view().entry,
        Some(ai("opencode", None, None))
    );
    assert!(
        !core
            .help_chats_view()
            .agents
            .iter()
            .any(|a| &**a == "codex")
    );
    assert!(core.set_help_chats(set("codex"), &agent()).is_err());
    let Err(CoreError::Rule(rule)) = core.set_help_chats(set("ghost"), &agent()) else {
        panic!("an unknown agent is a rule refusal")
    };
    assert_eq!(
        rule.to_string(),
        "Help can't run on this agent: ghost is not a Help chats agent; use claude or opencode or antigravity."
    );
    assert_eq!(file(&env)["helpChats"].as_array().map(Vec::len), Some(1));
    assert!(file(&env).get("aiHelp").is_none());
    assert_eq!(core.ai_help_entry(), RoleAgent::ai_help_builtin());
}

/// assist-agent R1.6: the setting survives a restart, its quote kept in history.
#[test]
fn ai_help_restart_keeps_setting() {
    let env = Env::new();
    let mut core = env.core();
    let set = SetAiHelp {
        entry: Some(ai("codex", None, None)),
        quote: Some("Use codex.".into()),
    };
    core.set_ai_help(set, &agent()).unwrap();
    drop(core);
    let view = env.core().ai_help_view();
    assert_eq!(view.entry, Some(ai("codex", None, None)));
    let [h] = &view.history[..] else {
        panic!("{:?}", view.history)
    };
    assert_eq!((h.by, h.quote.as_deref()), (agent(), Some("Use codex.")));
}

/// Help chats 1: an `aiHelp` value written before the split reads as Form help after two starts,
/// with its history, and `helpChats` stays at its default.
#[test]
fn ai_help_old_value_reads_as_form_help_after_two_starts() {
    let env = Env::new();
    let old = AiHelpSet {
        entry: Some(ai("codex", None, None)),
        at: Millis(1),
        by: Actor::Human,
        quote: Some("Use codex.".into()),
    };
    env.write_settings(&serde_json::json!({ "aiHelp": [old] }).to_string());
    for _ in 0..2 {
        let view = env.core().ai_help_view();
        assert_eq!(view.entry, Some(ai("codex", None, None)));
        let [h] = &view.history[..] else {
            panic!("{:?}", view.history)
        };
        assert_eq!(
            (h.by, h.quote.as_deref()),
            (Actor::Human, Some("Use codex."))
        );
    }
    assert_eq!(env.core().help_chats_entry(), RoleAgent::builtin());
}

/// assist-agent R1.3, R1.4: the human, or the foreman with the human's quote. Others are refused
/// and nothing is written.
#[test]
fn ai_help_who_may_set() {
    let env = Env::new();
    let mut core = env.core();
    let worker = match agent() {
        Actor::Agent(a) => Actor::Agent(AgentActor {
            foreman: false,
            ..a
        }),
        _ => unreachable!(),
    };
    let set = |quote: Option<&str>| SetAiHelp {
        entry: Some(ai("codex", None, None)),
        quote: quote.map(Into::into),
    };
    let human_only = RuleError::HumanOnly {
        action: Action::SetRoleAgent,
    };
    for (actor, quote, want) in [
        (worker, Some("Use codex."), human_only.clone()),
        (Actor::System, None, human_only),
        (agent(), None, RuleError::HumanWordRequired),
    ] {
        match core.set_ai_help(set(quote), &actor) {
            Err(CoreError::Rule(e)) => assert_eq!(e, want),
            r => panic!("{actor:?}: {r:?}"),
        }
    }
    assert_eq!(env.settings(), None);
    core.set_ai_help(set(Some("Use codex.")), &agent()).unwrap();
    let view = core.ai_help_view();
    let [h] = &view.history[..] else {
        panic!("{:?}", view.history)
    };
    assert_eq!((h.by, h.quote.as_deref()), (agent(), Some("Use codex.")));
    core.set_ai_help(set(None), &Actor::Human).unwrap();
    assert_eq!(core.ai_help_view().history.len(), 2);
}

/// assist-agent R2.2, R2.3: an agent outside the list, a model the agent does not offer, or an
/// effort its model does not offer is refused, and nothing changes.
#[test]
fn ai_help_refuses_unlisted_agent_model_and_effort() {
    let env = Env::new();
    write_agents(&env, AI_MATRIX);
    let mut core = env.core();
    for (entry, want) in [
        (
            ai("opencode", None, None),
            AiHelpRefusal::Agent {
                agent: "opencode".into(),
            },
        ),
        (
            ai("claude", Some("sonnet"), None),
            AiHelpRefusal::Model {
                agent: "claude".into(),
                model: "sonnet".into(),
            },
        ),
        (
            ai("claude", Some("haiku"), Some("high")),
            AiHelpRefusal::Effort {
                model: "haiku".into(),
                effort: "high".into(),
            },
        ),
        (
            ai("claude", None, Some("turbo")),
            AiHelpRefusal::Effort {
                model: "claude".into(),
                effort: "turbo".into(),
            },
        ),
    ] {
        let set = SetAiHelp {
            entry: Some(entry),
            quote: None,
        };
        match core.set_ai_help(set, &Actor::Human) {
            Err(CoreError::Rule(e)) => assert_eq!(
                e,
                RuleError::AiHelp {
                    code: Box::new(want)
                }
            ),
            r => panic!("{r:?}"),
        }
    }
    assert_eq!(env.settings(), None);
    assert_eq!(core.ai_help_entry(), RoleAgent::ai_help_builtin());
}

/// assist-agent R2.4: the built-in entry is allowed even when the agent's known models lack it.
#[test]
fn ai_help_builtin_allowed_when_models_lack_it() {
    let env = Env::new();
    write_agents(&env, AI_MATRIX_NO_HAIKU);
    let mut core = env.core();
    let set = SetAiHelp {
        entry: Some(RoleAgent::ai_help_builtin()),
        quote: None,
    };
    let view = core.set_ai_help(set, &Actor::Human).unwrap();
    assert_eq!(view.entry, Some(RoleAgent::ai_help_builtin()));
    assert_eq!(core.ai_help_entry(), RoleAgent::ai_help_builtin());
}
