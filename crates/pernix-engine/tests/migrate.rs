//! migrate D1: `Via::Migrated` and `Approver::System` are written only by the migrate route,
//! never accepted from a client (DQ1 O1).

#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use pernix_engine::verify::via_ok;
use pernix_model::*;
use pernix_rules::apply;
use rules::*;

const VIAS: [Via; 5] = [
    Via::Ui,
    Via::Cli,
    Via::Verbal,
    Via::AutoApprove,
    Via::Migrated,
];

/// Spec item with Requirements pending review at hash `[1; 32]`; `auto` puts it in Auto Approve.
fn pending(auto: bool) -> Item {
    let mut i = fixture(ItemType::Spec, Status::Specifying);
    i.docs = Some(Box::default());
    i.auto_approve = Some(if auto {
        DocSet::NONE.with(DocKind::Requirements)
    } else {
        DocSet::NONE
    });
    let b = VecBoard::of(&[]);
    let file = NewAttachment {
        name: "requirements.md".into(),
        media: MediaType::Markdown,
        size: 3,
        hash: ContentHash([1; 32]),
        lines: Some(1),
    };
    let doc = DocKind::Requirements;
    for (k, kind) in [
        (
            "u",
            CommandKind::UploadDoc {
                doc,
                file,
                cases: None,
            },
        ),
        ("s", CommandKind::SubmitDoc { doc }),
    ] {
        apply(&mut i, cmd(k, kind), &H, &ctx(&b)).unwrap();
    }
    i
}

fn approve(item: &mut Item, via: Via, quote: Option<&str>, actor: &Actor) -> Result<(), RuleError> {
    let b = VecBoard::of(&[]);
    let kind = CommandKind::ApproveDoc {
        doc: DocKind::Requirements,
        hash: ContentHash([1; 32]),
        via,
        quote: quote.map(Into::into),
    };
    apply(item, cmd("a", kind), actor, &ctx(&b)).map(|_| ())
}

#[test]
fn via_migrated_refused_from_clients() {
    for ch in [
        Channel::Ui,
        Channel::CliHuman,
        Channel::CliTerminal,
        Channel::System,
        Channel::Unknown,
    ] {
        assert!(!via_ok(Via::Migrated, ch), "{ch:?}");
    }
    for (role, actor) in role_pool() {
        for auto in [false, true] {
            for quote in [None, Some("ship it")] {
                let mut i = pending(auto);
                let before = i.clone();
                let r = approve(&mut i, Via::Migrated, quote, &actor);
                assert!(r.is_err(), "{role:?} auto={auto} quote={quote:?}");
                assert_eq!(i, before, "{role:?}");
            }
        }
    }
}

#[test]
fn system_approver_refused_from_clients() {
    let mut approved = 0;
    for (role, actor) in role_pool() {
        for via in VIAS {
            for auto in [false, true] {
                for quote in [None, Some("ship it")] {
                    let mut i = pending(auto);
                    if approve(&mut i, via, quote, &actor).is_err() {
                        continue;
                    }
                    let a = i.docs.as_ref().unwrap()[DocKind::Requirements as usize]
                        .approval
                        .clone()
                        .unwrap();
                    assert_ne!(a.by, Approver::System, "{role:?} {via:?}");
                    assert_ne!(a.via, Via::Migrated, "{role:?}");
                    approved += 1;
                }
            }
        }
    }
    assert!(
        approved > 0,
        "no client approval succeeded; the check is vacuous"
    );
    // SYS never approves at all (existing `ActorNotAllowed` path).
    for via in VIAS {
        let mut i = pending(true);
        assert!(matches!(
            approve(&mut i, via, None, &SYS),
            Err(RuleError::ActorNotAllowed { .. })
        ));
    }
}

// ---- migrate task 3: ids, `build`, `Core::migrate` over a scratch store ----

#[path = "../../pernix-store/src/testutil.rs"]
mod testutil;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use pernix_engine::ci::testing::Scripted;
use pernix_engine::core::{CoreError, RepoState};
use pernix_engine::events::Since;
use pernix_engine::migrate::{attachment_id, id_of, key_of, source_hash};
use pernix_engine::roots::Root;
use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
use pernix_model::text::{parse_project_key, parse_repo_key};
use pernix_model::wire::{
    BoardQuery, MigrateDoc, MigrateFile, MigrateItem, MigrateOutcome, MigrateRequest,
    MigrateResult, MigrateStatus,
};
use pernix_store::GitEnv;
use testutil::Scratch;

const ORCA_ID: &str = "alpha";
const RUN: Millis = Millis(1_800_000_000_000);
const T0: Millis = Millis(1_700_000_000_000);
const T1: Millis = Millis(1_700_000_100_000);
const T2: Millis = Millis(1_700_000_200_000);
const T5: Millis = Millis(1_700_000_500_000);

struct FixedClock;
impl Clock for FixedClock {
    fn now(&self) -> Millis {
        RUN
    }
    fn mono_ms(&self) -> u64 {
        0
    }
}

#[derive(Default)]
struct Counter(AtomicU64);
impl Entropy for Counter {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
            chunk.copy_from_slice(&n[..chunk.len()]);
        }
    }
}

struct World {
    s: Scratch,
    main: PathBuf,
    core: Core,
}

fn world() -> World {
    let s = Scratch::new();
    let main = s.repo(ORCA_ID);
    std::fs::create_dir_all(s.root.join("data")).unwrap();
    let core = open(&s, &main);
    World { s, main, core }
}

/// A Core over the scratch store; a second call reloads everything from disk.
fn open(s: &Scratch, main: &Path) -> Core {
    open_roots(s, &[(ORCA_ID, main)])
}

/// A Core over `roots` (orca id, main path), every slot bound to alice.
fn open_roots(s: &Scratch, roots: &[(&str, &Path)]) -> Core {
    let data = s.root.join("data");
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
        entropy: Arc::new(Counter::default()),
        github: Arc::new(Scripted::default()),
    };
    let roots: Vec<Root> = roots
        .iter()
        .map(|(id, main)| Root {
            orca_id: (*id).into(),
            name: "".into(),
            path: main.to_path_buf(),
            folder: false,
            remote: None,
        })
        .collect();
    let mut core = Core::open(cfg, &roots, 7);
    for (i, r) in roots.iter().enumerate() {
        if core.slots()[i].state == RepoState::NeedsLogin {
            core.bind_login(&r.orca_id, "alice", None).unwrap();
        }
        assert!(
            core.slots()[i].repo.is_some(),
            "{:?}",
            core.slots()[i].state
        );
    }
    core
}

impl World {
    fn run(&mut self, rec: &MigrateItem, dry: bool) -> MigrateResult {
        self.core.migrate(&req(rec, dry), RUN).unwrap()
    }

    fn dir(&self, id: ItemId) -> Option<PathBuf> {
        self.core.slots()[0].repo.as_ref().unwrap().item_dir(id)
    }

    fn load(&self, id: ItemId) -> Item {
        let dir = self.dir(id).expect("item dir");
        pernix_store::testing::load_dir(&dir, &mut Vec::new())
            .unwrap()
            .0
    }

    fn board_len(&self) -> usize {
        let mut out = Vec::new();
        self.core
            .board(&BoardQuery::default(), &Actor::Human, &mut out)
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        v["entries"].as_array().unwrap().len()
    }

    /// Every file under the data worktree's items dirs and the staging dir, with its bytes.
    fn tree(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        for root in [self.s.root.join("data"), self.main.join(".git/pernix")] {
            walk(&root, &mut out);
        }
        out.retain(|(p, _)| {
            p.components()
                .any(|c| c.as_os_str() == "items" || c.as_os_str() == "staging")
        });
        out.sort();
        out
    }
}

fn log_len(core: &Core) -> usize {
    match core.log().since(core.log().boot(), 0) {
        Since::Replay(it) => it.count(),
        Since::Resync => 0,
    }
}

fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if let Ok(b) = std::fs::read(&p) {
            out.push((p, b));
        }
    }
}

fn req(rec: &MigrateItem, dry: bool) -> MigrateRequest {
    MigrateRequest {
        repo: parse_repo_key(ORCA_ID).unwrap(),
        project: parse_project_key("alpha").unwrap(),
        dry_run: dry,
        item: rec.clone(),
    }
}

fn file(name: &str, text: &str) -> MigrateFile {
    MigrateFile {
        name: name.into(),
        text: text.into(),
    }
}

fn doc(name: &str, gate: DocGate, times: [Option<Millis>; 3]) -> Option<MigrateDoc> {
    Some(MigrateDoc {
        file: file(name, &format!("# {name}\n\nbody\n")),
        gate,
        created_at: times[0],
        updated_at: times[1],
        approved_at: times[2],
    })
}

/// Done spec: requirements fully timed, design approved without `approvedAt`, tasks draft
/// without `createdAt`, two other files.
fn done_spec(source: &str) -> MigrateItem {
    MigrateItem {
        source: source.into(),
        also: Box::new([]),
        origin: "docs/specs/2026-01-05-done-spec/requirements.md:1".into(),
        ty: ItemType::Spec,
        created_status: Status::Planned,
        status: Status::Done,
        human_go: true,
        assignee: Assignee::None,
        title: "Done spec".into(),
        description: "Migrated spec".into(),
        outcome: Some(MigrateOutcome::Merged),
        created: Some(T0),
        ended: Some(T5),
        docs: [
            doc(
                "requirements.md",
                DocGate::Approved,
                [Some(T0), Some(T1), Some(T2)],
            ),
            doc("design.md", DocGate::Approved, [Some(T1), Some(T1), None]),
            doc("tasks.md", DocGate::Draft, [None, None, None]),
        ],
        files: Box::new([
            file("closeout.md", "# Closeout\n"),
            file("journal.md", "- 2026-01-05 started\n"),
        ]),
    }
}

fn one_off(source: &str) -> MigrateItem {
    MigrateItem {
        source: source.into(),
        also: Box::new([]),
        origin: "plan.md:12".into(),
        ty: ItemType::Task,
        created_status: Status::Draft,
        status: Status::Draft,
        human_go: false,
        assignee: Assignee::None,
        title: "Candidate".into(),
        description: "- (2026-01-02) a candidate".into(),
        outcome: None,
        created: Some(T0),
        ended: None,
        docs: [None, None, None],
        files: Box::new([]),
    }
}

fn quote_of(item: &Item) -> &str {
    match &item.history.as_slice()[0].op {
        Op::Created { quote: Some(q), .. } => q,
        other => panic!("{other:?}"),
    }
}

#[test]
fn ids_deterministic_and_repo_scoped() {
    let a = id_of("alpha", "spec:2026-01-05-done-spec");
    assert_eq!(a, id_of("alpha", "spec:2026-01-05-done-spec"));
    assert_ne!(a, id_of("beta", "spec:2026-01-05-done-spec"));
    assert_ne!(a, id_of("alpha", "spec:2026-01-06-draft-only"));
    // No separator ambiguity: ("ab", "c") and ("a", "bc") differ.
    assert_ne!(id_of("ab", "c"), id_of("a", "bc"));
    assert!(a.to_string().starts_with("it_") && a.to_string().len() == 13);
    let k = key_of(a);
    assert_eq!(k.as_str(), format!("mig-{}", &a.to_string()[3..]));
    assert_ne!(attachment_id(a, "design.md"), attachment_id(a, "tasks.md"));
    // The daemon derives from the slot repo key (no remote: the Orca id).
    let mut w = world();
    let r = w.run(&one_off("cand:0123456789abcdef"), false);
    assert_eq!(r.id, id_of(ORCA_ID, "cand:0123456789abcdef"));
    assert_eq!(r.result, MigrateStatus::Created);
}

#[test]
fn existing_never_modified() {
    let mut w = world();
    let rec = done_spec("spec:2026-01-05-done-spec");
    let first = w.run(&rec, false);
    assert_eq!(first.result, MigrateStatus::Created);
    let (tree, board, item) = (w.tree(), w.board_len(), w.load(first.id));
    for dry in [false, true] {
        let again = w.run(&rec, dry);
        assert_eq!(
            (again.id, again.result),
            (first.id, MigrateStatus::Existing)
        );
        assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    }
    assert_eq!(w.tree(), tree);
    assert_eq!(w.board_len(), board);
    assert_eq!(w.load(first.id), item);
}

#[test]
fn any_attached_file_change_reports_changed() {
    let mut w = world();
    let rec = done_spec("spec:2026-01-05-done-spec");
    let id = w.run(&rec, false).id;
    let tree = w.tree();
    let edits: [Edit; 7] = [
        ("requirements", |r| {
            edit(&mut r.docs[0].as_mut().unwrap().file)
        }),
        ("design", |r| edit(&mut r.docs[1].as_mut().unwrap().file)),
        ("tasks", |r| edit(&mut r.docs[2].as_mut().unwrap().file)),
        ("closeout", |r| {
            let mut f = r.files.to_vec();
            edit(&mut f[0]);
            r.files = f.into();
        }),
        ("journal", |r| {
            let mut f = r.files.to_vec();
            edit(&mut f[1]);
            r.files = f.into();
        }),
        ("gate", |r| {
            r.docs[2].as_mut().unwrap().gate = DocGate::PendingReview
        }),
        ("description", |r| r.description = "Other".into()),
    ];
    for (what, f) in edits {
        let mut r = rec.clone();
        f(&mut r);
        assert_ne!(source_hash(&r), source_hash(&rec), "{what}");
        for dry in [true, false] {
            let res = w.run(&r, dry);
            assert_eq!((res.id, res.result), (id, MigrateStatus::Changed), "{what}");
        }
    }
    assert_eq!(w.tree(), tree, "a changed source never modifies the item");
}

type Edit = (&'static str, fn(&mut MigrateItem));

fn edit(f: &mut MigrateFile) {
    f.text = format!("{}edited\n", f.text).into();
}

#[test]
fn native_holder_reports_changed() {
    let mut w = world();
    let mut out = Vec::new();
    let native = w
        .core
        .create(
            CreateItem {
                ty: ItemType::Task,
                needs_qa: Some(true),
                status: Status::Draft,
                title: "Native".into(),
                description: "Body".into(),
                project: parse_project_key("alpha").unwrap(),
                repo: parse_repo_key(ORCA_ID).unwrap(),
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
            },
            pernix_model::text::parse_idem_key("n1").unwrap(),
            &Actor::Human,
            Channel::Ui,
            &mut |s: &str, _| Arc::from(s),
            &mut out,
        )
        .unwrap();
    let tree = w.tree();
    for dry in [true, false] {
        let r = w
            .core
            .migrate_at(&req(&one_off("cand:aa"), dry), native, RUN)
            .unwrap();
        assert_eq!(r.result, MigrateStatus::Changed);
        assert_eq!(&*r.warnings[0], "id held by a native item");
    }
    assert_eq!(w.tree(), tree);
}

#[test]
fn dry_run_writes_nothing() {
    let mut w = world();
    let rec = done_spec("spec:2026-01-05-done-spec");
    let (tree, log) = (w.tree(), log_len(&w.core));
    let r = w.run(&rec, true);
    assert_eq!(
        (r.id, r.result),
        (id_of(ORCA_ID, &rec.source), MigrateStatus::Created)
    );
    assert!(w.dir(r.id).is_none(), "no item dir");
    assert_eq!(w.tree(), tree, "no item or staging file");
    assert_eq!(w.board_len(), 0);
    assert_eq!(log_len(&w.core), log);
    assert_eq!(w.run(&rec, false).result, MigrateStatus::Created);
    assert_eq!(w.run(&rec, true).result, MigrateStatus::Existing);
    let mut changed = rec.clone();
    changed.title = "Renamed".into();
    let tree = w.tree();
    assert_eq!(w.run(&changed, true).result, MigrateStatus::Changed);
    assert_eq!(w.tree(), tree);
}

#[test]
fn migrated_approval_record() {
    let mut w = world();
    let rec = done_spec("spec:2026-01-05-done-spec");
    let id = w.run(&rec, false).id;
    let item = w.load(id);
    let docs = item.docs.as_ref().unwrap();
    for (k, at) in [(DocKind::Requirements, T2), (DocKind::Design, RUN)] {
        let d = &docs[k as usize];
        let a = d.approval.as_ref().unwrap();
        let att = item
            .attachments
            .iter()
            .find(|x| Some(x.id) == d.current)
            .unwrap();
        assert_eq!(a.by, Approver::System);
        assert_eq!(a.via, Via::Migrated);
        assert_eq!(a.at, at, "{k:?}");
        assert_eq!(a.hash, att.hash, "approval bound to the attached bytes");
        assert_eq!(
            a.quote.as_deref(),
            Some(&*format!(
                "migrated: approved per docs/specs/2026-01-05-done-spec/{} frontmatter; approver not recorded in the source",
                att.name
            ))
        );
        let (mut f, _) = w.core.attachment(id, att.id).unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut bytes).unwrap();
        let text = &rec.docs[k as usize].as_ref().unwrap().file.text;
        assert_eq!(bytes, text.as_bytes(), "{k:?}");
        assert_eq!(d.gate, DocGate::Approved);
    }
    assert_eq!(docs[DocKind::Tasks as usize].gate, DocGate::Draft);
    assert!(docs[DocKind::Tasks as usize].approval.is_none());
    // The legacy record maps by kind: tasks.md fills Tasks, test cases stay missing.
    let tasks = docs[DocKind::Tasks as usize].current;
    let name = item.attachments.iter().find(|x| Some(x.id) == tasks);
    assert_eq!(name.map(|a| &*a.name), Some("tasks.md"));
    assert_eq!(docs[DocKind::TestCases as usize], DocState::default());
    // auto-approve-default R4.4: unset, resolving to all three under the initial default On.
    assert_eq!(item.auto_approve, None, "R4.4");
    assert_eq!(item.auto_approve_resolved(true), DocSet::ALL, "R4.8");
    assert_eq!(item.created_by, ActorRef::System);
}

/// Op kinds and times of the history, in order.
fn timeline(item: &Item) -> Vec<(String, Millis)> {
    item.history
        .as_slice()
        .iter()
        .map(|e| {
            let k = serde_json::to_value(&e.op).unwrap();
            let k = match k {
                serde_json::Value::String(s) => s,
                serde_json::Value::Object(m) => m.keys().next().unwrap().clone(),
                other => panic!("{other:?}"),
            };
            (k, e.at)
        })
        .collect()
}

#[test]
fn history_times_created_at_earliest_source_time() {
    let mut w = world();
    let id = w.run(&done_spec("spec:a"), false).id;
    let item = w.load(id);
    assert_eq!(item.history.as_slice()[0].at, T0, "R9.1");
    assert!(matches!(
        item.history.as_slice()[0].op,
        Op::Created {
            status: Status::Planned,
            ..
        }
    ));
    let mut undated = one_off("cand:b");
    undated.created = None;
    let id = w.run(&undated, false).id;
    let item = w.load(id);
    assert_eq!(item.history.as_slice()[0].at, RUN);
    assert!(
        quote_of(&item).ends_with("; run time: created"),
        "{}",
        quote_of(&item)
    );
}

#[test]
fn history_times_terminal_status_event() {
    let mut w = world();
    let id = w.run(&done_spec("spec:a"), false).id;
    let item = w.load(id);
    let ev = item.history.as_slice();
    let ix = ev
        .iter()
        .position(|e| matches!(e.op, Op::Status { .. }))
        .unwrap();
    assert!(matches!(
        &ev[ix].op,
        Op::Status {
            from: Status::Planned,
            to: Status::Done,
            reason: None,
            quote: Some(_)
        }
    ));
    assert_eq!(ev[ix].at, T5, "R9.2 tasks completedAt");
    assert_eq!(ev[ix + 1].op, Op::Outcome(Outcome::Merged));
    assert_eq!(item.outcome, Some(Outcome::Merged));
    assert_eq!(
        ev.iter()
            .filter(|e| matches!(e.op, Op::Status { .. }))
            .count(),
        1
    );
    // Registry-only Abandoned: superseded resolved by `id_of`, no source time -> run time.
    let mut rec = one_off("task:t2");
    rec.status = Status::Abandoned;
    rec.outcome = Some(MigrateOutcome::Superseded("spec:a".into()));
    let abandoned = w.run(&rec, false).id;
    let item = w.load(abandoned);
    assert_eq!(item.outcome, Some(Outcome::Superseded(id)));
    let st = item
        .history
        .as_slice()
        .iter()
        .find(|e| matches!(e.op, Op::Status { .. }))
        .unwrap();
    assert_eq!(st.at, RUN);
    assert!(
        quote_of(&item).contains("run time: status"),
        "{}",
        quote_of(&item)
    );
}

#[test]
fn history_times_approval_at() {
    let mut w = world();
    let id = w.run(&done_spec("spec:a"), false).id;
    let item = w.load(id);
    let approvals: Vec<_> = item
        .history
        .as_slice()
        .iter()
        .filter_map(|e| match &e.op {
            Op::DocApproved { doc, approval } => Some((*doc, e.at, approval.at)),
            _ => None,
        })
        .collect();
    assert_eq!(
        approvals,
        [(DocKind::Requirements, T2, T2), (DocKind::Design, RUN, RUN)],
        "R9.3: event at = approval at"
    );
}

#[test]
fn history_times_marker_and_order() {
    let mut w = world();
    let rec = done_spec("spec:2026-01-05-done-spec");
    let id = w.run(&rec, false).id;
    let item = w.load(id);
    let fp = source_hash(&rec);
    for e in item.history.as_slice() {
        assert_eq!(
            (e.actor, e.channel),
            (ActorRef::System, Channel::System),
            "R9.4"
        );
        assert_eq!(e.key, key_of(id));
        assert_eq!(e.fingerprint, fp);
    }
    let want: Vec<(String, Millis)> = [
        ("created", T0),
        ("doc-uploaded", T0),
        ("doc-submitted", T1),
        ("doc-approved", T2),
        ("doc-uploaded", T1),
        ("doc-submitted", T1),
        ("doc-approved", RUN),
        ("doc-uploaded", RUN),
        ("status", T5),
        ("outcome", T5),
        ("attachment-added", RUN),
        ("attachment-added", RUN),
    ]
    .map(|(k, t)| (k.to_owned(), t))
    .into();
    assert_eq!(timeline(&item), want);
    assert_eq!(
        quote_of(&item),
        format!(
            "migrated: [spec:2026-01-05-done-spec] docs/specs/2026-01-05-done-spec/requirements.md:1 (source {fp:016x}); run time: design approved, tasks uploaded, 2 files attached"
        )
    );
    let names: Vec<_> = item
        .attachments
        .iter()
        .map(|a| (&*a.name, a.kind, a.by))
        .collect();
    assert_eq!(
        names,
        [
            (
                "requirements.md",
                AttachmentKind::SpecDoc(DocKind::Requirements),
                ActorRef::System
            ),
            (
                "design.md",
                AttachmentKind::SpecDoc(DocKind::Design),
                ActorRef::System
            ),
            (
                "tasks.md",
                AttachmentKind::SpecDoc(DocKind::Tasks),
                ActorRef::System
            ),
            ("closeout.md", AttachmentKind::File, ActorRef::System),
            ("journal.md", AttachmentKind::File, ActorRef::System),
        ]
    );
    assert!(
        item.attachments
            .iter()
            .all(|a| a.media == MediaType::Markdown)
    );
}

#[test]
fn history_times_status_since_last_status_event() {
    let mut w = world();
    let id = w.run(&done_spec("spec:a"), false).id;
    let done = w.load(id);
    assert_eq!(done.status_since, T5, "R9.5 terminal");
    let id = w.run(&one_off("cand:b"), false).id;
    let draft = w.load(id);
    assert_eq!(draft.status_since, T0, "R9.5 created");
}

#[test]
fn terminal_items_sealed_match() {
    let mut w = world();
    let id = w.run(&done_spec("spec:a"), false).id;
    let repo = w.core.slots()[0].repo.as_ref().unwrap();
    assert!(w.dir(id).unwrap().join("seal").is_file());
    assert_eq!(repo.seal_check(id, RUN).unwrap().0, SealCheck::Match);
    let open = w.run(&one_off("cand:b"), false).id;
    assert!(!w.dir(open).unwrap().join("seal").exists());
}

/// CR1: many long-named files and an overlong source and origin keep every quote under the
/// 8192 B read cap, so the item reloads after a restart and a rerun reports `existing`.
#[test]
fn many_files_quote_bounded_and_reloads() {
    let mut w = world();
    let mut rec = done_spec(&format!("spec:{}", "k".repeat(3000)));
    rec.origin = format!("{}/requirements.md:1", "o".repeat(9000)).into();
    rec.files = (0..400)
        .map(|i| file(&format!("{i:03}-{}.md", "n".repeat(248)), "x\n"))
        .collect();
    assert_eq!(rec.files[0].name.len(), 255);
    let id = w.run(&rec, false).id;
    let item = w.load(id);
    for e in item.history.as_slice() {
        let q = match &e.op {
            Op::Created { quote, .. } | Op::Status { quote, .. } => quote.as_deref(),
            Op::DocApproved { approval, .. } => approval.quote.as_deref(),
            _ => None,
        };
        if let Some(q) = q {
            assert!(q.len() <= 8192, "{} B", q.len());
        }
    }
    assert!(quote_of(&item).ends_with(", 400 files attached"));
    let World { s, main, core } = w;
    drop(core);
    let mut fresh = open(&s, &main);
    let again = fresh.migrate(&req(&rec, false), RUN).unwrap();
    assert_eq!((again.id, again.result), (id, MigrateStatus::Existing));
}

#[cfg(unix)]
#[test]
fn write_failure_leaves_no_item() {
    use std::os::unix::fs::PermissionsExt as _;
    let mut w = world();
    let first = w.run(&one_off("cand:a"), false).id;
    let items = w.dir(first).unwrap().parent().unwrap().to_path_buf();
    let set = |mode| std::fs::set_permissions(&items, std::fs::Permissions::from_mode(mode));
    let (board, log) = (w.board_len(), log_len(&w.core));
    set(0o500).unwrap();
    let rec = done_spec("spec:b");
    let e = w.core.migrate(&req(&rec, false), RUN);
    set(0o755).unwrap();
    assert!(matches!(e, Err(CoreError::Store(_))), "{e:?}");
    let id = id_of(ORCA_ID, &rec.source);
    assert!(w.dir(id).is_none(), "one save: no partial item");
    assert_eq!((w.board_len(), log_len(&w.core)), (board, log));
    // Rerun after the failure creates it whole.
    assert_eq!(w.run(&rec, false).result, MigrateStatus::Created);
}

#[test]
fn id_collision_against_held() {
    let mut w = world();
    let held = w.run(&one_off("cand:aaaa"), false).id;
    let tree = w.tree();
    let item = w.load(held);
    for other in [one_off("cand:bbbb"), done_spec("spec:x")] {
        for dry in [true, false] {
            let r = w.core.migrate_at(&req(&other, dry), held, RUN).unwrap();
            assert_eq!(r.result, MigrateStatus::Collision, "{}", other.source);
            assert_eq!(&*r.warnings[0], "cand:aaaa");
        }
    }
    // Same record bytes under another key: still a collision, never `existing`.
    let mut same = one_off("cand:aaaa");
    same.source = "cand:cccc".into();
    let r = w.core.migrate_at(&req(&same, false), held, RUN).unwrap();
    assert_eq!(r.result, MigrateStatus::Collision);
    assert_eq!(w.tree(), tree);
    assert_eq!(w.load(held), item);
}

#[test]
fn absorbed_key_held_warns() {
    let mut w = world();
    let plan = w.run(&one_off("plan:P7"), false).id;
    let mut rec = done_spec("spec:a");
    rec.also = Box::new(["plan:P7".into(), "task:none".into()]);
    let r = w.run(&rec, false);
    assert_eq!(r.result, MigrateStatus::Created);
    assert_eq!(
        r.warnings.to_vec(),
        [Box::<str>::from(format!(
            "already migrated as {plan}, not merged"
        ))]
    );
}

#[test]
fn unknown_or_closed_repo_refused() {
    let mut w = world();
    let mut r = req(&one_off("cand:a"), false);
    r.repo = parse_repo_key("other").unwrap();
    assert!(matches!(w.core.migrate(&r, RUN), Err(CoreError::NoRepo(_))));
}

/// Dry and real runs both refuse `rec` with `BadRequest(field)` and leave the tree unchanged.
fn refused(rec: &MigrateItem, field: &str) {
    let mut w = world();
    let tree = w.tree();
    for dry in [true, false] {
        match w.core.migrate(&req(rec, dry), RUN) {
            Err(CoreError::BadRequest(f)) => assert_eq!(f, field, "dry {dry}"),
            other => panic!("dry {dry}: {other:?}"),
        }
    }
    assert_eq!(w.tree(), tree);
    assert_eq!(w.board_len(), 0);
}

#[test]
fn over_long_title_refused() {
    let mut rec = done_spec("spec:2026-01-05-done-spec");
    rec.title = "t".repeat(121).into();
    refused(&rec, "title");
    rec.title = "  ".into();
    refused(&rec, "title");
}

#[test]
fn over_long_description_refused() {
    let mut rec = one_off("cand:a");
    rec.description = "d".repeat(65_537).into();
    refused(&rec, "description");
}

#[test]
fn bad_file_names_refused() {
    let mut rec = done_spec("spec:2026-01-05-done-spec");
    rec.files = Box::new([file("a/b.md", "x")]);
    refused(&rec, "file name");
    let mut rec = done_spec("spec:2026-01-05-done-spec");
    rec.docs[0].as_mut().unwrap().file.name = "n".repeat(256).into();
    refused(&rec, "file name");
}

#[test]
fn agent_assignee_refused() {
    let mut rec = one_off("cand:a");
    rec.assignee = Assignee::Agent(0);
    refused(&rec, "assignee");
}

/// Review r1 F1: only Draft, Planned, Done and Abandoned are migrated, in either status field.
#[test]
fn status_outside_allowlist_refused() {
    for bad in [
        Status::Specifying,
        Status::InProgress,
        Status::CodeReview,
        Status::Qa,
        Status::Pr,
    ] {
        let mut rec = one_off("cand:a");
        rec.status = bad;
        refused(&rec, "status");
        let mut rec = one_off("cand:a");
        rec.created_status = bad;
        refused(&rec, "status");
    }
}

/// Review r1 #3: a source key holding `] ` (registry cell `[T1] fix`) is recognised on rerun,
/// and a collision warning names the whole held key.
#[test]
fn bracket_key_reruns_existing() {
    let mut w = world();
    let rec = one_off("task:[T1] fix");
    let id = w.run(&rec, false).id;
    for dry in [true, false] {
        assert_eq!(
            w.run(&rec, dry).result,
            MigrateStatus::Existing,
            "dry {dry}"
        );
    }
    let r = w
        .core
        .migrate_at(&req(&one_off("cand:other"), true), id, RUN)
        .unwrap();
    assert_eq!(r.result, MigrateStatus::Collision);
    assert_eq!(&*r.warnings[0], "task:[T1] fix");
}

/// Review r1 #6: moving a source entry (new `origin` line) leaves it `existing`.
#[test]
fn moved_entry_reports_existing() {
    let mut w = world();
    let rec = one_off("cand:moved");
    let id = w.run(&rec, false).id;
    let mut moved = rec.clone();
    moved.origin = "plan.md:99".into();
    assert_eq!(source_hash(&moved), source_hash(&rec));
    for dry in [true, false] {
        let r = w.run(&moved, dry);
        assert_eq!((r.id, r.result), (id, MigrateStatus::Existing), "dry {dry}");
    }
}

/// Review r1 #8: a dry run refuses what the real run refuses (here a file over `FILE_MAX`).
#[test]
fn dry_run_refuses_like_real_run() {
    let mut w = world();
    let mut rec = one_off("cand:big");
    let big = "a".repeat(pernix_model::FILE_MAX as usize + 1);
    rec.files = Box::new([file("big.md", &big)]);
    let tree = w.tree();
    for dry in [true, false] {
        let e = w.core.migrate(&req(&rec, dry), RUN);
        assert!(matches!(e, Err(CoreError::Store(_))), "dry {dry}: {e:?}");
    }
    assert_eq!(w.tree(), tree);
}

/// Done-to-abandoned record superseded by `by`.
fn superseded(source: &str, by: &str) -> MigrateItem {
    let mut rec = one_off(source);
    rec.status = Status::Abandoned;
    rec.ended = Some(T5);
    rec.outcome = Some(MigrateOutcome::Superseded(by.into()));
    rec
}

fn with_remote(w: &mut World, remote: Option<&str>) {
    w.core.set_roots(&[Root {
        orca_id: ORCA_ID.into(),
        name: "".into(),
        path: w.main.clone(),
        folder: false,
        remote: remote.map(Into::into),
    }]);
}

/// Review r2 F1: ids made before the slot learned its remote are found again after it does.
#[test]
fn remote_learned_later_reports_existing() {
    let mut w = world();
    let target = w.run(&one_off("cand:new"), false).id;
    let old = superseded("cand:old", "cand:new");
    let old_id = w.run(&old, false).id;
    assert_eq!(target, id_of(ORCA_ID, "cand:new"));
    with_remote(&mut w, Some("github.com/acme/widgets"));
    let (tree, item) = (w.tree(), w.load(old_id));
    for dry in [true, false] {
        for (rec, id) in [(one_off("cand:new"), target), (old.clone(), old_id)] {
            let r = w.run(&rec, dry);
            assert_eq!((r.id, r.result), (id, MigrateStatus::Existing), "dry {dry}");
        }
    }
    assert_eq!(w.tree(), tree, "no new item dir");
    assert_eq!(w.load(old_id), item);
    assert_eq!(item.outcome, Some(Outcome::Superseded(target)));
    // A new record after the remote is set: remote-derived id, link to the held target.
    let late = w.run(&superseded("cand:late", "cand:new"), false);
    assert_eq!(late.id, id_of("github.com/acme/widgets", "cand:late"));
    assert_eq!(w.load(late.id).outcome, Some(Outcome::Superseded(target)));
    // An absorbed key held under the orca_id-derived id still warns.
    let mut rec = one_off("cand:absorbs");
    rec.also = Box::new(["cand:new".into()]);
    let r = w.run(&rec, false);
    assert_eq!(
        r.warnings.to_vec(),
        [Box::<str>::from(format!(
            "already migrated as {target}, not merged"
        ))]
    );
}

/// Review r2 F3: a held item that fails to load answers `changed`, writes nothing, and the run
/// goes on.
#[test]
fn unreadable_held_reports_changed() {
    let mut w = world();
    let rec = one_off("cand:broken");
    let id = w.run(&rec, false).id;
    std::fs::write(w.dir(id).unwrap().join("item.md"), b"not an item\n").unwrap();
    let tree = w.tree();
    for dry in [true, false] {
        let r = w.run(&rec, dry);
        assert_eq!((r.id, r.result), (id, MigrateStatus::Changed), "dry {dry}");
        assert_eq!(
            r.warnings.to_vec(),
            [Box::<str>::from("held item unreadable")]
        );
    }
    assert_eq!(w.tree(), tree);
    assert_eq!(
        w.run(&one_off("cand:next"), false).result,
        MigrateStatus::Created
    );
}

/// Review r2 F2a: a record is created Draft or Planned only.
#[test]
fn terminal_created_status_refused() {
    for bad in [Status::Done, Status::Abandoned] {
        let mut rec = done_spec("spec:a");
        rec.created_status = bad;
        refused(&rec, "status");
    }
}

/// Review r2 F2b: docs only on a spec.
#[test]
fn docs_on_one_off_refused() {
    let mut rec = one_off("cand:a");
    rec.docs[0] = doc("requirements.md", DocGate::Draft, [None, None, None]);
    refused(&rec, "docs");
}

/// Review r2 F2c: one name per attachment across docs and files.
#[test]
fn duplicate_attachment_name_refused() {
    let mut rec = done_spec("spec:a");
    rec.files = Box::new([file("design.md", "other\n")]);
    refused(&rec, "file name");
}

/// Review r2 F2d: an outcome needs a terminal status move.
#[test]
fn outcome_without_terminal_move_refused() {
    let mut rec = one_off("cand:a");
    rec.outcome = Some(MigrateOutcome::Merged);
    refused(&rec, "outcome");
    let mut rec = done_spec("spec:a");
    rec.status = Status::Planned;
    refused(&rec, "outcome");
}

/// R9.4-R9.6: a One-Off stores Auto Merge as a Spec does: created, type-edited or migrated
/// without an own value it writes no key and loads unset; an explicit value is written and kept.
#[test]
fn one_off_stores_auto_merge_as_spec() {
    let mut w = world();
    let create = |w: &mut World, k: &str, ty: ItemType, auto_merge: Option<bool>| {
        let c = CreateItem {
            ty,
            needs_qa: (ty == ItemType::Task).then_some(true),
            status: Status::Draft,
            title: k.into(),
            description: "Body".into(),
            project: parse_project_key("alpha").unwrap(),
            repo: parse_repo_key(ORCA_ID).unwrap(),
            agent: None,
            model: None,
            effort: None,
            auto_approve: None,
            auto_merge,
            relates_to: Box::new([]),
            quote: None,
            deps: None,
            skips: None,
            skips_reason: None,
        };
        let key = pernix_model::text::parse_idem_key(k).unwrap();
        w.core
            .create(
                c,
                key,
                &Actor::Human,
                Channel::Ui,
                &mut |s: &str, _| Arc::from(s),
                &mut Vec::new(),
            )
            .unwrap()
    };
    let new = create(&mut w, "n1", ItemType::Task, None);
    let asked_on = create(&mut w, "n2", ItemType::Task, Some(true));
    let unset_spec = create(&mut w, "n3", ItemType::Spec, None);
    let edited = create(&mut w, "n4", ItemType::Spec, None);
    let cmd = Command {
        key: pernix_model::text::parse_idem_key("t1").unwrap(),
        kind: CommandKind::EditType { ty: ItemType::Task },
    };
    w.core
        .command(
            edited,
            cmd,
            &Actor::Human,
            Channel::Ui,
            &mut |s: &str, _| Arc::from(s),
            &mut Vec::new(),
        )
        .unwrap();
    let migrated = w.run(&one_off("cand:f5"), false).id;
    let md = |w: &World, id| std::fs::read_to_string(w.dir(id).unwrap().join("item.md")).unwrap();
    for (what, id) in [
        ("new", new),
        ("type-edited", edited),
        ("migrated", migrated),
        ("unset spec", unset_spec),
    ] {
        assert!(!md(&w, id).contains("autoMerge"), "{what}: {}", md(&w, id));
        assert_eq!(w.load(id).auto_merge, None, "{what}");
    }
    assert!(
        md(&w, asked_on).contains("\nautoMerge: true\n"),
        "{}",
        md(&w, asked_on)
    );
    assert_eq!(w.load(asked_on).auto_merge, Some(true));
}

// ---- project-store task 4: `Core::project_migrate` (D10) ----

use pernix_model::wire::{
    ProjectCommand, ProjectMigratePart, ProjectMigrateRequest, ProjectMigrateResult,
};

fn charter_part(text: &str) -> ProjectMigratePart {
    ProjectMigratePart::Charter {
        text: text.into(),
        origin: "plan.md:3-9".into(),
    }
}

fn ruling_part(quote: &str, line: u32) -> ProjectMigratePart {
    ProjectMigratePart::Ruling {
        quote: quote.into(),
        given: Some(T1),
        origin: format!("plan.md:{line}").into(),
    }
}

impl World {
    /// No Orca project lists the repo: migrate's members are `req.repo` alone (D10).
    fn project(&mut self, part: ProjectMigratePart, dry: bool) -> ProjectMigrateResult {
        let req = ProjectMigrateRequest {
            repo: parse_repo_key(ORCA_ID).unwrap(),
            dry_run: dry,
            part,
        };
        self.core
            .project_migrate(&parse_project_key("alpha").unwrap(), &req)
            .unwrap()
    }

    fn project_json(&self, history: bool, retired: bool) -> serde_json::Value {
        let key = parse_project_key("alpha").unwrap();
        let mut out = Vec::new();
        let mut r = |s: &str| Arc::from(s);
        if history {
            self.core
                .project_history(&key, None, 200, &mut r, &mut out)
                .unwrap();
        } else {
            self.core
                .project_view(&key, retired, &mut r, &mut out)
                .unwrap();
        }
        serde_json::from_slice(&out).unwrap()
    }

    fn project_file(&self) -> Vec<u8> {
        let repo = self.core.slots()[0].repo.as_ref().unwrap();
        std::fs::read(repo.data_dir().join("alice/project/events.jsonl")).unwrap_or_default()
    }
}

/// R10.3, R10.4: a dry run writes nothing; a rerun answers `existing`; a stored charter that
/// differs from the source is `changed` and is not overwritten.
#[test]
fn project_rerun_existing_changed_not_overwritten() {
    let mut w = world();
    let dry = w.project(charter_part("# Charter\n<!-- note -->"), true);
    assert_eq!((dry.id, dry.result), (None, MigrateStatus::Created));
    assert!(w.project_file().is_empty());
    let c = w.project(charter_part("# Charter\n<!-- note -->"), false);
    assert_eq!(c.result, MigrateStatus::Created);
    let r = w.project(ruling_part("Ship small.", 12), false);
    assert_eq!(r.result, MigrateStatus::Created);
    let bytes = w.project_file();
    for (part, want) in [
        (charter_part("# Charter\n<!-- note -->"), c.id),
        (ruling_part("Ship small.", 12), r.id),
        // A moved source line with the same quote is the same ruling.
        (ruling_part("Ship small.", 14), r.id),
    ] {
        for dry in [true, false] {
            let again = w.project(part.clone(), dry);
            assert_eq!((again.id, again.result), (want, MigrateStatus::Existing));
        }
    }
    let changed = w.project(charter_part("# Edited elsewhere"), false);
    assert_eq!((changed.id, changed.result), (c.id, MigrateStatus::Changed));
    assert_eq!(w.project_file(), bytes);
    let v = w.project_json(false, false);
    assert_eq!(v["charter"]["text"], "# Charter\n<!-- note -->");
    assert_eq!(v["rulings"][0]["quote"], "Ship small.");
    assert_eq!(v["rulings"][0]["given"], T1.0);
}

/// R10.6: every migrated charter and ruling is a `migrated` history event by H.
#[test]
fn project_migrate_history_migrated_kind() {
    let mut w = world();
    w.project(charter_part("# C"), false);
    w.project(ruling_part("One.", 20), false);
    let h = w.project_json(true, false);
    let rows = h.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for e in rows {
        assert_eq!(e["kind"], "migrated", "{e}");
        assert_eq!(e["by"], "human");
        assert_eq!(e["at"], RUN.0);
    }
    assert!(rows.iter().any(|e| e["charter"]["text"] == "# C"));
    assert!(rows.iter().any(|e| e["ruling"]["source"] == "migrated"));
    let lines = String::from_utf8(w.project_file()).unwrap();
    assert!(lines.contains(r#""origin":"plan.md:3-9""#), "{lines}");
    assert!(lines.contains(r#""k":"mig-"#), "{lines}");
}

/// R10.8: a migrated ruling H retired is `existing` on a rerun and is not added again.
#[test]
fn rerun_does_not_readd_retired_ruling() {
    let mut w = world();
    let r = w.project(ruling_part("Old rule.", 30), false);
    let mut snap = pernix_orca::Snapshot::empty();
    snap.projects.rows = vec![pernix_orca::Project {
        id: "p1".into(),
        name: "alpha".into(),
        repo_ids: Box::new([ORCA_ID.into()]),
    }]
    .into();
    w.core.observe_projects(&Arc::new(snap));
    w.core
        .project_command(
            &parse_project_key("alpha").unwrap(),
            &ProjectCommand::RetireRuling { id: r.id.unwrap() },
            pernix_model::text::parse_idem_key("x1").unwrap(),
            &Actor::Human,
            Channel::CliHuman,
        )
        .unwrap();
    let bytes = w.project_file();
    let again = w.project(ruling_part("Old rule.", 30), false);
    assert_eq!((again.id, again.result), (r.id, MigrateStatus::Existing));
    assert_eq!(w.project_file(), bytes);
    assert_eq!(
        w.project_json(false, false)["rulings"],
        serde_json::json!([])
    );
    let all = w.project_json(false, true);
    assert_eq!(all["rulings"].as_array().unwrap().len(), 1);
    assert_eq!(all["rulings"][0]["retiredBy"], "human");
}

/// D10: a dry run over two members, one missing an event, writes nothing, repair included.
#[cfg(unix)]
#[test]
fn project_dry_run_two_members_writes_nothing() {
    use std::os::unix::fs::PermissionsExt as _;
    let s = Scratch::new();
    let (ma, mb) = (s.repo(ORCA_ID), s.repo("rb"));
    std::fs::create_dir_all(s.root.join("data")).unwrap();
    let mut core = open_roots(&s, &[(ORCA_ID, &ma), ("rb", &mb)]);
    let mut snap = pernix_orca::Snapshot::empty();
    snap.projects.rows = vec![pernix_orca::Project {
        id: "p1".into(),
        name: "alpha".into(),
        repo_ids: Box::new([ORCA_ID.into(), "rb".into()]),
    }]
    .into();
    core.observe_projects(&Arc::new(snap));
    let key = parse_project_key("alpha").unwrap();
    let run = |core: &mut Core, part, dry| {
        let req = ProjectMigrateRequest {
            repo: parse_repo_key(ORCA_ID).unwrap(),
            dry_run: dry,
            part,
        };
        core.project_migrate(&key, &req).unwrap()
    };
    run(&mut core, ruling_part("Both.", 1), false);
    // rb refuses writes: the next ruling lands in the first member only.
    let rb_dir = core.slots()[1]
        .repo
        .as_ref()
        .unwrap()
        .data_dir()
        .join("alice/project");
    let mode = |m| std::fs::Permissions::from_mode(m);
    std::fs::set_permissions(&rb_dir, mode(0o500)).unwrap();
    let late = run(&mut core, ruling_part("Late.", 2), false);
    std::fs::set_permissions(&rb_dir, mode(0o755)).unwrap();
    let files = |core: &Core| -> Vec<Vec<u8>> {
        (0..2)
            .map(|i| {
                let d = core.slots()[i]
                    .repo
                    .as_ref()
                    .unwrap()
                    .data_dir()
                    .to_path_buf();
                std::fs::read(d.join("alice/project/events.jsonl")).unwrap_or_default()
            })
            .collect()
    };
    let before = files(&core);
    let late_id = late.id.unwrap().to_string();
    assert!(!String::from_utf8_lossy(&before[1]).contains(&late_id));
    for part in [
        ruling_part("Late.", 2),
        ruling_part("New.", 3),
        charter_part("# C"),
    ] {
        run(&mut core, part, true);
    }
    assert_eq!(files(&core), before);
}

fn alpha_snap() -> Arc<pernix_orca::Snapshot> {
    let mut snap = pernix_orca::Snapshot::empty();
    snap.projects.rows = vec![pernix_orca::Project {
        id: "p1".into(),
        name: "alpha".into(),
        repo_ids: Box::new([ORCA_ID.into()]),
    }]
    .into();
    Arc::new(snap)
}

fn migrate_as(core: &mut Core, key: &str, dry: bool) -> Result<ProjectMigrateResult, CoreError> {
    let req = ProjectMigrateRequest {
        repo: parse_repo_key(ORCA_ID).unwrap(),
        dry_run: dry,
        part: ruling_part("Keyed.", 1),
    };
    core.project_migrate(&parse_project_key(key).unwrap(), &req)
}

/// F10, D10: a repo Orca maps to another project is refused `project`; its own key writes.
#[test]
fn project_migrate_key_must_match_repo() {
    let mut w = world();
    w.core.observe_projects(&alpha_snap());
    for dry in [true, false] {
        let e = migrate_as(&mut w.core, "typo", dry).unwrap_err();
        assert!(matches!(e, CoreError::BadRequest("project")), "{e:?}");
    }
    assert!(w.project_file().is_empty());
    let r = migrate_as(&mut w.core, "alpha", false).unwrap();
    assert_eq!(r.result, MigrateStatus::Created);
}

/// F10, D1: a repo with a newer schema is no write member: migrate is refused, nothing written.
#[test]
fn project_migrate_schema_too_new_repo_refused() {
    let w = world();
    let data = w.core.slots()[0]
        .repo
        .as_ref()
        .unwrap()
        .data_dir()
        .to_path_buf();
    std::fs::write(data.join("pernix.toml"), "schema = 2\n").unwrap();
    drop(w.core);
    let mut core = open(&w.s, &w.main);
    for dry in [true, false] {
        let e = migrate_as(&mut core, "alpha", dry).unwrap_err();
        assert!(matches!(e, CoreError::Unavailable("repo")), "{e:?}");
    }
    assert!(!data.join("alice/project/events.jsonl").exists());
}

/// Review 2 F4: an origin over the 64 KiB body cap is `BadRequest("origin")`, written nowhere
/// and reported nowhere.
#[test]
fn project_migrate_oversized_origin_refused() {
    let mut w = world();
    let origin: Box<str> = "o".repeat(70 * 1024).into();
    for part in [
        ProjectMigratePart::Charter {
            text: "# C".into(),
            origin: origin.clone(),
        },
        ProjectMigratePart::Ruling {
            quote: "Big origin.".into(),
            given: Some(T1),
            origin,
        },
    ] {
        let req = ProjectMigrateRequest {
            repo: parse_repo_key(ORCA_ID).unwrap(),
            dry_run: false,
            part,
        };
        let e = w
            .core
            .project_migrate(&parse_project_key("alpha").unwrap(), &req)
            .unwrap_err();
        assert!(matches!(e, CoreError::BadRequest("origin")), "{e:?}");
    }
    assert!(w.project_file().is_empty());
    assert_eq!(w.core.slots()[0].reports.iter().count(), 0);
}

/// R4.4, R13.4, D14: migrate stores a Spec with Auto Approve and Auto Merge unset, a One-Off
/// with `[]` and `false`, never an own on value.
#[test]
fn migrate_stores_no_own_auto_values() {
    let mut w = world();
    let mut open_spec = done_spec("spec:2026-01-06-open-spec");
    open_spec.origin = "docs/specs/2026-01-06-open-spec/requirements.md:1".into();
    open_spec.status = Status::Planned;
    open_spec.outcome = None;
    open_spec.ended = None;
    open_spec.docs = [None, None, None];
    for (rec, spec) in [
        (done_spec("spec:2026-01-05-done-spec"), true),
        (open_spec, true),
        (one_off("plan:candidate"), false),
    ] {
        let id = w.run(&rec, false).id;
        let item = w.load(id);
        let mut files = Vec::new();
        walk(&w.s.root, &mut files);
        let suffix = format!("{id}/item.md");
        let md = files
            .iter()
            .find(|(p, _)| p.ends_with(&suffix))
            .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
            .expect("item.md");
        assert!(!md.contains("autoMerge"), "{md}");
        if spec {
            assert!(!md.contains("autoApprove"), "{md}");
            assert_eq!((item.auto_approve, item.auto_merge), (None, None));
        } else {
            assert!(md.contains("autoApprove: []\n"), "{md}");
            assert_eq!(
                (item.auto_approve, item.auto_merge),
                (Some(DocSet::NONE), None)
            );
        }
        assert_eq!(item.auto_approve_resolved(false), DocSet::NONE);
        assert!(!item.auto_merge_resolved(false));
    }
}
