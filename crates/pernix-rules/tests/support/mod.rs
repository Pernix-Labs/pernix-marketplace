//! Shared test support: `VecBoard`, actors, fixed entropy and `fixture(ty, status)`.
#![allow(dead_code)] // each test binary uses a subset

use pernix_model::text::{
    parse_dispatch_id, parse_handle, parse_idem_key, parse_repo_key, parse_task_id,
};
use pernix_model::*;
use pernix_rules::matrix::{AgentEntry, Matrix, MatrixSource, ModelEntry, recommended};
use pernix_rules::{Board, Ctx, Summary, counts_toward_cap};

pub const NOW: Millis = Millis(1_000_000);
/// 8 ids worth of fixed entropy.
pub const ENTROPY: [u8; 40] = [
    0x10, 0x11, 0x12, 0x13, 0x14, 0x20, 0x21, 0x22, 0x23, 0x24, 0x30, 0x31, 0x32, 0x33, 0x34, 0x40,
    0x41, 0x42, 0x43, 0x44, 0x50, 0x51, 0x52, 0x53, 0x54, 0x60, 0x61, 0x62, 0x63, 0x64, 0x70, 0x71,
    0x72, 0x73, 0x74, 0x80, 0x81, 0x82, 0x83, 0x84,
];
pub const CAP: u16 = 2;

pub fn id(n: u8) -> ItemId {
    ItemId::from_raw([0, 0, 0, 0, n])
}
pub fn sha(n: u8) -> GitSha {
    GitSha::parse(&format!("{n:02x}").repeat(20)).unwrap()
}
pub fn att(n: u8) -> AttachmentId {
    AttachmentId::from_raw([9, 9, 9, 9, n])
}
pub fn key(s: &str) -> IdemKey {
    parse_idem_key(s).unwrap()
}
pub fn repo() -> RepoKey {
    parse_repo_key("pernix").unwrap()
}

fn agent(handle: &str, foreman: bool) -> AgentActor {
    AgentActor {
        handle: parse_handle(handle).unwrap(),
        agent: text::parse_agent_name("claude").unwrap(),
        model: Some(text::parse_model_name("opus-5.5").unwrap()),
        foreman,
    }
}

pub fn fm_agent() -> AgentActor {
    agent("term_f0", true)
}
pub fn as_agent() -> AgentActor {
    agent("term_a0", false)
}
pub fn rv_agent() -> AgentActor {
    agent("term_b0", false)
}
pub fn qa_agent() -> AgentActor {
    agent("term_c0", false)
}
pub fn ag_agent() -> AgentActor {
    agent("term_d0", false)
}

pub const H: Actor = Actor::Human;
pub const SYS: Actor = Actor::System;
pub fn fm() -> Actor {
    Actor::Agent(fm_agent())
}
pub fn as_() -> Actor {
    Actor::Agent(as_agent())
}
pub fn rv() -> Actor {
    Actor::Agent(rv_agent())
}
pub fn qa() -> Actor {
    Actor::Agent(qa_agent())
}
pub fn ag() -> Actor {
    Actor::Agent(ag_agent())
}

/// One actor per role. On a `fixture` item each holds exactly the role named (plus AG for agents).
pub fn role_pool() -> [(Role, Actor); 7] {
    [
        (Role::H, H),
        (Role::FM, fm()),
        (Role::AS, as_()),
        (Role::RV, rv()),
        (Role::QA, qa()),
        (Role::AG, ag()),
        (Role::SYS, SYS),
    ]
}

fn efforts(v: &[&str]) -> Box<[Effort]> {
    v.iter().map(|e| Effort::parse(e).unwrap()).collect()
}

fn model_row(agent: &str, id: &str, e: &[&str]) -> ModelEntry {
    ModelEntry {
        id: text::parse_model_name(id).unwrap(),
        label: id.into(),
        is_default: false,
        efforts: efforts(e),
        recommended: recommended(agent, id),
    }
}

fn agent_row(name: &str, models: &[(&str, &[&str])]) -> AgentEntry {
    AgentEntry {
        name: text::parse_agent_name(name).unwrap(),
        label: name.into(),
        is_default: name == "claude",
        models: models
            .iter()
            .map(|(id, e)| model_row(name, id, e))
            .collect(),
    }
}

/// Synthetic matrix, `source: orca`: claude (`opus-5.5` incl. `xhigh`, `sonnet-5.5`,
/// `haiku-5.5` with no efforts), codex (`gpt-6-luna`), opencode (no model choice).
pub fn matrix() -> Matrix {
    matrix_from(MatrixSource::Orca)
}

/// [`matrix`] with another `source`.
pub fn matrix_from(source: MatrixSource) -> Matrix {
    Matrix {
        source,
        read_at: Some(NOW),
        reason: None,
        agents: Box::new([
            agent_row(
                "claude",
                &[
                    ("opus-5.5", &["low", "medium", "high", "xhigh"]),
                    ("sonnet-5.5", &["low", "medium", "high"]),
                    ("haiku-5.5", &[]),
                ],
            ),
            agent_row("codex", &[("gpt-6-luna", &["low", "medium", "high"])]),
            agent_row("opencode", &[]),
        ]),
    }
}

/// Board of summaries and edges, indexed in insertion order.
pub struct VecBoard {
    pub items: Vec<(Summary, Vec<Dependency>)>,
    /// Ids that `counts_toward_cap` (the engine keeps this from its open-assignment index).
    pub counted: Vec<ItemId>,
    pub matrix: Matrix,
    /// `Board::auto_merge_default`.
    pub auto_merge_default: bool,
    /// `Board::auto_approve_default`.
    pub auto_approve_default: bool,
    /// `(source, target)` of every `relates_to` link (`Board::related_to`).
    pub related: Vec<(ItemId, ItemId)>,
    /// `Board::role_defaults` of every role: project, global.
    pub role_defaults: [Option<RoleAgent>; 2],
    /// `Board::known_no_ci` of every item: true by default, so the fixture's green without
    /// checks counts.
    pub known_no_ci: bool,
}

impl Default for VecBoard {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            counted: Vec::new(),
            matrix: matrix(),
            auto_merge_default: false,
            auto_approve_default: true,
            related: Vec::new(),
            role_defaults: [None, None],
            known_no_ci: true,
        }
    }
}

impl VecBoard {
    pub fn of(items: &[&Item]) -> Self {
        let mut b = Self::default();
        items.iter().for_each(|i| b.put(i));
        b
    }

    /// Inserts or replaces `item`'s summary and edges.
    pub fn put(&mut self, item: &Item) {
        let entry = (
            Summary {
                id: item.id,
                ty: item.ty,
                status: item.status,
                repo: item.repo,
            },
            item.deps.clone(),
        );
        self.related.retain(|(source, _)| *source != item.id);
        self.related
            .extend(item.relates_to.iter().map(|t| (item.id, *t)));
        self.counted.retain(|id| *id != item.id);
        if counts_toward_cap(item) {
            self.counted.push(item.id);
        }
        match self.items.iter_mut().find(|(s, _)| s.id == item.id) {
            Some(slot) => *slot = entry,
            None => self.items.push(entry),
        }
    }

    /// A bare item `id` in `status`, counted toward the cap in Specifying or In Progress.
    pub fn add(&mut self, n: u8, status: Status) -> ItemId {
        let mut it = fixture(ItemType::Task, status);
        it.id = id(n);
        self.put(&it);
        it.id
    }
}

impl Board for VecBoard {
    fn len(&self) -> u32 {
        self.items.len() as u32
    }
    fn index(&self, id: ItemId) -> Option<u32> {
        self.items
            .iter()
            .position(|(s, _)| s.id == id)
            .map(|i| i as u32)
    }
    fn summary(&self, ix: u32) -> Summary {
        self.items[ix as usize].0
    }
    fn deps(&self, ix: u32) -> &[Dependency] {
        &self.items[ix as usize].1
    }
    fn in_progress(&self) -> u16 {
        self.counted.len() as u16
    }
    fn matrix(&self) -> &Matrix {
        &self.matrix
    }
    fn auto_merge_default(&self) -> bool {
        self.auto_merge_default
    }
    fn auto_approve_default(&self) -> bool {
        self.auto_approve_default
    }
    fn related_to(&self, target: ItemId) -> bool {
        self.related.iter().any(|(_, t)| *t == target)
    }
    fn role_defaults(&self, _project: &ProjectKey, _role: AgentRole) -> [Option<RoleAgent>; 2] {
        self.role_defaults
    }
    fn known_no_ci(&self, _item: ItemId) -> bool {
        self.known_no_ci
    }
}

pub fn ctx(board: &VecBoard) -> Ctx<'_, VecBoard> {
    Ctx {
        now: NOW,
        entropy: &ENTROPY,
        board,
        cap: CAP,
        channel: Channel::Ui,
    }
}

pub fn cmd(k: &str, kind: CommandKind) -> Command {
    Command { key: key(k), kind }
}

/// A move to `to` carrying every optional input (reason, quote, PR number).
pub fn mv(to: Status) -> CommandKind {
    CommandKind::Move(MoveArgs {
        to,
        reason: Some("because".into()),
        quote: Some("go ahead".into()),
        superseded_by: None,
        pr: Some(7),
    })
}

/// `mv` without the human's quote.
pub fn mv_unquoted(to: Status) -> CommandKind {
    let CommandKind::Move(mut a) = mv(to) else {
        unreachable!()
    };
    a.quote = None;
    CommandKind::Move(a)
}

pub fn start_args() -> StartArgs {
    StartArgs {
        assignee: StartAssignee::Agent(AssignmentStart {
            dispatch: parse_dispatch_id("ctx_000000000001").unwrap(),
            task: parse_task_id("task_000000000001").unwrap(),
            worktree: "/tmp/wt".into(),
            actor: as_agent(),
            once: None,
        }),
        capacity_override: None,
        quote: None,
    }
}

fn record(ended: bool) -> AssignmentRecord {
    AssignmentRecord {
        dispatch: parse_dispatch_id("ctx_000000000000").unwrap(),
        task: parse_task_id("task_000000000000").unwrap(),
        worktree: "/tmp/wt0".into(),
        actor: 0,
        started: Millis(10),
        end: ended.then_some(AssignmentEnd {
            at: Millis(20),
            reason: EndReason::Done,
            cause: None,
        }),
        last_pushed: Some(sha(2)),
        pause: None,
        worktree_fate: ended.then_some(WorktreeFate::Removed),
        machine: None,
    }
}

/// The approved test-cases doc's one case id; fixture runs name it.
pub const CASE: &str = "TC1";

fn approved_docs() -> Box<[DocState; 4]> {
    Box::new(core::array::from_fn(|i| DocState {
        gate: DocGate::Approved,
        current: Some(att(i as u8)),
        submitted_at: Some(Millis(5)),
        approval: Some(Approval {
            by: Approver::Human,
            via: Via::Ui,
            quote: None,
            at: Millis(6),
            hash: ContentHash([i as u8; 32]),
        }),
        changes_on: None,
        cases: (i == DocKind::TestCases as usize).then(|| Box::from([Box::from(CASE)])),
        outdated: None,
    }))
}

/// An item (id `it_0000000001`) in `status` satisfying every precondition of the
/// forward rows leaving `status`. Backward rows need one helper: T8 `changes_requested`,
/// T10 `code_fail`, T15 `report_only` (see `prepare`). Actors: index 0 = AS, 1 = RV, 2 = QA.
pub fn fixture(ty: ItemType, status: Status) -> Item {
    use Status::*;
    let active_or_later = !matches!(status, Draft | Planned);
    let mut item = Item {
        priority: None,
        size: None,
        category: None,
        id: id(1),
        ty,
        status,
        status_since: Millis(100),
        title: "Fixture item".into(),
        description: "Fixture description".into(),
        project: text::parse_project_key("pernix").unwrap(),
        repo: repo(),
        agent: Some(text::parse_agent_name("claude").unwrap()),
        model: Some(text::parse_model_name("opus-5.5").unwrap()),
        effort: Some(Effort::Medium),
        assignee: Assignee::None,
        deps: Vec::new(),
        // A Spike skips every stage (R1.4).
        skips: if ty == ItemType::Spike {
            Skips::ALL
        } else {
            Skips::NONE
        },
        // Spec: unset, as created (resolves to all three under the initial default On).
        auto_approve: (ty == ItemType::Spike).then_some(DocSet::NONE),
        auto_merge: None,
        // Task: QA declared yes, so T5 passes.
        needs_qa: (ty == ItemType::Task).then_some(true),
        spike: (ty == ItemType::Spike).then(Box::default),
        docs: match ty {
            ItemType::Spec => Some(approved_docs()),
            // A Task holds its test cases only (R3.1).
            ItemType::Task => {
                let mut d: Box<[DocState; 4]> = Box::default();
                let tc = DocKind::TestCases as usize;
                d[tc] = approved_docs()[tc].clone();
                Some(d)
            }
            ItemType::Spike => None,
        },
        branch: None,
        head: None,
        review: ReviewState::default(),
        qa: QaState::default(),
        pr: None,
        assignments: Vec::new(),
        attachments: Vec::new(),
        threads: Vec::new(),
        notes: Vec::new(),
        submissions: Vec::new(),
        actors: vec![as_agent(), rv_agent(), qa_agent()],
        created_by: ActorRef::Human,
        human_go: status != Draft,
        relates_to: Box::new([]),
        outcome: None,
        history: History::new(),
        start_request: None,
        dag: None,
    };
    if active_or_later {
        item.assignee = Assignee::Agent(0);
        item.assignments.push(record(false));
        item.branch = Some("feat/fixture".into());
        item.head = Some(sha(2));
    }
    if ty == ItemType::Spike && active_or_later {
        // Report accepted with a no-follow-up reason, so T15 passes once the assignment ends.
        item.spike = Some(Box::new(SpikeState {
            report: Some(att(14)),
            accepted: Some(SpikeAccept {
                by: ActorRef::Human,
                at: Millis(40),
                no_follow_up: Some("nothing to follow up".into()),
            }),
        }));
    }
    if ty == ItemType::Spec && matches!(status, InProgress | CodeReview | Qa | Pr | Done) {
        item.dag = Some(Box::new(dag(&[("1", true)])));
    }
    if matches!(status, CodeReview | Qa | Pr | Done) {
        item.review.rounds.push(ReviewRound {
            n: 1,
            from: None,
            to: sha(2),
            report: Some(att(10)),
            reviewer: Some(ActorRef::Agent(1)),
            verdict: Some(Verdict::Pass),
            findings: None,
        });
    }
    if matches!(status, Qa | Pr | Done) {
        item.review.last_reviewed = Some(sha(1));
        item.qa = QaState {
            phase: QaPhase::Execution,
            case_author: Some(ActorRef::Agent(2)),
            cases: Some(att(11)),
            case_review: Some((ActorRef::Agent(2), Verdict::Pass)),
            runs: vec![RunReport {
                attachment: att(12),
                by: ActorRef::Agent(2),
                head: sha(2),
                at: Millis(50),
                cases: Box::new([CaseResult {
                    case: CASE.into(),
                    outcome: CaseOutcome::Pass,
                    waiver: None,
                }]),
            }],
            ..QaState::default()
        };
    }
    if matches!(status, Pr | Done) {
        item.assignments = vec![record(true)];
        item.pr = Some(PrState {
            number: 7,
            head: sha(2),
            ci: Ci::Green,
            ci_at: Millis(60),
            conflict: false,
            verdict: PrVerdict::Approved,
            verdict_at: Some(Millis(61)),
            permission: Some(Millis(62)),
            merged: Some(sha(2)),
            closed_at: None,
            cleanup_done: true,
            checks: None,
            run_url: None,
            verdict_head: Some(sha(2)),
            merge_request: Some(MergeRequest {
                by: ActorRef::Human,
                at: Millis(62),
            }),
            merge_refused: None,
        });
    }
    match status {
        Done => item.outcome = Some(Outcome::Merged),
        Abandoned => item.outcome = Some(Outcome::Dropped),
        _ => {}
    }
    item
}

pub fn coord(s: &str) -> Coord {
    parse_coord(s).unwrap()
}
pub fn task(n: u8) -> TaskId {
    parse_task_id(&format!("task_{n:012x}")).unwrap()
}

/// A coord record with task `task_…<n>`, standard verify, no rounds.
pub fn dag_coord(c: &str, approved: bool) -> DagCoord {
    let n = c
        .bytes()
        .fold(0u8, |a, b| a.wrapping_mul(31).wrapping_add(b));
    DagCoord {
        coord: coord(c),
        title: format!("Task {c}").into(),
        task: task(n),
        replaced: Box::new([]),
        pick: Pick {
            agent: text::parse_agent_name("claude").unwrap(),
            model: None,
            effort: None,
        },
        verify: VerifyMode::Standard,
        isolation: false,
        spec_hash: 1,
        removed: false,
        rounds: Vec::new(),
        rework: 0,
        rework_task: None,
        approved,
        escalated: None,
        grants: 0,
    }
}

/// A DAG from attachment 13 with the given coords and approvals.
pub fn dag(coords: &[(&str, bool)]) -> Dag {
    Dag {
        from: att(13),
        hash: ContentHash([7; 32]),
        at: Millis(90),
        coords: coords.iter().map(|(c, a)| dag_coord(c, *a)).collect(),
    }
}

/// Current round verdict `changes-requested` (T8).
pub fn changes_requested(item: &mut Item) {
    item.review.rounds.last_mut().unwrap().verdict = Some(Verdict::ChangesRequested);
}

/// Current run has a FAIL classed `code` (T10).
pub fn code_fail(item: &mut Item) {
    item.qa.runs.last_mut().unwrap().cases = Box::new([CaseResult {
        case: CASE.into(),
        outcome: CaseOutcome::Fail(FailClass::Code),
        waiver: None,
    }]);
}

/// Assignment ended `done`, worktree removed (T15 on a Spike).
pub fn report_only(item: &mut Item) {
    item.assignments = vec![record(true)];
}

/// Adjusts a `fixture` so `row`'s preconditions hold.
pub fn prepare(row: RowId, item: &mut Item) {
    match row {
        RowId::T8 => changes_requested(item),
        RowId::T10 => code_fail(item),
        RowId::T15 => report_only(item),
        // Done without a PR: the assignment ended and its worktree is gone (it_a420aa4cb8).
        RowId::T19 => {
            item.assignee = Assignee::None;
            item.assignments = vec![record(true)];
        }
        _ => {}
    }
}

pub fn create_args(ty: ItemType, status: Status) -> CreateItem {
    CreateItem {
        priority: None,
        size: None,
        category: None,
        ty,
        status,
        title: "New item".into(),
        description: "Body".into(),
        project: text::parse_project_key("pernix").unwrap(),
        repo: repo(),
        agent: Some(text::parse_agent_name("claude").unwrap()),
        model: Some(text::parse_model_name("opus-5.5").unwrap()),
        effort: None,
        auto_approve: None,
        auto_merge: None,
        relates_to: Box::new([]),
        quote: Some("human said go".into()),
        deps: None,
        skips: None,
        skips_reason: None,
        needs_qa: None,
    }
}
