//! Property tests P1-P6 over random command sequences (R17.5, R18.1, R19.2, R19.7, R20.3).
//! Fixed seed and no failure persistence: reproducible in CI, no regression files (R20.4).

mod support;

use pernix_model::text::{parse_agent_name, parse_model_name};
use pernix_model::*;
use pernix_rules::{Applied, Ctx, apply};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::*;

fn config() -> ProptestConfig {
    ProptestConfig {
        cases: 256,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x5052_4e58),
        ..ProptestConfig::default()
    }
}

/// 43 `CommandKind` variants (indices 0..=42) plus 3 extra `Move` slots.
const KINDS: u8 = 46;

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
    DocKind::ALL[usize::from(b % 3)]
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
        lines: b.is_multiple_of(2).then_some(40),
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
    }
}

fn case(b: u8) -> CaseResult {
    CaseResult {
        case: "docs/test-cases/feature/a.md".into(),
        outcome: match b % 4 {
            0 => CaseOutcome::Pass,
            1 => CaseOutcome::Fail(FailClass::Code),
            2 => CaseOutcome::Fail(FailClass::Env),
            _ => CaseOutcome::Blocked,
        },
        waiver: None,
    }
}

/// Bounded command of variant `ix % KINDS`, fields chosen by `b`.
fn kind(ix: u8, b: [u8; 4]) -> CommandKind {
    use CommandKind as C;
    let [p, q, r, s] = b;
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
                .then(|| parse_model_name("opus-5").unwrap()),
        },
        6 => C::EditEffort {
            effort: [None, Some(Effort::Low), Some(Effort::High)][usize::from(p % 3)],
        },
        7 => C::EditType {
            ty: [ItemType::OneOff, ItemType::Spec][usize::from(p % 2)],
        },
        8 => C::AddDependency {
            target: item_id(p),
            until: until(q),
        },
        9 => C::RemoveDependency { target: item_id(p) },
        10 => C::SetSkips {
            skips: Stage::ALL
                .into_iter()
                .enumerate()
                .filter(|(i, _)| p >> i & 1 == 1)
                .fold(Skips::NONE, |s, (_, st)| s.with(st)),
            reason: text(q),
        },
        11 => C::SetAutoApprove {
            set: DocKind::ALL
                .into_iter()
                .enumerate()
                .filter(|(i, _)| p >> i & 1 == 1)
                .fold(DocSet::NONE, |s, (_, d)| s.with(d)),
        },
        12 => C::SetAutoMerge {
            on: p.is_multiple_of(2),
        },
        13 => C::GrantMerge,
        14 => C::RevokeMerge,
        15 => C::AddAttachment(new_att(p)),
        16 => C::UploadDoc {
            doc: doc(p),
            file: new_att(q),
        },
        17 => C::SubmitDoc { doc: doc(p) },
        18 => C::ApproveDoc {
            doc: doc(p),
            hash: ContentHash([q % 4; 32]),
            via: [Via::Ui, Via::Cli, Via::Verbal, Via::AutoApprove][usize::from(r % 4)],
            quote: opt_text(s),
        },
        19 => C::AddNote {
            target: if p.is_multiple_of(2) {
                att(q % 12)
            } else {
                AttachmentId::from_raw(raw(q))
            },
            lines: LineRange {
                start: u32::from(r % 4),
                end: u32::from(r % 4 + s % 4),
            },
            body: text(s),
        },
        20 => C::EditNote {
            note: NoteId::from_raw(raw(p)),
            body: text(q),
        },
        21 => C::DeleteNote {
            note: NoteId::from_raw(raw(p)),
        },
        22 => C::RequestChanges {
            target: AttachmentId::from_raw(raw(p)),
        },
        23 => C::OpenThread(new_post(p)),
        24 => C::Reply {
            thread: ThreadId::from_raw(raw(p)),
            post: new_post(q),
        },
        25 => C::ResolveThread {
            thread: ThreadId::from_raw(raw(p)),
            note: opt_text(q),
        },
        26 => C::ReopenThread {
            thread: ThreadId::from_raw(raw(p)),
        },
        27 => C::RecordBranch { branch: text(p) },
        28 => C::RecordPush { sha: sha(p % 4) },
        29 => C::RecordReview {
            report: new_att(p),
            verdict: verdict(q),
        },
        30 => C::RecordQaCases {
            file: new_att(p),
            paths: if q.is_multiple_of(2) {
                Box::new(["docs/test-cases/feature/a.md".into()])
            } else {
                Box::new([])
            },
        },
        31 => C::RecordCaseReview {
            report: new_att(p),
            verdict: verdict(q),
        },
        32 => C::RecordRun {
            report: new_att(p),
            head: sha(q % 4),
            cases: Box::new([case(r)]),
        },
        33 => C::WaiveCase {
            run: u16::from(p % 2),
            case: "docs/test-cases/feature/a.md".into(),
            waiver: Waiver {
                reason: text(q),
                follow_up: item_id(r),
            },
        },
        34 => C::RecordCi {
            head: sha(p % 4),
            ci: [Ci::Pending, Ci::Green, Ci::Red(RedCause::Own)][usize::from(q % 3)],
        },
        35 => C::RecordConflict {
            conflict: p.is_multiple_of(2),
        },
        36 => C::RecordMerged { sha: sha(p % 4) },
        37 => C::RecordVerdict {
            verdict: [PrVerdict::Pending, PrVerdict::Changes, PrVerdict::Approved]
                [usize::from(p % 3)],
        },
        38 => C::RecordCleanup {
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
        39 => C::EndAssignment {
            reason: [
                EndReason::Done,
                EndReason::Dropped,
                EndReason::Failed,
                EndReason::Superseded,
            ][usize::from(p % 4)],
            cause: opt_text(q),
        },
        40 => C::Pause {
            sha: p.is_multiple_of(2).then(|| sha(q % 4)),
            note: opt_text(r),
        },
        41 => C::Resume,
        42 => C::RecordRuling { quote: text(p) },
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

fn arb_kind() -> impl Strategy<Value = CommandKind> {
    (0..KINDS, any::<[u8; 4]>()).prop_map(|(ix, b)| kind(ix, b))
}

fn arb_ty() -> impl Strategy<Value = ItemType> {
    prop_oneof![Just(ItemType::OneOff), Just(ItemType::Spec)]
}

/// Steps of `(command, actor index into role_pool)`.
fn arb_steps(max: usize) -> impl Strategy<Value = Vec<(CommandKind, usize)>> {
    prop::collection::vec((arb_kind(), 0..7usize), 0..max)
}

fn actor(ix: usize) -> Actor {
    role_pool()[ix % 7].1
}

/// The item plus ids 2..=8 in mixed statuses, so targets, cites and follow-ups exist.
fn board(item: &Item) -> VecBoard {
    let mut b = VecBoard::of(&[item]);
    for (n, s) in (2..=8).zip([
        Status::Done,
        Status::Planned,
        Status::Abandoned,
        Status::Draft,
        Status::InProgress,
        Status::Done,
        Status::Qa,
    ]) {
        b.add(n, s);
    }
    b
}

/// Applies `kind` with key `k{step}` and entropy shifted per step so minted ids vary.
fn step(item: &mut Item, n: usize, kind: CommandKind, actor: &Actor) -> Result<Applied, RuleError> {
    let b = board(item);
    let c = Ctx {
        entropy: &ENTROPY[(n % 4) * 5..],
        ..ctx(&b)
    };
    apply(item, cmd(&format!("k{n}"), kind), actor, &c)
}

/// An item of `ty` at `start`, then a random allowed path: moves that are rejected are skipped.
fn arb_item() -> impl Strategy<Value = Item> {
    (
        arb_ty(),
        0..7usize,
        prop::collection::vec((0..9usize, 0..7usize), 0..6),
    )
        .prop_map(|(ty, start, path)| {
            let mut item = fixture(ty, Status::ALL[start]);
            for (i, (to, a)) in path.into_iter().enumerate() {
                let _ = step(&mut item, 1000 + i, mv(Status::ALL[to]), &actor(a));
            }
            item
        })
}

/// Seqs run 1, 2, 3, ... with no gap (R17.5).
fn seqs_contiguous(item: &Item) -> bool {
    (1u32..)
        .zip(item.history.as_slice())
        .all(|(n, e)| e.seq == n)
}

proptest! {
    #![proptest_config(config())]

    /// P1: a rejected command leaves the item unchanged (design D1).
    #[test]
    fn p1_rejected_leaves_item_unchanged(mut item in arb_item(), steps in arb_steps(16)) {
        for (n, (k, a)) in steps.into_iter().enumerate() {
            let before = item.clone();
            if step(&mut item, n, k, &actor(a)).is_err() {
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
        kinds in prop::collection::vec(arb_kind(), 1..8),
    ) {
        // A walked item with history, abandoned by H (T18), plus a Done fixture.
        let mut abandoned = walked;
        for (n, (k, a)) in path.into_iter().enumerate() {
            let _ = step(&mut abandoned, n, k, &actor(a));
        }
        let _ = step(&mut abandoned, 50, mv(Status::Abandoned), &H);
        for mut item in [abandoned, fixture(ty, Status::Done)] {
            if !item.status.is_terminal() {
                continue;
            }
            for (n, k) in kinds.iter().enumerate() {
                for (_, a) in role_pool() {
                    let before = item.clone();
                    let r = step(&mut item, 100 + n, k.clone(), &a);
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
        for (n, (k, a)) in steps.into_iter().enumerate() {
            let before = item.history.as_slice().to_vec();
            let r = step(&mut item, n, k, &actor(a));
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
                let mut it = fixture(ItemType::OneOff, Status::Draft);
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
    fn p5_retry_is_idempotent(mut item in arb_item(), steps in arb_steps(8), k in arb_kind(), a in 0..7usize) {
        for (n, (k, a)) in steps.into_iter().enumerate() {
            let _ = step(&mut item, n, k, &actor(a));
        }
        let first = step(&mut item, 99, k.clone(), &actor(a));
        let once = item.clone();
        let second = step(&mut item, 99, k, &actor(a));
        prop_assert_eq!(&item, &once);
        match first {
            Ok(done) if !once.status.is_terminal() => {
                prop_assert_eq!(second, Ok(Applied { replayed: true, ..done }));
            }
            Ok(_) => prop_assert_eq!(second, Err(RuleError::ItemTerminal)),
            Err(_) => prop_assert!(second.is_err()),
        }
    }

    /// P6: the same inputs on two clones give equal results and states (R19.7).
    #[test]
    fn p6_deterministic(item in arb_item(), steps in arb_steps(16)) {
        let (mut x, mut y) = (item.clone(), item);
        for (n, (k, a)) in steps.into_iter().enumerate() {
            let rx = step(&mut x, n, k.clone(), &actor(a));
            let ry = step(&mut y, n, k, &actor(a));
            prop_assert_eq!(rx, ry);
            prop_assert_eq!(&x, &y);
        }
    }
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
