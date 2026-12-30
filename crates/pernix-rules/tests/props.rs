//! Property tests P1-P6 over random command sequences (R17.5, R18.1, R19.2, R19.7, R20.3).
//! Fixed seed and no failure persistence: reproducible in CI, no regression files (R20.4).

mod support;

use pernix_model::text::{parse_agent_name, parse_model_name};
use pernix_model::*;
use pernix_rules::{Applied, Ctx, Inputs, MoveVerdict, apply, moves};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use std::cell::RefCell;
use support::*;

fn config() -> ProptestConfig {
    ProptestConfig {
        cases: 256,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x5052_4e58),
        ..ProptestConfig::default()
    }
}

/// `VARIANTS` `CommandKind` variants (indices 0..=59) plus 2 extra `Move` slots.
const KINDS: u8 = 62;

fn text(b: u8) -> Box<str> {
    ["", "x", "because", "a longer reason text"][usize::from(b % 4)].into()
}

fn opt_text(b: u8) -> Option<Box<str>> {
    (!b.is_multiple_of(3)).then(|| text(b))
}

/// Ids at entropy slot `b % 8`, so they can hit ids minted earlier in the sequence.
fn raw(b: u8) -> [u8; 5] {
    ENTROPY[usize::from(b % 8) * 5..][..5].try_into().unwrap()
}

/// Board item ids 1..=8.
fn item_id(b: u8) -> ItemId {
    id(1 + b % 8)
}

fn status(b: u8) -> Status {
    Status::ALL[usize::from(b % 9)]
}

fn verdict(b: u8) -> Verdict {
    [Verdict::Pass, Verdict::ChangesRequested][usize::from(b % 2)]
}

fn doc(b: u8) -> DocKind {
    DocKind::ALL[usize::from(b % 4)]
}

fn until(b: u8) -> Until {
    [Until::Start, Until::Implement, Until::Merge][usize::from(b % 3)]
}

fn media(b: u8) -> MediaType {
    match b % 4 {
        0 => MediaType::Png,
        1 => MediaType::Markdown,
        2 => MediaType::Jpeg,
        _ => MediaType::Other("bin".into()),
    }
}

fn new_att(b: u8) -> NewAttachment {
    NewAttachment {
        name: ["a.md", "shot.png", ""][usize::from(b % 3)].into(),
        media: media(b),
        size: [10, 1 << 20, 64 << 20][usize::from(b % 3)],
        hash: ContentHash([b % 4; 32]),
        // Markdown needs a line count: `b % 5 == 0` leaves it out to keep the invalid shape.
        lines: (!b.is_multiple_of(5)).then_some(40),
    }
}

fn new_post(b: u8) -> NewPost {
    NewPost {
        body: text(b),
        needs_reply: b.is_multiple_of(2),
        images: if b.is_multiple_of(5) {
            Box::new([new_att(1)])
        } else {
            Box::new([])
        },
        cites: if b.is_multiple_of(3) {
            Box::new([item_id(b)])
        } else {
            Box::new([])
        },
        title: None,
    }
}

fn case(b: u8) -> CaseResult {
    CaseResult {
        case: "TC1".into(),
        outcome: match b % 4 {
            0 => CaseOutcome::Pass,
            1 => CaseOutcome::Fail(FailClass::Code),
            2 => CaseOutcome::Fail(FailClass::Env),
            _ => CaseOutcome::Blocked,
        },
        waiver: None,
    }
}

/// One of `xs` picked by `b`, or `None` for `b % 4 == 0` so unknown ids still occur.
fn nth<T>(xs: &[T], b: u8) -> Option<&T> {
    (!b.is_multiple_of(4))
        .then(|| xs.get(usize::from(b) % xs.len().max(1)))
        .flatten()
}

/// Bounded command of variant `ix % KINDS`, fields chosen by `b`. Thread, note,
/// attachment, dependency, run and hash fields resolve against `item`'s entities.
fn kind(ix: u8, b: [u8; 4], item: &Item) -> CommandKind {
    use CommandKind as C;
    let [p, q, r, s] = b;
    let thread = |b| nth(&item.threads, b).map_or_else(|| ThreadId::from_raw(raw(b)), |t| t.id);
    let note = |b| nth(&item.notes, b).map_or_else(|| NoteId::from_raw(raw(b)), |n| n.id);
    let attachment = |b| nth(&item.attachments, b).map(|a| a.id);
    // Even `b`: a doc whose gate is one of `gates`, so doc commands can find their stage.
    let doc_in = |b: u8, gates: &[DocGate]| {
        item.docs
            .as_ref()
            .and_then(|d| {
                DocKind::ALL
                    .into_iter()
                    .find(|&k| gates.contains(&d[k as usize].gate))
            })
            .filter(|_| b.is_multiple_of(2))
            .unwrap_or_else(|| doc(b))
    };
    let pr_head = |b: u8| match &item.pr {
        Some(pr) if !b.is_multiple_of(4) => pr.head,
        _ => sha(b % 4),
    };
    match ix % KINDS {
        0 => C::Move(MoveArgs {
            to: status(p),
            reason: opt_text(q),
            quote: opt_text(r),
            superseded_by: s.is_multiple_of(4).then(|| item_id(s)),
            pr: s.is_multiple_of(2).then_some(7),
        }),
        1 => C::Start(if p.is_multiple_of(3) {
            StartArgs {
                assignee: StartAssignee::Human,
                capacity_override: opt_text(q),
                quote: None,
            }
        } else {
            StartArgs {
                capacity_override: opt_text(q),
                ..start_args()
            }
        }),
        2 => C::Override { reason: text(p) },
        3 => C::EditTitle { title: text(p) },
        4 => C::EditDescription {
            description: text(p),
        },
        5 => C::EditAgentModel {
            agent: p
                .is_multiple_of(2)
                .then(|| parse_agent_name("claude").unwrap()),
            model: q
                .is_multiple_of(2)
                .then(|| parse_model_name("opus-5.5").unwrap()),
            effort: None,
        },
        6 => C::EditEffort {
            effort: [
                None,
                Some(Effort::Low),
                Some(Effort::High),
                Effort::parse("xhigh"),
            ][usize::from(p % 4)],
        },
        7 => {
            let ty = [ItemType::Task, ItemType::Spec][usize::from(p % 2)];
            C::EditType {
                size: (ty == ItemType::Spec).then_some(Size::Small),
                ty,
            }
        }
        8 => C::AddDependency {
            target: item_id(p),
            until: until(q),
        },
        9 => C::RemoveDependency {
            target: nth(&item.deps, p).map_or_else(|| item_id(p), |d| d.target),
        },
        10 => C::SetSkips {
            skips: Stage::ALL
                .into_iter()
                .enumerate()
                .filter(|(i, _)| p >> i & 1 == 1)
                .fold(Skips::NONE, |s, (_, st)| s.with(st)),
            reason: text(q),
        },
        // Even `p`: the current set with `doc(q)` toggled, so it can hit an unapproved doc.
        11 if p.is_multiple_of(2) => {
            let own = item.auto_approve_resolved(true);
            C::SetAutoApprove {
                set: Some(if own.contains(doc(q)) {
                    DocKind::ALL
                        .into_iter()
                        .filter(|&d| d != doc(q) && own.contains(d))
                        .fold(DocSet::NONE, DocSet::with)
                } else {
                    own.with(doc(q))
                }),
            }
        }
        11 => C::SetAutoApprove {
            set: Some(
                DocKind::ALL
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| p >> i & 1 == 1)
                    .fold(DocSet::NONE, |s, (_, d)| s.with(d)),
            ),
        },
        12 => C::SetAutoMerge {
            on: [None, Some(false), Some(true)][usize::from(p % 3)],
        },
        13 => C::GrantMerge,
        14 => C::RevokeMerge,
        15 => C::AddAttachment(new_att(p)),
        16 => C::UploadDoc {
            doc: doc(p),
            file: new_att(q),
            cases: r.is_multiple_of(2).then(|| Box::from([Box::from("TC1")])),
        },
        17 => C::SubmitDoc {
            doc: doc_in(p, &[DocGate::Draft, DocGate::ChangesRequested]),
        },
        18 => C::ApproveDoc {
            doc: doc_in(0, &[DocGate::PendingReview]),
            hash: item
                .docs
                .as_ref()
                .and_then(|d| d[doc_in(0, &[DocGate::PendingReview]) as usize].current)
                .and_then(|c| item.attachments.iter().find(|a| a.id == c))
                .filter(|_| !q.is_multiple_of(4))
                .map_or(ContentHash([q % 4; 32]), |a| a.hash),
            via: [
                Via::Ui,
                Via::Cli,
                Via::Verbal,
                Via::AutoApprove,
                Via::Migrated,
            ][usize::from(r % 5)],
            quote: opt_text(s),
        },
        19 => C::AddNote {
            target: (q % 7 != 0).then(|| attachment(q).unwrap_or_else(|| att(q % 12))),
            lines: LineRange {
                start: u32::from(r % 4),
                end: u32::from(r % 4 + s % 4),
            },
            body: text(s),
            quote: opt_text(r),
        },
        20 => C::EditNote {
            note: note(p),
            body: text(q),
        },
        21 => C::DeleteNote { note: note(p) },
        22 => C::RequestChanges {
            target: (p % 7 != 0)
                .then(|| attachment(p).unwrap_or_else(|| AttachmentId::from_raw(raw(p)))),
            note: (q % 3 == 0).then(|| note(q)),
        },
        23 => C::OpenThread(new_post(p)),
        24 => C::Reply {
            thread: thread(p),
            post: new_post(q),
        },
        25 => C::ResolveThread {
            thread: thread(p),
            note: opt_text(q),
        },
        26 => C::ReopenThread { thread: thread(p) },
        27 => C::RecordBranch { branch: text(p) },
        28 => C::RecordPush { sha: sha(p % 4) },
        29 => C::RecordReview {
            report: new_att(p),
            verdict: verdict(q),
            head: item
                .review
                .rounds
                .last()
                .map(|r| r.to)
                .filter(|_| !q.is_multiple_of(4))
                .unwrap_or_else(|| sha(q % 4))
                .into(),
            findings: None,
        },
        30 => C::RecordRun {
            report: new_att(p),
            head: item
                .head
                .filter(|_| !q.is_multiple_of(4))
                .unwrap_or_else(|| sha(q % 4)),
            cases: Box::new([case(r)]),
        },
        31 => C::WaiveCase {
            run: u16::from(p) % u16::try_from(item.qa.runs.len().max(1)).unwrap(),
            case: "TC1".into(),
            waiver: Waiver {
                reason: text(q),
                follow_up: item_id(r),
            },
        },
        32 => C::RecordCi {
            head: pr_head(p),
            ci: [Ci::Pending, Ci::Green, Ci::Red(RedCause::Own)][usize::from(q % 3)],
            checks: None,
            run_url: None,
        },
        33 => C::RecordConflict {
            conflict: p.is_multiple_of(2),
        },
        55 => C::RecordClosed {
            closed: p.is_multiple_of(2),
        },
        // An open decision when the item has one: otherwise the refusal is the case under test.
        56 => C::DecideDoc {
            doc: item
                .docs
                .as_ref()
                .and_then(|d| {
                    DocKind::ALL
                        .into_iter()
                        .find(|k| d[*k as usize].outdated.is_some())
                })
                .unwrap_or_else(|| doc(p)),
            fits: q.is_multiple_of(2),
            reason: text(r),
        },
        57 => C::Wait {
            what: text(r),
            until: Millis(NOW.0 + 60_000 * i64::from(p)),
        },
        58 => C::RecordNudge(Nudge {
            to: NudgeTo::Foreman,
            why: NudgeWhy::Late,
            step: OpenStep::ApproveDoc(doc(p)),
        }),
        59 => C::RecordWaitEnd {
            why: WaitEnd::LaterTurn,
        },
        34 => C::RecordMerged { sha: pr_head(p) },
        35 => C::RecordVerdict {
            verdict: [PrVerdict::Pending, PrVerdict::Changes, PrVerdict::Approved]
                [usize::from(p % 3)],
        },
        36 => C::RecordCleanup {
            fates: (0..p % 3)
                .map(|i| {
                    if i == q % 2 {
                        WorktreeFate::Removed
                    } else {
                        WorktreeFate::Kept(text(r))
                    }
                })
                .collect(),
        },
        37 => C::EndAssignment {
            reason: [
                EndReason::Done,
                EndReason::Dropped,
                EndReason::Failed,
                EndReason::Superseded,
            ][usize::from(p % 4)],
            cause: opt_text(q),
        },
        38 => C::Pause {
            sha: p.is_multiple_of(2).then(|| sha(q % 4)),
            note: opt_text(r),
        },
        39 => C::Resume,
        40 => C::RecordRuling { quote: text(p) },
        41 => C::RequestStart,
        42 => C::CancelStartRequest {
            reason: opt_text(p),
        },
        // A dispatch not yet on the item (odd `q`), else a reused one.
        43 => C::Restart(RestartArgs {
            cause: text(p),
            start: AssignmentStart {
                dispatch: pernix_model::text::parse_dispatch_id(&format!(
                    "ctx_{:012}",
                    if q % 2 == 1 {
                        100 + item.assignments.len()
                    } else {
                        1
                    }
                ))
                .unwrap(),
                ..start_args_agent()
            },
        }),
        // A dispatch not yet on the item (odd `q`), else a reused one.
        44 => C::RecordDispatch(AssignmentStart {
            dispatch: pernix_model::text::parse_dispatch_id(&format!(
                "ctx_{:012}",
                if q % 2 == 1 {
                    200 + item.assignments.len()
                } else {
                    1
                }
            ))
            .unwrap(),
            ..start_args_agent()
        }),
        45 => C::RecordPr {
            number: u32::from(p),
        },
        46 => C::RequestMerge,
        47 => C::RecordMergeRefused {
            head: pr_head(p),
            message: text(q),
        },
        48 => C::DeclareQa {
            needs: p.is_multiple_of(2),
        },
        49 => C::RecordSpikeReport { report: new_att(p) },
        50 => C::AcceptSpike {
            no_follow_up: opt_text(q),
        },
        51 => C::SetRoleAgent {
            role: pernix_model::AgentRole::ALL[usize::from(p % 5)],
            entry: r.is_multiple_of(2).then(|| pernix_model::RoleAgent {
                agent: pernix_model::AgentName::new("claude").unwrap(),
                model: None,
                effort: None,
            }),
            quote: opt_text(q),
            once: false,
        },
        52 => C::EditPriority {
            priority: [
                Priority::Low,
                Priority::Medium,
                Priority::High,
                Priority::Urgent,
            ][usize::from(p % 4)],
            quote: opt_text(q),
        },
        53 => C::EditSize {
            size: [Size::Tiny, Size::Small, Size::Medium, Size::Large][usize::from(p % 4)],
        },
        54 => C::EditCategory {
            category: [
                Category::Feature,
                Category::Bug,
                Category::Nfr,
                Category::Chore,
            ][usize::from(p % 4)],
        },
        // Weight moves up: most interesting state changes are moves.
        _ => C::Move(MoveArgs {
            to: status(p),
            reason: opt_text(q),
            quote: opt_text(r),
            superseded_by: None,
            pr: Some(7),
        }),
    }
}

fn arb_ty() -> impl Strategy<Value = ItemType> {
    prop_oneof![
        Just(ItemType::Task),
        Just(ItemType::Spec),
        Just(ItemType::Spike)
    ]
}

/// Variant index, field bytes, actor index, and whether to bias toward a permitted actor.
type Step = (u8, [u8; 4], usize, bool);

fn arb_step() -> impl Strategy<Value = Step> {
    (
        0..KINDS,
        any::<[u8; 4]>(),
        0..7usize,
        prop::bool::weighted(0.75),
    )
}

fn arb_steps(max: usize) -> impl Strategy<Value = Vec<Step>> {
    prop::collection::vec(arb_step(), 0..max)
}

fn actor(ix: usize) -> Actor {
    role_pool()[ix % 7].1
}

fn is_move(ix: u8) -> bool {
    matches!(ix % KINDS, 0 | 60..)
}

/// The item plus ids 2..=8 in mixed statuses, so targets, cites and follow-ups exist.
/// No other item counts toward the cap (R13.3), so `Start` stays under the cap of 2 and walks
/// leave Planned.
fn board(item: &Item) -> VecBoard {
    let mut b = VecBoard::of(&[item]);
    for (n, s) in (2..=8).zip([
        Status::Done,
        Status::Planned,
        Status::Abandoned,
        Status::Draft,
        Status::Planned,
        Status::Done,
        Status::Qa,
    ]) {
        b.add(n, s);
    }
    b
}

/// Applies `kind` with key `k{step}`. Entropy is unique per step and id slot
/// (`[n_hi, n_lo, slot, 0x5a, 0xa5]`), so ids minted in one sequence never collide.
fn step(item: &mut Item, n: usize, kind: CommandKind, actor: &Actor) -> Result<Applied, RuleError> {
    let b = board(item);
    let [hi, lo] = u16::try_from(n).unwrap().to_be_bytes();
    let entropy: [u8; 40] = core::array::from_fn(|i| [hi, lo, i as u8 / 5, 0x5a, 0xa5][i % 5]);
    let c = Ctx {
        entropy: &entropy,
        ..ctx(&b)
    };
    apply(item, cmd(&format!("k{n}"), kind), actor, &c)
}

/// A non-terminal move `moves()` reports `Allowed`, for the first actor from `a` that has
/// one. Terminal targets are left out so sequences keep going (P2 covers terminal items).
/// From Planned the allowed rows are T4/T5, which take `Start` instead of `Move`.
fn allowed_move(item: &Item, a: usize, pick: u8) -> Option<(CommandKind, Actor)> {
    let b = board(item);
    (0..7).map(|i| actor(a + i)).find_map(|who| {
        let ok: Vec<Status> = moves(item, &who, &b, CAP)
            .into_iter()
            .filter(|o| !o.to.is_terminal() && matches!(o.verdict, MoveVerdict::Allowed { .. }))
            .map(|o| o.to)
            .collect();
        // Back moves (T16/T17) exist from every status: 3 picks in 4 take forward moves
        // only, so items stay in late stages long enough for their commands.
        let ok = if pick.is_multiple_of(4) {
            ok
        } else {
            ok.into_iter().filter(|&t| t > item.status).collect()
        };
        let to = *ok.get(usize::from(pick) % ok.len().max(1))?;
        let start = matches!(to, Status::Specifying | Status::InProgress);
        let k = if item.status == Status::Planned && start {
            CommandKind::Start(start_args())
        } else {
            mv(to)
        };
        Some((k, who))
    })
}

/// The first actor from `a` that `kind` is accepted for, else `actor(a)`.
fn permitted(item: &Item, n: usize, kind: &CommandKind, a: usize) -> Actor {
    (0..7)
        .map(|i| actor(a + i))
        .find(|who| step(&mut item.clone(), n, kind.clone(), who).is_ok())
        .unwrap_or_else(|| actor(a))
}

/// Resolves a generated step against the current item. Biased moves come from `moves()`.
fn resolve(item: &Item, n: usize, (ix, b, a, bias): Step) -> (CommandKind, Actor) {
    if bias
        && is_move(ix)
        && let Some(m) = allowed_move(item, a, b[0])
    {
        return m;
    }
    let k = kind(ix, b, item);
    let who = if bias {
        permitted(item, n, &k, a)
    } else {
        actor(a)
    };
    (k, who)
}

/// Resolves and applies one step.
fn run(item: &mut Item, n: usize, s: Step) -> Result<Applied, RuleError> {
    let (k, who) = resolve(item, n, s);
    step(item, n, k, &who)
}

/// Fixture start statuses, weighted 3:1 toward the stages with the most commands.
const START: [Status; 13] = {
    use Status::*;
    [
        Draft, Planned, Specifying, InProgress, CodeReview, CodeReview, CodeReview, Qa, Qa, Qa, Pr,
        Pr, Pr,
    ]
};

/// Entity seeds, each a step biased to a permitted actor: a markdown attachment, a note
/// on it, a thread, a Requirements doc upload and submit (Spec only), a pause, a QA run with
/// a code FAIL on the head (QA only), a dependency on item 2 until merge, merge permission
/// (unmerged PR only) and a test-cases upload left in draft (Spec only).
const SEED: [Step; 10] = [
    (15, [1, 0, 0, 0], 0, true),
    (19, [0, 1, 1, 1], 0, true),
    (23, [1, 1, 1, 1], 0, true),
    (16, [0, 1, 0, 0], 0, true),
    (17, [0, 0, 0, 0], 0, true),
    (38, [0, 1, 1, 0], 0, true),
    (30, [1, 1, 1, 0], 0, true),
    (8, [1, 2, 0, 0], 0, true),
    (13, [0, 0, 0, 0], 0, true),
    (16, [2, 1, 0, 0], 0, true),
];

/// An item of `ty` at `start`, optionally with its stage pending (see below) or a start request, seeded with a
/// subset of `SEED`, then a random allowed path: each step is an option `moves()`
/// reports `Allowed` for a permitted actor.
fn arb_item() -> impl Strategy<Value = Item> {
    (
        arb_ty(),
        prop::sample::select(&START[..]),
        any::<bool>(),
        any::<u16>(),
        prop::collection::vec((0..7usize, any::<u8>()), 0..4),
    )
        .prop_map(|(ty, start, pending, seed, path)| {
            let mut item = fixture(ty, start);
            if pending {
                // Review/QA held at the round cap of 3 (QA with a code FAIL), as three
                // rejections leave it, or a PR not merged yet.
                match item.status {
                    Status::CodeReview => {
                        (item.review.rejections, item.review.held_since) = (3, Some(NOW));
                    }
                    Status::Qa => {
                        code_fail(&mut item);
                        (item.qa.rejections, item.qa.held_since) = (3, Some(NOW));
                    }
                    Status::Pr => {
                        let pr = item.pr.as_mut().unwrap();
                        (pr.merged, pr.permission) = (None, None);
                    }
                    _ => {}
                }
            }
            // The submit seed (bit 4) implies its upload (bit 3), so pending docs are common.
            let seed = seed | (seed >> 1 & 0b1000);
            for (i, &s) in SEED.iter().enumerate().filter(|(i, _)| seed >> i & 1 == 1) {
                let _ = run(&mut item, 900 + i, s);
            }
            for (i, (a, pick)) in path.into_iter().enumerate() {
                let Some((k, who)) = allowed_move(&item, a, pick) else {
                    break;
                };
                let r = step(&mut item, 1000 + i, k, &who);
                assert!(r.is_ok(), "moves() allowed but apply rejected: {r:?}");
            }
            // A start request waiting for the foreman (seed bit 10).
            if seed >> 10 & 1 == 1 && item.status == Status::Planned {
                item.start_request = Some(StartRequest {
                    by: ActorRef::Human,
                    at: NOW,
                    restart: false,
                });
            }
            item
        })
}

fn start_args_agent() -> AssignmentStart {
    match start_args().assignee {
        StartAssignee::Agent(s) => s,
        StartAssignee::Human => unreachable!(),
    }
}

/// Seqs run 1, 2, 3, ... with no gap (R17.5).
fn seqs_contiguous(item: &Item) -> bool {
    (1u32..)
        .zip(item.history.as_slice())
        .all(|(n, e)| e.seq == n)
}

proptest! {
    #![proptest_config(config())]

    /// R7.2: an `Allowed { needs }` option, sent with exactly the inputs `needs` names,
    /// never fails for a missing or invalid input.
    #[test]
    fn allowed_needs_are_sufficient(item in arb_item()) {
        let b = board(&item);
        for (_, who) in role_pool() {
            for o in moves(&item, &who, &b, CAP) {
                let MoveVerdict::Allowed { needs } = o.verdict else {
                    continue;
                };
                for k in commands_for(&item, o.to, needs) {
                    let r = step(&mut item.clone(), 0, k.clone(), &who);
                    prop_assert!(!input_error(&r), "{:?} {:?} {:?}: {:?}", who, k, needs, r);
                }
            }
        }
    }

    /// P1: a rejected command leaves the item unchanged (design D1).
    #[test]
    fn p1_rejected_leaves_item_unchanged(mut item in arb_item(), steps in arb_steps(16)) {
        for (n, s) in steps.into_iter().enumerate() {
            let before = item.clone();
            if run(&mut item, n, s).is_err() {
                prop_assert_eq!(&item, &before);
            }
        }
    }

    /// P2: a terminal item rejects every command by every actor with `ItemTerminal`, history included (R18.1).
    #[test]
    fn p2_terminal_rejects_everything(
        walked in arb_item(),
        ty in arb_ty(),
        path in arb_steps(8),
        kinds in prop::collection::vec((0..KINDS, any::<[u8; 4]>()), 1..8),
    ) {
        // A walked item with history, abandoned by H (T18), plus a Done fixture.
        let mut abandoned = walked;
        for (n, s) in path.into_iter().enumerate() {
            let _ = run(&mut abandoned, n, s);
        }
        let _ = step(&mut abandoned, 50, mv(Status::Abandoned), &H);
        for mut item in [abandoned, fixture(ty, Status::Done)] {
            if !item.status.is_terminal() {
                continue;
            }
            for (n, &(ix, b)) in kinds.iter().enumerate() {
                for (_, a) in role_pool() {
                    let before = item.clone();
                    let r = step(&mut item, 100 + n, kind(ix, b, &before), &a);
                    prop_assert_eq!(r, Err(RuleError::ItemTerminal));
                    prop_assert_eq!(&item, &before);
                }
            }
        }
    }

    /// P3: history is append-only; old history is a prefix, `seq` goes up by 1 from 1 (R17.5).
    #[test]
    fn p3_history_append_only(mut item in arb_item(), steps in arb_steps(16)) {
        prop_assert!(seqs_contiguous(&item));
        for (n, s) in steps.into_iter().enumerate() {
            let before = item.history.as_slice().to_vec();
            let r = run(&mut item, n, s);
            let after = item.history.as_slice();
            prop_assert!(after.starts_with(&before));
            prop_assert!(seqs_contiguous(&item));
            if let Ok(done) = r {
                prop_assert_eq!(done.first_seq as usize, before.len() + 1);
                prop_assert_eq!(usize::from(done.count), after.len() - before.len());
            }
        }
    }

    /// P4: random `AddDependency` over a 12-item board never creates a cycle, and is
    /// rejected with `DependencyCycle` exactly when the edge would close one.
    #[test]
    fn p4_dependencies_stay_acyclic(edges in prop::collection::vec((1..=12u8, 1..=12u8, 0..3u8), 0..40)) {
        let mut items: Vec<Item> = (1..=12)
            .map(|n| {
                let mut it = fixture(ItemType::Task, Status::Draft);
                it.id = id(n);
                it
            })
            .collect();
        for (n, (src, tgt, u)) in edges.into_iter().enumerate() {
            let b = VecBoard::of(&items.iter().collect::<Vec<_>>());
            let closes = src == tgt || reaches(&items, tgt, src);
            let item = &mut items[usize::from(src - 1)];
            let add = CommandKind::AddDependency { target: id(tgt), until: until(u) };
            let r = apply(item, cmd(&format!("k{n}"), add), &fm(), &ctx(&b));
            prop_assert_eq!(
                matches!(r, Err(RuleError::DependencyCycle { .. })),
                closes,
                "{} -> {}: {:?}", src, tgt, r
            );
            prop_assert!(closes || r.is_ok(), "{:?}", r);
            prop_assert!(acyclic(&items));
        }
    }

    /// P5: applying the same command twice equals applying it once (R19.2).
    #[test]
    fn p5_retry_is_idempotent(mut item in arb_item(), steps in arb_steps(8), last in arb_step()) {
        for (n, s) in steps.into_iter().enumerate() {
            let _ = run(&mut item, n, s);
        }
        let (k, a) = resolve(&item, 99, last);
        let first = step(&mut item, 99, k.clone(), &a);
        let once = item.clone();
        let second = step(&mut item, 99, k, &a);
        prop_assert_eq!(&item, &once);
        match first {
            // Terminal results replay too (AM11).
            Ok(done) => prop_assert_eq!(second, Ok(Applied { replayed: true, ..done })),
            Err(_) => prop_assert!(second.is_err()),
        }
    }

    /// P6: the same inputs on two clones give equal results and states (R19.7).
    #[test]
    fn p6_deterministic(item in arb_item(), steps in arb_steps(16)) {
        let (mut x, mut y) = (item.clone(), item);
        for (n, s) in steps.into_iter().enumerate() {
            let rx = run(&mut x, n, s);
            let ry = run(&mut y, n, s);
            prop_assert_eq!(rx, ry);
            prop_assert_eq!(&x, &y);
        }
    }
}

/// Number of `CommandKind` variants; `variant` maps each to its index.
const VARIANTS: usize = 60;

/// Index of `k`'s variant, matching `kind`'s `ix`. No wildcard: a new variant fails to
/// compile here until it gets an index (and `kind` must then generate it).
fn variant(k: &CommandKind) -> usize {
    use CommandKind as C;
    match k {
        C::Move { .. } => 0,
        C::Start { .. } => 1,
        C::Override { .. } => 2,
        C::EditTitle { .. } => 3,
        C::EditDescription { .. } => 4,
        C::EditAgentModel { .. } => 5,
        C::EditEffort { .. } => 6,
        C::EditType { .. } => 7,
        C::AddDependency { .. } => 8,
        C::RemoveDependency { .. } => 9,
        C::SetSkips { .. } => 10,
        C::SetAutoApprove { .. } => 11,
        C::SetAutoMerge { .. } => 12,
        C::GrantMerge => 13,
        C::RevokeMerge => 14,
        C::AddAttachment { .. } => 15,
        C::UploadDoc { .. } => 16,
        C::SubmitDoc { .. } => 17,
        C::ApproveDoc { .. } => 18,
        C::AddNote { .. } => 19,
        C::EditNote { .. } => 20,
        C::DeleteNote { .. } => 21,
        C::RequestChanges { .. } => 22,
        C::OpenThread { .. } => 23,
        C::Reply { .. } => 24,
        C::ResolveThread { .. } => 25,
        C::ReopenThread { .. } => 26,
        C::RecordBranch { .. } => 27,
        C::RecordPush { .. } => 28,
        C::RecordReview { .. } => 29,
        C::RecordRun { .. } => 30,
        C::WaiveCase { .. } => 31,
        C::RecordCi { .. } => 32,
        C::RecordConflict { .. } => 33,
        C::RecordMerged { .. } => 34,
        C::RecordVerdict { .. } => 35,
        C::RecordCleanup { .. } => 36,
        C::EndAssignment { .. } => 37,
        C::Pause { .. } => 38,
        C::Resume => 39,
        C::RecordRuling { .. } => 40,
        C::RequestStart => 41,
        C::CancelStartRequest { .. } => 42,
        C::Restart(_) => 43,
        C::RecordDispatch(_) => 44,
        C::RecordPr { .. } => 45,
        C::RequestMerge => 46,
        C::RecordMergeRefused { .. } => 47,
        C::DeclareQa { .. } => 48,
        C::RecordSpikeReport { .. } => 49,
        C::AcceptSpike { .. } => 50,
        C::SetRoleAgent { .. } => 51,
        C::EditPriority { .. } => 52,
        C::EditSize { .. } => 53,
        C::EditCategory { .. } => 54,
        C::RecordClosed { .. } => 55,
        C::DecideDoc { .. } => 56,
        C::Wait { .. } => 57,
        C::RecordNudge(_) => 58,
        C::RecordWaitEnd { .. } => 59,
        // Not generated until spec-engine task 2 gives `Dag` its rules.
        C::Dag(_) => VARIANTS,
    }
}

/// Generator coverage under the fixed seed: every `CommandKind` is accepted at least
/// once over the P3 inputs, so P3, P5 and P6 exercise accepted handlers too.
#[test]
fn every_kind_is_accepted() {
    let spec = fixture(ItemType::Spec, Status::Draft);
    for ix in 0..VARIANTS {
        let k = kind(u8::try_from(ix).unwrap(), [1; 4], &spec);
        assert_eq!(variant(&k), ix, "kind({ix}) generates the wrong variant");
    }
    // (accepted, tried) per variant index.
    let tally = RefCell::new([(0u32, 0u32); VARIANTS]);
    let strategy = (arb_item(), arb_steps(16));
    // Six times the P3 cases: rare kinds (doc approval, review, QA run, waiver) stay covered
    // as kinds grow; three was enough before the three priority, size and category kinds.
    let cfg = ProptestConfig {
        cases: 6 * config().cases,
        ..config()
    };
    proptest::test_runner::TestRunner::new(cfg)
        .run(&strategy, |(mut item, steps)| {
            for (n, s) in steps.into_iter().enumerate() {
                let (k, a) = resolve(&item, n, s);
                let v = variant(&k);
                let ok = step(&mut item, n, k, &a).is_ok();
                let c = &mut tally.borrow_mut()[v];
                c.0 += u32::from(ok);
                c.1 += 1;
            }
            Ok(())
        })
        .unwrap();
    let t = tally.into_inner();
    let never: Vec<usize> = (0..VARIANTS).filter(|&v| t[v].0 == 0).collect();
    assert!(
        never.is_empty(),
        "never accepted (variant index): {never:?}, (accepted, tried) per index: {t:?}"
    );
}

/// Independent DFS: `from` reaches `to` over `isBlockedBy` edges.
fn reaches(items: &[Item], from: u8, to: u8) -> bool {
    let mut seen = [false; 13];
    let mut stack = vec![from];
    while let Some(v) = stack.pop() {
        if v == to {
            return true;
        }
        if std::mem::replace(&mut seen[usize::from(v)], true) {
            continue;
        }
        stack.extend(
            items[usize::from(v - 1)]
                .deps
                .iter()
                .map(|d| d.target.raw()[4]),
        );
    }
    false
}

/// No item reaches itself through one or more edges.
fn acyclic(items: &[Item]) -> bool {
    items.iter().all(|it| {
        let n = it.id.raw()[4];
        it.deps
            .iter()
            .all(|d| !reaches(items, d.target.raw()[4], n))
    })
}

/// The command(s) for a move to `to` carrying exactly the inputs in `needs`: `start` with
/// an agent and with a human assignee when `ASSIGNEE`, else `move`.
fn commands_for(item: &Item, to: Status, needs: Inputs) -> Vec<CommandKind> {
    if needs.contains(Inputs::ASSIGNEE) {
        let human = StartArgs {
            assignee: StartAssignee::Human,
            ..start_args()
        };
        return vec![CommandKind::Start(start_args()), CommandKind::Start(human)];
    }
    let has = |i| needs.contains(i);
    vec![CommandKind::Move(MoveArgs {
        to,
        reason: has(Inputs::REASON).then(|| "because".into()),
        quote: has(Inputs::QUOTE).then(|| "go ahead".into()),
        superseded_by: has(Inputs::SUPERSEDED_BY).then(|| item_id(item.id.raw()[4])),
        pr: has(Inputs::PR_REF).then_some(7),
    })]
}

/// The command failed for a missing or invalid caller input (R7.2).
fn input_error(r: &Result<Applied, RuleError>) -> bool {
    use PreFailure as F;
    let inputs = [
        Pre::AssigneeResolved,
        Pre::Reason,
        Pre::HumanQuote,
        Pre::PrRef,
        Pre::SupersededBy,
    ];
    match r {
        Err(RuleError::QuoteRequired) => true,
        Err(RuleError::Preconditions(p)) => {
            matches!(
                p.primary,
                F::AssigneeRequired
                    | F::ReasonRequired
                    | F::QuoteRequired
                    | F::PrRefMissing
                    | F::SupersededByInvalid
            ) || inputs.into_iter().any(|i| p.failed.contains(i))
        }
        _ => false,
    }
}
