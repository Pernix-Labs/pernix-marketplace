//! `board::counts` equals `pernix_rules::counts_toward_cap` on random items (design Testing > `board.rs`);
//! `SnapBoard` answers as the `IndexBoard` it copies (DS13), `related_to` included.

#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use pernix_engine::board::counts;
use pernix_model::{Assignee, Item, ItemType, Millis, Skips, Stage, Status};
use pernix_rules::counts_toward_cap;
use pernix_store::{Entry, SealState, Who};
use proptest::prelude::*;

/// The entry `Index::put` writes for `item`.
fn entry(item: &Item) -> Entry {
    Entry {
        priority: None,
        size: None,
        category: None,
        id: item.id,
        repo: 0,
        project: 0,
        login: 0,
        ty: item.ty,
        status: item.status,
        skips: item.skips,
        seal: SealState::Open,
        assignee: match item.assignee {
            Assignee::None => Who::None,
            Assignee::Human => Who::Human,
            Assignee::Agent(_) => Who::Agent(0),
        },
        agent: None,
        model: None,
        status_since: item.status_since,
        wrote: Millis(0),
        rev: 0,
        title: item.title.clone(),
        deps: Box::new([]),
        error: None,
    }
}

proptest! {
    #[test]
    fn counts_matches_rules(st in 0usize..9, sk in 0u8..8, who in 0u8..3, spec: bool, open: bool) {
        let ty = if spec { ItemType::Spec } else { ItemType::Task };
        let mut item = rules::fixture(ty, Status::ALL[st]);
        let stages = [Stage::CodeReview, Stage::Qa, Stage::Pr];
        item.skips = (0..3).filter(|i| sk & (1 << i) != 0).fold(Skips::NONE, |s, i| s.with(stages[i]));
        item.assignee = [Assignee::None, Assignee::Human, Assignee::Agent(0)][usize::from(who)];
        if !open {
            item.assignments.clear();
        }
        // The engine reads the open assignment from its own index (`Core.open`), not the entry.
        prop_assert_eq!(counts(&entry(&item), item.assignments.iter().any(|r| r.end.is_none())), counts_toward_cap(&item));
    }
}

struct FixedClock;
impl pernix_engine::Clock for FixedClock {
    fn now(&self) -> Millis {
        Millis(1_000_000)
    }
    fn mono_ms(&self) -> u64 {
        0
    }
}

/// Item ids 0x01.., then a counter for scoped ids.
#[derive(Default)]
struct CountEntropy(std::sync::atomic::AtomicU64);
impl pernix_engine::Entropy for CountEntropy {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(5) {
            let n = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            let b = n.to_le_bytes();
            chunk.copy_from_slice(&[b[0], b[1], b[2], b[3], 0x51][..chunk.len()]);
        }
    }
}

#[test]
fn snap_board_answers_as_index_board() {
    use std::sync::Arc;

    use pernix_engine::board::{IndexBoard, SnapBoard};
    use pernix_engine::roots::Root;
    use pernix_engine::{Config, Core, DataDir};
    use pernix_model::text::parse_idem_key;
    use pernix_model::{Actor, Channel, Command, CommandKind, CreateItem};
    use pernix_rules::Board;
    use pernix_store::GitEnv;
    use serde_json::json;

    let s = testutil::Scratch::new();
    let main = s.repo("r");
    let data = s.root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let (clear, set) = s.env();
    let cfg = Config {
        data: DataDir(data),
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
            cli_env: pernix_orca::CliEnv(Box::new([])),
            timeouts: pernix_orca::Timeouts::default(),
        },
        orca_install_dir: None,
        clock: Arc::new(FixedClock),
        entropy: Arc::new(CountEntropy::default()),
        github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
    };
    let root = Root {
        orca_id: "pernix".into(),
        name: "".into(),
        path: main,
        folder: false,
        remote: None,
    };
    let mut core = Core::open(cfg, &[root], 7);
    if core.slots()[0].repo.is_none() {
        core.bind_login("pernix", "alice", None).unwrap();
    }
    let mut render = |_: &str, _| Arc::<str>::from("x");
    let mut out = Vec::new();
    let mut ids = Vec::new();
    for i in 0..4 {
        // Item 3 relates to item 0 (Spike follow-up, R2.4).
        let rel: Vec<String> = ids
            .iter()
            .take(usize::from(i == 3))
            .map(|id: &pernix_model::ItemId| id.to_string())
            .collect();
        let c: CreateItem = serde_json::from_value(json!({
            "type": "task", "status": "draft", "title": format!("Item {i}"), "description": "d",
            "project": "proj", "repo": "pernix", "agent": "claude", "model": "opus-5.5",
            "effort": null, "autoApprove": null, "autoMerge": false, "relatesTo": rel, "quote": null,
            "needsQa": true
        }))
        .unwrap();
        let key = parse_idem_key(&format!("c{i}")).unwrap();
        ids.push(
            core.create(c, key, &Actor::Human, Channel::Ui, &mut render, &mut out)
                .unwrap(),
        );
    }
    let mut run = |core: &mut Core, id, k: &str, kind: serde_json::Value| {
        let cmd = Command {
            key: parse_idem_key(k).unwrap(),
            kind: serde_json::from_value::<CommandKind>(kind).unwrap(),
        };
        core.command(id, cmd, &Actor::Human, Channel::Ui, &mut render, &mut out)
            .unwrap();
    };
    let dep = json!({"kind": "add-dependency", "target": ids[1].to_string(), "until": "merge"});
    run(&mut core, ids[0], "dep", dep);
    run(
        &mut core,
        ids[2],
        "pl",
        json!({"kind": "move", "to": "planned", "reason": null,
        "quote": null, "supersededBy": null, "pr": null}),
    );
    run(
        &mut core,
        ids[2],
        "st",
        json!({"kind": "start", "capacityOverride": null,
        "assignee": {"agent": {"dispatch": "ctx_00000000000a", "task": "task_00000000000a",
        "worktree": "/wt/a1", "actor": {"handle": "term_00000000-0000-4000-8000-0000000000a1",
        "agent": "claude", "model": "opus-5", "foreman": false}}}}),
    );

    let ib = IndexBoard {
        index: core.index(),
        matrix: core.matrix(),
        ci: &pernix_engine::ci::Recorder::default(),
        in_progress: core.in_progress(),
        auto_merge_default: false,
        auto_approve_default: true,
        roles: Default::default(),
    };
    let snap = SnapBoard::new(&ib, std::sync::Arc::clone(core.matrix()), Vec::new());
    assert_eq!(snap.len(), ib.len());
    for ix in 0..ib.len() {
        assert_eq!(snap.summary(ix), ib.summary(ix));
        assert_eq!(snap.deps(ix), ib.deps(ix));
        let id = ib.summary(ix).id;
        assert_eq!(snap.index(id), ib.index(id));
    }
    assert!(ib.deps(ib.index(ids[0]).unwrap()).len() == 1);
    let unknown = pernix_model::ItemId::from_raw([0xee; 5]);
    assert_eq!(snap.index(unknown), ib.index(unknown));
    assert_eq!(snap.in_progress(), ib.in_progress());
    assert_eq!(snap.in_progress(), 1);
    // `related_to` on both boards: only item 0 has a follow-up.
    for (n, &id) in ids.iter().enumerate() {
        assert_eq!(ib.related_to(id), n == 0, "item {n}");
        assert_eq!(snap.related_to(id), n == 0, "item {n}");
    }
    assert!(!snap.related_to(unknown) && !ib.related_to(unknown));
}
