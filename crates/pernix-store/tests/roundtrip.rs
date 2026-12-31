//! Lossless round trip (R5.1-R5.3): arbitrary items and real rules command sequences
//! save, load back `==`, and an unchanged re-save writes nothing (D6).
//! Fixed seed and no failure persistence: reproducible, no regression files.

// Generator seeds are raw value tuples, mapped to model types in `build`.
#![allow(clippy::type_complexity)]

#[allow(dead_code)]
mod support;

/// The rules crate's test board, actors and fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::Path;

use pernix_model::text::{
    parse_agent_name, parse_dispatch_id, parse_handle, parse_idem_key, parse_model_name,
    parse_project_key, parse_repo_key, parse_task_id,
};
use pernix_model::*;
use pernix_rules::{Applied, Ctx, MoveVerdict, apply, create, moves};
use pernix_store::StoreError;
use pernix_store::testing::{Persisted, load_dir, save_dir};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::testutil::Scratch;

fn config() -> ProptestConfig {
    ProptestConfig {
        cases: 256,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x5052_4e58),
        ..ProptestConfig::default()
    }
}

// ---------------------------------------------------------------- shared

/// Writes a staged file for every attachment hash, as `Repo::stage` would.
fn stage(staging: &Path, item: &Item) {
    fs::create_dir_all(staging).unwrap();
    for a in &item.attachments {
        let hex = a
            .hash
            .0
            .iter()
            .fold(String::new(), |s, b| s + &format!("{b:02x}"));
        fs::write(staging.join(hex), a.id.to_string()).unwrap();
    }
}

/// Sorted (relative path, bytes, mtime) of every file under `dir`.
fn snapshot(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                todo.push(p);
            } else {
                let m = fs::metadata(&p).unwrap().modified().unwrap();
                out.push((p.clone(), fs::read(&p).unwrap(), m));
            }
        }
    }
    out.sort();
    out
}

/// Re-saving `item` with `p` changes no file: nothing touched, or `Sealed` when sealed.
fn resave_is_noop(dir: &Path, item: &Item, p: &mut Persisted, staging: &Path, now: Millis) {
    let before = snapshot(dir);
    let r = save_dir(dir, item, p, staging, now, &mut Vec::new(), None);
    match r {
        Ok(t) => assert!(t.paths.is_empty(), "re-save wrote {:?}", t.paths),
        Err(StoreError::Sealed { item: id }) => {
            assert!(item.status.is_terminal());
            assert_eq!(id, item.id);
        }
        Err(e) => panic!("re-save failed: {e:?}"),
    }
    assert_eq!(snapshot(dir), before);
}

// ---------------------------------------------------------------- arb_item (R5.1)

fn ms() -> impl Strategy<Value = Millis> + Clone {
    any::<i64>().prop_map(Millis)
}

fn raw() -> impl Strategy<Value = [u8; 5]> + Clone {
    any::<[u8; 5]>()
}

/// Distinct raw ids, so keyed records and append-only lines never collide.
fn ids(max: usize) -> impl Strategy<Value = Vec<[u8; 5]>> + Clone {
    prop::collection::btree_set(raw(), 0..max).prop_map(|s| s.into_iter().collect())
}

/// R2.3 alphabet: `:`, `#`, quotes, edge spaces, non-ASCII, escapes, YAML keywords.
fn title() -> impl Strategy<Value = Box<str>> + Clone {
    prop_oneof![
        prop::sample::select(&["null", "true", "no", "~", "Yes", "off", "y"][..])
            .prop_map(Into::into),
        r#"[ ]{0,2}[a-zA-Z0-9:#"'é漢🚀\\\-\[\],{}@&*!%\x01\x7f]{1,12}[ \t\n]{0,2}"#
            .prop_map(|s: String| s.into()),
    ]
}

/// Non-blank reason or note text.
fn text() -> impl Strategy<Value = Box<str>> + Clone {
    r#"[a-z :#"é\n]{0,6}[a-zé]"#.prop_map(|s: String| s.into())
}

/// Markdown body, verbatim: any characters including CR and controls.
fn body() -> impl Strategy<Value = Box<str>> + Clone {
    "(?s).{0,24}".prop_map(|s: String| s.into())
}

fn sha() -> impl Strategy<Value = GitSha> + Clone {
    prop_oneof![
        any::<[u8; 20]>().prop_map(|b| hex(&b)),
        any::<[u8; 32]>().prop_map(|b| hex(&b)),
    ]
    .prop_map(|h| GitSha::parse(&h).unwrap())
}

fn hex(b: &[u8]) -> String {
    b.iter().fold(String::new(), |s, x| s + &format!("{x:02x}"))
}

fn hash() -> impl Strategy<Value = ContentHash> + Clone {
    any::<[u8; 32]>().prop_map(ContentHash)
}

/// `b` picks Human, System or an agent of an `n`-actor table.
fn actor_ref(b: u16, n: usize) -> ActorRef {
    match (b % 4, n) {
        (0, _) | (_, 0) => ActorRef::Human,
        (1, _) => ActorRef::System,
        _ => ActorRef::Agent((usize::from(b) % n) as u16),
    }
}

fn id5<K>(x: [u8; 5]) -> Id<K> {
    Id::from_raw(x)
}

fn pick<T: Copy>(xs: &[T], b: u8) -> T {
    xs[usize::from(b) % xs.len()]
}

fn effort(b: u8) -> Effort {
    let xhigh = Effort::parse("xhigh").unwrap();
    pick(&[Effort::Low, Effort::Medium, Effort::High, xhigh], b)
}

fn verdict(b: u8) -> Verdict {
    pick(&[Verdict::Pass, Verdict::ChangesRequested], b)
}

fn actors() -> impl Strategy<Value = Vec<AgentActor>> {
    prop::collection::btree_set((any::<u32>(), any::<bool>()), 0..4).prop_map(|s| {
        s.into_iter()
            .map(|(h, foreman)| AgentActor {
                handle: parse_handle(&format!("term_{h:x}-a")).unwrap(),
                agent: parse_agent_name(["claude", "codex", "a-1"][h as usize % 3]).unwrap(),
                model: Some(parse_model_name(["opus-5", "gpt-5.1", "m"][h as usize % 3]).unwrap()),
                foreman,
            })
            .collect()
    })
}

/// Scalar fields of `item.md`.
#[derive(Clone, Debug)]
struct Head {
    id: [u8; 5],
    ty: bool,
    status: u8,
    since: Millis,
    title: Box<str>,
    description: Box<str>,
    names: (u8, Option<u8>, Option<u8>, Option<u8>),
    assignee: (u8, u16),
    deps: Vec<([u8; 5], u8, Millis)>,
    sets: (u8, u8, bool, bool),
    branch: Option<Box<str>>,
    head: Option<GitSha>,
    created_by: u16,
    relates: Vec<[u8; 5]>,
    outcome: Option<(u8, [u8; 5])>,
}

fn head() -> impl Strategy<Value = Head> {
    (
        (raw(), any::<bool>(), any::<u8>(), ms(), title(), body()),
        (
            (
                any::<u8>(),
                any::<Option<u8>>(),
                any::<Option<u8>>(),
                any::<Option<u8>>(),
            ),
            (any::<u8>(), any::<u16>()),
            prop::collection::vec((raw(), any::<u8>(), ms()), 0..3),
            (any::<u8>(), any::<u8>(), any::<bool>(), any::<bool>()),
        ),
        (
            proptest::option::of("[a-z0-9_][a-z0-9_/-]{0,6}[a-z]".prop_map(|s: String| s.into())),
            proptest::option::of(sha()),
            any::<u16>(),
            prop::collection::vec(raw(), 0..3),
            proptest::option::of((any::<u8>(), raw())),
        ),
    )
        .prop_map(
            |(
                (id, ty, status, since, title, description),
                (names, assignee, deps, sets),
                (branch, head, created_by, relates, outcome),
            )| Head {
                id,
                ty,
                status,
                since,
                title,
                description,
                names,
                assignee,
                deps,
                sets,
                branch,
                head,
                created_by,
                relates,
                outcome,
            },
        )
}

/// `state.json` scalars and the review/QA records.
#[derive(Clone, Debug)]
struct State {
    docs: Option<
        Vec<(
            u8,
            Option<[u8; 5]>,
            Option<Millis>,
            Option<(u8, u8, Option<Box<str>>, Millis, ContentHash)>,
            Option<[u8; 5]>,
        )>,
    >,
    review: (u8, u8, Option<Millis>, Option<GitSha>),
    rounds: Vec<(
        u16,
        Option<GitSha>,
        GitSha,
        Option<[u8; 5]>,
        Option<u16>,
        Option<u8>,
    )>,
    qa: (
        bool,
        Option<u16>,
        Option<[u8; 5]>,
        Option<(u16, u8)>,
        u8,
        u8,
        Option<Millis>,
    ),
    runs: Vec<(
        [u8; 5],
        u16,
        GitSha,
        Millis,
        Vec<(u8, u8, Option<(Box<str>, [u8; 5])>)>,
    )>,
    pr: Option<(
        u32,
        GitSha,
        u8,
        Millis,
        bool,
        u8,
        Option<Millis>,
        Option<Millis>,
        Option<GitSha>,
        bool,
    )>,
}

fn state() -> impl Strategy<Value = State> {
    let doc = (
        any::<u8>(),
        proptest::option::of(raw()),
        proptest::option::of(ms()),
        proptest::option::of((
            any::<u8>(),
            any::<u8>(),
            proptest::option::of(text()),
            ms(),
            hash(),
        )),
        proptest::option::of(raw()),
    );
    let rounds = prop::collection::btree_map(
        any::<u16>(),
        (
            proptest::option::of(sha()),
            sha(),
            proptest::option::of(raw()),
            proptest::option::of(any::<u16>()),
            proptest::option::of(any::<u8>()),
        ),
        0..3,
    )
    .prop_map(|m| {
        m.into_iter()
            .map(|(n, (a, b, c, d, e))| (n, a, b, c, d, e))
            .collect()
    });
    let case = (
        any::<u8>(),
        any::<u8>(),
        proptest::option::of((text(), raw())),
    );
    let runs = (
        ids(3),
        prop::collection::vec(
            (any::<u16>(), sha(), ms(), prop::collection::vec(case, 0..3)),
            3,
        ),
    )
        .prop_map(|(ids, rest)| {
            ids.into_iter()
                .zip(rest)
                .map(|(i, (a, b, c, d))| (i, a, b, c, d))
                .collect()
        });
    let pr = (
        any::<u32>(),
        sha(),
        any::<u8>(),
        ms(),
        any::<bool>(),
        any::<u8>(),
        proptest::option::of(ms()),
        proptest::option::of(ms()),
        proptest::option::of(sha()),
        any::<bool>(),
    );
    (
        proptest::option::of(prop::collection::vec(doc, 4)),
        (
            any::<u8>(),
            any::<u8>(),
            proptest::option::of(ms()),
            proptest::option::of(sha()),
        ),
        rounds,
        (
            any::<bool>(),
            proptest::option::of(any::<u16>()),
            proptest::option::of(raw()),
            proptest::option::of((any::<u16>(), any::<u8>())),
            any::<u8>(),
            any::<u8>(),
            proptest::option::of(ms()),
        ),
        runs,
        proptest::option::of(pr),
    )
        .prop_map(|(docs, review, rounds, qa, runs, pr)| State {
            docs,
            review,
            rounds,
            qa,
            runs,
            pr,
        })
}

/// Records: assignments, attachments, threads with posts, notes, submissions.
#[derive(Clone, Debug)]
struct Records {
    assignments: Vec<(
        u64,
        u64,
        Box<str>,
        u16,
        Millis,
        Option<(Millis, u8, Option<Box<str>>)>,
        Option<GitSha>,
        Option<(Millis, Option<GitSha>, Option<Box<str>>)>,
        Option<Option<Box<str>>>,
    )>,
    attachments: Vec<(
        [u8; 5],
        Box<str>,
        u8,
        u64,
        ContentHash,
        Option<u32>,
        (u8, u16),
        Option<([u8; 5], [u8; 5])>,
        u16,
        Millis,
    )>,
    threads: Vec<(
        [u8; 5],
        u16,
        Millis,
        Option<(u16, Millis, Option<Box<str>>)>,
        Vec<(
            [u8; 5],
            u16,
            Millis,
            Box<str>,
            bool,
            Vec<[u8; 5]>,
            Vec<[u8; 5]>,
        )>,
    )>,
    notes: Vec<(
        [u8; 5],
        [u8; 5],
        u16,
        (u32, u32),
        Box<str>,
        u16,
        Millis,
        Option<[u8; 5]>,
    )>,
    submissions: Vec<([u8; 5], u16, Millis, [u8; 5], Vec<[u8; 5]>)>,
}

/// `n` values of `s` keyed by distinct raw ids.
fn keyed<T: std::fmt::Debug>(
    max: usize,
    s: impl Strategy<Value = T> + Clone,
) -> impl Strategy<Value = Vec<([u8; 5], T)>> + Clone {
    ids(max).prop_flat_map(move |ids| {
        let n = ids.len();
        prop::collection::vec(s.clone(), n)
            .prop_map(move |v| ids.clone().into_iter().zip(v).collect())
    })
}

fn records() -> impl Strategy<Value = Records> {
    let assignments = prop::collection::btree_map(
        any::<u64>(),
        (
            any::<u64>(),
            "[a-z/ ]{0,6}[a-z]".prop_map(|s: String| Box::<str>::from(s)),
            any::<u16>(),
            ms(),
            proptest::option::of((ms(), any::<u8>(), proptest::option::of(text()))),
            proptest::option::of(sha()),
            proptest::option::of((
                ms(),
                proptest::option::of(sha()),
                proptest::option::of(body()),
            )),
            proptest::option::of(proptest::option::of(text())),
        ),
        0..3,
    )
    .prop_map(|m| {
        m.into_iter()
            .map(|(d, (t, w, a, s, e, p, pa, f))| {
                (
                    d & 0xffff_ffff_ffff,
                    t & 0xffff_ffff_ffff,
                    w,
                    a,
                    s,
                    e,
                    p,
                    pa,
                    f,
                )
            })
            .collect::<Vec<_>>()
    })
    .prop_filter("distinct dispatch ids", |v| {
        let mut d: Vec<_> = v.iter().map(|x| x.0).collect();
        d.sort_unstable();
        d.dedup();
        d.len() == v.len()
    });
    let attachments = keyed(
        5,
        (
            r#"[a-zA-Z0-9 :"é.]{0,8}[a-z]"#.prop_map(|s: String| Box::<str>::from(s)),
            any::<u8>(),
            any::<u64>(),
            hash(),
            proptest::option::of(any::<u32>()),
            (any::<u8>(), any::<u16>()),
            proptest::option::of((raw(), raw())),
            any::<u16>(),
            ms(),
        ),
    )
    .prop_map(|v| {
        v.into_iter()
            .map(|(i, (a, b, c, d, e, f, g, h, j))| (i, a, b, c, d, e, f, g, h, j))
            .collect()
    });
    let post = (
        any::<u16>(),
        ms(),
        body(),
        any::<bool>(),
        prop::collection::vec(raw(), 0..2),
        prop::collection::vec(raw(), 0..2),
    );
    let threads = keyed(
        3,
        (
            any::<u16>(),
            ms(),
            proptest::option::of((any::<u16>(), ms(), proptest::option::of(text()))),
            keyed(3, post),
        ),
    )
    .prop_map(|v| {
        v.into_iter()
            .map(|(i, (a, b, c, posts))| {
                let posts = posts
                    .into_iter()
                    .map(|(p, (a, b, c, d, e, f))| (p, a, b, c, d, e, f))
                    .collect();
                (i, a, b, c, posts)
            })
            .collect()
    });
    let notes = keyed(
        4,
        (
            raw(),
            any::<u16>(),
            (any::<u32>(), any::<u32>()),
            body(),
            any::<u16>(),
            ms(),
            proptest::option::of(raw()),
        ),
    )
    .prop_map(|v| {
        v.into_iter()
            .map(|(i, (a, b, c, d, e, f, g))| (i, a, b, c, d, e, f, g))
            .collect()
    });
    let submissions = keyed(
        3,
        (
            any::<u16>(),
            ms(),
            raw(),
            prop::collection::vec(raw(), 0..3),
        ),
    )
    .prop_map(|v| {
        v.into_iter()
            .map(|(i, (a, b, c, d))| (i, a, b, c, d))
            .collect()
    });
    (assignments, attachments, threads, notes, submissions).prop_map(
        |(assignments, attachments, threads, notes, submissions)| Records {
            assignments,
            attachments,
            threads,
            notes,
            submissions,
        },
    )
}

const MEDIA: [&str; 6] = ["png", "jpeg", "gif", "webp", "markdown", "other"];

fn media(b: u8) -> MediaType {
    match MEDIA[usize::from(b) % 6] {
        "png" => MediaType::Png,
        "jpeg" => MediaType::Jpeg,
        "gif" => MediaType::Gif,
        "webp" => MediaType::Webp,
        "markdown" => MediaType::Markdown,
        _ => MediaType::Other("application/pdf".into()),
    }
}

fn kind((b, n): (u8, u16)) -> AttachmentKind {
    match b % 7 {
        0 => AttachmentKind::File,
        1 => AttachmentKind::Image,
        2 => AttachmentKind::SpecDoc(pick(&DocKind::ALL, b)),
        3 => AttachmentKind::ReviewReport(n),
        4 => AttachmentKind::QaCases,
        5 => AttachmentKind::QaCaseReview,
        _ => AttachmentKind::QaRun,
    }
}

/// History ops: `(variant, byte, text, time)`; ops with an index need that record.
type OpSeed = (u8, u8, Box<str>, Millis);

fn op(s: &OpSeed, item: &Item) -> Option<Op> {
    let (v, b, t, at) = s;
    let n = |len: usize| (len > 0).then(|| (usize::from(*b) % len) as u16);
    Some(match v % 12 {
        10 => Op::MergeRequested,
        11 => Op::MergeRefused(Box::new(MergeRefusal {
            at: *at,
            head: item.pr.as_ref()?.head,
            message: t.clone(),
        })),
        0 => Op::Status {
            from: pick(&Status::ALL, *b),
            to: pick(&Status::ALL, b / 9),
            reason: Some(t.clone()),
            quote: None,
        },
        1 => Op::Title {
            from: item.title.clone(),
            to: t.clone(),
        },
        2 => Op::AssignmentStarted {
            index: n(item.assignments.len())?,
        },
        3 => Op::QaRun {
            index: n(item.qa.runs.len())?,
        },
        4 => Op::Waiver {
            run: n(item.qa.runs.len())?,
            case: u16::from(*b),
            previous: Some(Box::new(Waiver {
                reason: t.clone(),
                follow_up: item.id,
            })),
        },
        5 => Op::NoteDeleted(Box::new(item.notes.first()?.clone())),
        6 => Op::Lww(Box::new(LwwLoss {
            won_at: *at,
            lost_at: Millis(at.0.wrapping_sub(1)),
            item_md: t.clone(),
            state: "{}\n".into(),
            fields: None,
            lost_on: None,
            won_on: None,
        })),
        7 => Op::DependencyAdded(Dependency {
            target: item.id,
            until: pick(&[Until::Start, Until::Implement, Until::Merge], *b),
            added_at: *at,
        }),
        8 => Op::Description {
            from: t.clone(),
            to: item.description.clone(),
        },
        _ => Op::Paused {
            index: n(item.assignments.len())?,
            sha: None,
            note: Some(t.clone()),
        },
    })
}

#[allow(clippy::too_many_lines)]
fn build(actors: Vec<AgentActor>, h: Head, s: State, r: Records, ops: &[(u16, OpSeed)]) -> Item {
    let n = actors.len();
    let ar = |b: u16| actor_ref(b, n);
    let (agent, model, eff, _) = (h.names.1, h.names.2, h.names.3, h.names.0);
    let mut item = Item {
        priority: None,
        size: None,
        category: None,
        id: id5(h.id),
        ty: if h.ty { ItemType::Spec } else { ItemType::Task },
        status: pick(&Status::ALL, h.status),
        status_since: h.since,
        title: h.title,
        description: h.description,
        project: parse_project_key(pick(&["pernix", "github:o/r", "a.b_c-d"], h.names.0)).unwrap(),
        repo: parse_repo_key(pick(&["pernix", "github:o/r"], h.names.0 / 3)).unwrap(),
        agent: agent.map(|b| parse_agent_name(pick(&["claude", "codex"], b)).unwrap()),
        model: model.map(|b| parse_model_name(pick(&["opus-5", "gpt-5.1"], b)).unwrap()),
        effort: eff.map(effort),
        assignee: match (h.assignee.0 % 3, n) {
            (0, _) => Assignee::None,
            (1, _) | (_, 0) => Assignee::Human,
            _ => Assignee::Agent((usize::from(h.assignee.1) % n) as u16),
        },
        deps: h
            .deps
            .into_iter()
            .map(|(t, u, at)| Dependency {
                target: id5(t),
                until: pick(&[Until::Start, Until::Implement, Until::Merge], u),
                added_at: at,
            })
            .collect(),
        skips: Stage::ALL
            .into_iter()
            .enumerate()
            .filter(|(i, _)| h.sets.0 >> i & 1 == 1)
            .fold(Skips::NONE, |x, (_, st)| x.with(st)),
        // Stored all three (Spec) or `[]` (Task) needs a backing history event (D3, R3.6);
        // covered by the legacy tests.
        auto_approve: Some(
            DocKind::ALL
                .into_iter()
                .enumerate()
                .filter(|(i, _)| h.sets.1 >> i & 1 == 1)
                .fold(DocSet::NONE, |x, (_, d)| x.with(d)),
        )
        .filter(|s| *s != DocSet::LEGACY_ALL && (h.ty || *s != DocSet::NONE)),
        // Stored `false` needs its history event (D3); covered by the auto-merge tests.
        auto_merge: h.sets.2.then_some(true),
        needs_qa: (!h.ty).then_some(h.sets.2),
        spike: None,
        docs: s
            .docs
            .map(|d| {
                let v: Vec<DocState> = d
                    .into_iter()
                    .map(|(g, cur, sub, ap, ch)| DocState {
                        gate: pick(
                            &[
                                DocGate::Missing,
                                DocGate::Draft,
                                DocGate::PendingReview,
                                DocGate::Approved,
                                DocGate::ChangesRequested,
                            ],
                            g,
                        ),
                        current: cur.map(id5),
                        submitted_at: sub,
                        approval: ap.map(|(f, via, quote, at, hash)| Approval {
                            by: pick(&[Approver::Human, Approver::Foreman, Approver::System], f),
                            via: pick(
                                &[
                                    Via::Ui,
                                    Via::Cli,
                                    Via::Verbal,
                                    Via::AutoApprove,
                                    Via::Migrated,
                                ],
                                via,
                            ),
                            quote,
                            at,
                            hash,
                        }),
                        changes_on: ch.map(id5),
                        cases: g
                            .is_multiple_of(2)
                            .then(|| Box::new(["TC1".into(), "TC20".into()]) as Box<[_]>),
                        outdated: g.is_multiple_of(3).then_some(pernix_model::docs::Outdated {
                            by: DocKind::Requirements,
                            at: Millis(9),
                        }),
                    })
                    .collect();
                let mut v = <[DocState; 4]>::try_from(v).unwrap();
                // A Task stores its test-cases slot only (R3.1).
                if !h.ty {
                    for (k, d) in DocKind::ALL.into_iter().zip(&mut v) {
                        if k != DocKind::TestCases {
                            *d = DocState::default();
                        }
                    }
                }
                Box::new(v)
            })
            // Every Task loads with its slot (R3.1).
            .or_else(|| (!h.ty).then(Box::default)),
        branch: h.branch,
        head: h.head,
        review: ReviewState {
            rounds: s
                .rounds
                .into_iter()
                .map(|(rn, from, to, report, by, v)| ReviewRound {
                    n: rn,
                    from,
                    to,
                    report: report.map(id5),
                    reviewer: by.map(ar),
                    verdict: v.map(verdict),
                    findings: None,
                })
                .collect(),
            rejections: s.review.0,
            overrides: s.review.1,
            held_since: s.review.2,
            last_reviewed: s.review.3,
        },
        qa: QaState {
            phase: if s.qa.0 {
                QaPhase::Execution
            } else {
                QaPhase::Cases
            },
            case_author: s.qa.1.map(ar),
            cases: s.qa.2.map(id5),
            case_review: s.qa.3.map(|(a, v)| (ar(a), verdict(v))),
            runs: s
                .runs
                .into_iter()
                .map(|(i, by, head, at, cases)| RunReport {
                    attachment: id5(i),
                    by: ar(by),
                    head,
                    at,
                    cases: cases
                        .into_iter()
                        .map(|(p, o, w)| CaseResult {
                            case: pick(
                                &[
                                    "docs/test-cases/feature/a.md",
                                    "docs/test-cases/product/x y/b.md",
                                ],
                                p,
                            )
                            .into(),
                            outcome: pick(
                                &[
                                    CaseOutcome::Pass,
                                    CaseOutcome::Blocked,
                                    CaseOutcome::Fail(FailClass::Code),
                                    CaseOutcome::Fail(FailClass::Case),
                                    CaseOutcome::Fail(FailClass::Env),
                                ],
                                o,
                            ),
                            waiver: w.map(|(reason, f)| Waiver {
                                reason,
                                follow_up: id5(f),
                            }),
                        })
                        .collect(),
                })
                .collect(),
            rejections: s.qa.4,
            overrides: s.qa.5,
            held_since: s.qa.6,
            case_reviews: Vec::new(),
        },
        pr: s.pr.map(
            |(
                number,
                head,
                ci,
                ci_at,
                conflict,
                v,
                verdict_at,
                permission,
                merged,
                cleanup_done,
            )| PrState {
                number,
                closed_at: None,
                head,
                ci: pick(
                    &[
                        Ci::Pending,
                        Ci::Green,
                        Ci::Red(RedCause::Own),
                        Ci::Red(RedCause::Infra),
                        Ci::Red(RedCause::Flake),
                    ],
                    ci,
                ),
                ci_at,
                conflict,
                verdict: pick(
                    &[PrVerdict::Pending, PrVerdict::Changes, PrVerdict::Approved],
                    v,
                ),
                verdict_at,
                permission,
                merged,
                cleanup_done,
                checks: None,
                run_url: None,
                // P3 keys, seeded from the fields above so they are set and unset across cases.
                verdict_head: merged,
                merge_request: permission.map(|at| MergeRequest {
                    by: ActorRef::Human,
                    at,
                }),
                merge_refused: verdict_at.map(|at| {
                    Box::new(MergeRefusal {
                        at,
                        head,
                        message: "head moved".into(),
                    })
                }),
            },
        ),
        assignments: if n == 0 {
            Vec::new()
        } else {
            r.assignments
                .into_iter()
                .map(
                    |(d, t, wt, a, started, end, pushed, pause, fate)| AssignmentRecord {
                        dispatch: parse_dispatch_id(&format!("ctx_{d:012x}")).unwrap(),
                        task: parse_task_id(&format!("task_{t:012x}")).unwrap(),
                        worktree: wt,
                        actor: (usize::from(a) % n) as u16,
                        started,
                        end: end.map(|(at, why, cause)| AssignmentEnd {
                            at,
                            reason: pick(
                                &[
                                    EndReason::Done,
                                    EndReason::Dropped,
                                    EndReason::Failed,
                                    EndReason::Superseded,
                                ],
                                why,
                            ),
                            cause,
                        }),
                        last_pushed: pushed,
                        pause: pause.map(|(at, sha, note)| Pause { at, sha, note }),
                        worktree_fate: fate
                            .map(|f| f.map_or(WorktreeFate::Removed, WorktreeFate::Kept)),
                        machine: None,
                    },
                )
                .collect()
        },
        attachments: r
            .attachments
            .into_iter()
            .map(
                |(i, name, m, size, hash, lines, k, origin, by, at)| Attachment {
                    id: id5(i),
                    name,
                    media: media(m),
                    size,
                    hash,
                    lines,
                    kind: kind(k),
                    origin: origin.map_or(Origin::Item, |(t, p)| Origin::Post {
                        thread: id5(t),
                        post: id5(p),
                    }),
                    by: ar(by),
                    at,
                },
            )
            .collect(),
        threads: r
            .threads
            .into_iter()
            .map(|(i, by, at, st, posts)| Thread {
                id: id5(i),
                opened_by: ar(by),
                at,
                state: st.map_or(ThreadState::Open, |(by, at, note)| ThreadState::Resolved {
                    by: ar(by),
                    at,
                    note,
                }),
                posts: posts
                    .into_iter()
                    .map(|(p, by, at, body, needs_reply, images, cites)| Post {
                        id: id5(p),
                        author: ar(by),
                        at,
                        body,
                        needs_reply,
                        images: images.into_iter().map(id5).collect(),
                        cites: cites.into_iter().map(id5).collect(),
                    })
                    .collect(),
                title: None,
            })
            .collect(),
        notes: r
            .notes
            .into_iter()
            .map(
                |(i, target, number, (start, end), body, by, at, sent)| Note {
                    id: id5(i),
                    target: Some(id5(target)),
                    number,
                    lines: LineRange { start, end },
                    quote: None,
                    body,
                    author: ar(by),
                    at,
                    sent: sent.map(id5),
                },
            )
            .collect(),
        submissions: r
            .submissions
            .into_iter()
            .map(|(i, by, at, target, notes)| Submission {
                id: id5(i),
                by: ar(by),
                at,
                target: Some(id5(target)),
                notes: notes.into_iter().map(id5).collect(),
            })
            .collect(),
        actors,
        created_by: ar(h.created_by),
        human_go: h.sets.3,
        relates_to: h.relates.into_iter().map(id5).collect(),
        outcome: h.outcome.map(|(b, x)| match b % 4 {
            0 => Outcome::Merged,
            1 => Outcome::Report,
            2 => Outcome::Dropped,
            _ => Outcome::Superseded(id5(x)),
        }),
        history: History::new(),
        // Bit 7 is above every `Stage` bit `skips` reads.
        start_request: (h.sets.0 >> 7 == 1).then(|| StartRequest {
            by: ar(h.created_by),
            at: h.since,
            restart: h.since.0 % 2 == 1,
        }),
        dag: None,
    };
    // One `thread-opened` per thread in vec order (load orders threads by it), then random ops.
    let key = |i: usize| parse_idem_key(&format!("k-{i}")).unwrap();
    let opened: Vec<_> = item
        .threads
        .iter()
        .map(|t| (t.id, t.opened_by, t.at))
        .collect();
    for (i, (thread, by, at)) in opened.into_iter().enumerate() {
        let post = item.threads[i]
            .posts
            .first()
            .map_or(PostId::from_raw([0; 5]), |p| p.id);
        item.history.append(
            at,
            by,
            Channel::Unknown,
            key(i),
            i as u64,
            Op::ThreadOpened { thread, post },
        );
    }
    for (i, (a, seed)) in ops.iter().enumerate() {
        if let Some(o) = op(seed, &item) {
            let k = key(100 + i);
            item.history.append(
                seed.3,
                ar(*a),
                Channel::Unknown,
                k,
                u64::from(seed.1) << 40,
                o,
            );
        }
    }
    item
}

fn arb_item() -> impl Strategy<Value = Item> {
    (
        actors(),
        head(),
        state(),
        records(),
        prop::collection::vec(
            (any::<u16>(), (any::<u8>(), any::<u8>(), text(), ms())),
            0..6,
        ),
    )
        .prop_map(|(a, h, s, r, ops)| build(a, h, s, r, &ops))
}

proptest! {
    #![proptest_config(config())]

    /// R5.1, R5.3: save -> load `==`; saving again (cached or freshly loaded state) writes nothing.
    #[test]
    fn arbitrary_item_round_trips(item in arb_item(), t1 in ms(), t2 in ms()) {
        let s = Scratch::new();
        let (dir, staging) = (s.root.join("it"), s.root.join("staging"));
        fs::create_dir_all(&dir).unwrap();
        stage(&staging, &item);
        let mut buf = Vec::new();
        let mut p = Persisted::default();
        save_dir(&dir, &item, &mut p, &staging, t1, &mut buf, None).unwrap();
        let (got, mut lp) = load_dir(&dir, &mut buf).unwrap();
        prop_assert_eq!(&got, &item);
        resave_is_noop(&dir, &item, &mut p, &staging, t2);
        resave_is_noop(&dir, &got, &mut lp, &staging, t2);
    }
}

// ---------------------------------------------------------------- rules sequences (R5.2)

use rules::{CAP, ENTROPY, VecBoard, att, create_args, ctx, id, mv, role_pool, start_args};

/// 46 `CommandKind` variants (0..=45) plus 3 extra `Move` slots, as in the rules props.
const KINDS: u8 = 49;

fn rtext(b: u8) -> Box<str> {
    ["", "x", "because: \"y\"", "a longer reason é"][usize::from(b % 4)].into()
}

fn ropt(b: u8) -> Option<Box<str>> {
    (!b.is_multiple_of(3)).then(|| rtext(b))
}

fn rraw(b: u8) -> [u8; 5] {
    ENTROPY[usize::from(b % 8) * 5..][..5].try_into().unwrap()
}

fn rsha(n: u8) -> GitSha {
    rules::sha(n)
}

fn doc(b: u8) -> DocKind {
    DocKind::ALL[usize::from(b % 4)]
}

fn new_att(b: u8) -> NewAttachment {
    NewAttachment {
        name: ["a.md", "shot: 1.png", ""][usize::from(b % 3)].into(),
        media: [
            MediaType::Png,
            MediaType::Markdown,
            MediaType::Jpeg,
            MediaType::Other("bin".into()),
        ][usize::from(b % 4)]
        .clone(),
        size: [10, 1 << 20, 64 << 20][usize::from(b % 3)],
        hash: ContentHash([b % 4; 32]),
        lines: (!b.is_multiple_of(5)).then_some(40),
    }
}

fn new_post(b: u8) -> NewPost {
    NewPost {
        body: rtext(b),
        needs_reply: b.is_multiple_of(2),
        images: if b.is_multiple_of(5) {
            Box::new([new_att(1)])
        } else {
            Box::new([])
        },
        cites: if b.is_multiple_of(3) {
            Box::new([id(1 + b % 8)])
        } else {
            Box::new([])
        },
        title: None,
    }
}

fn nth<T>(xs: &[T], b: u8) -> Option<&T> {
    (!b.is_multiple_of(4))
        .then(|| xs.get(usize::from(b) % xs.len().max(1)))
        .flatten()
}

/// Command of variant `ix % KINDS`, fields from `b`, ids resolved against `item`
/// (the generator of `pernix-rules/tests/props.rs`).
#[allow(clippy::too_many_lines)]
fn kind_of(ix: u8, [p, q, r, s]: [u8; 4], item: &Item) -> CommandKind {
    use CommandKind as C;
    let thread = |b| nth(&item.threads, b).map_or_else(|| ThreadId::from_raw(rraw(b)), |t| t.id);
    let note = |b| nth(&item.notes, b).map_or_else(|| NoteId::from_raw(rraw(b)), |n| n.id);
    let attachment = |b| nth(&item.attachments, b).map(|a| a.id);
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
        _ => rsha(b % 4),
    };
    let case = || "docs/test-cases/feature/a.md".into();
    match ix % KINDS {
        0 => C::Move(MoveArgs {
            to: Status::ALL[usize::from(p % 9)],
            reason: ropt(q),
            quote: ropt(r),
            superseded_by: s.is_multiple_of(4).then(|| id(1 + s % 8)),
            pr: s.is_multiple_of(2).then_some(7),
        }),
        1 => C::Start(if p.is_multiple_of(3) {
            StartArgs {
                assignee: StartAssignee::Human,
                capacity_override: ropt(q),
                quote: None,
            }
        } else {
            StartArgs {
                capacity_override: ropt(q),
                ..start_args()
            }
        }),
        2 => C::Override { reason: rtext(p) },
        3 => C::EditTitle { title: rtext(p) },
        4 => C::EditDescription {
            description: rtext(p),
        },
        5 => C::EditAgentModel {
            agent: p
                .is_multiple_of(2)
                .then(|| parse_agent_name("claude").unwrap()),
            model: q
                .is_multiple_of(2)
                .then(|| parse_model_name("opus-5").unwrap()),
            effort: None,
        },
        6 => C::EditEffort {
            effort: [None, Some(Effort::Low), Some(Effort::High)][usize::from(p % 3)],
        },
        7 => {
            let ty = [ItemType::Task, ItemType::Spec][usize::from(p % 2)];
            C::EditType {
                size: (ty == ItemType::Spec).then_some(Size::Small),
                ty,
            }
        }
        8 => C::AddDependency {
            target: id(1 + p % 8),
            until: [Until::Start, Until::Implement, Until::Merge][usize::from(q % 3)],
        },
        9 => C::RemoveDependency {
            target: nth(&item.deps, p).map_or_else(|| id(1 + p % 8), |d| d.target),
        },
        10 => C::SetSkips {
            skips: Stage::ALL
                .into_iter()
                .enumerate()
                .filter(|(i, _)| p >> i & 1 == 1)
                .fold(Skips::NONE, |x, (_, st)| x.with(st)),
            reason: rtext(q),
        },
        11 => C::SetAutoApprove {
            set: Some(
                DocKind::ALL
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| p >> i & 1 == 1)
                    .fold(DocSet::NONE, |x, (_, d)| x.with(d)),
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
            cases: r
                .is_multiple_of(2)
                .then(|| Box::new(["TC1".into()]) as Box<[_]>),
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
            quote: ropt(s),
        },
        19 => C::AddNote {
            target: (q % 7 != 0).then(|| attachment(q).unwrap_or_else(|| att(q % 12))),
            lines: LineRange {
                start: u32::from(r % 4),
                end: u32::from(r % 4 + s % 4),
            },
            body: rtext(s),
            quote: ropt(r),
        },
        20 => C::EditNote {
            note: note(p),
            body: rtext(q),
        },
        21 => C::DeleteNote { note: note(p) },
        22 => C::RequestChanges {
            target: (p % 7 != 0)
                .then(|| attachment(p).unwrap_or_else(|| AttachmentId::from_raw(rraw(p)))),
            note: (q % 3 == 0).then(|| note(q)),
        },
        23 => C::OpenThread(new_post(p)),
        24 => C::Reply {
            thread: thread(p),
            post: new_post(q),
        },
        25 => C::ResolveThread {
            thread: thread(p),
            note: ropt(q),
        },
        26 => C::ReopenThread { thread: thread(p) },
        27 => C::RecordBranch { branch: rtext(p) },
        28 => C::RecordPush { sha: rsha(p % 4) },
        29 => C::RecordReview {
            report: new_att(p),
            verdict: [Verdict::Pass, Verdict::ChangesRequested][usize::from(q % 2)],
            head: Some(rsha(p % 4)),
            findings: None,
        },
        30 => C::UploadDoc {
            doc: DocKind::TestCases,
            file: new_att(p),
            cases: Some(Box::new(["TC1".into(), "TC2".into()])),
        },
        31 => C::UploadDoc {
            doc: DocKind::TestCases,
            file: new_att(p),
            cases: None,
        },
        32 => C::RecordRun {
            report: new_att(p),
            head: item
                .head
                .filter(|_| !q.is_multiple_of(4))
                .unwrap_or_else(|| rsha(q % 4)),
            cases: Box::new([CaseResult {
                case: case(),
                outcome: [
                    CaseOutcome::Pass,
                    CaseOutcome::Fail(FailClass::Code),
                    CaseOutcome::Fail(FailClass::Env),
                    CaseOutcome::Blocked,
                ][usize::from(r % 4)],
                waiver: None,
            }]),
        },
        33 => C::WaiveCase {
            run: u16::from(p) % u16::try_from(item.qa.runs.len().max(1)).unwrap(),
            case: case(),
            waiver: Waiver {
                reason: rtext(q),
                follow_up: id(1 + r % 8),
            },
        },
        34 => C::RecordCi {
            head: pr_head(p),
            ci: [Ci::Pending, Ci::Green, Ci::Red(RedCause::Own)][usize::from(q % 3)],
            checks: None,
            run_url: None,
        },
        35 => C::RecordConflict {
            conflict: p.is_multiple_of(2),
        },
        36 => C::RecordMerged { sha: pr_head(p) },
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
                        WorktreeFate::Kept(rtext(r))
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
            cause: ropt(q),
        },
        40 => C::Pause {
            sha: p.is_multiple_of(2).then(|| rsha(q % 4)),
            note: ropt(r),
        },
        41 => C::Resume,
        42 => C::RecordRuling { quote: rtext(p) },
        43 => C::EditPriority {
            priority: [
                Priority::Low,
                Priority::Medium,
                Priority::High,
                Priority::Urgent,
            ][usize::from(p % 4)],
            quote: ropt(q),
        },
        44 => C::EditSize {
            size: [Size::Tiny, Size::Small, Size::Medium, Size::Large][usize::from(p % 4)],
        },
        45 => C::EditCategory {
            category: [
                Category::Feature,
                Category::Bug,
                Category::Nfr,
                Category::Chore,
            ][usize::from(p % 4)],
        },
        46 => C::RecordClosed {
            closed: p.is_multiple_of(2),
        },
        _ => C::Move(MoveArgs {
            to: Status::ALL[usize::from(p % 9)],
            reason: ropt(q),
            quote: ropt(r),
            superseded_by: None,
            pr: Some(7),
        }),
    }
}

/// The item plus ids 2..=8 in mixed statuses, so targets, cites and follow-ups exist.
fn board(item: &Item) -> VecBoard {
    let mut b = VecBoard::of(&[item]);
    for (n, st) in (2..=8).zip([
        Status::Done,
        Status::Planned,
        Status::Abandoned,
        Status::Draft,
        Status::Planned,
        Status::Done,
        Status::Qa,
    ]) {
        b.add(n, st);
    }
    b
}

/// Applies `kind` with key `k{n}` and entropy unique per step and id slot. An agent
/// `Start` gets dispatch id `n`: the store keys assignments by dispatch id (D7) and Orca
/// mints one per dispatch, while rules accept a reused one.
fn step(
    item: &mut Item,
    n: usize,
    mut kind: CommandKind,
    actor: &Actor,
) -> Result<Applied, RuleError> {
    if let CommandKind::Start(StartArgs {
        assignee: StartAssignee::Agent(a),
        ..
    }) = &mut kind
    {
        a.dispatch = parse_dispatch_id(&format!("ctx_{n:012x}")).unwrap();
    }
    let b = board(item);
    let [hi, lo] = u16::try_from(n).unwrap().to_be_bytes();
    let entropy: [u8; 40] = core::array::from_fn(|i| [hi, lo, i as u8 / 5, 0x5a, 0xa5][i % 5]);
    let c = Ctx {
        entropy: &entropy,
        channel: Channel::Unknown, // no `ch` on disk until task 2
        ..ctx(&b)
    };
    apply(item, rules::cmd(&format!("k{n}"), kind), actor, &c)
}

fn actor(ix: usize) -> Actor {
    role_pool()[ix % 7].1
}

/// A forward move `moves()` allows for the first actor from `a` that has one (terminal
/// targets included, so sealing saves occur).
fn allowed_move(item: &Item, a: usize, pick: u8) -> Option<(CommandKind, Actor)> {
    let b = board(item);
    (0..7).map(|i| actor(a + i)).find_map(|who| {
        let ok: Vec<Status> = moves(item, &who, &b, CAP)
            .into_iter()
            .filter(|o| matches!(o.verdict, MoveVerdict::Allowed { .. }))
            .filter(|o| pick.is_multiple_of(4) || o.to > item.status)
            .filter(|o| !o.to.is_terminal() || pick.is_multiple_of(5))
            .map(|o| o.to)
            .collect();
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

/// Variant index, field bytes, actor index, move bias.
type Step = (u8, [u8; 4], usize, bool);

fn resolve(item: &Item, n: usize, (ix, b, a, bias): Step) -> (CommandKind, Actor) {
    if bias
        && matches!(ix % KINDS, 0 | 46..)
        && let Some(m) = allowed_move(item, a, b[0])
    {
        return m;
    }
    let k = kind_of(ix, b, item);
    let who = (0..7)
        .map(|i| actor(a + i))
        .find(|who| step(&mut item.clone(), n, k.clone(), who).is_ok())
        .unwrap_or_else(|| actor(a));
    (k, who)
}

/// Entity seeds from the rules props (each biased to a permitted actor): a markdown
/// attachment, a note on it, a thread, a doc upload and submit, a pause, QA cases, a
/// dependency, merge permission.
const SEED: [Step; 9] = [
    (15, [1, 0, 0, 0], 0, true),
    (19, [0, 1, 1, 1], 0, true),
    (23, [1, 1, 1, 1], 0, true),
    (16, [0, 1, 0, 0], 0, true),
    (17, [0, 0, 0, 0], 0, true),
    (40, [0, 1, 1, 0], 0, true),
    (30, [1, 0, 0, 0], 0, true),
    (8, [1, 2, 0, 0], 0, true),
    (13, [0, 0, 0, 0], 0, true),
];

/// Start states: `create` in Draft or Planned, or a rules fixture already in a later stage
/// (its preconditions met), so sequences reach review, QA and PR commands.
const START: [Option<Status>; 8] = [
    None,
    None,
    Some(Status::Specifying),
    Some(Status::InProgress),
    Some(Status::CodeReview),
    Some(Status::Qa),
    Some(Status::Qa),
    Some(Status::Pr),
];

proptest! {
    #![proptest_config(config())]

    /// R5.2: an item from `create` (or a rules fixture), then random commands through
    /// `apply`; every accepted change is saved with the cached `Persisted` and loads back `==`.
    #[test]
    fn rules_sequences_round_trip(
        spec in any::<bool>(),
        start in 0..START.len(),
        seed in any::<u16>(),
        steps in prop::collection::vec((0..KINDS, any::<[u8; 4]>(), 0..7usize, prop::bool::weighted(0.75)), 0..40),
    ) {
        let s = Scratch::new();
        let (dir, staging) = (s.root.join("it"), s.root.join("staging"));
        let ty = if spec { ItemType::Spec } else { ItemType::Task };
        let b = VecBoard::default();
        let mk = |st, who: &Actor| {
            let mut c = create_args(ty, st);
            c.title = " Title: \"#1\" null ".into();
            // The foreman's creates need a category, and a size on a Spec or Spike (R3.3, R3.6).
            c.category = Some(Category::Bug);
            c.size = (ty != ItemType::Task).then_some(Size::Small);
            create(
                c,
                parse_idem_key("create").unwrap(),
                who,
                &Ctx {
                    channel: Channel::Unknown,
                    ..ctx(&b)
                },
            )
        };
        let mut item = match START[start] {
            Some(st) => rules::fixture(ty, st),
            None if start == 1 => mk(Status::Planned, &rules::fm()).unwrap(),
            None => mk(Status::Draft, &rules::H).unwrap(),
        };
        fs::create_dir_all(&dir).unwrap();
        stage(&staging, &item);
        let mut buf = Vec::new();
        let mut p = Persisted::default();
        let mut now = Millis(-5);
        save_dir(&dir, &item, &mut p, &staging, now, &mut buf, None).unwrap();
        let seeds = SEED.iter().enumerate().filter(|(i, _)| seed >> i & 1 == 1).map(|(i, s)| (900 + i, *s));
        for (n, st) in seeds.chain(steps.into_iter().enumerate()) {
            if item.status.is_terminal() {
                break;
            }
            let before = item.clone();
            let (k, who) = resolve(&item, n, st);
            if step(&mut item, n, k, &who).is_err() || item == before {
                prop_assert_eq!(&item, &before);
                continue;
            }
            now = Millis(now.0 + 1);
            stage(&staging, &item);
            save_dir(&dir, &item, &mut p, &staging, now, &mut buf, None).unwrap();
            let (got, _) = load_dir(&dir, &mut buf).unwrap();
            prop_assert_eq!(&got, &item);
        }
        let (got, mut lp) = load_dir(&dir, &mut buf).unwrap();
        resave_is_noop(&dir, &got, &mut lp, &staging, Millis(i64::MAX));
        resave_is_noop(&dir, &item, &mut p, &staging, Millis(i64::MIN));
    }
}

// ---------------------------------------------------------------- Auto Merge tri-state

/// `rules::fixture` with `own` stored; `event` adds an `auto-merge` line (`from` the opposite).
fn auto_merge_fixture(ty: ItemType, status: Status, own: Option<bool>, event: bool) -> Item {
    let mut i = rules::fixture(ty, status);
    i.auto_merge = own;
    if event {
        i.history.append(
            Millis(7),
            ActorRef::Human,
            Channel::Ui,
            parse_idem_key("auto-merge-1").unwrap(),
            0,
            Op::AutoMerge {
                from: own.map(|b| !b),
                to: own,
            },
        );
    }
    i
}

/// Saves `item` into a fresh dir under `s`; returns the dir and its `item.md` text.
fn saved(s: &Scratch, name: &str, item: &Item) -> (std::path::PathBuf, String) {
    let (dir, staging) = (s.root.join(name), s.root.join("staging"));
    fs::create_dir_all(&dir).unwrap();
    stage(&staging, item);
    let mut p = Persisted::default();
    save_dir(
        &dir,
        item,
        &mut p,
        &staging,
        Millis(1),
        &mut Vec::new(),
        None,
    )
    .unwrap();
    let md = fs::read_to_string(dir.join("item.md")).unwrap();
    (dir, md)
}

fn load(dir: &Path) -> (Item, Persisted) {
    load_dir(dir, &mut Vec::new()).unwrap()
}

/// R1.6: `true`, `false` with its event, and no key each survive save, load, save byte for byte.
#[test]
fn auto_merge_three_states_byte_stable() {
    let s = Scratch::new();
    for (n, (own, event, line)) in [
        (Some(true), false, Some("autoMerge: true\n")),
        (Some(false), true, Some("autoMerge: false\n")),
        (None, false, None),
    ]
    .into_iter()
    .enumerate()
    {
        let item = auto_merge_fixture(ItemType::Spec, Status::InProgress, own, event);
        let (dir, md) = saved(&s, &format!("a{n}"), &item);
        assert_eq!(md.contains("autoMerge"), line.is_some(), "{md}");
        if let Some(l) = line {
            assert!(md.contains(l), "{md}");
        }
        let (got, mut lp) = load(&dir);
        assert_eq!(got, item);
        resave_is_noop(&dir, &got, &mut lp, &s.root.join("staging"), Millis(2));
        let (_, again) = saved(&s, &format!("b{n}"), &got);
        assert_eq!(again, md);
    }
}

/// R8.1: a non-terminal Spec stored `false` with no `auto-merge` event loads unset.
#[test]
fn legacy_false_without_event_loads_unset() {
    let s = Scratch::new();
    for (n, st) in [
        Status::Draft,
        Status::Planned,
        Status::Specifying,
        Status::InProgress,
        Status::CodeReview,
        Status::Qa,
        Status::Pr,
    ]
    .into_iter()
    .enumerate()
    {
        let legacy = auto_merge_fixture(ItemType::Spec, st, Some(false), false);
        let (dir, md) = saved(&s, &format!("l{n}"), &legacy);
        assert!(md.contains("autoMerge: false\n"));
        let (got, _) = load(&dir);
        assert_eq!(got.auto_merge, None, "{st:?}");
        assert_eq!(got.history, legacy.history, "no conversion event");
    }
}

/// R8.3: loading a converted item again changes nothing, and a load writes no file.
#[test]
fn legacy_rule_idempotent() {
    let s = Scratch::new();
    let legacy = auto_merge_fixture(ItemType::Spec, Status::InProgress, Some(false), false);
    let (dir, _) = saved(&s, "it", &legacy);
    let before = snapshot(&dir);
    let (first, _) = load(&dir);
    let (second, _) = load(&dir);
    assert_eq!(first.auto_merge, None);
    assert_eq!(first, second);
    assert_eq!(snapshot(&dir), before);
}

/// R8.1, R8.2, R9.6: sealed or terminal items and history-backed `false` keep `false`; a
/// non-terminal One-Off `false` without an event loads unset, as a Spec.
#[test]
fn sealed_not_converted_one_off_converted() {
    let s = Scratch::new();
    for (n, (ty, st, event)) in [
        (ItemType::Spec, Status::Done, false),
        (ItemType::Spec, Status::Abandoned, false),
        (ItemType::Task, Status::Done, false),
        (ItemType::Spec, Status::InProgress, true),
        (ItemType::Task, Status::InProgress, true),
    ]
    .into_iter()
    .enumerate()
    {
        let item = auto_merge_fixture(ty, st, Some(false), event);
        let (dir, _) = saved(&s, &format!("k{n}"), &item);
        let (got, _) = load(&dir);
        assert_eq!(got.auto_merge, Some(false), "{ty:?} {st:?} {event}");
        assert_eq!(got, item);
    }
    for (n, st) in [Status::Planned, Status::InProgress, Status::Pr]
        .into_iter()
        .enumerate()
    {
        let legacy = auto_merge_fixture(ItemType::Task, st, Some(false), false);
        let (dir, _) = saved(&s, &format!("o{n}"), &legacy);
        let (got, _) = load(&dir);
        assert_eq!(got.auto_merge, None, "{st:?}");
        assert_eq!(got.history, legacy.history, "no conversion event");
    }
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/item-sealed");
    let (sealed, _) = load(&golden);
    assert_eq!(sealed.auto_merge, Some(false));
}

/// R8.1, R8.3 (ruling point 1): the first save after conversion makes the decision durable.
#[test]
fn legacy_decided_once() {
    let s = Scratch::new();
    let staging = s.root.join("staging");
    for (n, (event, want, line)) in [(false, None, false), (true, Some(false), true)]
        .into_iter()
        .enumerate()
    {
        let legacy = auto_merge_fixture(ItemType::Spec, Status::InProgress, Some(false), event);
        let (dir, _) = saved(&s, &format!("d{n}"), &legacy);
        let (mut got, mut lp) = load(&dir);
        assert_eq!(got.auto_merge, want);
        got.title = "Edited".into();
        let t = save_dir(
            &dir,
            &got,
            &mut lp,
            &staging,
            Millis(3),
            &mut Vec::new(),
            None,
        )
        .unwrap();
        assert!(!t.paths.is_empty());
        let md = fs::read_to_string(dir.join("item.md")).unwrap();
        assert_eq!(md.contains("autoMerge: false\n"), line, "{md}");
        assert_eq!(md.contains("autoMerge"), line, "{md}");
        for _ in 0..2 {
            let (later, _) = load(&dir);
            assert_eq!(later.auto_merge, want);
            assert_eq!(later, got);
        }
    }
}

/// R8.4: with the default off, every legacy fixture resolves the same before and after
/// conversion. Before = the stored bool today's rules read; after = `auto_merge_resolved(false)`.
#[test]
fn resolved_identical_before_and_after_conversion() {
    let s = Scratch::new();
    let mut n = 0;
    for (ty, st) in [
        (ItemType::Spec, Status::Draft),
        (ItemType::Spec, Status::InProgress),
        (ItemType::Spec, Status::Pr),
        (ItemType::Spec, Status::Done),
        (ItemType::Task, Status::InProgress),
        (ItemType::Task, Status::Done),
    ] {
        for (stored, event) in [(true, false), (true, true), (false, false), (false, true)] {
            // A legacy One-Off `false` without an event now resolves to the default (R9.6, intended).
            let legacy = auto_merge_fixture(ty, st, Some(stored), event);
            n += 1;
            let (dir, _) = saved(&s, &format!("r{n}"), &legacy);
            let (got, _) = load(&dir);
            assert_eq!(
                got.auto_merge_resolved(false),
                stored,
                "{ty:?} {st:?} {stored} {event}"
            );
        }
    }
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for (name, stored) in [("item-golden", true), ("item-sealed", false)] {
        let (got, _) = load(&golden.join(name));
        assert_eq!(got.auto_merge_resolved(false), stored, "{name}");
    }
}

// ---------------------------------------------------------------- Auto Approve tri-state

/// Which `auto-approve` history backs a stored Auto Approve value.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Backing {
    /// No `auto-approve` line (never set, or created by an older daemon).
    None,
    /// A human `SetAutoApprove` line.
    Human,
    /// A retype: `type` and `auto-approve` lines in one command group.
    Retype,
    /// A human set, then a retype.
    HumanThenRetype,
    /// A retype, then a human set.
    RetypeThenHuman,
}

fn push(i: &mut Item, at: i64, key: &str, op: Op) {
    i.history.append(
        Millis(at),
        ActorRef::Human,
        Channel::Ui,
        parse_idem_key(key).unwrap(),
        0,
        op,
    );
}

/// `rules::fixture` with Auto Approve `own` stored and the `backing` history (`from` `[]`).
fn approve_fixture(ty: ItemType, status: Status, own: Option<DocSet>, backing: Backing) -> Item {
    let mut i = rules::fixture(ty, status);
    i.auto_approve = own;
    let set = |i: &mut Item, at, key: &str| {
        push(
            i,
            at,
            key,
            Op::AutoApprove {
                from: Some(DocSet::NONE),
                to: own,
            },
        );
    };
    let retype = |i: &mut Item, at, key: &str| {
        push(
            i,
            at,
            key,
            Op::Type {
                from: ItemType::Task,
                to: ItemType::Spec,
                docs: None,
            },
        );
        push(
            i,
            at,
            key,
            Op::AutoApprove {
                from: Some(DocSet::NONE),
                to: own,
            },
        );
    };
    match backing {
        Backing::None => {}
        Backing::Human => set(&mut i, 7, "approve-1"),
        Backing::Retype => retype(&mut i, 7, "retype-1"),
        Backing::HumanThenRetype => {
            set(&mut i, 7, "approve-1");
            retype(&mut i, 8, "retype-1");
        }
        Backing::RetypeThenHuman => {
            retype(&mut i, 7, "retype-1");
            set(&mut i, 8, "approve-1");
        }
    }
    i
}

const NON_TERMINAL: [Status; 7] = [
    Status::Draft,
    Status::Planned,
    Status::Specifying,
    Status::InProgress,
    Status::CodeReview,
    Status::Qa,
    Status::Pr,
];

/// R1.7: unset, `[]`, one doc and all three (with its event) survive save, load, save byte for byte.
#[test]
fn auto_approve_states_byte_stable() {
    let s = Scratch::new();
    let one = Some(DocSet::NONE.with(DocKind::Design));
    for (n, (own, backing, line)) in [
        (None, Backing::None, None),
        (Some(DocSet::NONE), Backing::None, Some("autoApprove: []\n")),
        (one, Backing::None, Some("autoApprove: [design]\n")),
        (
            Some(DocSet::LEGACY_ALL),
            Backing::Human,
            Some("autoApprove: [requirements, design, tasks]\n"),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let item = approve_fixture(ItemType::Spec, Status::InProgress, own, backing);
        let (dir, md) = saved(&s, &format!("a{n}"), &item);
        assert_eq!(md.contains("autoApprove"), line.is_some(), "{md}");
        if let Some(l) = line {
            assert!(md.contains(l), "{md}");
        }
        let (got, mut lp) = load(&dir);
        assert_eq!(got, item);
        resave_is_noop(&dir, &got, &mut lp, &s.root.join("staging"), Millis(2));
        let (_, again) = saved(&s, &format!("b{n}"), &got);
        assert_eq!(again, md);
    }
}

/// R9.1: a non-terminal Spec storing all three docs with no `auto-approve` line loads unset.
#[test]
fn legacy_all_three_without_event_loads_unset() {
    let s = Scratch::new();
    for (n, st) in NON_TERMINAL.into_iter().enumerate() {
        let legacy = approve_fixture(ItemType::Spec, st, Some(DocSet::LEGACY_ALL), Backing::None);
        let (dir, md) = saved(&s, &format!("l{n}"), &legacy);
        assert!(md.contains("autoApprove: [requirements, design, tasks]\n"));
        let (got, _) = load(&dir);
        assert_eq!(got.auto_approve, None, "{st:?}");
        assert_eq!(got.history, legacy.history, "no conversion event");
    }
}

/// R3.1: a Task stored with no docs (a migrated One-Off) loads with an empty test-cases slot,
/// and saving it again writes the same bytes; a non-default slot is written.
#[test]
fn task_without_docs_loads_empty_slot() {
    let s = Scratch::new();
    let mut legacy = rules::fixture(ItemType::Task, Status::InProgress);
    legacy.docs = None;
    let (dir, _) = saved(&s, "t", &legacy);
    let state = fs::read_to_string(dir.join("state.json")).unwrap();
    assert!(!state.contains("\"docs\""), "{state}");
    let (got, mut lp) = load(&dir);
    assert_eq!(got.docs, Some(Box::default()));
    resave_is_noop(&dir, &got, &mut lp, &s.root.join("staging"), Millis(2));
    let tc = rules::fixture(ItemType::Task, Status::InProgress);
    let (dir, _) = saved(&s, "u", &tc);
    assert!(
        fs::read_to_string(dir.join("state.json"))
            .unwrap()
            .contains("\"docs\"")
    );
    assert_eq!(load(&dir).0.docs, tc.docs);
}

/// R3.6: a non-terminal Task storing `[]` with no backing event (P1's create) loads unset; a
/// human `[]` with its event stays own.
#[test]
fn task_empty_own_without_event_loads_unset() {
    let s = Scratch::new();
    for (n, (backing, want)) in [(Backing::None, None), (Backing::Human, Some(DocSet::NONE))]
        .into_iter()
        .enumerate()
    {
        let item = approve_fixture(
            ItemType::Task,
            Status::InProgress,
            Some(DocSet::NONE),
            backing,
        );
        let (dir, md) = saved(&s, &format!("k{n}"), &item);
        assert!(md.contains("autoApprove: []\n"), "{md}");
        let (got, _) = load(&dir);
        assert_eq!(got.auto_approve, want, "{backing:?}");
        assert_eq!(got.history, item.history, "{backing:?}");
    }
}

/// R9.1, DF5: the latest `auto-approve` line backs the value only when it is not part of a
/// type change; a human set followed by a retype is a retype value.
#[test]
fn legacy_retype_event_does_not_back() {
    let s = Scratch::new();
    for (n, (backing, want)) in [
        (Backing::Retype, None),
        (Backing::HumanThenRetype, None),
        (Backing::RetypeThenHuman, Some(DocSet::LEGACY_ALL)),
        (Backing::Human, Some(DocSet::LEGACY_ALL)),
    ]
    .into_iter()
    .enumerate()
    {
        let item = approve_fixture(
            ItemType::Spec,
            Status::Specifying,
            Some(DocSet::LEGACY_ALL),
            backing,
        );
        let (dir, _) = saved(&s, &format!("t{n}"), &item);
        let (got, _) = load(&dir);
        assert_eq!(got.auto_approve, want, "{backing:?}");
        assert_eq!(got.history, item.history, "{backing:?}");
    }
}

/// R9.1, D3: the latest non-retype `auto-approve` line backs a stored all three only when its
/// `to` is all three; loading again changes nothing (R9.3).
#[test]
fn legacy_event_to_must_be_all_three() {
    let s = Scratch::new();
    for (n, (to, want)) in [
        (Some(DocSet::NONE), None),
        (Some(DocSet::LEGACY_ALL), Some(DocSet::LEGACY_ALL)),
    ]
    .into_iter()
    .enumerate()
    {
        let mut item = approve_fixture(
            ItemType::Spec,
            Status::InProgress,
            Some(DocSet::LEGACY_ALL),
            Backing::Human,
        );
        push(
            &mut item,
            8,
            "approve-2",
            Op::AutoApprove {
                from: Some(DocSet::LEGACY_ALL),
                to,
            },
        );
        let (dir, _) = saved(&s, &format!("e{n}"), &item);
        let before = snapshot(&dir);
        let (first, _) = load(&dir);
        let (second, _) = load(&dir);
        assert_eq!(first.auto_approve, want, "{to:?}");
        assert_eq!(first.history, item.history, "{to:?}");
        assert_eq!(first, second, "{to:?}");
        assert_eq!(snapshot(&dir), before, "{to:?}");
    }
}

/// R9.3: loading a converted item again changes nothing, and a load writes no file.
#[test]
fn legacy_approve_rule_idempotent() {
    let s = Scratch::new();
    let legacy = approve_fixture(
        ItemType::Spec,
        Status::InProgress,
        Some(DocSet::LEGACY_ALL),
        Backing::None,
    );
    let (dir, _) = saved(&s, "it", &legacy);
    let before = snapshot(&dir);
    let (first, _) = load(&dir);
    let (second, _) = load(&dir);
    assert_eq!(first.auto_approve, None);
    assert_eq!(first, second);
    assert_eq!(snapshot(&dir), before);
}

/// R9.1, R9.2: sealed or terminal items, One-Off items, other sets and a backed all three keep
/// their stored set.
#[test]
fn sealed_and_terminal_not_converted() {
    let s = Scratch::new();
    let one = Some(DocSet::NONE.with(DocKind::Requirements));
    for (n, (ty, st, own, backing)) in [
        (
            ItemType::Spec,
            Status::Done,
            Some(DocSet::LEGACY_ALL),
            Backing::None,
        ),
        (
            ItemType::Spec,
            Status::Abandoned,
            Some(DocSet::LEGACY_ALL),
            Backing::None,
        ),
        (
            ItemType::Spec,
            Status::Done,
            Some(DocSet::LEGACY_ALL),
            Backing::Retype,
        ),
        (
            ItemType::Task,
            Status::Done,
            Some(DocSet::NONE),
            Backing::None,
        ),
        (
            ItemType::Spec,
            Status::InProgress,
            Some(DocSet::NONE),
            Backing::None,
        ),
        (ItemType::Spec, Status::InProgress, one, Backing::None),
        (
            ItemType::Spec,
            Status::InProgress,
            Some(DocSet::LEGACY_ALL),
            Backing::Human,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let item = approve_fixture(ty, st, own, backing);
        let (dir, _) = saved(&s, &format!("k{n}"), &item);
        let (got, _) = load(&dir);
        assert_eq!(got.auto_approve, own, "{ty:?} {st:?} {own:?} {backing:?}");
        assert_eq!(got, item);
    }
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/item-sealed");
    let (sealed, _) = load(&golden);
    assert_eq!(sealed.auto_approve, Some(DocSet::LEGACY_ALL));
}

/// R9.1: the first save after conversion writes the decided form; later loads agree.
#[test]
fn legacy_approve_decided_once() {
    let s = Scratch::new();
    let staging = s.root.join("staging");
    for (n, (backing, want, line)) in [
        (Backing::None, None, false),
        (Backing::Human, Some(DocSet::LEGACY_ALL), true),
    ]
    .into_iter()
    .enumerate()
    {
        let legacy = approve_fixture(
            ItemType::Spec,
            Status::InProgress,
            Some(DocSet::LEGACY_ALL),
            backing,
        );
        let (dir, _) = saved(&s, &format!("d{n}"), &legacy);
        let (mut got, mut lp) = load(&dir);
        assert_eq!(got.auto_approve, want);
        got.title = "Edited".into();
        let t = save_dir(
            &dir,
            &got,
            &mut lp,
            &staging,
            Millis(3),
            &mut Vec::new(),
            None,
        )
        .unwrap();
        assert!(!t.paths.is_empty());
        let md = fs::read_to_string(dir.join("item.md")).unwrap();
        assert_eq!(md.contains("autoApprove"), line, "{md}");
        for _ in 0..2 {
            let (later, _) = load(&dir);
            assert_eq!(later.auto_approve, want);
            assert_eq!(later, got);
        }
    }
}

/// R9.4: with the default at its initial On, every fixture resolves the same set before and
/// after conversion. Before = the stored set today's rules read; after = `auto_approve_resolved(true)`.
#[test]
fn approve_resolved_identical_before_and_after_conversion() {
    let s = Scratch::new();
    let mut n = 0;
    let one = DocSet::NONE.with(DocKind::Tasks);
    for (ty, st) in [
        (ItemType::Spec, Status::Draft),
        (ItemType::Spec, Status::Specifying),
        (ItemType::Spec, Status::Pr),
        (ItemType::Spec, Status::Done),
        (ItemType::Spec, Status::Abandoned),
        (ItemType::Task, Status::InProgress),
        (ItemType::Task, Status::Done),
    ] {
        for stored in [DocSet::LEGACY_ALL, DocSet::NONE, one] {
            // Today's daemon stores `[]` on every One-Off (create, SpecOnly, EditType reset).
            if ty == ItemType::Task && stored != DocSet::NONE {
                continue;
            }
            for backing in [
                Backing::None,
                Backing::Human,
                Backing::Retype,
                Backing::HumanThenRetype,
                Backing::RetypeThenHuman,
            ] {
                let legacy = approve_fixture(ty, st, Some(stored), backing);
                n += 1;
                let (dir, _) = saved(&s, &format!("r{n}"), &legacy);
                let (got, _) = load(&dir);
                // A never-set legacy item follows the default, which now holds test cases too.
                let want = if got.auto_approve.is_none() {
                    match ty {
                        ItemType::Task => DocSet::NONE.with(DocKind::TestCases),
                        _ => DocSet::ALL,
                    }
                } else {
                    stored
                };
                assert_eq!(
                    got.auto_approve_resolved(true),
                    want,
                    "{ty:?} {st:?} {stored:?} {backing:?}"
                );
            }
        }
    }
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for (name, stored) in [
        (
            "item-golden",
            DocSet::NONE
                .with(DocKind::Requirements)
                .with(DocKind::Tasks),
        ),
        ("item-sealed", DocSet::LEGACY_ALL),
    ] {
        let (got, _) = load(&golden.join(name));
        assert_eq!(got.auto_approve_resolved(true), stored, "{name}");
    }
}

/// R4.1, D3: an older daemon's create (all three, no event) or FM retype (all three with a
/// type-change event), synced in, loads unset and follows the default.
#[test]
fn older_daemon_all_three_loads_unset() {
    let s = Scratch::new();
    for (n, backing) in [Backing::None, Backing::Retype].into_iter().enumerate() {
        let mut older = approve_fixture(
            ItemType::Spec,
            Status::Draft,
            Some(DocSet::LEGACY_ALL),
            backing,
        );
        let created = Op::Created {
            status: Status::Draft,
            quote: None,
        };
        let mut h = History::new();
        h.append(
            Millis(1),
            ActorRef::Human,
            Channel::Ui,
            parse_idem_key("create-1").unwrap(),
            0,
            created,
        );
        for e in older.history.as_slice() {
            h.append(e.at, e.actor, e.channel, e.key, 0, e.op.clone());
        }
        older.history = h;
        let (dir, md) = saved(&s, &format!("o{n}"), &older);
        assert!(md.contains("autoApprove: [requirements, design, tasks]\n"));
        let (got, _) = load(&dir);
        assert_eq!(got.auto_approve, None, "{backing:?}");
        assert_eq!(got.auto_approve_resolved(true), DocSet::ALL);
        assert_eq!(got.auto_approve_resolved(false), DocSet::NONE);
    }
}

// ---------------------------------------------------------------- QA run case names

/// R3.6, R5.1: a One-Off `qa run` names its cases freely (`NAME=OUTCOME`, model `CaseResult`);
/// the v0.0.4 record `{"case":"TC1",...}` written through `RecordRun` loads back `==`.
#[test]
fn qa_run_case_names_round_trip() {
    let s = Scratch::new();
    let mut item = rules::fixture(ItemType::Task, Status::Qa);
    item.qa.phase = QaPhase::Execution;
    item.qa.case_author = None;
    // R5.3: the run names every approved test-cases id once.
    item.docs.as_mut().unwrap()[DocKind::TestCases as usize].cases =
        Some(Box::new(["TC1".into(), "TC2".into()]));
    let cases =
        [("TC1", CaseOutcome::Pass), ("TC2", CaseOutcome::Blocked)].map(|(c, o)| CaseResult {
            case: c.into(),
            outcome: o,
            waiver: None,
        });
    let run = CommandKind::RecordRun {
        report: new_att(1),
        head: rsha(1),
        cases: Box::new(cases),
    };
    step(&mut item, 1, run, &rules::qa()).unwrap();
    let (dir, _) = saved(&s, "run", &item);
    let line = fs::read_to_string(dir.join("qa.jsonl")).unwrap();
    assert!(
        line.contains(
            r#""cases":[{"case":"TC1","outcome":"pass"},{"case":"TC2","outcome":"blocked"}]"#
        ),
        "{line}"
    );
    assert_eq!(load(&dir).0, item);
}

/// experts D4: `consultations.jsonl` appends line by line and reloads in order; a sealed item
/// writes nothing.
#[test]
fn consultations_append_and_reload() {
    use pernix_store::testing::{append_consult, load_consults};
    let s = Scratch::new();
    let item = rules::fixture(ItemType::Task, Status::InProgress);
    let (dir, _) = saved(&s, "cs", &item);
    let (_, mut p) = load(&dir);
    let id = ConsultId::from_raw([0x3f, 0x9a, 0x12, 0xbc, 0x04]);
    let lines = [
        ConsultLine::Sent {
            id,
            turn: 1,
            sent_at: Millis(20),
            git: None,
        },
        ConsultLine::Ended {
            id,
            turn: 1,
            at: Millis(40),
            outcome: TurnOutcome::Answered {
                a: "Use a partial index.\nOn (project, status).".into(),
                cut: false,
            },
            ms: 20,
            changed_while_working: Some(Vec::new()),
            whole_wait: true,
        },
    ];
    let mut buf = Vec::new();
    assert_eq!(load_consults(&dir, &mut buf).unwrap(), []);
    for l in &lines {
        append_consult(&dir, item.id, &mut p, l, &mut buf, None).unwrap();
    }
    assert_eq!(load_consults(&dir, &mut buf).unwrap(), lines);
    assert_eq!(load(&dir).0, item);

    fs::write(dir.join("seal"), b"").unwrap();
    let before = fs::read(dir.join("consultations.jsonl")).unwrap();
    let got = append_consult(&dir, item.id, &mut p, &lines[0], &mut buf, None);
    assert!(matches!(got, Err(StoreError::Sealed { .. })), "{got:?}");
    assert_eq!(fs::read(dir.join("consultations.jsonl")).unwrap(), before);

    // CTR-11: read leniently: a line kind from a newer pernixd is skipped, a new key ignored.
    let mut more = before;
    more.extend_from_slice(b"{\"line\":\"later-kind\",\"id\":\"cs_3f9a12bc04\",\"turn\":1}\n");
    more.extend_from_slice(
        b"{\"line\":\"sent\",\"id\":\"cs_3f9a12bc04\",\"turn\":2,\"sentAt\":50,\"git\":null,\"newKey\":1}\n",
    );
    fs::write(dir.join("consultations.jsonl"), more).unwrap();
    let mut want = lines.to_vec();
    want.push(ConsultLine::Sent {
        id,
        turn: 2,
        sent_at: Millis(50),
        git: None,
    });
    assert_eq!(load_consults(&dir, &mut buf).unwrap(), want);
}

/// it_6ecb454421 D1, D2: `experts.jsonl` appends line by line and reloads in order; a line this
/// version cannot read is skipped; a sealed item writes nothing.
#[test]
fn expert_assigns_append_and_reload() {
    use pernix_store::testing::{append_expert_assign, load_expert_assigns};
    let s = Scratch::new();
    let item = rules::fixture(ItemType::Spec, Status::InProgress);
    let (dir, _) = saved(&s, "ea", &item);
    let (_, mut p) = load(&dir);
    let expert = ProjectEventId::from_raw([0, 0, 0, 0, 1]);
    let lines = [
        ExpertAssignLine::Assigned {
            key: parse_idem_key("ea-1").unwrap(),
            at: Millis(20),
            by: Actor::Human,
            channel: Channel::Ui,
            expert,
            name: "PostgreSQL DBA".into(),
            agent: parse_agent_name("claude").unwrap(),
            model: None,
            part: ItemPart::Design,
            computer: None,
            required: true,
        },
        ExpertAssignLine::Unassigned {
            key: parse_idem_key("ea-2").unwrap(),
            at: Millis(30),
            by: Actor::Human,
            channel: Channel::CliHuman,
            expert,
            name: "PostgreSQL DBA".into(),
        },
    ];
    let mut buf = Vec::new();
    assert_eq!(load_expert_assigns(&dir, &mut buf).unwrap(), []);
    for l in &lines {
        append_expert_assign(&dir, item.id, &mut p, l, &mut buf, None).unwrap();
    }
    assert_eq!(load_expert_assigns(&dir, &mut buf).unwrap(), lines);
    assert_eq!(load(&dir).0, item);

    // A line kind this version lacks is skipped; a field it lacks is ignored and the line stays.
    let later = ExpertAssignLine::Unassigned {
        key: parse_idem_key("ea-3").unwrap(),
        at: Millis(40),
        by: Actor::Human,
        channel: Channel::Ui,
        expert,
        name: "PostgreSQL DBA".into(),
    };
    let mut future = serde_json::to_value(&later).unwrap();
    future["futureField"] = true.into();
    let mut more = fs::read(dir.join("experts.jsonl")).unwrap();
    more.extend_from_slice(b"{\"line\":\"later-kind\",\"key\":\"ea-9\"}\n");
    more.extend_from_slice(format!("{future}\n").as_bytes());
    fs::write(dir.join("experts.jsonl"), &more).unwrap();
    let mut want = lines.to_vec();
    want.push(later);
    assert_eq!(load_expert_assigns(&dir, &mut buf).unwrap(), want);

    fs::write(dir.join("seal"), b"").unwrap();
    let before = fs::read(dir.join("experts.jsonl")).unwrap();
    let got = append_expert_assign(&dir, item.id, &mut p, &lines[0], &mut buf, None);
    assert!(matches!(got, Err(StoreError::Sealed { .. })), "{got:?}");
    assert_eq!(fs::read(dir.join("experts.jsonl")).unwrap(), before);
}

/// Experts D4: `Repo::append_consult` writes under a save intent and carries the item's hash,
/// so a later save keeps the line without a hand-edit scan and the commit holds it.
#[test]
fn repo_consult_append_survives_save_and_commits() {
    use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts};
    struct Never;
    impl PushPolicy for Never {
        fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
            false
        }
    }
    let s = Scratch::new();
    let main = s.repo("r");
    let (clear, set) = s.env();
    let o = RepoOpts {
        path: &main,
        login: Some("alice"),
        own_logins: &[],
        policy: &Never,
        git: GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        },
        crash_at: None,
    };
    let mut repo = Repo::open(&o, Millis(0)).unwrap().0;
    let mut item = rules::fixture(ItemType::Task, Status::InProgress);
    repo.create(&item, Millis(10)).unwrap();
    let line = ConsultLine::Sent {
        id: ConsultId::from_raw([0x3f, 0x9a, 0x12, 0xbc, 0x04]),
        turn: 1,
        sent_at: Millis(20),
        git: None,
    };
    repo.append_consult(item.id, &line, Millis(20)).unwrap();
    item.title = "Renamed after the consultation".into();
    repo.save(&item, Millis(30)).unwrap();
    assert_eq!(repo.consults(item.id).unwrap(), [line]);
    let out = repo.commit(Millis(100_000)).unwrap();
    assert!(out.reports.is_empty(), "{:?}", out.reports);
    let rel = repo
        .item_dir(item.id)
        .unwrap()
        .join("consultations.jsonl")
        .strip_prefix(repo.data_dir())
        .unwrap()
        .to_owned();
    let data = repo.data_dir().to_owned();
    // A git `rev:path` takes `/` on every OS.
    let rel = rel.to_string_lossy().replace('\\', "/");
    let committed = s.ok(&data, &["show", &format!("HEAD:{rel}")]);
    assert!(committed.contains("\"line\":\"sent\""), "{committed}");
}
