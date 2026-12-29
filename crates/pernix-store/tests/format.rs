//! Item dir format: golden bytes, load == fixture, idempotent re-save, adversarial titles,
//! corrupt input with line numbers, seal (R2-R5, R12.1, R12.3, D6, D9).

#[allow(dead_code)]
mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use pernix_model::text::{
    parse_agent_name, parse_dispatch_id, parse_handle, parse_idem_key, parse_machine_name,
    parse_model_name, parse_project_key, parse_repo_key, parse_task_id,
};
use pernix_model::*;
use pernix_store::testing::{Persisted, load_dir, save_dir};
use pernix_store::{Corruption, FmError, StoreError};
use sha2::{Digest, Sha256};
use support::testutil::Scratch;

const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/item-golden");
const T1: Millis = Millis(1_763_368_802_113); // 2025-11-17T08:40:02.113Z
const T2: Millis = Millis(1_763_372_402_113);

fn id<K: id::Kind>(n: u8) -> Id<K> {
    Id::from_raw([0x3f, 0x9a, 0x01, 0xc2, n])
}

fn sha(n: u8) -> GitSha {
    GitSha::parse(&format!("{n:02x}").repeat(20)).unwrap()
}

fn agent(handle: &str, foreman: bool) -> AgentActor {
    AgentActor {
        handle: parse_handle(handle).unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("claude-opus-5-5").unwrap()),
        foreman,
    }
}

/// Attachment bytes by id byte; the content hash is real.
fn bytes(n: u8) -> Vec<u8> {
    format!("# attachment {n}\n\nline\n").into_bytes()
}

fn attachment(n: u8, media: MediaType, kind: AttachmentKind, origin: Origin) -> Attachment {
    let b = bytes(n);
    Attachment {
        id: id(n),
        name: format!("file {n}: \"x\" é.md").into(),
        lines: matches!(media, MediaType::Markdown).then_some(3),
        media,
        size: b.len() as u64,
        hash: ContentHash(Sha256::digest(&b).into()),
        kind,
        origin,
        by: ActorRef::Agent(0),
        at: T1,
    }
}

fn approval(n: u8) -> Approval {
    Approval {
        by: Approver::Human,
        via: Via::Ui,
        quote: Some("ship it: \"yes\"".into()),
        at: T1,
        hash: ContentHash([n; 32]),
    }
}

fn note(n: u8, sent: Option<SubmissionId>) -> Note {
    Note {
        id: id(n),
        target: Some(id(1)),
        number: u16::from(n),
        lines: LineRange { start: 3, end: 7 },
        quote: None,
        body: "Is this right?\n- yes".into(),
        author: ActorRef::Human,
        at: T1,
        sent,
    }
}

fn ev(item: &mut Item, key: &str, actor: ActorRef, op: Op) {
    let fp = item.history.len() as u64 * 0x0101_0101;
    // Every written channel reaches the golden `history.jsonl` (R4.12).
    let channel = match actor {
        ActorRef::System => Channel::System,
        ActorRef::Human if item.history.len().is_multiple_of(2) => Channel::Ui,
        ActorRef::Human => Channel::CliHuman,
        ActorRef::Agent(_) => Channel::CliTerminal,
    };
    item.history
        .append(T1, actor, channel, parse_idem_key(key).unwrap(), fp, op);
}

/// The fixture before its second save: one note not yet deleted, assignment 0 still
/// running, thread 1 still open, a shorter history.
#[allow(clippy::too_many_lines)]
fn first() -> Item {
    let docs = DocKind::ALL.map(|k| {
        let (n, gate) = match k {
            DocKind::Requirements => (1, DocGate::Approved),
            DocKind::Design => (2, DocGate::PendingReview),
            DocKind::Tasks => (3, DocGate::ChangesRequested),
            DocKind::TestCases => return DocState::default(),
        };
        DocState {
            gate,
            current: Some(id(n)),
            submitted_at: Some(T1),
            approval: (k == DocKind::Requirements).then(|| approval(n)),
            changes_on: (k == DocKind::Tasks).then(|| id(n)),
            cases: None,
            outdated: None,
        }
    });
    let image = Origin::Post {
        thread: id(1),
        post: id(2),
    };
    let mut item = Item {
        priority: None,
        size: None,
        category: None,
        id: id(0xd4),
        ty: ItemType::Spec,
        status: Status::Pr,
        status_since: T1,
        title: " Agents declare: when a thread needs the human # \"null\" ".into(),
        description: "## Goal\n\nDescription markdown, verbatim to EOF.\n---\nnot: frontmatter\n"
            .into(),
        project: parse_project_key("github:alice/claude-marketplace").unwrap(),
        repo: parse_repo_key("github:alice/claude-marketplace").unwrap(),
        agent: Some(parse_agent_name("claude").unwrap()),
        model: Some(parse_model_name("claude-opus-5-5").unwrap()),
        effort: Some(Effort::Medium),
        assignee: Assignee::Agent(0),
        deps: vec![
            Dependency {
                target: id(0x10),
                until: Until::Start,
                added_at: T1,
            },
            Dependency {
                target: id(0x11),
                until: Until::Merge,
                added_at: Millis(-1),
            },
        ],
        skips: Skips::NONE.with(Stage::Qa),
        auto_approve: Some(
            DocSet::NONE
                .with(DocKind::Requirements)
                .with(DocKind::Tasks),
        ),
        auto_merge: Some(true),
        needs_qa: None,
        spike: None,
        docs: Some(Box::new(docs)),
        branch: Some("alice/spec-x".into()),
        head: Some(sha(0x9f)),
        review: ReviewState {
            rounds: vec![
                ReviewRound {
                    n: 1,
                    from: None,
                    to: sha(1),
                    report: Some(id(5)),
                    reviewer: Some(ActorRef::Agent(1)),
                    verdict: Some(Verdict::ChangesRequested),
                    findings: None,
                },
                ReviewRound {
                    n: 2,
                    from: Some(sha(1)),
                    to: sha(2),
                    report: None,
                    reviewer: Some(ActorRef::Agent(1)),
                    verdict: None,
                    findings: None,
                },
            ],
            rejections: 1,
            overrides: 1,
            held_since: Some(T1),
            last_reviewed: Some(sha(1)),
        },
        qa: QaState {
            phase: QaPhase::Execution,
            case_author: Some(ActorRef::Agent(0)),
            cases: Some(id(6)),
            case_review: Some((ActorRef::Agent(1), Verdict::Pass)),
            runs: vec![RunReport {
                attachment: id(7),
                by: ActorRef::Agent(1),
                head: sha(2),
                at: T1,
                cases: Box::new([
                    CaseResult {
                        case: "docs/test-cases/feature/a.md".into(),
                        outcome: CaseOutcome::Fail(FailClass::Env),
                        waiver: Some(Waiver {
                            reason: "flaky runner".into(),
                            follow_up: id(0x12),
                        }),
                    },
                    CaseResult {
                        case: "docs/test-cases/product/b.md".into(),
                        outcome: CaseOutcome::Pass,
                        waiver: None,
                    },
                ]),
            }],
            rejections: 2,
            overrides: 0,
            held_since: None,
            case_reviews: Vec::new(),
        },
        pr: Some(PrState {
            number: 12,
            head: sha(2),
            ci: Ci::Red(RedCause::Flake),
            ci_at: T1,
            conflict: false,
            verdict: PrVerdict::Approved,
            verdict_at: Some(T1),
            permission: Some(T1),
            merged: None,
            closed_at: None,
            cleanup_done: false,
            checks: None,
            run_url: None,
            verdict_head: None,
            merge_request: None,
            merge_refused: None,
        }),
        assignments: vec![
            AssignmentRecord {
                dispatch: parse_dispatch_id("ctx_90fa7b91e66a").unwrap(),
                task: parse_task_id("task_1c3106905ce2").unwrap(),
                worktree: "/tmp/wt 1".into(),
                actor: 0,
                started: T1,
                end: None,
                last_pushed: Some(sha(1)),
                pause: Some(Pause {
                    at: T1,
                    sha: Some(sha(1)),
                    note: Some("brb\n".into()),
                }),
                worktree_fate: None,
                machine: None,
            },
            AssignmentRecord {
                dispatch: parse_dispatch_id("ctx_aaaaaaaaaaaa").unwrap(),
                task: parse_task_id("task_bbbbbbbbbbbb").unwrap(),
                worktree: "wt".into(),
                actor: 2,
                started: T1,
                end: Some(AssignmentEnd {
                    at: T1,
                    reason: EndReason::Superseded,
                    cause: None,
                }),
                last_pushed: None,
                pause: None,
                worktree_fate: Some(WorktreeFate::Removed),
                machine: None,
            },
        ],
        attachments: vec![
            attachment(
                1,
                MediaType::Markdown,
                AttachmentKind::SpecDoc(DocKind::Requirements),
                Origin::Item,
            ),
            attachment(
                2,
                MediaType::Markdown,
                AttachmentKind::SpecDoc(DocKind::Design),
                Origin::Item,
            ),
            attachment(
                3,
                MediaType::Markdown,
                AttachmentKind::SpecDoc(DocKind::Tasks),
                Origin::Item,
            ),
            attachment(4, MediaType::Png, AttachmentKind::Image, image),
            attachment(
                5,
                MediaType::Markdown,
                AttachmentKind::ReviewReport(1),
                Origin::Item,
            ),
            attachment(
                6,
                MediaType::Markdown,
                AttachmentKind::QaCases,
                Origin::Item,
            ),
            attachment(
                7,
                MediaType::Other("application/pdf".into()),
                AttachmentKind::QaRun,
                Origin::Item,
            ),
        ],
        threads: vec![
            Thread {
                id: id(2),
                opened_by: ActorRef::Human,
                at: T1,
                state: ThreadState::Resolved {
                    by: ActorRef::Agent(2),
                    at: T1,
                    note: None,
                },
                posts: vec![Post {
                    id: id(3),
                    author: ActorRef::Human,
                    at: T1,
                    body: String::new().into(),
                    needs_reply: false,
                    images: Box::new([]),
                    cites: Box::new([]),
                }],
                title: None,
            },
            Thread {
                id: id(1),
                opened_by: ActorRef::Agent(0),
                at: T1,
                state: ThreadState::Open,
                posts: vec![
                    Post {
                        id: id(1),
                        author: ActorRef::Agent(0),
                        at: T1,
                        body: "Which way?".into(),
                        needs_reply: true,
                        images: Box::new([]),
                        cites: Box::new([id(0x10)]),
                    },
                    Post {
                        id: id(2),
                        author: ActorRef::Human,
                        at: T1,
                        body: "This one: see image".into(),
                        needs_reply: false,
                        images: Box::new([id(4)]),
                        cites: Box::new([]),
                    },
                ],
                title: None,
            },
        ],
        notes: vec![note(1, Some(id(1))), note(2, None), note(3, None)],
        submissions: vec![Submission {
            id: id(1),
            by: ActorRef::Human,
            at: T1,
            target: Some(id(1)),
            notes: Box::new([id(1)]),
        }],
        actors: vec![
            agent("term_8ca9cfc5-1b2c", false),
            agent("term_77bb", false),
            agent("term_77aa", true),
        ],
        created_by: ActorRef::Human,
        human_go: true,
        relates_to: Box::new([id(0x13)]),
        outcome: Some(Outcome::Superseded(id(0x14))),
        history: History::new(),
        start_request: None,
        dag: None,
    };
    ev(
        &mut item,
        "create-1",
        ActorRef::Human,
        Op::Created {
            status: Status::Draft,
            quote: None,
        },
    );
    ev(
        &mut item,
        "open-2",
        ActorRef::Human,
        Op::ThreadOpened {
            thread: id(2),
            post: id(3),
        },
    );
    ev(
        &mut item,
        "open-1",
        ActorRef::Agent(0),
        Op::ThreadOpened {
            thread: id(1),
            post: id(1),
        },
    );
    ev(
        &mut item,
        "start-1",
        ActorRef::Agent(2),
        Op::AssignmentStarted { index: 0 },
    );
    ev(
        &mut item,
        "run-1",
        ActorRef::Agent(1),
        Op::QaRun { index: 0 },
    );
    item
}

/// `first()` after the second save: note 3 deleted, assignment 0 ended with a kept
/// worktree, thread 1 resolved, history grown (waiver, note deletion, LWW).
fn second() -> Item {
    let mut item = first();
    let gone = item.notes.pop().unwrap();
    let a = &mut item.assignments[0];
    a.end = Some(AssignmentEnd {
        at: T2,
        reason: EndReason::Failed,
        cause: Some("boom".into()),
    });
    a.worktree_fate = Some(WorktreeFate::Kept("dirty tree".into()));
    item.threads[1].state = ThreadState::Resolved {
        by: ActorRef::Human,
        at: T2,
        note: Some("settled: \"a\"".into()),
    };
    item.threads[1].posts.push(Post {
        id: id(4),
        author: ActorRef::Agent(0),
        at: T2,
        body: "ok".into(),
        needs_reply: false,
        images: Box::new([]),
        cites: Box::new([]),
    });
    item.title = "Agents declare: when a thread needs the human".into();
    ev(
        &mut item,
        "waive-1",
        ActorRef::Human,
        Op::Waiver {
            run: 0,
            case: 0,
            previous: None,
        },
    );
    ev(
        &mut item,
        "del-3",
        ActorRef::Human,
        Op::NoteDeleted(Box::new(gone)),
    );
    let lww = Op::Lww(Box::new(LwwLoss {
        won_at: T2,
        lost_at: T1,
        item_md: "---\nid: it_3f9a01c2d4\n---\n".into(),
        state: "{}\n".into(),
        fields: None,
        lost_on: None,
        won_on: None,
    }));
    ev(&mut item, "lww-00112233445566aa", ActorRef::System, lww);
    item
}

/// Stages every attachment's bytes under `staging/<sha256 hex>`.
fn stage(staging: &Path, item: &Item) {
    fs::create_dir_all(staging).unwrap();
    for a in &item.attachments {
        let hex = a
            .hash
            .0
            .iter()
            .fold(String::new(), |s, b| s + &format!("{b:02x}"));
        fs::write(staging.join(hex), bytes(a.id.raw()[4])).unwrap();
    }
}

/// Writes the fixture into `dir` with the two saves the golden records.
fn write_golden(s: &Scratch, dir: &Path) -> Persisted {
    let staging = s.root.join("staging");
    let mut buf = Vec::new();
    let mut p = Persisted::default();
    fs::create_dir_all(dir).unwrap();
    stage(&staging, &first());
    save_dir(dir, &first(), &mut p, &staging, T1, &mut buf, None).unwrap();
    save_dir(dir, &second(), &mut p, &staging, T2, &mut buf, None).unwrap();
    p
}

/// Sorted (relative path, bytes) of every file under `dir`.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn mtimes(dir: &Path) -> Vec<(String, SystemTime)> {
    files(dir)
        .into_iter()
        .map(|(rel, _)| {
            let m = fs::metadata(dir.join(&rel)).unwrap().modified().unwrap();
            (rel, m)
        })
        .collect()
}

fn copy_dir(from: &Path, to: &Path) {
    for (rel, b) in files(from) {
        let p = to.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b).unwrap();
    }
}

#[test]
fn render_matches_golden_bytes() {
    let s = Scratch::new();
    let dir = s.root.join("it");
    write_golden(&s, &dir);
    if std::env::var_os("PERNIX_BLESS").is_some() {
        let _ = fs::remove_dir_all(GOLDEN);
        copy_dir(&dir, Path::new(GOLDEN));
    }
    let (got, want) = (files(&dir), files(Path::new(GOLDEN)));
    let names = |v: &[(String, Vec<u8>)]| v.iter().map(|f| f.0.clone()).collect::<Vec<_>>();
    assert_eq!(names(&got), names(&want));
    for ((path, g), (_, w)) in got.iter().zip(&want) {
        assert!(
            g == w,
            "{path} differs:\n--- got\n{}\n--- want\n{}",
            String::from_utf8_lossy(g),
            String::from_utf8_lossy(w)
        );
    }
}

#[test]
fn golden_loads_to_fixture_and_resave_changes_nothing() {
    let s = Scratch::new();
    let dir = s.root.join("it");
    copy_dir(Path::new(GOLDEN), &dir);
    let mut buf = Vec::new();
    let (item, mut p) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!(item, second());
    let (before, times) = (files(&dir), mtimes(&dir));
    let staging = s.root.join("staging");
    let t = save_dir(&dir, &item, &mut p, &staging, Millis(9), &mut buf, None).unwrap();
    assert!(t.paths.is_empty(), "{:?}", t.paths);
    assert_eq!(files(&dir), before);
    assert_eq!(mtimes(&dir), times);
}

#[test]
fn cached_persisted_matches_a_fresh_load() {
    let s = Scratch::new();
    let dir = s.root.join("it");
    let mut p = write_golden(&s, &dir);
    let mut buf = Vec::new();
    let staging = s.root.join("staging");
    let t = save_dir(&dir, &second(), &mut p, &staging, Millis(9), &mut buf, None).unwrap();
    assert!(t.paths.is_empty(), "{:?}", t.paths);
}

/// R2.3: titles with `:`, `#`, quotes, spaces, non-ASCII and YAML keywords round-trip.
#[test]
fn adversarial_titles_round_trip() {
    let titles = [
        "null",
        "true",
        "no",
        "~",
        "Yes",
        "a: b",
        "# heading",
        "x #y",
        "\"quoted\"",
        "'single'",
        " lead",
        "trail ",
        "  both  ",
        "é漢字 🚀",
        "back\\slash",
        "tab\tin",
        "nl\nin",
        "ctl\u{1}",
        "-dash",
        "[list]",
        "{map}",
        "a,b",
        "key:",
        "@at",
        "*star",
        "&amp",
        "!bang",
        "%pct",
    ];
    let s = Scratch::new();
    let staging = s.root.join("staging");
    stage(&staging, &first());
    let mut buf = Vec::new();
    for (i, t) in titles.iter().enumerate() {
        let dir = s.root.join(format!("t{i}"));
        fs::create_dir_all(&dir).unwrap();
        let mut item = second();
        item.title = (*t).into();
        let mut p = Persisted::default();
        save_dir(&dir, &item, &mut p, &staging, T1, &mut buf, None).unwrap();
        stage(&staging, &item);
        let (got, mut p2) = load_dir(&dir, &mut buf).unwrap();
        assert_eq!(got.title, item.title, "{t:?}");
        assert_eq!(got, item, "{t:?}");
        let t2 = save_dir(&dir, &got, &mut p2, &staging, T2, &mut buf, None).unwrap();
        assert!(t2.paths.is_empty(), "{t:?}");
    }
}

/// F4: open line `title` round-trips; a control char in it is `Corrupt` (api-gaps-2 R1).
#[test]
fn thread_title_round_trips_and_control_char_is_corrupt() {
    let s = Scratch::new();
    let staging = s.root.join("staging");
    stage(&staging, &first());
    let mut buf = Vec::new();
    let dir = s.root.join("it");
    fs::create_dir_all(&dir).unwrap();
    let mut item = second();
    item.threads[0].title = Some("Retry budget for flaky CI".into());
    let mut p = Persisted::default();
    save_dir(&dir, &item, &mut p, &staging, T1, &mut buf, None).unwrap();
    stage(&staging, &item);
    let file = dir.join(format!("threads/{}.jsonl", item.threads[0].id));
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.lines()
            .next()
            .unwrap()
            .ends_with(r#","title":"Retry budget for flaky CI"}"#),
        "{text}"
    );
    let (got, mut p2) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!(got, item);
    let t2 = save_dir(&dir, &got, &mut p2, &staging, T2, &mut buf, None).unwrap();
    assert!(t2.paths.is_empty(), "{:?}", t2.paths);
    let bad = text.replacen("Retry budget", "Retry\\u0007budget", 1);
    fs::write(&file, &bad).unwrap();
    let (path, line, reason) = corrupt_of(&dir);
    assert_eq!((path, line), (file.clone(), 1));
    assert_eq!(
        reason,
        Corruption::Value(TextError::Shape {
            field: TextField::Title
        })
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), bad);
}

/// F5: round line `findings` sits between `verdict` and `w` and round-trips; a round
/// without it writes today's bytes (api-gaps-2 R3).
#[test]
fn review_findings_round_trip() {
    let s = Scratch::new();
    let staging = s.root.join("staging");
    stage(&staging, &first());
    let mut buf = Vec::new();
    let dir = s.root.join("it");
    fs::create_dir_all(&dir).unwrap();
    let mut item = second();
    item.review.rounds[0].findings = Some(3);
    let mut p = Persisted::default();
    save_dir(&dir, &item, &mut p, &staging, T1, &mut buf, None).unwrap();
    stage(&staging, &item);
    let text = fs::read_to_string(dir.join("reviews.jsonl")).unwrap();
    let round = |n: u8| {
        let head = format!(r#"{{"n":{n},"#);
        text.lines().find(|l| l.starts_with(&head)).unwrap()
    };
    assert!(
        round(1).contains(r#""verdict":"changes-requested","findings":3,"w":"#),
        "{text}"
    );
    assert!(!round(2).contains("findings"), "{text}");
    let (got, mut p2) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!(got, item);
    let t2 = save_dir(&dir, &got, &mut p2, &staging, T2, &mut buf, None).unwrap();
    assert!(t2.paths.is_empty(), "{:?}", t2.paths);
}

/// F6: `caseReviews` after `caseReview` (design "Data Models" example) round-trips; empty
/// renders today's bytes (golden has no key) (api-gaps-2 R5).
#[test]
fn state_json_case_reviews_round_trip() {
    let golden = fs::read_to_string(Path::new(GOLDEN).join("state.json")).unwrap();
    assert!(!golden.contains("caseReviews"), "{golden}");
    let s = Scratch::new();
    let dir = s.root.join("it");
    let mut p = write_golden(&s, &dir);
    let mut item = second();
    item.qa.case_reviews = vec![
        CaseReview {
            case: "docs/test-cases/feature/login.md".into(),
            verdict: Verdict::ChangesRequested,
            note: Some("Step 3 has no expected result".into()),
        },
        CaseReview {
            case: "docs/test-cases/product/a.md".into(),
            verdict: Verdict::Pass,
            note: None,
        },
    ];
    let (mut buf, staging) = (Vec::new(), s.root.join("staging"));
    save_dir(&dir, &item, &mut p, &staging, T2, &mut buf, None).unwrap();
    let got = fs::read_to_string(dir.join("state.json")).unwrap();
    let want = r#"      "pass"
    ],
    "caseReviews": [
      {
        "case": "docs/test-cases/feature/login.md",
        "verdict": "changes-requested",
        "note": "Step 3 has no expected result"
      },
      {
        "case": "docs/test-cases/product/a.md",
        "verdict": "pass"
      }
    ],
    "rejections": 2,"#;
    assert!(got.contains(want), "{got}");
    let (back, mut p2) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!(back, item);
    let t2 = save_dir(&dir, &back, &mut p2, &staging, T2, &mut buf, None).unwrap();
    assert!(t2.paths.is_empty(), "{:?}", t2.paths);
    // Back to empty: today's bytes.
    save_dir(&dir, &second(), &mut p2, &staging, T2, &mut buf, None).unwrap();
    let got = fs::read_to_string(dir.join("state.json")).unwrap();
    assert_eq!(got, golden);
}

fn corrupt_of(dir: &Path) -> (PathBuf, u32, Corruption) {
    match load_dir(dir, &mut Vec::new()) {
        Err(StoreError::Corrupt { path, line, reason }) => (path, line, reason),
        other => panic!("expected Corrupt, got {other:?}"),
    }
}

/// R2.6, R3.6: unknown keys and CRLF fail with the 1-based line; the file is untouched.
#[test]
fn unknown_key_and_crlf_are_corrupt_with_line() {
    let s = Scratch::new();
    let edit = |name: &str, file: &str, f: &dyn Fn(&str) -> String| {
        let dir = s.root.join(name);
        copy_dir(Path::new(GOLDEN), &dir);
        let p = dir.join(file);
        let text = f(&fs::read_to_string(&p).unwrap());
        fs::write(&p, &text).unwrap();
        let got = corrupt_of(&dir);
        assert_eq!(fs::read_to_string(&p).unwrap(), text);
        assert_eq!(got.0, p);
        got
    };
    let (_, line, reason) = edit("key", "item.md", &|t| {
        t.replacen("type: ", "color: red\ntype: ", 1)
    });
    assert_eq!(
        (line, reason),
        (3, Corruption::Frontmatter(FmError::UnknownKey))
    );
    let (_, line, reason) = edit("crlf", "item.md", &|t| {
        t.replacen("status: pr\n", "status: pr\r\n", 1)
    });
    assert_eq!(
        (line, reason),
        (4, Corruption::Frontmatter(FmError::BadByte))
    );
    let (_, line, reason) = edit("jkey", "assignments.jsonl", &|t| {
        let mut l: Vec<String> = t.lines().map(str::to_owned).collect();
        l[1] = l[1].replacen("{", "{\"x\":1,", 1);
        l.join("\n") + "\n"
    });
    assert_eq!((line, reason), (2, Corruption::Json));
    let (_, line, reason) = edit("jcrlf", "history.jsonl", &|t| {
        t.replacen('\n', "\r\n", 2).replacen("\r\n", "\n", 1)
    });
    assert_eq!((line, reason), (2, Corruption::Json));
}

/// R12.1, R12.3, D9: a terminal save writes `seal` last; the next save writes nothing.
#[test]
fn terminal_save_seals_then_refuses() {
    let s = Scratch::new();
    let dir = s.root.join("it");
    let mut p = write_golden(&s, &dir);
    let mut item = second();
    item.status = Status::Done;
    let mut buf = Vec::new();
    let staging = s.root.join("staging");
    let t = save_dir(&dir, &item, &mut p, &staging, T2, &mut buf, None).unwrap();
    assert_eq!(t.paths.last(), Some(&dir.join("seal")));
    let seal = fs::read_to_string(dir.join("seal")).unwrap();
    assert!(seal.starts_with("sha256:") && seal.len() == 72, "{seal:?}");
    let before = files(&dir);
    item.title = "changed".into();
    let r = save_dir(&dir, &item, &mut p, &staging, T2, &mut buf, None);
    assert!(
        matches!(r, Err(StoreError::Sealed { item: i }) if i == item.id),
        "{r:?}"
    );
    assert_eq!(files(&dir), before);
    assert_eq!(load_dir(&dir, &mut buf).unwrap().0.status, Status::Done);
}

/// F1a-b: `checks` after `ciAt`, `runUrl` after `checks`; both absent when `None` (golden).
#[test]
fn state_json_pr_checks_and_run_url() {
    let golden = fs::read_to_string(Path::new(GOLDEN).join("state.json")).unwrap();
    assert!(!golden.contains("\"checks\"") && !golden.contains("\"runUrl\""));
    let s = Scratch::new();
    let dir = s.root.join("it");
    let mut p = write_golden(&s, &dir);
    let mut item = second();
    let pr = item.pr.as_mut().unwrap();
    pr.checks = Some(
        [
            Check {
                name: "build · linux".into(),
                state: CheckState::Fail,
                url: Some("https://github.com/o/r/actions/runs/7/job/9".into()),
                at: T1,
            },
            Check {
                name: "lint".into(),
                state: CheckState::Running,
                url: None,
                at: T2,
            },
        ]
        .into(),
    );
    pr.run_url = Some("https://github.com/o/r/actions/runs/7".into());
    let (mut buf, staging) = (Vec::new(), s.root.join("staging"));
    save_dir(&dir, &item, &mut p, &staging, T2, &mut buf, None).unwrap();
    let got = fs::read_to_string(dir.join("state.json")).unwrap();
    let want = r#"    "ciAt": "2025-11-17T08:40:02.113Z",
    "checks": [
      {
        "name": "build · linux",
        "state": "fail",
        "url": "https://github.com/o/r/actions/runs/7/job/9",
        "at": "2025-11-17T08:40:02.113Z"
      },
      {
        "name": "lint",
        "state": "running",
        "at": "2025-11-17T09:40:02.113Z"
      }
    ],
    "runUrl": "https://github.com/o/r/actions/runs/7",
    "conflict": false,"#;
    assert!(got.contains(want), "{got}");
    assert_eq!(load_dir(&dir, &mut buf).unwrap().0, item);
    // Back to `None`: both keys gone again.
    save_dir(&dir, &second(), &mut p, &staging, T2, &mut buf, None).unwrap();
    let got = fs::read_to_string(dir.join("state.json")).unwrap();
    assert!(
        !got.contains("\"checks\"") && !got.contains("\"runUrl\""),
        "{got}"
    );
}

/// R12.1: a record keeps the computer that started it; the line holds `m` only when it names one.
#[test]
fn assignment_machine_is_stored_only_when_named() {
    let s = Scratch::new();
    let dir = s.root.join("it");
    let staging = s.root.join("staging");
    let mut item = first();
    item.assignments[0].machine = Some(parse_machine_name("mac-a").unwrap());
    stage(&staging, &item);
    fs::create_dir_all(&dir).unwrap();
    let mut buf = Vec::new();
    let mut p = Persisted::default();
    save_dir(&dir, &item, &mut p, &staging, T1, &mut buf, None).unwrap();
    let lines = fs::read_to_string(dir.join("assignments.jsonl")).unwrap();
    let named: Vec<&str> = lines.lines().filter(|l| l.contains("\"m\":")).collect();
    assert_eq!(named.len(), 1, "{lines}");
    assert!(named[0].contains("\"m\":\"mac-a\""), "{lines}");
    let (back, _) = load_dir(&dir, &mut buf).unwrap();
    assert_eq!(back, item);
}
