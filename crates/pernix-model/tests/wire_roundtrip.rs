//! AM1 / DC5: every response type decodes from `serde_json::Value` and re-encodes to the same bytes.

use std::borrow::Cow;

use pernix_model::error::PreFailure;
use pernix_model::text::{
    parse_agent_name, parse_handle, parse_idem_key, parse_model_name, parse_project_key,
};
use pernix_model::wire::*;
use pernix_model::*;
use serde::Deserialize;
use serde_json::Value;

/// `to_vec` -> `Value` -> `T::deserialize(&value)` -> `to_vec` equals the first bytes.
macro_rules! roundtrip {
    ($ty:ident, $v:expr) => {{
        let v = $v;
        let first = serde_json::to_vec(&v).unwrap();
        let value: Value = serde_json::from_slice(&first).unwrap();
        let back = $ty::deserialize(&value).unwrap();
        assert_eq!(back, v, stringify!($ty));
        assert_eq!(
            String::from_utf8(serde_json::to_vec(&back).unwrap()).unwrap(),
            String::from_utf8(first).unwrap(),
            stringify!($ty)
        );
    }};
}

/// Newline, quote, backslash, tab, control char (`\u0001`), non-ASCII.
const TRICKY: &str = "say \"hi\"\nback\\slash\ttab \u{1} caf\u{e9} \u{1F600}";

fn item() -> ItemId {
    ItemId::from_raw([1, 2, 3, 4, 5])
}
fn att() -> AttachmentId {
    AttachmentId::from_raw([6, 7, 8, 9, 10])
}
fn sha() -> GitSha {
    GitSha::parse(&"ab".repeat(20)).unwrap()
}
fn hash() -> ContentHash {
    ContentHash::parse(&format!("sha256:{}", "cd".repeat(32))).unwrap()
}
fn agent() -> ActorView<'static> {
    ActorView::Agent {
        handle: "term_ab",
        agent: "claude",
        model: Some(TRICKY),
        foreman: true,
    }
}
fn flags() -> FlagSet {
    let mut f = FlagSet::EMPTY;
    f.insert(Flag {
        kind: FlagKind::Blocked,
        reason: FlagReason::Dependency {
            target: item(),
            until: Until::Merge,
            abandoned: false,
        },
        raised_at: Millis(3),
    });
    f.insert(Flag {
        kind: FlagKind::Paused,
        reason: FlagReason::Paused,
        raised_at: Millis(4),
    });
    f
}
fn op() -> Op {
    Op::Created {
        status: Status::Planned,
        quote: Some(TRICKY.into()),
    }
}
fn rule_error() -> RuleError {
    RuleError::Preconditions(PreconditionReport {
        row: RowId::T4,
        checked: PreSet::of(Pre::AssigneeResolved).with(Pre::Capacity),
        failed: PreSet::of(Pre::AssigneeResolved),
        primary: PreFailure::AssigneeRequired,
    })
}
fn event_view<'a>(op: &'a Op) -> EventView<'a> {
    EventView {
        id: EventId {
            item: item(),
            key: "k-1",
            group: 2,
        },
        pos: 9,
        boot: u64::MAX,
        at: Millis(5),
        actor: agent(),
        channel: Channel::CliTerminal,
        kind: EventKind::Created,
        summary: TRICKY.into(),
        detail: EventDetail::ChangesRequested {
            op: Cow::Borrowed(op),
            attachment: Some(att()),
            file: "design.md".into(),
            submission: SubmissionId::from_raw([1, 1, 1, 1, 1]),
            notes: 2,
            read: "pernix item notes x design.md".into(),
        },
        thread: None,
    }
}
fn note_view() -> NoteView<'static> {
    NoteView {
        id: NoteId::from_raw([2, 2, 2, 2, 2]),
        number: 1,
        file: "design.md",
        target: Some(att()),
        lines: LineRange { start: 3, end: 7 },
        excerpt: TRICKY,
        quote: Some(TRICKY),
        author: ActorView::Human,
        at: Millis(6),
        body: TRICKY,
        body_html: "<p>x</p>",
        state: NoteState::Sent,
        submission: None,
    }
}

#[allow(clippy::too_many_lines)] // one literal per field of the largest view
fn item_view<'a>(
    op: &'a Op,
    err: &'a RuleError,
    docs: &'a [DocState; 4],
    cases: &'a [CaseResult],
) -> ItemView<'a> {
    let moves = std::array::from_fn(|i| MoveView {
        to: Status::Qa,
        verdict: match i {
            0 => MoveVerdictView::Rejected {
                error: Cow::Borrowed(err),
                needs: Needs {
                    reason: true,
                    ..Needs::default()
                },
            },
            1 => MoveVerdictView::Allowed {
                needs: Needs {
                    assignee: Some(true),
                    ..Needs::default()
                },
            },
            _ => MoveVerdictView::Unreachable,
        },
    });
    ItemView {
        priority: None,
        size: None,
        category: None,
        waits: None,
        standing: None,
        missing_experts: None,
        id: item(),
        ty: ItemType::Spec,
        status: Status::InProgress,
        status_since: Millis(1),
        title: TRICKY,
        description: TRICKY,
        description_html: "<p>a &amp; b</p>",
        project: "p",
        repo: "r",
        login: "octo",
        agent: Some("claude"),
        model: None,
        effort: Some(Effort::High),
        assignee: AssigneeView::Agent {
            handle: "term_ab",
            agent: "claude",
            model: Some("m"),
        },
        deps: Cow::Owned(vec![Dependency {
            target: item(),
            until: Until::Implement,
            added_at: Millis(2),
        }]),
        skips: Skips::NONE.with(Stage::Qa),
        auto_approve: DocSet::NONE.with(DocKind::Design),
        auto_merge: true,
        docs: Some(Cow::Borrowed(docs)),
        branch: Some("feat/x"),
        head: Some(sha()),
        review: ReviewView {
            rounds: vec![RoundView {
                n: 1,
                from: None,
                to: sha(),
                report: Some(att()),
                reviewer: Some(agent()),
                verdict: Some(Verdict::ChangesRequested),
                findings: Some(3),
            }],
            rejections: 1,
            overrides: 0,
            held_since: None,
            last_reviewed: Some(sha()),
            cap: Some(3),
        },
        qa: QaView {
            phase: QaPhase::Execution,
            case_author: Some(ActorView::System),
            cases: Some(att()),
            case_reviewer: None,
            case_verdict: Some(Verdict::Pass),
            runs: vec![RunView {
                attachment: att(),
                by: agent(),
                head: sha(),
                at: Millis(3),
                cases: Cow::Borrowed(cases),
            }],
            rejections: 0,
            overrides: 1,
            held_since: Some(Millis(4)),
            cap: Some(3),
            case_reviews: Cow::Owned(vec![CaseReview {
                case: "docs/test-cases/a.md".into(),
                verdict: Verdict::ChangesRequested,
                note: Some(TRICKY.into()),
            }]),
        },
        pr: Some(Cow::Owned(PrState {
            number: 12,
            head: sha(),
            ci: Ci::Red(RedCause::Flake),
            ci_at: Millis(5),
            conflict: false,
            verdict: PrVerdict::Approved,
            verdict_at: Some(Millis(6)),
            permission: None,
            merged: None,
            closed_at: None,
            cleanup_done: false,
            checks: None,
            run_url: None,
            verdict_head: None,
            merge_request: None,
            merge_refused: None,
        })),
        assignments: vec![AssignmentView {
            dispatch: text::parse_dispatch_id("ctx_0123456789ab").unwrap(),
            task: text::parse_task_id("task_0123456789ab").unwrap(),
            worktree: "/w/x",
            actor: agent(),
            started: Millis(1),
            end: Some(Cow::Owned(AssignmentEnd {
                at: Millis(2),
                reason: EndReason::Failed,
                cause: Some(TRICKY.into()),
            })),
            last_pushed: Some(sha()),
            pause: Some(Cow::Owned(Pause {
                at: Millis(3),
                sha: None,
                note: Some("n".into()),
            })),
            worktree_fate: Some(Cow::Owned(WorktreeFate::Kept("/w/k".into()))),
            liveness: Some(LivenessView {
                state: LivenessState::Blocked,
                since: Millis(5),
                heartbeat: Some(Millis(4)),
                observed_age_ms: None,
            }),
            pushed_at: None,
        }],
        attachments: vec![AttachmentView {
            id: att(),
            name: TRICKY,
            media: Cow::Owned(MediaType::Other("text/plain".into())),
            size: 10,
            hash: hash(),
            lines: Some(2),
            kind: AttachmentKind::SpecDoc(DocKind::Tasks),
            origin: Origin::Post {
                thread: ThreadId::from_raw([3, 3, 3, 3, 3]),
                post: PostId::from_raw([4, 4, 4, 4, 4]),
            },
            by: ActorView::Human,
            at: Millis(7),
        }],
        threads: vec![ThreadView {
            id: ThreadId::from_raw([3, 3, 3, 3, 3]),
            opened_by: ActorView::Human,
            at: Millis(8),
            state: ThreadStateView::Resolved {
                by: agent(),
                at: Millis(9),
                note: Some(TRICKY),
            },
            posts: vec![PostView {
                id: PostId::from_raw([4, 4, 4, 4, 4]),
                author: agent(),
                at: Millis(9),
                body: TRICKY,
                body_html: "<p>x</p>",
                needs_reply: true,
                images: Cow::Owned(vec![att()]),
                cites: Cow::Owned(vec![item()]),
                unread: Some(true),
            }],
            title: Some(TRICKY),
            unread: Some(false),
        }],
        notes: vec![note_view()],
        submissions: vec![SubmissionView {
            id: SubmissionId::from_raw([1, 1, 1, 1, 1]),
            by: ActorView::Human,
            at: Millis(10),
            target: Some(att()),
            notes: Cow::Owned(vec![NoteId::from_raw([2, 2, 2, 2, 2])]),
        }],
        actors: vec![ActorView::Human, agent()],
        created_by: ActorView::Human,
        human_go: true,
        relates_to: Cow::Owned(vec![item()]),
        outcome: Some(Outcome::Superseded(item())),
        history: vec![HistoryView {
            id: EventId {
                item: item(),
                key: "k-1",
                group: 0,
            },
            at: Millis(1),
            actor: ActorView::System,
            channel: Channel::Ui,
            op: Cow::Borrowed(op),
        }],
        moves,
        flags: flags(),
        seal: SealView::Mismatch,
        writable: false,
        locks: None,
        pr_url: None,
        tampered: None,
        start_request: Some(StartRequestView {
            by: ActorView::Human,
            at: Millis(6),
            restart: true,
        }),
        dag: None,
        auto_merge_setting: None,
        auto_approve_setting: None,
        needs_qa: None,
        spike: None,
        merge_waiting: None,
        role_agents: None,
    }
}

#[test]
fn small_responses() {
    roundtrip!(
        Health,
        Health {
            app: "pernix",
            version: "0.0.1",
            protocol: 1,
            pid: 7,
            boot: u64::MAX,
            ui: UiState::AddrInUse,
        }
    );
    roundtrip!(
        SessionToken,
        SessionToken {
            url: "http://127.0.0.1:1/#t=x",
            expires_at: Millis(1),
        }
    );
    roundtrip!(Revoked, Revoked { revoked: 3 });
    roundtrip!(
        Rendered,
        Rendered {
            html: TRICKY,
            lines: None,
        }
    );
    roundtrip!(
        Rendered,
        Rendered {
            html: "<p/>",
            lines: Some(4),
        }
    );
    roundtrip!(
        PushPolicy,
        PushPolicy {
            repo: "r",
            push: true,
        }
    );
    let logins: Box<[Box<str>]> = Box::new(["octo".into(), "cat".into()]);
    roundtrip!(
        LoginBound,
        LoginBound {
            repo: "r",
            login: "octo",
            own_logins: Cow::Borrowed(&logins),
            machine: None,
        }
    );
    roundtrip!(
        LoginBound,
        LoginBound {
            repo: "r",
            login: "octo",
            own_logins: Cow::Borrowed(&logins),
            machine: Some("mac-7f3a"),
        }
    );
    roundtrip!(
        OwnLogins,
        OwnLogins {
            own_logins: Cow::Borrowed(&logins),
        }
    );
    roundtrip!(
        Staged,
        Staged {
            hash: hash(),
            size: 1,
            lines: Some(1),
            media: MediaType::Png,
        }
    );
}

#[test]
fn watch_lines() {
    let op = op();
    let th = ThreadId::from_raw([3, 3, 3, 3, 3]);
    let none = serde_json::to_string(&event_view(&op)).unwrap();
    assert!(!none.contains("\"thread\""), "{none}");
    roundtrip!(
        EventView,
        EventView {
            thread: Some(th),
            ..event_view(&op)
        }
    );
    let ident = EventIdent {
        item: item(),
        key: parse_idem_key("k_7a2f-9").unwrap(),
        group: 3,
    };
    roundtrip!(EventIdent, ident);
    let sample = [item(), ItemId::from_raw([9; 5])];
    let states = [
        WatchState::DaemonUnavailable {
            reason: TRICKY.into(),
        },
        WatchState::DaemonOk,
        WatchState::Replaced,
        WatchState::StateReset,
        WatchState::CaughtUp,
        WatchState::Unreadable { item: item() },
        WatchState::ProtocolMismatch { daemon: 2, cli: 1 },
        WatchState::NotVerified {
            reason: "no claim".into(),
        },
        WatchState::Exit {
            signal: "SIGTERM".into(),
        },
        WatchState::Resumed {
            since: Millis(7),
            items: 4,
            threads: 1,
            board: true,
            sample: Cow::Borrowed(&sample),
        },
    ];
    for st in &states {
        roundtrip!(WatchState, st.clone());
        roundtrip!(WatchLine, WatchLine::State { state: st.clone() });
    }
    roundtrip!(
        WatchLine,
        WatchLine::Event {
            event: EventView {
                thread: Some(th),
                ..event_view(&op)
            }
        }
    );
    assert_eq!(
        serde_json::to_string(&WatchLine::State {
            state: WatchState::CaughtUp
        })
        .unwrap(),
        r#"{"type":"state","state":"caught-up"}"#
    );
    roundtrip!(WatchHello, WatchHello { watch: u64::MAX });
    assert_eq!(
        serde_json::to_string(&WatchHello { watch: 0xab }).unwrap(),
        r#"{"watch":"00000000000000ab"}"#
    );
    let idents = [ident];
    roundtrip!(
        WatchAck,
        WatchAck {
            watch: 1,
            events: Cow::Borrowed(&idents),
            caught_up: true,
        }
    );
    roundtrip!(
        WatchAck,
        WatchAck {
            watch: u64::MAX,
            events: Cow::Borrowed(&[]),
            caught_up: false,
        }
    );
}

#[test]
fn item_board_events() {
    let op = op();
    let err = rule_error();
    let docs: [DocState; 4] = [
        DocState {
            gate: DocGate::Approved,
            current: Some(att()),
            submitted_at: Some(Millis(1)),
            approval: Some(Approval {
                by: Approver::Foreman,
                via: Via::Cli,
                quote: Some(TRICKY.into()),
                at: Millis(2),
                hash: hash(),
            }),
            changes_on: None,
            cases: None,
            outdated: None,
        },
        DocState::default(),
        DocState {
            cases: Some(Box::new(["TC1".into(), TRICKY.into()])),
            ..DocState::default()
        },
        DocState::default(),
    ];
    let cases = [CaseResult {
        case: TRICKY.into(),
        outcome: CaseOutcome::Fail(FailClass::Env),
        waiver: Some(Waiver {
            reason: "r".into(),
            follow_up: item(),
        }),
    }];
    roundtrip!(ItemView, item_view(&op, &err, &docs, &cases));
    roundtrip!(
        ItemView,
        ItemView {
            priority: None,
            size: None,
            category: None,
            missing_experts: None,
            locks: Some(Field::ALL.to_vec()),
            pr_url: Some("https://github.com/o/r/pull/12".into()),
            tampered: Some(vec![
                SealPathView {
                    path: TRICKY.into(),
                    change: SealChange::Changed,
                },
                SealPathView {
                    path: "a/b.md".into(),
                    change: SealChange::Removed,
                },
            ]),
            ..item_view(&op, &err, &docs, &cases)
        }
    );
    roundtrip!(
        ItemView,
        ItemView {
            priority: None,
            size: None,
            category: None,
            missing_experts: None,
            locks: Some(vec![]),
            tampered: Some(vec![]),
            ..item_view(&op, &err, &docs, &cases)
        }
    );
    let events = [event_view(&op)];
    roundtrip!(
        Applied,
        Applied {
            item: item(),
            replayed: false,
            events: Cow::Borrowed(&events),
            item_view: Some(item_view(&op, &err, &docs, &cases)),
        }
    );
    roundtrip!(EventView, event_view(&op));
    roundtrip!(
        EventView,
        EventView {
            detail: EventDetail::Op(Cow::Borrowed(&op)),
            ..event_view(&op)
        }
    );
    roundtrip!(
        EventView,
        EventView {
            detail: EventDetail::Report(StoreErrorView {
                code: "parse",
                item: Some(item()),
                path: Some(TRICKY.into()),
            }),
            ..event_view(&op)
        }
    );
    let entry = BoardEntry {
        priority: None,
        size: None,
        category: None,
        id: item(),
        ty: ItemType::Task,
        title: TRICKY,
        status: Status::Pr,
        status_since: Millis(1),
        assignee: AssigneeView::Human,
        agent: None,
        model: Some("m"),
        repo: "r",
        project: "p",
        login: "octo",
        gates: Some([
            DocGate::Draft,
            DocGate::Missing,
            DocGate::Approved,
            DocGate::ChangesRequested,
        ]),
        seal: SealView::Match,
        flags: flags(),
        writable: true,
        error: Some(TRICKY),
        moves: None,
        skips: Some(Skips::NONE.with(Stage::Qa)),
        liveness: Some(LivenessState::Idle),
        outcome: Some(Outcome::Superseded(item())),
        start_agent: Some(StartAgent {
            state: StartAgentState::Started,
            agent: Some(parse_agent_name("claude").unwrap()),
            model: Some(parse_model_name("m").unwrap()),
            effort: Effort::parse("high"),
        }),
        wait: None,
        standing: None,
    };
    let json = serde_json::to_value(&entry).unwrap();
    assert!(json.get("wait").is_none() && json.get("standing").is_none());
    let entry = BoardEntry {
        standing: Some(Standing {
            quiet_since: Some(Millis(3)),
            wait: Some(StandingWait {
                until: Millis(4),
                what: TRICKY.into(),
            }),
            foreman_late: Some(true),
            red: Some(Flag {
                kind: FlagKind::Attention,
                reason: FlagReason::AgentStopped {
                    woken: Some(Millis(5)),
                },
                raised_at: Millis(6),
            }),
            decisions: Some(vec![DocKind::Design]),
        }),
        ..entry
    };
    let moves = item_view(&op, &err, &docs, &cases).moves;
    roundtrip!(
        Board,
        Board {
            entries: vec![
                entry.clone(),
                BoardEntry {
                    priority: None,
                    size: None,
                    category: None,
                    moves: Some(moves),
                    standing: Some(Standing::default()),
                    start_agent: Some(StartAgent {
                        state: StartAgentState::Missing,
                        agent: None,
                        model: None,
                        effort: None,
                    }),
                    ..entry
                },
            ],
            at: Millis(2),
            in_progress: Some(InProgressView { count: 2, limit: 3 }),
            cards_per_column: Some(7),
            message_questions: None,
            pauses: None,
            restart: None,
        }
    );
    roundtrip!(
        Board,
        Board {
            entries: vec![],
            at: Millis(2),
            in_progress: None,
            cards_per_column: None,
            message_questions: None,
            pauses: None,
            restart: None,
        }
    );
    roundtrip!(InProgressView, InProgressView { count: 4, limit: 3 });
    roundtrip!(
        SetLimit,
        SetLimit {
            in_progress_limit: 99
        }
    );
    assert_eq!(
        serde_json::to_string(&SetLimit {
            in_progress_limit: 3
        })
        .unwrap(),
        r#"{"inProgressLimit":3}"#
    );
    roundtrip!(
        Notes,
        Notes {
            attachment: Some(att()),
            file: TRICKY,
            notes: vec![note_view()],
        }
    );
}

#[test]
fn system_status() {
    let logins: Box<[Box<str>]> = Box::new(["octo".into()]);
    let section = SectionAge {
        section: "terminals",
        path: ReadPath::Cli,
        age_ms: Some(1),
    };
    let mr = MethodReason {
        method: "m",
        reason: "r",
    };
    let status = |state| SystemStatus {
        daemon: DaemonInfo {
            version: "0.0.1",
            build: "b",
            uptime_ms: 1,
            ui_addr: "127.0.0.1:1",
            ui: UiState::Ok,
            cli_socket: TRICKY,
            starts_at_login: Some(StartsAtLogin {
                manager: ServiceManager::TaskScheduler,
                crash_restart: true,
            }),
            orca_install_dir: Some("/o"),
            watch_journal: Some(JournalDamage {
                at: Millis(9),
                bytes: 4096,
            }),
            read_marks: Some(JournalDamage {
                at: Millis(10),
                bytes: 7,
            }),
            web: Some(WebState::Embedded),
            host: None,
            listen: Vec::new(),
        },
        orca: OrcaView {
            state,
            last_good_read: Some(2),
            terminals: 3,
            projects: 4,
            sections: [section; 9],
            socket: None,
            terminals_with_items: None,
        },
        sync: SyncView {
            repos_scanned: 1,
            last_push: Some(Millis(1)),
            last_fetch: None,
            commits_waiting: 2,
            own_logins: Cow::Borrowed(&logins),
        },
        repos: vec![
            RepoRow {
                repo: "r",
                name: TRICKY,
                path: "/scratch/clones/r",
                project: Some("p"),
                login: None,
                last_push: None,
                last_fetch: Some(Millis(3)),
                items: 4,
                state: RepoState::PushNeedsCredentials {
                    command: "git push",
                },
                machine: Some("mac-7f3a"),
                ci: None,
            },
            RepoRow {
                repo: "r2",
                name: "n",
                path: "/scratch/clones/r2",
                project: None,
                login: Some("octo"),
                last_push: None,
                last_fetch: None,
                items: 0,
                state: RepoState::InSync,
                machine: None,
                ci: None,
            },
        ],
        projects: Some(vec![
            ProjectRow {
                key: "p",
                name: TRICKY,
            },
            ProjectRow {
                key: "q",
                name: "n",
            },
        ]),
        agents: Some(MatrixStatusView {
            source: MatrixSource::AgentsOnly,
            read_at: Some(Millis(8)),
            reason: Some(Cow::Borrowed(TRICKY)),
        }),
        in_progress: Some(InProgressView { count: 1, limit: 3 }),
        footprint: Some(footprint(
            Some(Slowed {
                rungs: 2,
                since: Millis(5),
            }),
            None,
        )),
    };
    roundtrip!(
        SystemStatus,
        status(OrcaStateView::Degraded {
            app_version: "1.0",
            protocol: Some(2),
            cli: vec![CliRouted {
                method: "m",
                reason: "r",
                floor_s: 5,
            }],
            off: vec![mr],
            partial: vec![PartialList {
                method: "m",
                reason: "partial",
                shown: 4,
                total: Some(9),
            }],
            unread_hosts: Some(2),
            last_read: 6,
        })
    );
    roundtrip!(
        SystemStatus,
        SystemStatus {
            projects: None,
            agents: None,
            in_progress: None,
            footprint: None,
            ..status(OrcaStateView::Unsupported {
                app_version: None,
                reasons: vec![mr],
            })
        }
    );
}

#[test]
fn starts_at_login_wire_shape() {
    for (m, name) in [
        (ServiceManager::Launchd, "launchd"),
        (ServiceManager::TaskScheduler, "task-scheduler"),
        (ServiceManager::RunKey, "run-key"),
        (ServiceManager::Systemd, "systemd"),
    ] {
        let s = StartsAtLogin {
            manager: m,
            crash_restart: false,
        };
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            format!(r#"{{"manager":"{name}","crashRestart":false}}"#)
        );
        roundtrip!(StartsAtLogin, s);
    }
}

#[test]
fn errors() {
    let err = rule_error();
    for detail in [
        ErrorDetail::Rule(Cow::Borrowed(&err)),
        ErrorDetail::Rule(Cow::Owned(RuleError::DependencyCycle {
            path: Box::new([item(), item()]),
        })),
        ErrorDetail::Store(StoreErrorView {
            code: "c",
            item: None,
            path: None,
        }),
        ErrorDetail::NotVerified {
            reason: VerifyReason::InOrcaTerminalWithoutClaim {
                handle: parse_handle("term_ab").ok(),
            },
            data_age_ms: Some(1),
        },
        ErrorDetail::ChannelNotAllowed {
            kind: CmdTag::ApproveDoc,
            channel: Channel::CliHuman,
        },
        ErrorDetail::BadRequest {
            field: "title",
            reason: Some(TRICKY),
        },
        ErrorDetail::BadRequest {
            field: "title",
            reason: None,
        },
        ErrorDetail::NotFound { id: "it_x" },
        ErrorDetail::TooLarge { limit: 9 },
        ErrorDetail::Auth(AuthReason::NoSession),
        ErrorDetail::Unavailable { reason: TRICKY },
    ] {
        roundtrip!(
            Error,
            Error {
                kind: ErrorKind::Rule,
                detail,
                message: TRICKY,
            }
        );
    }
}

/// R6.6: `--json` state and event lines decode straight from text, escapes included; an ack
/// without `caughtUp` decodes as `false`.
#[test]
fn watch_lines_decode_from_str_with_escapes() {
    for st in [
        WatchState::DaemonUnavailable {
            reason: TRICKY.into(),
        },
        WatchState::NotVerified {
            reason: "a \"b\"".into(),
        },
        WatchState::Exit {
            signal: "SIG\tTERM".into(),
        },
    ] {
        let s = serde_json::to_string(&WatchLine::State { state: st.clone() }).unwrap();
        assert_eq!(
            serde_json::from_str::<WatchLine<'_>>(&s).unwrap(),
            WatchLine::State { state: st }
        );
    }
    let op = op();
    // Actor handle/agent/model and the event key keep `&str`: their grammars (text.rs) hold no
    // char JSON escapes, so only the fixture's TRICKY model needs replacing.
    let actor = ActorView::Agent {
        handle: "term_ab",
        agent: "claude",
        model: Some("opus-4.5"),
        foreman: true,
    };
    for ev in [
        EventView {
            actor,
            ..event_view(&op)
        },
        EventView {
            actor,
            detail: EventDetail::Report(StoreErrorView {
                code: "parse",
                item: Some(item()),
                path: Some("C:\\x \"y\"\n".into()),
            }),
            ..event_view(&op)
        },
    ] {
        let s = serde_json::to_string(&WatchLine::Event { event: ev.clone() }).unwrap();
        assert_eq!(
            serde_json::from_str::<WatchLine<'_>>(&s).unwrap(),
            WatchLine::Event { event: ev }
        );
    }
    let a: WatchAck<'_> = serde_json::from_str(r#"{"watch":"01","events":[]}"#).unwrap();
    assert!(!a.caught_up);
    let a: WatchAck<'_> =
        serde_json::from_str(r#"{"watch":"01","events":[],"caughtUp":true}"#).unwrap();
    assert!(a.caught_up);
}

fn checks() -> Box<[Check]> {
    Box::new([
        Check {
            name: TRICKY.into(),
            state: CheckState::Fail,
            url: Some("https://github.com/o/r/actions/runs/7/job/9".into()),
            at: Millis(1),
        },
        Check {
            name: "lint".into(),
            state: CheckState::Running,
            url: None,
            at: Millis(2),
        },
    ])
}

fn absent<T: serde::Serialize>(v: &T, keys: &[&str]) {
    let json = serde_json::to_string(v).unwrap();
    for k in keys {
        assert!(!json.contains(&format!("\"{k}\":")), "{k} in {json}");
    }
}

#[test]
fn api_gaps_responses() {
    roundtrip!(
        SearchHits,
        SearchHits {
            ids: vec![item(), ItemId::from_raw([9, 9, 9, 9, 9])],
            at: Millis(4),
        }
    );
    roundtrip!(
        SearchHits,
        SearchHits {
            ids: vec![],
            at: Millis(0),
        }
    );
    let blob = |size| BlobInfo { size, oid: sha() };
    roundtrip!(
        SealChanges,
        SealChanges {
            item: item(),
            sealed_commit: sha(),
            paths: vec![
                SealPathDiff {
                    path: "item.md".into(),
                    change: SealChange::Changed,
                    text: Some(format!("@@ -1 +1 @@\n-a\n+{TRICKY}\n")),
                    truncated: false,
                    sealed: Some(blob(1)),
                    current: Some(blob(2)),
                },
                SealPathDiff {
                    path: "bin.png".into(),
                    change: SealChange::Added,
                    text: None,
                    truncated: true,
                    sealed: None,
                    current: Some(blob(70_000)),
                },
                SealPathDiff {
                    path: "gone.md".into(),
                    change: SealChange::Removed,
                    text: None,
                    truncated: false,
                    sealed: Some(blob(3)),
                    current: None,
                },
            ],
        }
    );
    roundtrip!(
        Restored,
        Restored {
            item: item(),
            paths: vec![SealPathView {
                path: "attachments/a.md".into(),
                change: SealChange::Added,
            }],
        }
    );
    roundtrip!(ItemPath, ItemPath { path: TRICKY });
    for c in [SealChange::Changed, SealChange::Added, SealChange::Removed] {
        roundtrip!(SealChange, c);
    }
    for c in [CheckState::Pass, CheckState::Fail, CheckState::Running] {
        roundtrip!(CheckState, c);
    }
    assert_eq!(
        serde_json::to_string(&SealChange::Removed).unwrap(),
        "\"removed\""
    );
    assert_eq!(
        serde_json::to_string(&CheckState::Running).unwrap(),
        "\"running\""
    );
}

#[test]
fn api_gaps_model_optional_fields() {
    let pr = PrState {
        number: 1,
        head: sha(),
        ci: Ci::Green,
        ci_at: Millis(1),
        conflict: false,
        verdict: PrVerdict::Pending,
        verdict_at: None,
        permission: None,
        merged: None,
        closed_at: None,
        cleanup_done: false,
        checks: None,
        run_url: None,
        verdict_head: None,
        merge_request: None,
        merge_refused: None,
    };
    absent(
        &pr,
        &[
            "checks",
            "runUrl",
            "verdictHead",
            "mergeRequest",
            "mergeRefused",
        ],
    );
    roundtrip!(
        PrState,
        PrState {
            checks: Some(checks()),
            run_url: Some("https://github.com/o/r/actions/runs/7".into()),
            ..pr.clone()
        }
    );
    let refusal = MergeRefusal {
        at: Millis(4),
        head: sha(),
        message: TRICKY.into(),
    };
    let merge = PrState {
        verdict_head: Some(sha()),
        merge_request: Some(MergeRequest {
            by: ActorRef::Human,
            at: Millis(3),
        }),
        merge_refused: Some(Box::new(refusal.clone())),
        ..pr.clone()
    };
    roundtrip!(PrState, pr);
    let json = serde_json::to_value(&merge).unwrap();
    assert_eq!(json["mergeRequest"]["by"], "human");
    assert_eq!(json["mergeRefused"]["at"], 4);
    roundtrip!(PrState, merge);
    roundtrip!(CommandKind, CommandKind::RequestMerge);
    roundtrip!(
        CommandKind,
        CommandKind::RecordMergeRefused {
            head: sha(),
            message: TRICKY.into(),
        }
    );
    roundtrip!(Op, Op::MergeRequested);
    roundtrip!(Op, Op::MergeRefused(Box::new(refusal)));

    let ci = |checks, run_url| CommandKind::RecordCi {
        head: sha(),
        ci: Ci::Red(RedCause::Own),
        checks,
        run_url,
    };
    absent(&ci(None, None), &["checks", "runUrl"]);
    roundtrip!(CommandKind, ci(None, None));
    roundtrip!(
        CommandKind,
        ci(Some(checks()), Some("https://ci.example/run/1".into()))
    );

    let op_ci = |checks, run_url| Op::PrCi {
        head: sha(),
        ci: Ci::Pending,
        checks,
        run_url,
    };
    absent(&op_ci(None, None), &["checks", "runUrl"]);
    roundtrip!(Op, op_ci(None, None));
    roundtrip!(
        Op,
        op_ci(
            Some(Box::new(checks().into_vec())),
            Some(Box::new("https://ci.example/r".into()))
        )
    );

    let lww = LwwLoss {
        won_at: Millis(2),
        lost_at: Millis(1),
        item_md: TRICKY.into(),
        state: "{}".into(),
        fields: None,
        won_on: None,
        lost_on: None,
    };
    absent(&lww, &["fields", "wonOn", "lostOn"]);
    roundtrip!(Op, Op::Lww(Box::new(lww.clone())));
    roundtrip!(
        Op,
        Op::Lww(Box::new(LwwLoss {
            fields: Some(Box::new([Field::Title, Field::Skip(Stage::Qa)])),
            won_on: Some(text::parse_machine_name("mac-7f3a").unwrap()),
            lost_on: Some(text::parse_machine_name("linux-09bc").unwrap()),
            ..lww
        }))
    );

    let create = CreateItem {
        priority: None,
        size: None,
        category: None,
        ty: ItemType::Task,
        status: Status::Draft,
        title: "t".into(),
        description: TRICKY.into(),
        project: text::parse_project_key("p").unwrap(),
        repo: text::parse_repo_key("r").unwrap(),
        agent: None,
        model: None,
        effort: None,
        auto_approve: None,
        auto_merge: Some(false),
        relates_to: Box::new([]),
        quote: None,
        deps: None,
        skips: None,
        skips_reason: None,
        needs_qa: None,
    };
    absent(&create, &["deps", "skips", "skipsReason"]);
    roundtrip!(
        CreateItem,
        CreateItem {
            deps: Some(Box::new([NewDependency {
                target: item(),
                until: Until::Merge,
            }])),
            skips: Some(Skips::NONE.with(Stage::Qa)),
            skips_reason: Some(TRICKY.into()),
            ..create.clone()
        }
    );
    roundtrip!(CreateItem, create);

    let login = LoginRequest {
        repo: text::parse_repo_key("r").unwrap(),
        login: "octo".into(),
        machine: None,
    };
    absent(&login, &["machine"]);
    roundtrip!(
        LoginRequest,
        LoginRequest {
            machine: Some("mac-7f3a".into()),
            ..login.clone()
        }
    );
    roundtrip!(LoginRequest, login);

    let needs = Needs::default();
    absent(&needs, &["assignee"]);
    // An old peer's JSON (no new keys) still decodes, with every new field `None`.
    let old: LoginBound<'_> =
        serde_json::from_str(r#"{"repo":"r","login":"o","ownLogins":[]}"#).unwrap();
    assert_eq!(old.machine, None);
    let old: Needs = serde_json::from_str(
        r#"{"reason":false,"quote":false,"override":false,"confirmDrop":false,"supersededBy":false,"prRef":false}"#,
    )
    .unwrap();
    assert_eq!(old, Needs::default());
}

fn has<T: serde::Serialize>(v: &T, parts: &[&str]) {
    let json = serde_json::to_string(v).unwrap();
    for p in parts {
        assert!(json.contains(p), "{p} not in {json}");
    }
}

#[test]
fn api_gaps_2_wire_fields() {
    let op = op();
    let err = rule_error();
    let docs: [DocState; 4] = Default::default();
    let mut v = item_view(&op, &err, &docs, &[]);
    has(
        &v,
        &[
            r#""findings":3"#,
            r#""cap":3"#,
            r#""unread":true"#,
            r#""caseReviews":[{"#,
        ],
    );
    v.threads[0].title = None;
    v.threads[0].unread = None;
    v.threads[0].posts[0].unread = None;
    v.review.rounds[0].findings = None;
    v.review.cap = None;
    v.qa.cap = None;
    v.qa.case_reviews = Cow::Borrowed(&[]);
    has(
        &v,
        &[
            r#""title":null"#,
            r#""findings":null"#,
            r#""caseReviews":[]"#,
        ],
    );
    absent(&v, &["unread", "cap"]);
    roundtrip!(ItemView, v.clone());

    // Main-era JSON (no new keys) decodes with every new field none or empty.
    let mut old: Value = serde_json::to_value(&v).unwrap();
    old["threads"][0].as_object_mut().unwrap().remove("title");
    old["review"]["rounds"][0]
        .as_object_mut()
        .unwrap()
        .remove("findings");
    old["qa"].as_object_mut().unwrap().remove("caseReviews");
    assert_eq!(ItemView::deserialize(&old).unwrap(), v);

    let note = CaseReview {
        case: "docs/test-cases/a.md".into(),
        verdict: Verdict::Pass,
        note: None,
    };
    has(&note, &[r#""note":null"#]);
    roundtrip!(
        CaseReview,
        CaseReview {
            note: Some(TRICKY.into()),
            ..note.clone()
        }
    );
    let bare: CaseReview =
        serde_json::from_str(r#"{"case":"docs/test-cases/a.md","verdict":"pass"}"#).unwrap();
    assert_eq!(bare, note);
    roundtrip!(CaseReview, note);

    let empty: MarkRead = serde_json::from_str("{}").unwrap();
    assert_eq!(empty, MarkRead::default());
    assert_eq!(serde_json::to_string(&empty).unwrap(), "{}");
    roundtrip!(MarkRead, empty);
    let post = PostId::from_raw([4, 4, 4, 4, 4]);
    let up = MarkRead { up_to: Some(post) };
    has(&up, &[r#""upTo":"#]);
    roundtrip!(MarkRead, up);
    let null: MarkRead = serde_json::from_str(r#"{"upTo":null}"#).unwrap();
    assert_eq!(null, MarkRead::default());
    let mark = ReadMark {
        item: item(),
        thread: ThreadId::from_raw([3, 3, 3, 3, 3]),
        up_to: post,
    };
    has(&mark, &[r#""item":"#, r#""thread":"#, r#""upTo":"#]);
    roundtrip!(ReadMark, mark);
}

#[test]
fn api_gaps_2_model_fields() {
    let post = NewPost {
        body: TRICKY.into(),
        needs_reply: false,
        images: Box::new([]),
        cites: Box::new([]),
        title: None,
    };
    absent(&post, &["title"]);
    roundtrip!(
        NewPost,
        NewPost {
            title: Some("Retry budget".into()),
            ..post.clone()
        }
    );
    roundtrip!(CommandKind, CommandKind::OpenThread(post.clone()));
    roundtrip!(NewPost, post);

    let report = NewAttachment {
        name: "r.md".into(),
        media: MediaType::Markdown,
        size: 1,
        hash: hash(),
        lines: None,
    };
    let review = |findings| CommandKind::RecordReview {
        report: report.clone(),
        verdict: Verdict::Pass,
        head: Some(sha()),
        findings,
    };
    absent(&review(None), &["findings"]);
    // R7.1: `head` is an added optional field: absent when None.
    let headless = CommandKind::RecordReview {
        report: report.clone(),
        verdict: Verdict::Pass,
        head: None,
        findings: None,
    };
    absent(&headless, &["head", "findings"]);
    roundtrip!(CommandKind, headless);
    roundtrip!(CommandKind, review(None));
    roundtrip!(CommandKind, review(Some(u16::MAX)));
    let upload = |cases| CommandKind::UploadDoc {
        doc: DocKind::TestCases,
        file: report.clone(),
        cases,
    };
    absent(&upload(None), &["cases"]);
    roundtrip!(CommandKind, upload(None));
    roundtrip!(
        CommandKind,
        upload(Some(Box::new(["TC1".into(), TRICKY.into()])))
    );
    assert_eq!(
        serde_json::to_value(DocKind::TestCases).unwrap(),
        "test-cases"
    );
    absent(&DocState::default(), &["cases"]);
    for body in [
        r#"{"kind":"record-qa-cases","file":{}}"#,
        r#"{"kind":"record-case-review"}"#,
    ] {
        assert!(serde_json::from_str::<CommandKind>(body).is_err(), "{body}");
    }

    let thread = Thread {
        id: ThreadId::from_raw([3, 3, 3, 3, 3]),
        opened_by: ActorRef::Human,
        at: Millis(1),
        state: ThreadState::Open,
        posts: vec![],
        title: None,
    };
    absent(&thread, &["title"]);
    roundtrip!(
        Thread,
        Thread {
            title: Some(TRICKY.into()),
            ..thread.clone()
        }
    );
    roundtrip!(Thread, thread);

    let round = ReviewRound {
        n: 1,
        from: None,
        to: sha(),
        report: None,
        reviewer: None,
        verdict: None,
        findings: None,
    };
    absent(&round, &["findings"]);
    roundtrip!(
        ReviewRound,
        ReviewRound {
            findings: Some(0),
            ..round
        }
    );
    roundtrip!(ReviewRound, round);

    let qa = QaState::default();
    absent(&qa, &["caseReviews"]);
    roundtrip!(
        QaState,
        QaState {
            case_reviews: vec![CaseReview {
                case: "docs/test-cases/a.md".into(),
                verdict: Verdict::Pass,
                note: None,
            }],
            ..qa.clone()
        }
    );
    roundtrip!(QaState, qa);
}

/// ci-recorder R8.1: `RepoRow.ci` is additive; absent `ci` keeps today's bytes and old JSON parses.
#[test]
fn ci_status_wire_additive() {
    let base = RepoRow {
        repo: "r",
        name: "r",
        path: "/scratch/clones/r",
        project: None,
        login: Some("alpha"),
        last_push: None,
        last_fetch: None,
        items: 1,
        state: RepoState::InSync,
        machine: None,
        ci: None,
    };
    let today = r#"{"repo":"r","name":"r","path":"/scratch/clones/r","project":null,"login":"alpha","lastPush":null,"lastFetch":null,"items":1,"state":"in-sync"}"#;
    assert_eq!(serde_json::to_string(&base).unwrap(), today);
    let old: Value = serde_json::from_str(today).unwrap();
    assert_eq!(RepoRow::deserialize(&old).unwrap(), base);
    roundtrip!(RepoRow, base.clone());
    let states = [
        (CiRecState::Polling, "polling"),
        (CiRecState::Offline, "offline"),
        (CiRecState::AuthFailed, "auth-failed"),
        (CiRecState::GhStalled, "gh-stalled"),
        (CiRecState::GhMissing, "gh-missing"),
        (CiRecState::RateLimited, "rate-limited"),
        (CiRecState::NoAccess, "no-access"),
        (CiRecState::BadOutput, "bad-output"),
    ];
    for (state, tag) in states {
        let ci = CiStatusView {
            state,
            items: 2,
            head_mismatch: 1,
            last_ok: Some(Millis(5)),
            next: None,
            until: Some(Millis(9)),
            command: Some("gh auth login"),
        };
        let row = RepoRow {
            ci: Some(ci),
            ..base.clone()
        };
        let json = serde_json::to_string(&row).unwrap();
        assert!(
            json.ends_with(&format!(
                r#""ci":{{"state":"{tag}","items":2,"headMismatch":1,"lastOk":5,"next":null,"until":9,"command":"gh auth login"}}}}"#
            )),
            "{json}"
        );
        roundtrip!(RepoRow, row);
    }
}

#[test]
fn daemon_info_web_round_trip() {
    let base = DaemonInfo {
        version: "0.0.1",
        build: "b",
        uptime_ms: 1,
        ui_addr: "127.0.0.1:1",
        ui: UiState::Ok,
        cli_socket: "/scratch/sock",
        starts_at_login: None,
        orca_install_dir: None,
        watch_journal: None,
        read_marks: None,
        web: None,
        host: None,
        listen: Vec::new(),
    };
    absent(&base, &["web"]);
    roundtrip!(DaemonInfo, base.clone());
    for (w, tag) in [
        (WebState::Embedded, "embedded"),
        (WebState::Placeholder, "placeholder"),
    ] {
        let d = DaemonInfo {
            web: Some(w),
            ..base.clone()
        };
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.ends_with(&format!(r#","web":"{tag}"}}"#)), "{json}");
        roundtrip!(DaemonInfo, d);
    }
}

#[test]
fn agent_matrix_and_start_route() {
    let matrix = |source, reason: Option<&'static str>| AgentMatrixView {
        source,
        read_at: Some(Millis(5)),
        reason: reason.map(Cow::Borrowed),
        agents: vec![
            AgentEntryView {
                name: "claude",
                label: Cow::Borrowed(TRICKY),
                is_default: true,
                expert: true,
                models: vec![
                    ModelEntryView {
                        id: "claude-opus-5-5",
                        label: Cow::Borrowed("Opus 5.5"),
                        is_default: true,
                        efforts: vec![Effort::Low, Effort::parse("xhigh").unwrap()],
                        recommended: true,
                        saved: false,
                    },
                    ModelEntryView {
                        id: "haiku-5-5",
                        label: Cow::Borrowed("Haiku"),
                        is_default: false,
                        efforts: vec![],
                        recommended: false,
                        saved: false,
                    },
                ],
                own: None,
            },
            AgentEntryView {
                name: "opencode",
                label: Cow::Borrowed("opencode"),
                is_default: false,
                expert: false,
                models: vec![],
                own: None,
            },
        ],
    };
    roundtrip!(AgentMatrixView, matrix(MatrixSource::Orca, None));
    roundtrip!(
        AgentMatrixView,
        matrix(MatrixSource::AgentsOnly, Some(TRICKY))
    );
    let v = serde_json::to_value(matrix(MatrixSource::Orca, None)).unwrap();
    assert_eq!(v["source"], "orca");
    assert_eq!(v["readAt"], 5);
    assert!(v["reason"].is_null() && v.get("reason").is_some(), "{v}");
    assert_eq!(v["agents"][0]["isDefault"], true);
    assert_eq!(v["agents"][0]["models"][0]["efforts"][1], "xhigh");
    assert!(v["agents"][0].get("efforts").is_none(), "{v}");
    assert!(
        v["agents"][0]["models"][0].get("workerStart").is_none(),
        "{v}"
    );
    for (s, w) in [
        (MatrixSource::Orca, "orca"),
        (MatrixSource::AgentsOnly, "agents-only"),
        (MatrixSource::Stale, "stale"),
        (MatrixSource::Unavailable, "unavailable"),
    ] {
        assert_eq!(serde_json::to_value(s).unwrap(), w);
        roundtrip!(
            MatrixStatusView,
            MatrixStatusView {
                source: s,
                read_at: None,
                reason: Some(Cow::Borrowed(TRICKY)),
            }
        );
    }
    let key = parse_idem_key("start-1").unwrap();
    let receipt = StartReceipt {
        dispatch: text::parse_dispatch_id("ctx_0123456789ab").unwrap(),
        task: text::parse_task_id("task_0123456789ab").unwrap(),
        terminal: parse_handle("term_0b7a11").unwrap(),
        state: "ready".into(),
        role: Some("coordinator".into()),
        created_worktree: Some("repo_1::/wt/it-1".into()),
    };
    for phase in [
        StartPhase::Check,
        StartPhase::Record {
            lease: Some("00ff00ff00ff00ff".into()),
            receipt: receipt.clone(),
        },
        StartPhase::Record {
            lease: None,
            receipt,
        },
        StartPhase::Abort {
            lease: "00ff00ff00ff00ff".into(),
            reason: StartAbort::BadReceipt,
            blocked: None,
            terminal: None,
            dispatch: None,
        },
        StartPhase::Abort {
            lease: "00ff00ff00ff00ff".into(),
            reason: StartAbort::Failed,
            blocked: Some(TRICKY.into()),
            terminal: None,
            dispatch: None,
        },
        StartPhase::Abort {
            lease: "00ff00ff00ff00ff".into(),
            reason: StartAbort::Failed,
            blocked: Some("agent-trust-workspace".into()),
            terminal: Some(parse_handle("term_0b7a11").unwrap()),
            dispatch: Some(text::parse_dispatch_id("ctx_0123456789ab").unwrap()),
        },
    ] {
        roundtrip!(
            StartFlowRequest,
            StartFlowRequest {
                key,
                capacity_override: Some(TRICKY.into()),
                restart_cause: Some(TRICKY.into()),
                once: None,
                phase,
            }
        );
    }
    let v = serde_json::to_value(StartFlowRequest {
        key,
        capacity_override: None,
        restart_cause: None,
        once: None,
        phase: StartPhase::Check,
    })
    .unwrap();
    assert_eq!(v["phase"], "check");
    assert!(v.get("restartCause").is_none(), "{v}");
    roundtrip!(
        StartPlan,
        StartPlan {
            item: item(),
            lease: "00ff00ff00ff00ff".into(),
            agent: "claude".into(),
            model: "opus-5.5".into(),
            worker_model: Some("claude-opus-5-5".into()),
            effort: Some(Effort::Medium),
            pass_effort: true,
            effort_note: None,
            repo_path: "/r".into(),
            placement: Placement::NewChild,
            base_branch: Some("main".into()),
            name: "it_0102030405-1".into(),
            task_title: TRICKY.into(),
            prompt: TRICKY.into(),
            role: Some("coordinator".into()),
            from: Some(parse_handle("term_0b7a11").unwrap()),
        }
    );
    roundtrip!(
        StartPlan,
        StartPlan {
            item: item(),
            lease: "00ff00ff00ff00ff".into(),
            agent: "opencode".into(),
            model: "".into(),
            worker_model: None,
            effort: Some(Effort::High),
            pass_effort: false,
            effort_note: Some(TRICKY.into()),
            repo_path: "/r".into(),
            placement: Placement::NewTopLevel,
            base_branch: None,
            name: "it_0102030405-1".into(),
            task_title: TRICKY.into(),
            prompt: TRICKY.into(),
            role: None,
            from: None,
        }
    );
}

/// R12.10 (R-3b): effort is an open value of 1-16 bytes `[a-z0-9-]`; old values keep their variants.
#[test]
fn effort_open_value() {
    for (s, e) in [
        ("low", Effort::Low),
        ("medium", Effort::Medium),
        ("high", Effort::High),
    ] {
        assert_eq!(Effort::parse(s), Some(e));
        assert_eq!(
            serde_json::from_str::<Effort>(&format!("\"{s}\"")).unwrap(),
            e
        );
        assert_eq!(serde_json::to_string(&e).unwrap(), format!("\"{s}\""));
    }
    for s in ["xhigh", "max", "ultra", "a", "0123456789abcdef"] {
        let e = Effort::parse(s).unwrap();
        assert!(matches!(e, Effort::Other(_)), "{s}");
        assert_eq!(e.as_str(), s);
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(json, format!("\"{s}\""));
        assert_eq!(serde_json::from_str::<Effort>(&json).unwrap(), e);
    }
    for s in ["", "X-High", "x high", "caf\u{e9}", "0123456789abcdef0"] {
        assert_eq!(Effort::parse(s), None, "{s:?}");
        let err = serde_json::from_value::<Effort>(Value::String(s.into())).unwrap_err();
        assert!(
            err.to_string()
                .contains("invalid effort: 1-16 bytes of [a-z0-9-]"),
            "{s:?}: {err}"
        );
    }
    assert!(serde_json::from_str::<Effort>("1").is_err());
}

/// migrate D1/D3: the two new members and every Migrate* body round trip with their wire names.
#[test]
fn migrate_wire_round_trip() {
    roundtrip!(Approver, Approver::System);
    roundtrip!(Via, Via::Migrated);
    assert_eq!(
        serde_json::to_string(&(Approver::System, Via::Migrated)).unwrap(),
        r#"["system","migrated"]"#
    );
    let file = |n: &str| MigrateFile {
        name: n.into(),
        text: TRICKY.into(),
    };
    let doc = MigrateDoc {
        file: file("requirements.md"),
        gate: DocGate::Approved,
        created_at: Some(Millis(1)),
        updated_at: Some(Millis(2)),
        approved_at: None,
    };
    for outcome in [
        None,
        Some(MigrateOutcome::Merged),
        Some(MigrateOutcome::Report),
        Some(MigrateOutcome::Dropped),
        Some(MigrateOutcome::Superseded("spec:b".into())),
    ] {
        let req = MigrateRequest {
            repo: text::parse_repo_key("r").unwrap(),
            project: text::parse_project_key("p").unwrap(),
            dry_run: true,
            item: MigrateItem {
                source: "spec:a".into(),
                also: Box::new(["plan:P1".into()]),
                origin: "docs/specs/a/requirements.md:1".into(),
                ty: ItemType::Spec,
                created_status: Status::Draft,
                status: Status::Done,
                human_go: true,
                assignee: Assignee::Human,
                title: TRICKY.into(),
                description: TRICKY.into(),
                outcome,
                created: Some(Millis(1)),
                ended: None,
                docs: [Some(doc.clone()), None, None],
                files: Box::new([file("journal.md")]),
            },
        };
        has(
            &req,
            &[
                "\"dryRun\":true",
                "\"createdStatus\":\"draft\"",
                "\"humanGo\":true",
            ],
        );
        roundtrip!(MigrateRequest, req);
    }
    let v = serde_json::to_value(MigrateOutcome::Superseded("spec:b".into())).unwrap();
    assert_eq!(v, serde_json::json!({"superseded": "spec:b"}));
    has(
        &doc,
        &[
            "\"gate\":\"approved\"",
            "\"createdAt\"",
            "\"updatedAt\"",
            "\"approvedAt\":null",
        ],
    );
    for result in [
        MigrateStatus::Created,
        MigrateStatus::Existing,
        MigrateStatus::Changed,
        MigrateStatus::Collision,
    ] {
        roundtrip!(
            MigrateResult,
            MigrateResult {
                id: item(),
                result,
                warnings: Box::new([TRICKY.into()]),
            }
        );
    }
    assert_eq!(
        serde_json::to_string(&MigrateResult {
            id: item(),
            result: MigrateStatus::Collision,
            warnings: Box::new([]),
        })
        .unwrap(),
        format!(
            r#"{{"id":"{}","result":"collision","warnings":[]}}"#,
            item()
        )
    );
}

/// R1.7: bodies from clients before the tri-state keep their meaning; null and absent = unset.
#[test]
fn old_bodies_decode() {
    for (body, on) in [
        (r#"{"kind":"set-auto-merge","on":true}"#, Some(true)),
        (r#"{"kind":"set-auto-merge","on":false}"#, Some(false)),
        (r#"{"kind":"set-auto-merge","on":null}"#, None),
    ] {
        let k: CommandKind = serde_json::from_str(body).unwrap();
        assert_eq!(k, CommandKind::SetAutoMerge { on }, "{body}");
    }
    // Review F4: a missing `on` is refused (was a 400 with the bool), never read as Use default.
    assert!(serde_json::from_str::<CommandKind>(r#"{"kind":"set-auto-merge"}"#).is_err());
    let base = r#"{"type":"spec","status":"draft","title":"t","description":"","project":"p","repo":"r","agent":null,"model":null,"effort":null,"autoApprove":null,"relatesTo":[],"quote":null"#;
    for (tail, want) in [
        (r#","autoMerge":true}"#, Some(true)),
        (r#","autoMerge":false}"#, Some(false)),
        (r#","autoMerge":null}"#, None),
        ("}", None),
    ] {
        let c: CreateItem = serde_json::from_str(&format!("{base}{tail}")).unwrap();
        assert_eq!(c.auto_merge, want, "{tail}");
    }
    let op: Op = serde_json::from_str(r#"{"auto-merge":{"from":true,"to":false}}"#).unwrap();
    assert_eq!(
        op,
        Op::AutoMerge {
            from: Some(true),
            to: Some(false)
        }
    );
}

#[test]
fn auto_merge_default_wire() {
    roundtrip!(SetAutoMergeDefault, SetAutoMergeDefault { on: true });
    assert!(serde_json::from_str::<SetAutoMergeDefault>(r#"{"on":true,"x":1}"#).is_err());
    assert!(serde_json::from_str::<SetAutoMergeDefault>(r#"{"on":"yes"}"#).is_err());
    roundtrip!(
        AutoMergeDefault,
        AutoMergeDefault {
            on: true,
            changed_at: Some(Millis(5)),
            changed_by: Some(Channel::CliHuman),
        }
    );
    let bare = AutoMergeDefault {
        on: false,
        changed_at: None,
        changed_by: None,
    };
    assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"on":false}"#);
    roundtrip!(AutoMergeDefault, bare);
    for own in [None, Some(false), Some(true)] {
        roundtrip!(AutoMergeSetting, AutoMergeSetting { own, default: true });
    }
    roundtrip!(
        Op,
        Op::AutoMerge {
            from: None,
            to: Some(true)
        }
    );
    roundtrip!(CommandKind, CommandKind::SetAutoMerge { on: None });
}

/// auto-approve-default R1.8: list bodies from clients before the tri-state keep their meaning;
/// `null` = Use default; a missing `set` is refused.
#[test]
fn old_auto_approve_bodies_decode() {
    let one = DocSet::NONE.with(DocKind::Design);
    for (body, set) in [
        (
            r#"{"kind":"set-auto-approve","set":["requirements","design","tasks"]}"#,
            Some(DocSet::LEGACY_ALL),
        ),
        (r#"{"kind":"set-auto-approve","set":["design"]}"#, Some(one)),
        (
            r#"{"kind":"set-auto-approve","set":[]}"#,
            Some(DocSet::NONE),
        ),
        (r#"{"kind":"set-auto-approve","set":null}"#, None),
    ] {
        let k: CommandKind = serde_json::from_str(body).unwrap();
        assert_eq!(k, CommandKind::SetAutoApprove { set }, "{body}");
    }
    assert!(serde_json::from_str::<CommandKind>(r#"{"kind":"set-auto-approve"}"#).is_err());
    let base = r#"{"type":"spec","status":"draft","title":"t","description":"","project":"p","repo":"r","agent":null,"model":null,"effort":null,"relatesTo":[],"quote":null"#;
    for (tail, want) in [
        (r#","autoApprove":["design"]}"#, Some(one)),
        (r#","autoApprove":[]}"#, Some(DocSet::NONE)),
        (r#","autoApprove":null}"#, None),
        ("}", None),
    ] {
        let c: CreateItem = serde_json::from_str(&format!("{base}{tail}")).unwrap();
        assert_eq!(c.auto_approve, want, "{tail}");
    }
    let op: Op =
        serde_json::from_str(r#"{"auto-approve":{"from":["requirements"],"to":[]}}"#).unwrap();
    assert_eq!(
        op,
        Op::AutoApprove {
            from: Some(DocSet::NONE.with(DocKind::Requirements)),
            to: Some(DocSet::NONE)
        }
    );
}

#[test]
fn auto_approve_default_wire() {
    roundtrip!(SetAutoApproveDefault, SetAutoApproveDefault { on: true });
    assert!(serde_json::from_str::<SetAutoApproveDefault>(r#"{"on":true,"x":1}"#).is_err());
    assert!(serde_json::from_str::<SetAutoApproveDefault>(r#"{"on":"yes"}"#).is_err());
    roundtrip!(
        CardsPerColumn,
        CardsPerColumn {
            cards_per_column: 7,
            history: vec![CardsPerColumnSet {
                cards_per_column: 7,
                at: Millis(1),
                by: Actor::Human,
                quote: "Seven cards.".into(),
            }]
        }
    );
    assert!(serde_json::from_str::<CardsPerColumn>(r#"{"cardsPerColumn":7,"x":1}"#).is_err());
    assert!(serde_json::from_str::<CardsPerColumn>(r#"{"cardsPerColumn":7.5}"#).is_err());
    roundtrip!(
        AutoApproveDefault,
        AutoApproveDefault {
            on: true,
            changed_at: Some(Millis(5)),
            changed_by: Some(Channel::Ui),
        }
    );
    let bare = AutoApproveDefault {
        on: false,
        changed_at: None,
        changed_by: None,
    };
    assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"on":false}"#);
    roundtrip!(AutoApproveDefault, bare);
    for own in [None, Some(DocSet::NONE), Some(DocSet::ALL)] {
        roundtrip!(
            AutoApproveSetting,
            AutoApproveSetting { own, default: true }
        );
    }
    assert_eq!(
        serde_json::to_string(&AutoApproveSetting {
            own: None,
            default: false
        })
        .unwrap(),
        r#"{"own":null,"default":false}"#
    );
    roundtrip!(
        Op,
        Op::AutoApprove {
            from: None,
            to: Some(DocSet::ALL)
        }
    );
    roundtrip!(CommandKind, CommandKind::SetAutoApprove { set: None });
}

/// project-store D15, R12.1: main-era bodies decode with the new types, and new bodies with
/// every new field decode with main-era copies (serde ignores unknown keys). PROTOCOL stays 4.
#[test]
#[allow(clippy::too_many_lines)] // one main-era copy per changed view
fn project_store_old_bodies_decode() {
    // Main-era copies of the three changed views (main ef2bf47 fields, no new ones).
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    #[allow(dead_code)]
    struct MainDaemonInfo {
        version: Box<str>,
        build: Box<str>,
        uptime_ms: u64,
        ui_addr: Box<str>,
        ui: UiState,
        cli_socket: Box<str>,
        starts_at_login: Option<StartsAtLogin>,
        orca_install_dir: Option<Box<str>>,
        #[serde(default)]
        watch_journal: Option<JournalDamage>,
        #[serde(default)]
        read_marks: Option<JournalDamage>,
        #[serde(default)]
        web: Option<WebState>,
    }
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    #[allow(dead_code)]
    struct MainOrcaView {
        state: Value,
        last_good_read: Option<u64>,
        terminals: u32,
        projects: u32,
        sections: [Value; 9],
    }
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    #[allow(dead_code)]
    struct MainAssignmentView {
        dispatch: DispatchId,
        task: TaskId,
        worktree: Box<str>,
        actor: Value,
        started: Millis,
        end: Option<AssignmentEnd>,
        last_pushed: Option<GitSha>,
        pause: Option<Pause>,
        worktree_fate: Option<WorktreeFate>,
        #[serde(default)]
        liveness: Option<LivenessView>,
    }

    // Main-era JSON -> new types; new fields read as absent.
    let daemon = r#"{"version":"0.0.1","build":"b","uptimeMs":1,"uiAddr":"127.0.0.1:1","ui":"ok","cliSocket":"/scratch/sock","startsAtLogin":null,"orcaInstallDir":null,"web":"embedded"}"#;
    let d: DaemonInfo<'_> = serde_json::from_str(daemon).unwrap();
    assert_eq!(d.host, None);
    assert_eq!(serde_json::to_string(&d).unwrap(), daemon);
    let section = r#"{"section":"terminals","path":"cli","ageMs":null}"#;
    let orca = format!(
        r#"{{"state":{{"unavailable":{{"reason":"no-socket","since":1}}}},"lastGoodRead":null,"terminals":3,"projects":1,"sections":[{}]}}"#,
        [section; 9].join(",")
    );
    let o: OrcaView<'_> = serde_json::from_str(&orca).unwrap();
    assert_eq!((&o.socket, o.terminals_with_items), (&None, None));
    assert_eq!(serde_json::to_string(&o).unwrap(), orca);
    let assignment = format!(
        r#"{{"dispatch":"ctx_0123456789ab","task":"task_0123456789ab","worktree":"/w/x","actor":"human","started":1,"end":null,"lastPushed":"{}","pause":null,"worktreeFate":null}}"#,
        sha()
    );
    let a: AssignmentView<'_> = serde_json::from_str(&assignment).unwrap();
    assert_eq!(a.pushed_at, None);
    assert_eq!(serde_json::to_string(&a).unwrap(), assignment);
    // Full main-era SystemStatus and ItemView shapes.
    let status = format!(
        r#"{{"daemon":{daemon},"orca":{orca},"sync":{{"reposScanned":0,"lastPush":null,"lastFetch":null,"commitsWaiting":0,"ownLogins":[]}},"repos":[]}}"#
    );
    let s: SystemStatus<'_> = serde_json::from_str(&status).unwrap();
    assert_eq!(serde_json::to_string(&s).unwrap(), status);
    let (op, err, cases) = (op(), rule_error(), []);
    let docs: [DocState; 4] = std::array::from_fn(|_| DocState {
        gate: DocGate::Missing,
        current: None,
        submitted_at: None,
        approval: None,
        changes_on: None,
        cases: None,
        outdated: None,
    });
    let item = serde_json::to_value(item_view(&op, &err, &docs, &cases)).unwrap();
    assert!(item["assignments"][0].get("pushedAt").is_none(), "{item}");
    let back = ItemView::deserialize(&item).unwrap();
    assert_eq!(back.assignments[0].pushed_at, None);
    // Main-era CommandKind bodies, the DAG override included, decode unchanged.
    for body in [
        r#"{"kind":"resume"}"#.to_owned(),
        r#"{"kind":"dag","override":{"coord":"c1","reason":"one more"}}"#.to_owned(),
        format!(
            r#"{{"kind":"dag","round":{{"coord":"c1","sha":"{}","verifyTask":null}}}}"#,
            sha()
        ),
    ] {
        let k: CommandKind = serde_json::from_str(&body).unwrap();
        assert_eq!(serde_json::to_string(&k).unwrap(), body);
    }

    // New JSON with every new field -> main-era copies.
    let d = DaemonInfo {
        host: Some("mac-studio"),
        ..serde_json::from_str(daemon).unwrap()
    };
    let json = serde_json::to_string(&d).unwrap();
    assert!(json.ends_with(r#","host":"mac-studio"}"#), "{json}");
    let old: MainDaemonInfo = serde_json::from_str(&json).unwrap();
    assert_eq!(&*old.cli_socket, "/scratch/sock");
    let o = OrcaView {
        socket: Some(Cow::Borrowed("/scratch/.orca/runtime.sock")),
        terminals_with_items: Some(6),
        ..serde_json::from_str(&orca).unwrap()
    };
    let json = serde_json::to_string(&o).unwrap();
    assert!(
        json.ends_with(r#","socket":"/scratch/.orca/runtime.sock","terminalsWithItems":6}"#),
        "{json}"
    );
    let old: MainOrcaView = serde_json::from_str(&json).unwrap();
    assert_eq!((old.terminals, old.projects), (3, 1));
    let a = AssignmentView {
        pushed_at: Some(Millis(42)),
        ..serde_json::from_str(&assignment).unwrap()
    };
    let json = serde_json::to_string(&a).unwrap();
    assert!(json.ends_with(r#","pushedAt":42}"#), "{json}");
    let old: MainAssignmentView = serde_json::from_str(&json).unwrap();
    assert_eq!(old.last_pushed, Some(sha()));
    // New `Action` members only appear in refusals from new routes.
    for (a, s) in [
        (Action::EditCharter, "edit-charter"),
        (Action::AddRuling, "add-ruling"),
        (Action::RetireRuling, "retire-ruling"),
        (Action::EditContext, "edit-context"),
    ] {
        assert_eq!(serde_json::to_value(a).unwrap(), s);
    }
}

/// Every `Footprint` field set except the `slowed` / `restoredAt` pair the caller picks.
fn footprint(slowed: Option<Slowed>, restored_at: Option<Millis>) -> Footprint {
    Footprint {
        cpu_ppm15: Some(1200),
        cpu_span_ms: Some(900_000),
        cpu_ppm1: Some(800),
        rss_bytes: Some(30_000_000),
        rss_peak_bytes: Some(31_000_000),
        sample_age_ms: Some(7),
        limits: FootprintLimits {
            cpu_ppm: 2000,
            rss_bytes: 41_943_040,
        },
        cpu: LimitState {
            over_since: Some(Millis(3)),
            peak: Some(2000),
            last: None,
        },
        rss: LimitState {
            over_since: None,
            peak: None,
            last: Some(EndedBreach {
                start: Millis(1),
                end: Millis(2),
                peak: 42_000_000,
            }),
        },
        idle_tick_allocs: Some(0),
        items: 9,
        cold_scan_ms: Some(12),
        slowed,
        restored_at,
    }
}

/// footprint-soak R5.2: main-era `SystemStatus` bodies decode with the new types, and new
/// bodies with `footprint` decode with a main `22f31b7` copy (serde ignores unknown keys).
/// PROTOCOL stays 5.
#[test]
fn footprint_old_bodies_decode() {
    // Main 22f31b7 `SystemStatus`; nested views are unchanged, so kept as JSON values.
    #[derive(Debug, Deserialize, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct MainSystemStatus {
        daemon: Value,
        orca: Value,
        sync: Value,
        repos: Vec<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        projects: Option<Vec<Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agents: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        in_progress: Option<Value>,
    }
    let section = r#"{"section":"terminals","path":"cli","ageMs":null}"#;
    let main = format!(
        r#"{{"daemon":{{"version":"0.0.1","build":"b","uptimeMs":1,"uiAddr":"127.0.0.1:1","ui":"ok","cliSocket":"/scratch/sock","startsAtLogin":null,"orcaInstallDir":null,"web":"embedded"}},"orca":{{"state":{{"unavailable":{{"reason":"no-socket","since":1}}}},"lastGoodRead":null,"terminals":3,"projects":1,"sections":[{}]}},"sync":{{"reposScanned":0,"lastPush":null,"lastFetch":null,"commitsWaiting":0,"ownLogins":[]}},"repos":[],"projects":[],"inProgress":{{"count":1,"limit":3}}}}"#,
        [section; 9].join(",")
    );
    // Main-era JSON -> new types: no footprint, same bytes back.
    let s: SystemStatus<'_> = serde_json::from_str(&main).unwrap();
    assert_eq!(s.footprint, None);
    assert_eq!(serde_json::to_string(&s).unwrap(), main);
    let main_value: Value = serde_json::from_str(&main).unwrap();

    // New JSON (one body slowed, one restored) -> new types unchanged, main copy drops only it.
    let slowed = Slowed {
        rungs: 1,
        since: Millis(4),
    };
    for (fp, tail) in [
        (
            footprint(Some(slowed), None),
            r#""slowed":{"rungs":1,"since":4}}}"#,
        ),
        (footprint(None, Some(Millis(6))), r#""restoredAt":6}}"#),
    ] {
        let json = serde_json::to_string(&SystemStatus {
            footprint: Some(fp.clone()),
            ..serde_json::from_str(&main).unwrap()
        })
        .unwrap();
        assert!(
            json.contains(r#","footprint":{"cpuPpm15":1200,"cpuSpanMs":900000,"cpuPpm1":800,"rssBytes":30000000,"rssPeakBytes":31000000,"sampleAgeMs":7,"limits":{"cpuPpm":2000,"rssBytes":41943040},"cpu":{"overSince":3,"peak":2000},"rss":{"last":{"start":1,"end":2,"peak":42000000}},"idleTickAllocs":0,"items":9,"coldScanMs":12,"#),
            "{json}"
        );
        assert!(json.ends_with(tail), "{json}");
        let new: SystemStatus<'_> = serde_json::from_str(&json).unwrap();
        assert_eq!(new.footprint, Some(fp));
        assert_eq!(serde_json::to_string(&new).unwrap(), json);
        let old: MainSystemStatus = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_value(&old).unwrap(), main_value);
    }
}

/// project-store D8: project views and bodies round-trip; optional fields are omitted.
#[test]
fn project_wire_round_trip() {
    let rev = ProjectEventId::from_raw([1, 2, 3, 4, 5]);
    let charter = CharterView {
        rev,
        version: 2,
        text: TRICKY,
        html: Cow::Borrowed("<p>x</p>"),
        by: ActorView::Human,
        at: Millis(3),
    };
    let ruling = RulingView {
        id: rev,
        quote: TRICKY,
        given: Millis(1),
        source: RulingSource::Migrated,
        item: Some(item()),
        by: agent(),
        at: Millis(2),
        retired_by: Some(ActorView::Human),
        retired_at: Some(Millis(4)),
    };
    let context = ContextView {
        id: rev,
        kind: ContextKind::Link,
        path: None,
        link: Some("https://x.test"),
        text: None,
        machine: None,
        replaces: None,
        why: "w",
        by: ActorView::Human,
        at: Millis(5),
    };
    roundtrip!(
        ProjectView,
        ProjectView {
            project: "pernix",
            charter: Some(charter.clone()),
            conflicts: vec![charter.clone()],
            rulings: vec![ruling.clone()],
            context: vec![context.clone()],
            repos: 2,
            unreadable: vec!["r"],
            role_agents: None,
            experts: Some(vec![ExpertView {
                id: rev,
                rev,
                name: "PostgreSQL DBA",
                description: Cow::Borrowed("Indexes"),
                instructions: Some(Cow::Borrowed(TRICKY)),
                instructions_hidden: false,
                agent: "claude",
                model: Some("opus"),
                effort: None,
                by: ActorView::Human,
                at: Millis(6),
                reason: None,
                added: ExpertAdded {
                    by: ActorView::Human,
                    at: Millis(5),
                    reason: Some(Cow::Borrowed("design needs a DBA")),
                },
            }]),
            pause: None,
        }
    );
    let empty = ProjectView {
        project: "p",
        charter: None,
        conflicts: vec![],
        rulings: vec![],
        context: vec![],
        repos: 0,
        unreadable: vec![],
        role_agents: None,
        experts: None,
        pause: None,
    };
    absent(&empty, &["charter", "pause"]);
    roundtrip!(ProjectView, empty);
    roundtrip!(
        ProjectEventView,
        ProjectEventView {
            id: rev,
            kind: ProjectEventKind::CharterSaved,
            by: ActorView::Human,
            at: Millis(1),
            charter: Some(charter.clone()),
            previous: Some(charter),
            ruling: Some(ruling),
            context: Some(context),
            role_agent: None,
            expert: None,
        }
    );
    // An older pernixd sends no `kind`.
    for (body, kind) in [
        (r#""path":"docs""#, ContextKind::Path),
        (r#""link":"https://x.test""#, ContextKind::Link),
    ] {
        let json = format!(
            r#"{{"id":"{rev}",{body},"why":"w","by":{},"at":5}}"#,
            serde_json::to_string(&ActorView::Human).unwrap()
        );
        assert_eq!(
            serde_json::from_str::<ContextView<'_>>(&json).unwrap().kind,
            kind
        );
    }
    assert_eq!(
        serde_json::to_value(ProjectEventKind::ContextRemoved).unwrap(),
        "context-removed"
    );
    assert_eq!(
        serde_json::to_value(ProjectEventKind::ExpertGitOn).unwrap(),
        "expert-git-on"
    );
    assert_eq!(
        serde_json::to_value(ProjectEventKind::ExpertGitOff).unwrap(),
        "expert-git-off"
    );
    roundtrip!(
        ProjectWriteResult,
        ProjectWriteResult {
            id: rev,
            held: 1,
            repos: 2,
            summary: "Saved in 1 of 2 repos; the rest get it at the next sync.".into(),
            partial: None,
        }
    );
    for (body, cmd) in [
        (
            r#"{"kind":"save-charter","base":null,"text":"t"}"#,
            ProjectCommand::SaveCharter {
                base: None,
                text: "t".into(),
                resolves: None,
            },
        ),
        (
            r#"{"kind":"add-ruling","quote":"q","source":"verbal","item":"it_x"}"#,
            ProjectCommand::AddRuling {
                quote: "q".into(),
                given: None,
                source: Some(RulingSource::Verbal),
                item: Some("it_x".into()),
            },
        ),
        (
            r#"{"kind":"add-context","path":"docs/a.md","why":"w"}"#,
            ProjectCommand::AddContext {
                path: Some("docs/a.md".into()),
                link: None,
                why: "w".into(),
            },
        ),
        (
            r#"{"kind":"remove-context","id":"pe_0102030405"}"#,
            ProjectCommand::RemoveContext { id: rev },
        ),
        (
            r#"{"kind":"add-note","title":"t","text":"x","machine":"m","replaces":"pe_0102030405"}"#,
            ProjectCommand::AddNote {
                title: "t".into(),
                text: "x".into(),
                machine: Some("m".into()),
                replaces: Some(rev),
            },
        ),
        // ProjectOp::Expert add, edit, remove (experts task 1).
        (
            r#"{"kind":"add-expert","name":"PostgreSQL DBA","description":"d","instructions":"p","agent":{"agent":"claude","model":"opus","effort":"medium"},"reason":"r","git":true}"#,
            ProjectCommand::AddExpert {
                name: "PostgreSQL DBA".into(),
                description: "d".into(),
                instructions: "p".into(),
                agent: Some(pernix_model::RoleAgent::builtin()),
                reason: Some("r".into()),
                git: Some(true),
            },
        ),
        (
            r#"{"kind":"edit-expert","expert":"pe_0102030405","instructions":"p2"}"#,
            ProjectCommand::EditExpert {
                expert: rev,
                name: None,
                description: None,
                instructions: Some("p2".into()),
                agent: None,
                reason: None,
            },
        ),
        (
            r#"{"kind":"rm-expert","expert":"pe_0102030405","reason":"r"}"#,
            ProjectCommand::RmExpert {
                expert: rev,
                reason: Some("r".into()),
            },
        ),
    ] {
        assert_eq!(serde_json::from_str::<ProjectCommand>(body).unwrap(), cmd);
        assert_eq!(serde_json::to_string(&cmd).unwrap(), body);
    }
    assert!(
        serde_json::from_str::<ProjectCommand>(r#"{"kind":"retire-ruling","id":"it_0102030405"}"#)
            .is_err()
    );
    roundtrip!(
        ProjectMigrateRequest,
        ProjectMigrateRequest {
            repo: text::parse_repo_key("r").unwrap(),
            dry_run: true,
            part: ProjectMigratePart::Ruling {
                quote: TRICKY.into(),
                given: None,
                origin: "plan.md:9".into(),
            },
        }
    );
    roundtrip!(
        ProjectMigrateResult,
        ProjectMigrateResult {
            id: Some(rev),
            result: MigrateStatus::Existing,
        }
    );
    let q: ProjectQuery = serde_json::from_str(r#"{"project":"a/b:c","retired":true}"#).unwrap();
    assert_eq!((q.project.as_str(), q.retired), ("a/b:c", Some(true)));
}

/// Review 2 F6: a JSON-escaped Windows pipe name in `orca.socket` decodes through the typed
/// `SystemStatus` path `pernix migrate` uses.
#[test]
fn system_status_escaped_socket_decodes() {
    let daemon = r#"{"version":"0.0.1","build":"b","uptimeMs":1,"uiAddr":"127.0.0.1:1","ui":"ok","cliSocket":"/scratch/sock","startsAtLogin":null,"orcaInstallDir":null,"web":"embedded"}"#;
    let section = r#"{"section":"terminals","path":"cli","ageMs":null}"#;
    let orca = format!(
        r#"{{"state":{{"unavailable":{{"reason":"no-socket","since":1}}}},"lastGoodRead":null,"terminals":3,"projects":1,"sections":[{}],"socket":"\\\\.\\pipe\\orca"}}"#,
        [section; 9].join(",")
    );
    let body = format!(
        r#"{{"daemon":{daemon},"orca":{orca},"sync":{{"reposScanned":0,"lastPush":null,"lastFetch":null,"commitsWaiting":0,"ownLogins":[]}},"repos":[]}}"#
    );
    let s: SystemStatus<'_> = serde_json::from_slice(body.as_bytes()).unwrap();
    assert_eq!(s.orca.socket.as_deref(), Some(r"\\.\pipe\orca"));
    assert_eq!(serde_json::to_string(&s).unwrap(), body);
}

/// P119 P1: Task/Spike types, QA declaration and Spike commands, ops, refusals and views.
#[test]
fn types_spike_qa_wire() {
    for (t, w) in [
        (ItemType::Spec, "spec"),
        (ItemType::Task, "task"),
        (ItemType::Spike, "spike"),
    ] {
        assert_eq!(serde_json::to_value(t).unwrap(), w);
        roundtrip!(ItemType, t);
    }
    assert!(serde_json::from_str::<ItemType>(r#""one-off""#).is_err());

    let accept = || SpikeAccept {
        by: ActorRef::Human,
        at: Millis(3),
        no_follow_up: Some(TRICKY.into()),
    };
    has(&accept(), &[r#""noFollowUp":"#]);
    roundtrip!(SpikeAccept, accept());
    roundtrip!(SpikeState, SpikeState::default());
    let spike = || SpikeState {
        report: Some(att()),
        accepted: Some(accept()),
    };
    roundtrip!(SpikeState, spike());
    roundtrip!(AttachmentKind, AttachmentKind::SpikeReport);
    assert_eq!(
        serde_json::to_value(AttachmentKind::SpikeReport).unwrap(),
        "spike-report"
    );

    let file = NewAttachment {
        name: "report.md".into(),
        media: MediaType::Markdown,
        size: 9,
        hash: hash(),
        lines: Some(2),
    };
    for (k, tag, kind) in [
        (
            CommandKind::DeclareQa { needs: true },
            CmdTag::DeclareQa,
            "declare-qa",
        ),
        (
            CommandKind::RecordSpikeReport { report: file },
            CmdTag::RecordSpikeReport,
            "record-spike-report",
        ),
        (
            CommandKind::AcceptSpike { no_follow_up: None },
            CmdTag::AcceptSpike,
            "accept-spike",
        ),
        (
            CommandKind::AcceptSpike {
                no_follow_up: Some(TRICKY.into()),
            },
            CmdTag::AcceptSpike,
            "accept-spike",
        ),
    ] {
        assert_eq!(serde_json::to_value(&k).unwrap()["kind"], kind);
        assert_eq!(CmdTag::of(&k), tag);
        roundtrip!(CmdTag, tag);
        roundtrip!(CommandKind, k);
    }
    let k: CommandKind = serde_json::from_str(r#"{"kind":"declare-qa","needs":false}"#).unwrap();
    assert_eq!(k, CommandKind::DeclareQa { needs: false });
    let k: CommandKind = serde_json::from_str(r#"{"kind":"accept-spike"}"#).unwrap();
    assert_eq!(k, CommandKind::AcceptSpike { no_follow_up: None });

    // `needsQa` absent or null = undeclared.
    let base = r#"{"type":"task","status":"draft","title":"t","description":"","project":"p","repo":"r","agent":null,"model":null,"effort":null,"relatesTo":[],"quote":null"#;
    for (tail, want) in [
        (r#","needsQa":true}"#, Some(true)),
        (r#","needsQa":false}"#, Some(false)),
        (r#","needsQa":null}"#, None),
        ("}", None),
    ] {
        let c: CreateItem = serde_json::from_str(&format!("{base}{tail}")).unwrap();
        assert_eq!(c.needs_qa, want, "{tail}");
        roundtrip!(CreateItem, c);
    }

    for op in [
        Op::QaDeclared {
            from: None,
            to: true,
        },
        Op::QaDeclared {
            from: Some(true),
            to: false,
        },
        Op::SpikeReport(att()),
        Op::SpikeAccepted(Box::new(accept())),
    ] {
        roundtrip!(Op, op);
    }
    assert!(size_of::<Event>() <= 128, "Event {}", size_of::<Event>());

    for a in [
        Action::DeclareQa,
        Action::RecordSpikeReport,
        Action::AcceptSpike,
    ] {
        roundtrip!(Action, a);
        roundtrip!(RuleError, RuleError::TaskOnly { action: a });
    }
    roundtrip!(RuleError, RuleError::QaByDeclaration);
    for e in [
        RuleError::CasesInvalid { line: 7 },
        RuleError::CaseMismatch {
            case: TRICKY.into(),
        },
        RuleError::NoTestCases,
        RuleError::DocNotAllowed {
            doc: DocKind::Design,
        },
    ] {
        roundtrip!(RuleError, e);
    }
    assert_eq!(
        serde_json::to_string(&DocSet::ALL).unwrap(),
        r#"["requirements","design","test-cases","tasks"]"#
    );
    assert_eq!(DocSet::LEGACY_ALL, DocSet::ALL.without(DocKind::TestCases));
    roundtrip!(Field, Field::NeedsQa);
    assert_eq!(serde_json::to_value(Field::NeedsQa).unwrap(), "needs-qa");
    roundtrip!(FlagReason, FlagReason::SpikeReview);
    roundtrip!(FlagReason, FlagReason::CiAuth);
    roundtrip!(FlagReason, FlagReason::CiStalled);
    roundtrip!(FlagReason, FlagReason::AgentUnreachable);
    for woken in [None, Some(Millis(5))] {
        roundtrip!(FlagReason, FlagReason::AgentStopped { woken });
    }
    let nudge = Nudge {
        to: NudgeTo::Foreman,
        why: NudgeWhy::Late,
        step: OpenStep::ApproveDoc(DocKind::Design),
    };
    roundtrip!(Op, Op::Nudge(nudge));
    roundtrip!(CommandKind, CommandKind::RecordNudge(nudge));
    for (p, f) in [
        (Pre::QaDeclared, PreFailure::QaUndeclared),
        (Pre::SpikeReport, PreFailure::SpikeReportMissing),
        (Pre::SpikeAccepted, PreFailure::SpikeNotAccepted),
        (Pre::FollowUp, PreFailure::FollowUpMissing),
    ] {
        roundtrip!(Pre, p);
        roundtrip!(
            PreconditionReport,
            PreconditionReport {
                row: RowId::T15,
                checked: PreSet::of(p).with(Pre::CleanupDone),
                failed: PreSet::of(p),
                primary: f,
            }
        );
    }
    assert!(serde_json::from_str::<Pre>(r#""all-stages-skipped""#).is_err());

    let op = op();
    let err = rule_error();
    let docs: [DocState; 4] = Default::default();
    let v = item_view(&op, &err, &docs, &[]);
    absent(&v, &["needsQa", "spike"]);
    roundtrip!(
        ItemView,
        ItemView {
            priority: None,
            size: None,
            category: None,
            missing_experts: None,
            ty: ItemType::Task,
            needs_qa: Some(false),
            ..v.clone()
        }
    );
    let spiked = ItemView {
        priority: None,
        size: None,
        category: None,
        missing_experts: None,
        ty: ItemType::Spike,
        spike: Some(Cow::Owned(spike())),
        ..v
    };
    has(&spiked, &[r#""spike":{"report":"#, r#""accepted":{"by":"#]);
    roundtrip!(ItemView, spiked);
}

/// listen-addresses DD7, Data Models: refusal codes, the new action, the settings entry, the
/// views and `DaemonInfo.listen` (absent when empty, so older bodies are unchanged).
#[test]
fn listen_addresses_wire() {
    use ListenRefusal as L;
    for (code, tag) in [
        (L::AlreadyOn, "already-on"),
        (L::LoopbackFixed, "loopback-fixed"),
        (L::InvalidAddress, "invalid-address"),
        (L::AddressNotAllowed, "address-not-allowed"),
        (L::Duplicate, "duplicate"),
        (L::TooMany, "too-many"),
        (L::UnencryptedNotAllowed, "unencrypted-not-allowed"),
        (L::LoopbackOnly, "loopback-only"),
        (L::NotServing, "not-serving"),
        (L::NotConfigured, "not-configured"),
    ] {
        let e = RuleError::Listen { code };
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            format!(r#"{{"listen":{{"code":"{tag}"}}}}"#)
        );
        assert_eq!(e.to_string(), code.to_string());
        roundtrip!(RuleError, e);
    }
    assert_eq!(
        L::UnencryptedNotAllowed.to_string(),
        "Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session."
    );
    assert_eq!(
        serde_json::to_value(Action::SetListenAddrs).unwrap(),
        "set-listen-addrs"
    );
    roundtrip!(
        RuleError,
        RuleError::HumanOnly {
            action: Action::SetListenAddrs
        }
    );
    assert_eq!(
        serde_json::to_value(Action::SetCardsPerColumn).unwrap(),
        "set-cards-per-column"
    );

    let a: ListenAddr = serde_json::from_str(r#"{"addr":"fd7a:115c:a1e0:0:0:0:0:1"}"#).unwrap();
    assert!(!a.allow_unencrypted);
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        r#"{"addr":"fd7a:115c:a1e0::1"}"#
    );
    roundtrip!(
        ListenAddr,
        ListenAddr {
            addr: "192.168.1.20".parse().unwrap(),
            allow_unencrypted: true,
        }
    );
    let req: AddListenAddr = serde_json::from_str(r#"{"addr":"not an ip"}"#).unwrap();
    assert_eq!((&*req.addr, req.allow_unencrypted), ("not an ip", false));
    assert!(serde_json::from_str::<AddListenAddr>(r#"{"addr":"x","port":1}"#).is_err());
    roundtrip!(
        PairRequest,
        PairRequest {
            addr: TRICKY.into()
        }
    );

    let entry = ListenEntry {
        addr: "fd7a:115c:a1e0::1".into(),
        url: "http://[fd7a:115c:a1e0::1]:4417".into(),
        iface: Some("utun4 Tailscale".into()),
        tailscale: true,
        allow_unencrypted: false,
        state: ListenState::AddrInUse,
    };
    let json = serde_json::to_string(&entry).unwrap();
    assert!(
        json.ends_with(r#""tailscale":true,"allowUnencrypted":false,"state":"addr-in-use"}"#),
        "{json}"
    );
    roundtrip!(
        ListenView,
        ListenView {
            port: 4417,
            loopback: "127.0.0.1:4417".into(),
            addrs: vec![entry.clone()],
            candidates: vec![ListenCandidate {
                addr: "192.168.1.31".into(),
                iface: "en1".into(),
                tailscale: false,
            }],
            desk: true,
        }
    );
    let link = PairLink {
        url: "http://100.101.102.103:4417/open#t=secret-token".into(),
        expires_at: Millis(60_000),
        qr: vec!["101".into(), "010".into(), "101".into()],
    };
    assert!(
        serde_json::to_string(&link)
            .unwrap()
            .contains(r#""expiresAt":60000"#)
    );
    let dbg = format!("{link:?}");
    assert!(!dbg.contains("secret") && !dbg.contains("101"), "{dbg}");
    roundtrip!(PairLink, link);

    let base = DaemonInfo {
        version: "0.0.1",
        build: "b",
        uptime_ms: 1,
        ui_addr: "127.0.0.1:1",
        ui: UiState::Ok,
        cli_socket: "/scratch/sock",
        starts_at_login: None,
        orca_install_dir: None,
        watch_journal: None,
        read_marks: None,
        web: None,
        host: None,
        listen: Vec::new(),
    };
    absent(&base, &["listen"]);
    let d = DaemonInfo {
        listen: vec![entry],
        ..base
    };
    let json = serde_json::to_string(&d).unwrap();
    assert!(json.ends_with(r#""state":"addr-in-use"}]}"#), "{json}");
    roundtrip!(DaemonInfo, d);
}

/// experts D11: one line per `ConsultLine` variant.
#[test]
fn consult_lines_wire() {
    let id = ConsultId::from_raw([0x3f, 0x9a, 0x12, 0xbc, 0x04]);
    let by = Actor::Agent(AgentActor {
        handle: parse_handle("term_ab").unwrap(),
        agent: parse_agent_name("claude").unwrap(),
        model: Some(parse_model_name("opus").unwrap()),
        foreman: false,
    });
    roundtrip!(
        ConsultLine,
        ConsultLine::Started {
            id,
            turn: 1,
            at: Millis(10),
            by,
            expert: ExpertRef::Project(ProjectEventId::from_raw([1; 5])),
            rev: Some(ProjectEventId::from_raw([2; 5])),
            name: "PostgreSQL DBA".into(),
            agent: RoleAgent::builtin(),
            machine: text::parse_machine_name("mac-7f3a").unwrap(),
            terminal: parse_handle("term_e1").unwrap(),
            q: TRICKY.into(),
            files: vec![ConsultFile {
                name: "docs/design.md".into(),
                bytes: 1234,
                sha256: hash(),
            }],
        }
    );
    roundtrip!(
        ConsultLine,
        ConsultLine::Sent {
            id,
            turn: 1,
            sent_at: Millis(20),
            git: Some(GitSnapshot {
                root: "/wt".into(),
                files: vec![
                    GitFile {
                        path: "a.rs".into(),
                        sha256: Some(hash()),
                    },
                    GitFile {
                        path: "gone.rs".into(),
                        sha256: None,
                    },
                ],
            }),
        }
    );
    roundtrip!(
        ConsultLine,
        ConsultLine::Stop {
            id,
            turn: 1,
            at: Millis(30),
            by: Actor::Human,
        }
    );
    roundtrip!(
        ConsultLine,
        ConsultLine::Ended {
            id,
            turn: 1,
            at: Millis(40),
            outcome: TurnOutcome::Answered {
                a: TRICKY.into(),
                cut: true,
            },
            ms: 30,
            changed_while_working: Some(vec!["a.rs".into()]),
            whole_wait: true,
        }
    );
    roundtrip!(
        ConsultLine,
        ConsultLine::Ended {
            id,
            turn: 2,
            at: Millis(50),
            outcome: TurnOutcome::Failed {
                reason: FailReason::Stopped,
            },
            ms: 0,
            changed_while_working: None,
            whole_wait: false,
        }
    );
    roundtrip!(
        ConsultLine,
        ConsultLine::Ended {
            id,
            turn: 2,
            at: Millis(50),
            outcome: TurnOutcome::Failed {
                reason: FailReason::NoAnswer,
            },
            ms: 0,
            changed_while_working: None,
            whole_wait: false,
        }
    );
}

/// Review CTR-4: the posted body carries no server-owned field; one is refused.
#[test]
fn consult_post_wire() {
    let id = ConsultId::from_raw([0x3f, 0x9a, 0x12, 0xbc, 0x04]);
    let started = ConsultPost::Started {
        id,
        turn: 1,
        at: Millis(10),
        expert: ExpertRef::Project(ProjectEventId::from_raw([1; 5])),
        rev: None,
        terminal: parse_handle("term_e1").unwrap(),
        q: TRICKY.into(),
        files: vec![],
    };
    let json = serde_json::to_string(&started).unwrap();
    roundtrip!(ConsultPost, started);
    // A global expert's start names its `rev` (global-experts D5).
    roundtrip!(
        ConsultPost,
        ConsultPost::Started {
            id,
            turn: 1,
            at: Millis(10),
            expert: ExpertRef::Global,
            rev: Some(ProjectEventId::from_raw([2; 5])),
            terminal: parse_handle("term_e1").unwrap(),
            q: TRICKY.into(),
            files: vec![],
        }
    );
    assert!(
        json.starts_with(r#"{"line":"started","id":"cs_3f9a12bc04""#),
        "{json}"
    );
    let owned = json.replacen('{', r#"{"by":"human","#, 1);
    assert!(
        serde_json::from_str::<ConsultPost>(&owned).is_err(),
        "{owned}"
    );
    roundtrip!(
        ConsultPost,
        ConsultPost::Sent {
            id,
            turn: 1,
            sent_at: Millis(20),
            git: None,
        }
    );
    roundtrip!(
        ConsultPost,
        ConsultPost::Ended {
            id,
            turn: 1,
            at: Millis(40),
            outcome: TurnOutcome::Failed {
                reason: FailReason::Closed,
            },
            ms: 0,
            changed_while_working: None,
            whole_wait: false,
        }
    );
}

#[test]
fn pause_agents_wire() {
    let view = PauseView {
        project: "pernix".into(),
        name: "Pernix".into(),
        reason: Some(TRICKY.into()),
        by: PauseBy::Foreman,
        at: Millis(7),
    };
    let no_reason = PauseView {
        reason: None,
        by: PauseBy::Human,
        ..view.clone()
    };
    absent(&no_reason, &["reason"]);
    roundtrip!(PauseView, no_reason);
    let line = WatchLine::Pause {
        pause: PauseEvent {
            n: 3,
            project: "pernix".into(),
            name: "Pernix".into(),
            paused: true,
            reason: Some(TRICKY.into()),
            by: PauseBy::Foreman,
            at: Millis(7),
        },
    };
    let json = serde_json::to_string(&line).unwrap();
    assert!(
        json.starts_with(r#"{"type":"pause","pause":{"n":3,"project":"pernix""#),
        "{json}"
    );
    roundtrip!(WatchLine, line);
    let line = WatchLine::News {
        news: pernix_model::wire::NewsEvent {
            n: 1,
            text: "New rule".into(),
            at: Millis(7),
        },
    };
    assert_eq!(
        serde_json::to_string(&line).unwrap(),
        r#"{"type":"news","news":{"n":1,"text":"New rule","at":7}}"#
    );
    roundtrip!(WatchLine, line);
    let seen = AgentSeen {
        project: Some("pernix".into()),
        who: AgentWho::Worker,
        title: Some(TRICKY.into()),
        state: AgentState::Waiting,
    };
    let other = AgentSeen {
        project: None,
        who: AgentWho::Other,
        title: None,
        state: AgentState::Unseen,
    };
    absent(&other, &["project", "title"]);
    let board = |pauses, restart| Board {
        entries: vec![],
        at: Millis(2),
        in_progress: None,
        cards_per_column: None,
        message_questions: None,
        pauses,
        restart,
    };
    roundtrip!(
        Board,
        board(
            Some(vec![view.clone()]),
            Some(vec![seen.clone(), other.clone()])
        )
    );
    let json = serde_json::to_string(&board(None, None)).unwrap();
    assert!(
        !json.contains("pauses") && !json.contains("restart"),
        "{json}"
    );
    roundtrip!(Board, board(None, None));
    roundtrip!(AgentSeen, seen);
    roundtrip!(AgentSeen, other);
    roundtrip!(
        Pauses,
        Pauses {
            pauses: vec![view.clone()]
        }
    );
    roundtrip!(PauseView, view);
}

/// assist-agent R2.2, R2.3, D5, D6, D8: the Form help wire types round-trip, and each refusal
/// names what the person can change.
#[test]
fn ai_help_wire() {
    let entry = RoleAgent {
        agent: parse_agent_name("codex").unwrap(),
        model: None,
        effort: None,
    };
    let at = Millis(7);
    roundtrip!(
        AiHelpSet,
        AiHelpSet {
            entry: Some(entry),
            at,
            by: Actor::Human,
            quote: Some(TRICKY.into()),
        }
    );
    roundtrip!(
        AiHelpSet,
        AiHelpSet {
            entry: None,
            at,
            by: Actor::Human,
            quote: None,
        }
    );
    let view = AiHelpView {
        entry: Some(entry),
        built_in: RoleAgent::ai_help_builtin(),
        agents: vec!["claude".into(), "codex".into()],
        history: vec![AiHelpSet {
            entry: Some(entry),
            at,
            by: Actor::Human,
            quote: None,
        }],
    };
    roundtrip!(AiHelpView, view);
    roundtrip!(
        SetAiHelp,
        SetAiHelp {
            entry: Some(entry),
            quote: Some(TRICKY.into()),
        }
    );
    roundtrip!(
        SetAiHelp,
        SetAiHelp {
            entry: None,
            quote: None
        }
    );
    roundtrip!(
        AiHelpState,
        AiHelpState {
            agent: "codex".into(),
            state: AiHelpAvailability::NotOffered,
        }
    );

    let refusal = |code| RuleError::AiHelp {
        code: Box::new(code),
    };
    let agent = refusal(AiHelpRefusal::Agent {
        agent: "opencode".into(),
    });
    assert_eq!(
        agent.to_string(),
        "Form help can't run on opencode. Choose claude or codex."
    );
    let model = refusal(AiHelpRefusal::Model {
        agent: "claude".into(),
        model: "x".into(),
    });
    assert_eq!(model.to_string(), r#"claude doesn't offer the model "x"."#);
    let effort = refusal(AiHelpRefusal::Effort {
        model: "haiku".into(),
        effort: "x".into(),
    });
    assert_eq!(effort.to_string(), r#"haiku doesn't offer the effort "x"."#);
    roundtrip!(RuleError, agent);
    roundtrip!(RuleError, model);
    roundtrip!(RuleError, effort);
}

/// it_6ecb454421 task 7: a global expert's assignment line keeps its computer; a line without
/// one (project expert, older pernixd) reads as `None` and writes no key. The view names the
/// computer of an `only-on` row.
#[test]
fn expert_assign_computer_wire() {
    let line = ExpertAssignLine::Assigned {
        key: parse_idem_key("k1").unwrap(),
        at: Millis(10),
        by: Actor::Human,
        channel: Channel::CliHuman,
        expert: ProjectEventId::from_raw([1; 5]),
        name: "Release helper".into(),
        agent: parse_agent_name("claude").unwrap(),
        model: None,
        part: ItemPart::Whole,
        computer: Some(text::parse_machine_name("mac-7f3a").unwrap()),
        required: true,
    };
    let v = serde_json::to_value(&line).unwrap();
    roundtrip!(ExpertAssignLine, line);
    assert_eq!(v["computer"], "mac-7f3a");
    let mut old = v;
    old.as_object_mut().unwrap().remove("computer");
    let back = ExpertAssignLine::deserialize(&old).unwrap();
    assert!(matches!(
        back,
        ExpertAssignLine::Assigned { computer: None, .. }
    ));
    assert!(!serde_json::to_string(&back).unwrap().contains("computer"));
    let row = AssignedExpert {
        expert: ProjectEventId::from_raw([1; 5]),
        name: "Release helper".into(),
        description: "".into(),
        agent: "claude".into(),
        model: None,
        part: ItemPart::Whole,
        by: Actor::Human,
        at: Millis(10),
        state: ExpertRowState::OnlyOn,
        computer: Some("mac-7f3a".into()),
        asked: ExpertAsked {
            count: 0,
            last_by: None,
            last_role: None,
            last_at: None,
        },
        required: true,
        answered: false,
    };
    let v = serde_json::to_value(&row).unwrap();
    roundtrip!(AssignedExpert, row);
    assert_eq!(v["state"], "only-on");
    assert_eq!(v["computer"], "mac-7f3a");
    assert_eq!(
        serde_json::to_value(ExpertRowState::RemovedComputer).unwrap(),
        "removed-computer"
    );
}

/// wait-permission D12, D13, D15: an agent wait is absent-when-none, and a start that failed while
/// waiting keeps its Op and line shape.
#[test]
fn agent_wait_and_start_blocked_wire() {
    let wait = AgentWait {
        role: WaitRole::Architect,
        name: None,
        agent: parse_agent_name("claude").unwrap(),
        model: None,
        kind: WaitKind::Permission,
        since: Millis(1),
        terminal: parse_handle("term_0b7a11").unwrap(),
        dispatch: None,
    };
    let json = serde_json::to_value(&wait).unwrap();
    assert_eq!(json["role"], "architect");
    assert_eq!(json["kind"], "permission");
    for absent in ["name", "model", "dispatch"] {
        assert!(json.get(absent).is_none(), "{json}");
    }
    roundtrip!(
        AgentWait,
        AgentWait {
            role: WaitRole::Expert,
            name: Some(TRICKY.into()),
            agent: parse_agent_name("claude").unwrap(),
            model: Some(parse_model_name("claude-opus-5-5").unwrap()),
            kind: WaitKind::SignIn,
            since: Millis(1),
            terminal: parse_handle("term_0b7a11").unwrap(),
            dispatch: Some(text::parse_dispatch_id("ctx_0123456789ab").unwrap()),
        }
    );
    roundtrip!(AgentWait, wait);

    let (view_op, view_err) = (op(), rule_error());
    let docs: [DocState; 4] = Default::default();
    let view = serde_json::to_value(item_view(&view_op, &view_err, &docs, &[])).unwrap();
    assert!(view.get("waits").is_none(), "{view}");

    let op = Op::StartBlocked(Box::new(StartBlockedOp {
        role: WaitRole::Worker,
        agent: parse_agent_name("claude").unwrap(),
        dispatch: Some(text::parse_dispatch_id("ctx_0123456789ab").unwrap()),
        reason: TRICKY.into(),
        kind: WaitKind::Trust,
        terminal: parse_handle("term_0b7a11").unwrap(),
    }));
    roundtrip!(Op, op);
    roundtrip!(
        StartBlockedLine,
        StartBlockedLine {
            key: parse_idem_key("sb-0123456789abcdef").unwrap(),
            at: Millis(2),
            role: WaitRole::Coordinator,
            agent: parse_agent_name("claude").unwrap(),
            dispatch: None,
            reason: "failed".into(),
            kind: WaitKind::Other,
            terminal: parse_handle("term_0b7a11").unwrap(),
        }
    );
}

/// required-consult D1, D6: the mark is written only when set, an older line reads as not
/// required, and the approval record keeps its names.
#[test]
fn expert_assign_required_wire() {
    let key = parse_idem_key("k2").unwrap();
    let expert = ProjectEventId::from_raw([1; 5]);
    let changed = |required: bool, was_required: bool| ExpertAssignLine::Changed {
        key,
        at: Millis(10),
        by: Actor::Human,
        channel: Channel::Ui,
        from: expert,
        from_name: "PostgreSQL DBA".into(),
        expert,
        name: "PostgreSQL DBA".into(),
        agent: parse_agent_name("claude").unwrap(),
        model: None,
        part: ItemPart::Design,
        computer: None,
        required,
        was_required,
    };
    let unmarked = changed(false, false);
    assert!(
        !serde_json::to_string(&unmarked)
            .unwrap()
            .contains("required")
    );
    roundtrip!(ExpertAssignLine, unmarked);
    let marked = changed(true, true);
    let v = serde_json::to_value(&marked).unwrap();
    assert_eq!(
        (&v["required"], &v["wasRequired"]),
        (&Value::Bool(true), &Value::Bool(true))
    );
    roundtrip!(ExpertAssignLine, marked);

    let record = ExpertAssignLine::ApprovedWithout {
        key,
        at: Millis(20),
        by: Actor::Human,
        channel: Channel::Ui,
        doc: DocKind::Design,
        experts: vec![MissingExpert {
            expert,
            name: "PostgreSQL DBA".into(),
        }],
    };
    let v = serde_json::to_value(&record).unwrap();
    assert_eq!(v["line"], "approved-without");
    assert_eq!(v["doc"], "design");
    roundtrip!(ExpertAssignLine, record);
}

/// expert-projects D5, D6: the save body with each op, the answer, and the refusal detail.
#[test]
fn expert_save_wire() {
    let expert = ProjectEventId::from_raw([1; 5]);
    let key = parse_project_key("pernix").unwrap();
    let other = parse_project_key("sync").unwrap();
    let save = ExpertSave::Save {
        expert: Some(expert),
        name: Some("PostgreSQL DBA".into()),
        description: Some(TRICKY.into()),
        instructions: Some(TRICKY.into()),
        agent: Some(RoleAgent::builtin()),
        reason: None,
        projects: vec![
            ProjectChange::Add {
                project: key,
                git: Some(true),
            },
            ProjectChange::Add {
                project: other,
                git: None,
            },
            ProjectChange::Remove { project: key },
            ProjectChange::Git {
                project: other,
                git: false,
            },
        ],
    };
    let v = serde_json::to_value(&save).unwrap();
    assert_eq!(v["kind"], "save");
    assert_eq!(v["projects"][0]["op"], "add");
    assert_eq!(v["projects"][2]["op"], "remove");
    assert_eq!(v["projects"][3]["op"], "git");
    roundtrip!(ExpertSave, save);

    // A save with only a git choice names no field, and a misspelled field is refused (R12.2).
    let mut git_only = serde_json::json!({
        "kind": "save",
        "expert": expert,
        "projects": [{"op": "git", "project": "pernix", "git": false}],
    });
    assert_eq!(
        ExpertSave::deserialize(&git_only).unwrap(),
        ExpertSave::Save {
            expert: Some(expert),
            name: None,
            description: None,
            instructions: None,
            agent: None,
            reason: None,
            projects: vec![ProjectChange::Git {
                project: key,
                git: false,
            }],
        }
    );
    git_only["instuctions"] = Value::from("x");
    assert!(ExpertSave::deserialize(&git_only).is_err());

    let remove = ExpertSave::Remove {
        expert,
        project: None,
        reason: Some(TRICKY.into()),
    };
    assert_eq!(serde_json::to_value(&remove).unwrap()["kind"], "remove");
    roundtrip!(ExpertSave, remove);
    let one = ExpertSave::Remove {
        expert,
        project: Some(key),
        reason: None,
    };
    let mut extra = serde_json::to_value(&one).unwrap();
    extra["x"] = Value::Bool(true);
    assert!(ExpertSave::deserialize(&extra).is_err());
    roundtrip!(ExpertSave, one);

    // A typo in a git choice is refused, never read as the default (expert-projects D5).
    let changes = [
        ProjectChange::Add {
            project: key,
            git: Some(true),
        },
        ProjectChange::Remove { project: key },
        ProjectChange::Git {
            project: key,
            git: false,
        },
    ];
    for change in changes {
        let mut v = serde_json::to_value(&change).unwrap();
        v["gti"] = Value::Bool(true);
        assert!(ProjectChange::deserialize(&v).is_err());
    }
    let remove_git = serde_json::json!({"op": "remove", "project": "pernix", "git": true});
    assert!(ProjectChange::deserialize(&remove_git).is_err());

    let saved = ExpertSaved {
        expert,
        complete: false,
        edit_saved: Some(false),
        projects: vec![ProjectSaved {
            project: key,
            did: Did::GitOff,
            code: SaveCode::Failed,
            reason: Some(ReasonView {
                code: ExpertReason::RepoClosed,
                repo: Some("repo-a".into()),
                text: TRICKY.into(),
            }),
            git: Some(true),
            text_in_repo: true,
            held: 1,
            repos: 2,
            computer: Some("m-7f3a".into()),
        }],
    };
    let v = serde_json::to_value(&saved).unwrap();
    assert_eq!(v["editSaved"], false);
    assert_eq!(v["projects"][0]["textInRepo"], true);
    assert_eq!(v["projects"][0]["did"], "git-off");
    assert_eq!(v["projects"][0]["reason"]["code"], "repo-closed");
    roundtrip!(ExpertSaved, saved);

    let refusal = ExpertSaveRefusal {
        code: ExpertSaveCode::NothingSaved,
        projects: vec![
            ProjectRefusal {
                project: key,
                reason: Some(ReasonView {
                    code: ExpertReason::RepoClosed,
                    repo: None,
                    text: TRICKY.into(),
                }),
            },
            ProjectRefusal {
                project: other,
                reason: None,
            },
        ],
    };
    let e = Error {
        kind: ErrorKind::ExpertSave,
        detail: ErrorDetail::ExpertSave(refusal),
        message: "Nothing was saved.",
    };
    let v = serde_json::to_value(&e).unwrap();
    assert_eq!(v["kind"], "expert-save");
    assert_eq!(v["detail"]["expert-save"]["code"], "nothing-saved");
    assert_eq!(
        v["detail"]["expert-save"]["projects"][1]["reason"],
        Value::Null
    );
    roundtrip!(Error, e);

    for code in [
        ExpertSaveCode::NameTaken,
        ExpertSaveCode::NotWritable,
        ExpertSaveCode::NoProject,
        ExpertSaveCode::NothingSaved,
        ExpertSaveCode::NoNewGlobal,
        ExpertSaveCode::NotInProject,
    ] {
        assert_eq!(serde_json::to_value(code).unwrap(), code.as_str());
    }
}

/// expert-projects D9, R14.1: a project row of `GET /api/experts` keeps its fields flat beside
/// `copies`. A row without `copies` still reads, with none.
#[test]
fn expert_lookup_project_row_carries_copies() {
    let rev = ProjectEventId::from_raw([1, 2, 3, 4, 5]);
    let expert = ExpertView {
        id: rev,
        rev,
        name: "PostgreSQL DBA",
        description: Cow::Borrowed("Indexes"),
        instructions: None,
        instructions_hidden: true,
        agent: "claude",
        model: None,
        effort: None,
        by: ActorView::Human,
        at: Millis(6),
        reason: None,
        added: ExpertAdded {
            by: ActorView::Human,
            at: Millis(5),
            reason: None,
        },
    };
    let copy = CopyView {
        project: parse_project_key("alpha").unwrap(),
        here: true,
        git: false,
        state: CopyState::Later,
        reason: Some(ReasonView {
            code: ExpertReason::RepoClosed,
            repo: Some("ra".into()),
            text: "repo ra: is not open".into(),
        }),
        by: ActorView::Human,
        at: Millis(7),
        text_in_repo: false,
    };
    let with = ExpertLookup::Project {
        expert: expert.clone(),
        copies: vec![copy],
    };
    roundtrip!(ExpertLookup, with);
    let row = ExpertLookup::Project {
        expert,
        copies: Vec::new(),
    };
    let mut v = serde_json::to_value(&row).unwrap();
    assert_eq!(v["scope"], "project");
    assert_eq!(v["name"], "PostgreSQL DBA");
    assert_eq!(v["copies"], serde_json::json!([]));
    v.as_object_mut().unwrap().remove("copies");
    assert_eq!(ExpertLookup::deserialize(&v).unwrap(), row);
}

/// Help chats 1 (design section 3): each sample parses and prints back the same JSON.
#[test]
fn help_chat_samples_round_trip() {
    fn same<T: serde::de::DeserializeOwned + serde::Serialize>(text: &str) -> T {
        let v: Value = serde_json::from_str(text).unwrap();
        let t: T = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(serde_json::to_value(&t).unwrap(), v, "{text}");
        t
    }

    let unsupported: HelpView = same(
        r#"{"state":"unsupported","agent":null,"terminal":null,"reason":null,"text":"Help doesn't work on Windows yet.","agents":[]}"#,
    );
    assert_eq!(unsupported.state, HelpState::Unsupported);
    let starting: HelpView = same(
        r#"{"state":"starting","agent":"claude","terminal":null,"reason":null,"text":"Claude is starting.","agents":[]}"#,
    );
    assert_eq!(starting.state, HelpState::Starting);
    let waiting: HelpView = same(
        r#"{"state":"waiting","agent":"claude","terminal":"term_a","reason":null,"text":"Claude asks once whether it may work in this folder. Choose Yes at the computer.","agents":[]}"#,
    );
    assert!(waiting.terminal.is_some());
    same::<HelpView>(
        r#"{"state":"not-set-up","agent":"claude","terminal":null,"reason":"Claude was closed before it was ready.","text":"Set up Help.","agents":[]}"#,
    );
    let no_agent: HelpView = same(
        r#"{"state":"no-agent","agent":null,"terminal":null,"reason":null,"text":"No agent can run Help.","agents":[{"agent":"claude","usable":false,"reason":"Not signed in"},{"agent":"codex","usable":false,"reason":"Can't use Pernix yet"}]}"#,
    );
    assert_eq!(no_agent.agents.len(), 2);
    let note: HelpAgent = same(
        r#"{"agent":"opencode","usable":true,"reason":null,"note":"Pernix can't check the sign-in"}"#,
    );
    assert!(note.note.is_some());
    same::<HelpAgent>(r#"{"agent":"claude","usable":false,"reason":"Not signed in"}"#);

    let head: ChatHead = same(
        r#"{"id":"ch_0a1b2c3d4e","title":"Where is the limit of open items","archivedAt":null,"openedBy":{"kind":"human"},"agent":{"agent":"opencode","model":null,"effort":null},"createdAt":1798800000000,"changedAt":1798800060000,"lastEntry":3,"state":"waiting-at-computer","wait":"permission","terminal":"term_a","newAnswer":false}"#,
    );
    assert_eq!(head.wait, Some(WaitKind::Permission));

    let view: ChatView = same(
        r#"{"chat":{"id":"ch_0a1b2c3d4e","title":"Where is the limit","archivedAt":null,"openedBy":{"kind":"human"},"agent":{"agent":"opencode","model":null,"effort":null},"createdAt":1798800000000,"changedAt":1798800060000,"lastEntry":3,"state":"waiting-at-computer","wait":"permission","terminal":"term_a","newAnswer":false},"earlier":false,"entries":[
 {"n":1,"kind":"turn","question":{"by":{"kind":"human"},"at":1798800000000,"text":"Where is the limit?","again":null},
  "state":"answered","queued":false,"notes":[{"at":1798800004000,"text":"I am looking in Settings."}],
  "answer":{"by":{"kind":"help"},"agent":{"agent":"claude","model":"opus","effort":"medium"},"at":1798800009000,
   "text":"In **Settings**.","html":"<p>In <strong>Settings</strong>.</p>","taken":null,
   "sources":[{"kind":"page","path":"/settings"},{"kind":"item","id":"it_d91e4d3f3a"},{"kind":"file","path":"/p/weather/docs/limits.md","line":12,"label":"weather/docs/limits.md"}],
   "items":["it_d91e4d3f3a"]},
  "reason":null,"detail":null,"wait":null,"terminal":null},
 {"n":2,"kind":"agent","at":1798800020000,"from":{"agent":"claude","model":"opus","effort":"medium"},"to":{"agent":"opencode","model":null,"effort":null}},
 {"n":3,"kind":"turn","question":{"by":{"kind":"human"},"at":1798800030000,"text":"And the default?","again":null},
  "state":"waiting-at-computer","queued":false,"notes":[],"answer":null,"reason":null,"detail":"OpenCode waits for a permission.","wait":"permission","terminal":"term_a"}]}"#,
    );
    assert_eq!(view.entries.len(), 3);

    let hit: Hit = same(
        r#"{"chat":"ch_0a1b2c3d4e","title":"Where is the limit of open items","archived":false,"changedAt":1798800060000,"archivedAt":null,"where":"answer","entry":1,"snippet":"In Settings."}"#,
    );
    assert_eq!(hit.place, HitWhere::Answer);

    let event: ChatEvent = same(r#"{"chat":"ch_0a1b2c3d4e","change":"turn","entry":3}"#);
    assert_eq!(event.change, ChatChange::Turn);
    same::<HelpEvent>("{}");

    let refused: RuleError = same(r#"{"chat":{"code":"turn-runs"}}"#);
    assert_eq!(
        refused.to_string(),
        "An answer is running. You can stop it."
    );
    let not_ready: RuleError = same(
        r#"{"chat":{"code":"help-not-ready","help":{"state":"no-agent","agent":null,"terminal":null,"reason":null,"text":"No agent can run Help.","agents":[{"agent":"claude","usable":false,"reason":"Not signed in"},{"agent":"codex","usable":false,"reason":"Can't use Pernix yet"}]}}}"#,
    );
    assert_eq!(
        not_ready.to_string(),
        "Help isn't ready. Run: pernix chat setup"
    );
    for code in [
        r#"{"chat":{"code":"no-turn"}}"#,
        r#"{"chat":{"code":"not-repeatable"}}"#,
        r#"{"chat":{"code":"late"}}"#,
        r#"{"chat":{"code":"not-archived"}}"#,
        r#"{"chat":{"code":"agent-unusable","reason":"Not signed in"}}"#,
        r#"{"chat":{"code":"orca-unreachable"}}"#,
        r#"{"chat":{"code":"windows"}}"#,
        r#"{"chat":{"code":"bad-source","reason":"Path has ..."}}"#,
        r#"{"chat":{"code":"read-only"}}"#,
    ] {
        same::<RuleError>(code);
    }
    assert_eq!(
        serde_json::to_value(RuleError::Chat(Box::new(ChatRefusal::OrcaUnreachable))).unwrap(),
        serde_json::json!({"chat":{"code":"orca-unreachable"}})
    );
}

/// Help chats 1 (R1.8): a question or answer by an unknown `kind` reads as another agent, not as
/// damage; the chat still parses.
#[test]
fn help_chat_unknown_author_kind() {
    assert_eq!(
        serde_json::from_str::<Author>(r#"{"kind":"robot"}"#).unwrap(),
        Author::Other
    );
    assert_eq!(
        serde_json::from_str::<Author>(r#"{"kind":"human"}"#).unwrap(),
        Author::Human
    );
    let turn: Turn = serde_json::from_str(
        r#"{"n":1,"question":{"by":{"kind":"robot"},"at":1,"text":"x","again":null},"state":"working","queued":false,"notes":[],"answer":null,"reason":null,"detail":null,"wait":null,"terminal":null}"#,
    )
    .unwrap();
    assert_eq!(turn.question.by, Author::Other);
    assert_eq!(turn.state, TurnState::Working);

    let reply: ReplySource = serde_json::from_str(r#"{"kind":"file","path":"/p/a.md"}"#).unwrap();
    assert_eq!(
        reply,
        ReplySource::File {
            path: "/p/a.md".into(),
            line: None
        }
    );
    assert!(
        serde_json::from_str::<ReplySource>(r#"{"kind":"file","path":"/p/a.md","label":"a"}"#)
            .is_err()
    );
}

/// Help chats 1 (design section 4): the stored `chat.json` and entry files parse and print back
/// the same JSON, a waiting turn keeps its `wait`.
#[test]
fn help_chat_stored_samples_round_trip() {
    fn same<T: serde::de::DeserializeOwned + serde::Serialize>(text: &str) -> T {
        let v: Value = serde_json::from_str(text).unwrap();
        let t: T = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(serde_json::to_value(&t).unwrap(), v, "{text}");
        t
    }

    let head: ChatFile = same(
        r#"{"v":1,"id":"ch_0a1b2c3d4e","title":"Where is the limit","titleBy":"first-words","openedBy":{"kind":"human"},"createdAt":1798800000000,"archivedAt":null,"agent":{"agent":"claude","model":"opus","effort":"medium"},"seen":1,"key":"k1"}"#,
    );
    assert_eq!(head.seen, 1);

    let turn: EntryFile = same(
        r#"{"kind":"turn","v":1,"n":1,"key":"k2","question":{"by":{"kind":"human"},"at":1798800000000,"text":"…","again":null},"state":"working","sent":{"at":1798800001000,"handle":"term_a","boot":"5f2c"},"tries":1,"notes":[],"answer":null,"reason":null,"detail":null,"wait":null}"#,
    );
    let EntryFile::Turn(turn) = turn else {
        panic!("turn entry")
    };
    assert_eq!(turn.state, TurnState::Working);

    let waiting: EntryFile = same(
        r#"{"kind":"turn","v":1,"n":3,"key":"k4","question":{"by":{"kind":"human"},"at":1798800030000,"text":"And the default?","again":null},"state":"waiting-at-computer","sent":{"at":1798800031000,"handle":"term_a","boot":"5f2c"},"tries":1,"notes":[],"answer":null,"reason":null,"detail":"OpenCode waits for a permission.","wait":"permission"}"#,
    );
    let EntryFile::Turn(waiting) = waiting else {
        panic!("turn entry")
    };
    assert_eq!(waiting.wait, Some(WaitKind::Permission));

    let file: EntryFile = same(
        r#"{"kind":"turn","v":1,"n":1,"key":"k3","question":{"by":{"kind":"human"},"at":1798800000000,"text":"Where is the limit?","again":null},"state":"answered","sent":null,"tries":1,"notes":[],"answer":{"by":{"kind":"help"},"agent":{"agent":"claude","model":"opus","effort":"medium"},"at":1798800009000,"text":"In **Settings**.","html":"<p>In <strong>Settings</strong>.</p>","taken":null,"sources":[{"kind":"file","path":"/p/weather/docs/limits.md","line":12,"label":"weather/docs/limits.md"}],"items":[]},"reason":null,"detail":null,"wait":null}"#,
    );
    let EntryFile::Turn(file) = file else {
        panic!("turn entry")
    };
    assert!(matches!(
        file.answer.map(|a| a.sources),
        Some(ref s) if matches!(s.first(), Some(ChatSource::File { label, .. }) if &**label == "weather/docs/limits.md")
    ));

    same::<EntryFile>(
        r#"{"kind":"agent","v":1,"n":2,"key":"k5","at":1798800020000,"from":{"agent":"claude","model":"opus","effort":"medium"},"to":{"agent":"opencode","model":null,"effort":null}}"#,
    );
}

/// Help chats 1 (R8.3, R14.3): `changedAt`, the request fingerprints and the keys of notes and
/// answers of a stored chat read back and print the same JSON.
#[test]
fn help_chat_stored_keys_and_times_round_trip() {
    fn same<T: serde::de::DeserializeOwned + serde::Serialize>(text: &str) -> T {
        let v: Value = serde_json::from_str(text).unwrap();
        let t: T = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(serde_json::to_value(&t).unwrap(), v, "{text}");
        t
    }

    let head: ChatFile = same(
        r#"{"v":1,"id":"ch_0a1b2c3d4e","title":"Where is the limit","titleBy":"first-words","openedBy":{"kind":"human"},"createdAt":1798800000000,"archivedAt":null,"agent":{"agent":"claude","model":"opus","effort":"medium"},"seen":0,"key":"k1","fp":"new [\"x\",null]","changedAt":1798800060000}"#,
    );
    assert_eq!(head.changed_at, Some(Millis(1798800060000)));

    let turn: EntryFile = same(
        r#"{"kind":"turn","v":1,"n":1,"key":"k3","fp":"send \"x\"","question":{"by":{"kind":"human"},"at":1798800000000,"text":"x","again":null},"state":"answered","sent":null,"tries":1,"notes":[],"answer":null,"reason":null,"detail":null,"wait":null,"changedAt":1798800009000,"replies":[{"key":"r1","fp":"reply {}"}]}"#,
    );
    let EntryFile::Turn(turn) = turn else {
        panic!("turn entry")
    };
    assert_eq!(turn.changed_at, Some(Millis(1798800009000)));
    assert_eq!(turn.replies.len(), 1);

    same::<EntryFile>(
        r#"{"kind":"agent","v":1,"n":2,"key":"k5","fp":"agent {}","at":1798800020000,"from":{"agent":"claude","model":"opus","effort":"medium"},"to":{"agent":"opencode","model":null,"effort":null}}"#,
    );
}
