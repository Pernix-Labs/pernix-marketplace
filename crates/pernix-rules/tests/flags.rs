//! Derived flags: each reason with its raise time, oldest reason, severity order,
//! terminal items, heartbeat boundary, determinism (R13).

mod support;

use pernix_model::text::parse_machine_name;
use pernix_model::*;
use pernix_rules::flags;
use support::*;

/// Observations with a fresh heartbeat, so active fixtures raise nothing from liveness.
fn quiet() -> Observations {
    Observations {
        last_heartbeat: Some(Millis(20)),
        ..Observations::default()
    }
}

fn run(item: &Item, board: &VecBoard, obs: &Observations) -> FlagSet {
    flags(item, board, obs, CAP, NOW)
}

/// The flag of `kind` raised on `item` with an empty board and quiet observations.
fn get(item: &Item, kind: FlagKind) -> Option<(FlagReason, Millis)> {
    run(item, &VecBoard::of(&[item]), &quiet())
        .get(kind)
        .map(|f| (f.reason, f.raised_at))
}

fn edge(n: u8, until: Until, at: i64) -> Dependency {
    Dependency {
        target: id(n),
        until,
        added_at: Millis(at),
    }
}

fn thread(n: u8, author: ActorRef, at: i64) -> Thread {
    Thread {
        id: ThreadId::from_raw([7, 7, 7, 7, n]),
        opened_by: author,
        at: Millis(at),
        state: ThreadState::Open,
        posts: vec![Post {
            id: PostId::from_raw([8, 8, 8, 8, n]),
            author,
            at: Millis(at),
            body: "question".into(),
            needs_reply: true,
            images: Box::new([]),
            cites: Box::new([]),
        }],
        title: None,
    }
}

fn pending_doc(item: &mut Item, doc: DocKind, at: i64) {
    let d = &mut item.docs.as_mut().unwrap()[doc as usize];
    d.gate = DocGate::PendingReview;
    d.submitted_at = Some(Millis(at));
}

fn blocked_by(
    status: Status,
    target: Status,
    until: Until,
    added: i64,
) -> Option<(FlagReason, Millis)> {
    let mut item = fixture(ItemType::Spec, status);
    item.deps.push(edge(2, until, added));
    let mut board = VecBoard::of(&[&item]);
    board.add(2, target);
    run(&item, &board, &quiet())
        .get(FlagKind::Blocked)
        .map(|f| (f.reason, f.raised_at))
}

#[test]
fn blocked_dependency_raised_at_later_of_status_and_edge() {
    let reason = |abandoned| FlagReason::Dependency {
        target: id(2),
        until: Until::Start,
        abandoned,
    };
    assert_eq!(
        blocked_by(Status::Planned, Status::InProgress, Until::Start, 150),
        Some((reason(false), Millis(150)))
    );
    assert_eq!(
        blocked_by(Status::Planned, Status::InProgress, Until::Start, 50),
        Some((reason(false), Millis(100)))
    );
    // D8: abandoned target stays unresolved and is named.
    assert_eq!(
        blocked_by(Status::Planned, Status::Abandoned, Until::Start, 50),
        Some((reason(true), Millis(100)))
    );
    assert_eq!(
        blocked_by(Status::Planned, Status::Done, Until::Start, 50),
        None
    );
}

#[test]
fn blocked_dependency_only_on_next_gated_move() {
    use Status::*;
    assert_eq!(blocked_by(Planned, InProgress, Until::Merge, 50), None);
    assert_eq!(blocked_by(Planned, InProgress, Until::Implement, 50), None);
    assert!(blocked_by(Specifying, InProgress, Until::Implement, 50).is_some());
    assert_eq!(blocked_by(Specifying, InProgress, Until::Merge, 50), None);
    assert!(blocked_by(Pr, InProgress, Until::Merge, 50).is_some());
    // Task T5 checks implement edges at start.
    let mut item = fixture(ItemType::Task, Planned);
    item.deps.push(edge(2, Until::Implement, 50));
    let mut board = VecBoard::of(&[&item]);
    board.add(2, InProgress);
    assert!(
        run(&item, &board, &quiet())
            .get(FlagKind::Blocked)
            .is_some()
    );
}

#[test]
fn blocked_capacity_at_planned() {
    let item = fixture(ItemType::Task, Status::Planned);
    let mut board = VecBoard::of(&[&item]);
    board.add(2, Status::InProgress);
    assert_eq!(run(&item, &board, &quiet()).get(FlagKind::Blocked), None);
    // QA is not counted (R13.3); a Specifying item fills the cap.
    board.add(3, Status::Qa);
    assert_eq!(run(&item, &board, &quiet()).get(FlagKind::Blocked), None);
    board.add(4, Status::Specifying);
    let f = run(&item, &board, &quiet()).get(FlagKind::Blocked).unwrap();
    assert_eq!((f.reason, f.raised_at), (FlagReason::Capacity, Millis(100)));
    // Not raised outside Planned.
    let draft = fixture(ItemType::Task, Status::Draft);
    assert_eq!(run(&draft, &board, &quiet()).get(FlagKind::Blocked), None);
}

#[test]
fn doc_approval_routes_by_auto_approve() {
    let mut item = fixture(ItemType::Spec, Status::Specifying);
    pending_doc(&mut item, DocKind::Design, 400);
    let foreman = Some((FlagReason::DocApproval(DocKind::Design), Millis(400)));
    assert_eq!(get(&item, FlagKind::WaitingForeman), foreman);
    assert_eq!(get(&item, FlagKind::WaitingHuman), None);
    item.auto_approve = Some(DocSet::NONE);
    assert_eq!(get(&item, FlagKind::WaitingHuman), foreman);
    assert_eq!(get(&item, FlagKind::WaitingForeman), None);
}

/// quiet-items R8.2 to R8.4: any open question to the human hides the foreman's label for a doc,
/// and only that one.
#[test]
fn open_question_hides_the_foreman_label_for_a_doc() {
    let mut item = fixture(ItemType::Spec, Status::Specifying);
    pending_doc(&mut item, DocKind::Design, 400);
    let doc = Some((FlagReason::DocApproval(DocKind::Design), Millis(400)));
    assert_eq!(get(&item, FlagKind::WaitingForeman), doc);
    item.threads.push(thread(1, ActorRef::Agent(0), 500));
    let asked = Some((FlagReason::ThreadTurn(item.threads[0].id), Millis(500)));
    assert_eq!(get(&item, FlagKind::WaitingForeman), None);
    assert_eq!(get(&item, FlagKind::WaitingHuman), asked);
    // Another foreman step keeps its label, although the doc is older.
    item.review.held_since = Some(Millis(600));
    let cap = Some((FlagReason::RoundCap(Stage::CodeReview), Millis(600)));
    assert_eq!(get(&item, FlagKind::WaitingForeman), cap);
    item.review.held_since = None;
    // Answered or resolved: the doc still waits.
    let open = item.threads[0].clone();
    item.threads[0].state = ThreadState::Resolved {
        by: ActorRef::Human,
        at: Millis(600),
        note: None,
    };
    assert_eq!(get(&item, FlagKind::WaitingForeman), doc);
    item.threads[0] = open;
    let answer = Post {
        author: ActorRef::Human,
        at: Millis(600),
        needs_reply: false,
        ..item.threads[0].posts[0].clone()
    };
    item.threads[0].posts.push(answer);
    assert_eq!(get(&item, FlagKind::WaitingForeman), doc);
}

/// quiet-items R5.7, R6.4: `asked` while a wait for the foreman runs, `close` once only closing is
/// left.
#[test]
fn asked_and_close_wait_on_foreman() {
    let mut item = fixture(ItemType::Spec, Status::InProgress);
    let (by, via) = (ActorRef::Agent(0), Channel::CliTerminal);
    let wait = |what: &str, until| Op::Waits {
        what: what.into(),
        until,
        again: false,
    };
    let mut log = |at: i64, op| {
        item.history
            .append(Millis(at), by, via, key(&format!("k{at}")), 0, op);
        get(&item, FlagKind::WaitingForeman)
    };
    let after = Millis(NOW.0 + 1);
    assert_eq!(log(200, wait("load test", after)), None);
    let asked = |at| Some((FlagReason::Asked, Millis(at)));
    assert_eq!(log(300, wait("foreman", after)), asked(300));
    assert_eq!(log(400, wait("foreman", after)), asked(400));
    let why = WaitEnd::LaterTurn;
    assert_eq!(log(500, Op::WaitEnded { why }), None);
    // Its time is over.
    assert_eq!(log(600, wait("foreman", NOW)), None);

    let mut item = fixture(ItemType::Spec, Status::Pr);
    let merged = Op::Merged(sha(2));
    item.history
        .append(Millis(700), ActorRef::System, via, key("m"), 0, merged);
    let close = |at| Some((FlagReason::Close, Millis(at)));
    assert_eq!(get(&item, FlagKind::WaitingForeman), close(700));
    let item = fixture(ItemType::Spike, Status::InProgress);
    assert_eq!(get(&item, FlagKind::WaitingForeman), close(40));
}

#[test]
fn thread_turn_human_on_open_threads_only() {
    let mut item = fixture(ItemType::Task, Status::InProgress);
    item.threads.push(thread(1, ActorRef::Agent(0), 400));
    let th = item.threads[0].id;
    assert_eq!(
        get(&item, FlagKind::WaitingHuman),
        Some((FlagReason::ThreadTurn(th), Millis(400)))
    );
    item.threads[0].state = ThreadState::Resolved {
        by: ActorRef::Human,
        at: Millis(500),
        note: None,
    };
    assert_eq!(get(&item, FlagKind::WaitingHuman), None);
    // Human asked: agents' turn, not the human's.
    item.threads[0] = thread(1, ActorRef::Human, 400);
    assert_eq!(get(&item, FlagKind::WaitingHuman), None);
}

#[test]
fn merge_permission_waits_on_human() {
    let mut item = fixture(ItemType::Task, Status::Pr);
    assert_eq!(get(&item, FlagKind::WaitingHuman), None); // permission granted
    item.pr.as_mut().unwrap().permission = None;
    let want = Some((FlagReason::MergePermission, Millis(61)));
    assert_eq!(get(&item, FlagKind::WaitingHuman), want);
    // Auto Merge on clears the wait for a Task as for a Spec (R9.2).
    item.auto_merge = Some(true);
    assert_eq!(get(&item, FlagKind::WaitingHuman), None);
    item.auto_merge = None;
    code_fail(&mut item);
    assert_eq!(get(&item, FlagKind::WaitingHuman), None); // QA not passed
    item.skips = Skips::NONE.with(Stage::Qa);
    assert_eq!(get(&item, FlagKind::WaitingHuman), want); // QA skipped
    item.pr.as_mut().unwrap().ci = Ci::Pending;
    assert_eq!(get(&item, FlagKind::WaitingHuman), None);
}

/// R8.7: a standing merge refusal raises Attention at the refusal time.
#[test]
fn merge_refused_needs_attention() {
    let mut item = fixture(ItemType::Task, Status::Pr);
    assert_eq!(get(&item, FlagKind::Attention), None);
    item.pr.as_mut().unwrap().merge_refused = Some(Box::new(MergeRefusal {
        at: Millis(70),
        head: sha(2),
        message: "protected".into(),
    }));
    assert_eq!(
        get(&item, FlagKind::Attention),
        Some((FlagReason::MergeRefused, Millis(70)))
    );
}

/// A Draft waits for no one by its state alone, whoever made it and whatever it was before (W5).
#[test]
fn draft_raises_no_flag_without_an_open_question() {
    let mut item = fixture(ItemType::Task, Status::Draft);
    item.actors.push(fm_agent());
    for by in [
        ActorRef::Human,
        ActorRef::Agent(3),
        ActorRef::Agent(0),
        ActorRef::System,
    ] {
        item.created_by = by;
        for stale_go in [false, true] {
            item.human_go = stale_go;
            assert_eq!(get(&item, FlagKind::WaitingHuman), None, "{by:?}");
        }
    }
}

/// An agent's open question on a Draft shows as the thread's turn, raised at the question.
#[test]
fn open_question_on_a_draft_raises_thread_turn() {
    let mut item = fixture(ItemType::Task, Status::Draft);
    let t = thread(1, ActorRef::Agent(0), 40);
    let id = t.id;
    item.threads.push(t);
    assert_eq!(
        get(&item, FlagKind::WaitingHuman),
        Some((FlagReason::ThreadTurn(id), Millis(40)))
    );
}

#[test]
fn agent_blocked_from_liveness() {
    let item = fixture(ItemType::Task, Status::InProgress);
    let obs = Observations {
        liveness: Some((Liveness::BlockedOnInput, Millis(700))),
        ..quiet()
    };
    let f = run(&item, &VecBoard::of(&[&item]), &obs)
        .get(FlagKind::WaitingHuman)
        .unwrap();
    assert_eq!(
        (f.reason, f.raised_at),
        (FlagReason::AgentBlocked, Millis(700))
    );
}

#[test]
fn agent_waiting_raises_agent_blocked_at_the_older_wait() {
    let item = fixture(ItemType::Task, Status::InProgress);
    let board = VecBoard::of(&[&item]);
    let at = |obs: Observations| {
        let f = run(&item, &board, &obs)
            .get(FlagKind::WaitingHuman)
            .unwrap();
        (f.reason, f.raised_at)
    };
    let waiting = |t| Observations {
        agent_waiting: Some(Millis(t)),
        ..quiet()
    };
    let blocked = |t| Observations {
        liveness: Some((Liveness::BlockedOnInput, Millis(t))),
        ..quiet()
    };
    assert_eq!(at(waiting(700)), (FlagReason::AgentBlocked, Millis(700)));
    assert_eq!(at(blocked(500)), (FlagReason::AgentBlocked, Millis(500)));
    let both = Observations {
        liveness: Some((Liveness::BlockedOnInput, Millis(500))),
        ..waiting(700)
    };
    assert_eq!(at(both), (FlagReason::AgentBlocked, Millis(500)));
}

#[test]
fn expert_waiting_while_observed() {
    let item = fixture(ItemType::Task, Status::InProgress);
    let cs = ConsultId::from_raw([7; 5]);
    let obs = Observations {
        expert_waiting: Some((cs, Millis(700))),
        ..quiet()
    };
    let board = VecBoard::of(&[&item]);
    let f = run(&item, &board, &obs)
        .get(FlagKind::WaitingHuman)
        .unwrap();
    assert_eq!(
        (f.reason, f.raised_at),
        (FlagReason::ExpertWaiting(cs), Millis(700))
    );
    // Cleared once the row works again or the turn ended.
    assert_eq!(
        run(&item, &board, &quiet()).get(FlagKind::WaitingHuman),
        None
    );
}

#[test]
fn pr_verdict_pending_waits_on_foreman() {
    let mut item = fixture(ItemType::Task, Status::Pr);
    let pr = item.pr.as_mut().unwrap();
    pr.verdict = PrVerdict::Pending;
    pr.verdict_at = None;
    pr.merged = None;
    assert_eq!(
        get(&item, FlagKind::WaitingForeman),
        Some((FlagReason::PrVerdict, Millis(60)))
    );
    item.pr.as_mut().unwrap().ci = Ci::Red(RedCause::Own);
    assert_eq!(get(&item, FlagKind::WaitingForeman), None);
}

#[test]
fn round_cap_held() {
    let mut item = fixture(ItemType::Task, Status::CodeReview);
    item.review.held_since = Some(Millis(300));
    assert_eq!(
        get(&item, FlagKind::WaitingForeman),
        Some((FlagReason::RoundCap(Stage::CodeReview), Millis(300)))
    );
    let mut item = fixture(ItemType::Task, Status::Qa);
    item.qa.held_since = Some(Millis(310));
    assert_eq!(
        get(&item, FlagKind::WaitingForeman),
        Some((FlagReason::RoundCap(Stage::Qa), Millis(310)))
    );
}

#[test]
fn qa_env_fail_on_current_run() {
    let mut item = fixture(ItemType::Task, Status::Qa);
    item.qa.runs[0].cases = Box::new([CaseResult {
        case: "TC1".into(),
        outcome: CaseOutcome::Fail(FailClass::Env),
        waiver: None,
    }]);
    assert_eq!(
        get(&item, FlagKind::WaitingForeman),
        Some((FlagReason::QaEnv, Millis(50)))
    );
    // A later passing run clears it.
    let mut pass = item.qa.runs[0].clone();
    pass.at = Millis(80);
    pass.cases = Box::new([CaseResult {
        case: "TC1".into(),
        outcome: CaseOutcome::Pass,
        waiver: None,
    }]);
    item.qa.runs.push(pass);
    assert_eq!(get(&item, FlagKind::WaitingForeman), None);
}

#[test]
fn attention_from_observations() {
    let item = fixture(ItemType::Task, Status::InProgress);
    let board = VecBoard::of(&[&item]);
    let cases = [
        (
            Observations {
                dispatch: Some((DispatchHealth::Failed, Millis(800))),
                ..quiet()
            },
            FlagReason::DispatchFailed,
        ),
        (
            Observations {
                dispatch: Some((DispatchHealth::Lost, Millis(800))),
                ..quiet()
            },
            FlagReason::DispatchLost,
        ),
        (
            Observations {
                liveness: Some((Liveness::TerminalGone, Millis(800))),
                ..quiet()
            },
            FlagReason::TerminalGone,
        ),
    ];
    for (obs, reason) in cases {
        let f = run(&item, &board, &obs).get(FlagKind::Attention).unwrap();
        assert_eq!((f.reason, f.raised_at), (reason, Millis(800)));
    }
    assert!(run(&item, &board, &quiet()).is_empty());
}

fn at_with(item: &Item, board: &VecBoard, obs: &Observations, now: i64) -> Option<FlagReason> {
    flags(item, board, obs, CAP, Millis(now))
        .get(FlagKind::Attention)
        .map(|f| f.reason)
}

/// R12.1, R12.5: the newest record decides; no name or no record leaves the item to every computer.
#[test]
fn home_follows_the_newest_record() {
    let here = parse_machine_name("mac-a").unwrap();
    let other = parse_machine_name("mac-b").unwrap();
    let mut item = fixture(ItemType::Task, Status::InProgress);
    assert!(item.home(Some(&other)), "record without a name");
    item.assignments[0].machine = Some(here);
    assert!(item.home(Some(&here)));
    assert!(!item.home(Some(&other)));
    assert!(!item.home(None));
    item.assignments.clear();
    assert!(item.home(Some(&other)), "no record");
}

#[test]
fn no_heartbeat_boundary() {
    let item = fixture(ItemType::Task, Status::InProgress); // assignment started at 10
    let board = VecBoard::of(&[&item]);
    let obs = Observations::default();
    let at = |now| flags(&item, &board, &obs, CAP, Millis(now)).get(FlagKind::Attention);
    assert_eq!(at(10 + 299_999), None);
    let f = at(10 + 300_000).unwrap();
    assert_eq!(
        (f.reason, f.raised_at),
        (FlagReason::NoHeartbeat, Millis(300_010))
    );
    // A heartbeat from before this assignment does not count.
    let stale = Observations {
        last_heartbeat: Some(Millis(5)),
        ..obs
    };
    assert!(
        flags(&item, &board, &stale, CAP, NOW)
            .get(FlagKind::Attention)
            .is_some()
    );
    // Another computer runs the agent: no flag about its silence here (R12.2).
    let away = Observations {
        elsewhere: true,
        ..obs
    };
    assert_eq!(at_with(&item, &board, &away, 10 + 300_000), None);
    // No open assignment, no flag.
    let pr = fixture(ItemType::Task, Status::Pr);
    assert_eq!(
        flags(&pr, &board, &obs, CAP, NOW).get(FlagKind::Attention),
        None
    );
}

#[test]
fn paused_open_assignment() {
    let mut item = fixture(ItemType::Task, Status::InProgress);
    item.assignments[0].pause = Some(Pause {
        at: Millis(500),
        sha: None,
        note: None,
    });
    assert_eq!(
        get(&item, FlagKind::Paused),
        Some((FlagReason::Paused, Millis(500)))
    );
}

#[test]
fn terminal_item_yields_only_tampered() {
    let mut item = fixture(ItemType::Task, Status::Done);
    item.pr.as_mut().unwrap().permission = None;
    item.review.held_since = Some(Millis(300));
    item.threads.push(thread(1, ActorRef::Agent(0), 400));
    let obs = Observations {
        liveness: Some((Liveness::TerminalGone, Millis(800))),
        dispatch: Some((DispatchHealth::Lost, Millis(800))),
        last_heartbeat: None,
        seal: Some((SealCheck::Mismatch, Millis(900))),
        ci_auth: Some(Millis(850)),
        ci_stalled: Some(Millis(840)),
        expert_waiting: Some((ConsultId::from_raw([1; 5]), Millis(860))),
        agent_waiting: Some(Millis(870)),
        elsewhere: false,
    };
    let board = VecBoard::of(&[&item]);
    let got: Vec<_> = run(&item, &board, &obs).iter().collect();
    assert_eq!(
        got,
        [Flag {
            kind: FlagKind::Tampered,
            reason: FlagReason::SealMismatch,
            raised_at: Millis(900),
        }]
    );
    let clean = Observations {
        seal: Some((SealCheck::Match, Millis(900))),
        ..obs
    };
    assert!(run(&item, &board, &clean).is_empty());
    // Mismatch on a non-terminal item is not Tampered.
    let live = fixture(ItemType::Task, Status::InProgress);
    let seal = Observations {
        seal: Some((SealCheck::Mismatch, Millis(900))),
        ..quiet()
    };
    assert!(run(&live, &board, &seal).get(FlagKind::Tampered).is_none());
}

#[test]
fn oldest_reason_wins() {
    let mut item = fixture(ItemType::Task, Status::Planned);
    item.deps.push(edge(2, Until::Start, 300));
    item.deps.push(edge(3, Until::Start, 200));
    let mut board = VecBoard::of(&[&item]);
    board.add(2, Status::Draft);
    board.add(3, Status::Draft);
    let f = run(&item, &board, &quiet()).get(FlagKind::Blocked).unwrap();
    assert_eq!(f.raised_at, Millis(200));
    assert!(matches!(f.reason, FlagReason::Dependency { target, .. } if target == id(3)));
    // Capacity at status_since (100) is older than both edges.
    board.add(4, Status::InProgress);
    board.add(5, Status::InProgress);
    let f = run(&item, &board, &quiet()).get(FlagKind::Blocked).unwrap();
    assert_eq!((f.reason, f.raised_at), (FlagReason::Capacity, Millis(100)));

    let mut spec = fixture(ItemType::Spec, Status::Specifying);
    spec.auto_approve = Some(DocSet::NONE);
    pending_doc(&mut spec, DocKind::Requirements, 900);
    spec.threads.push(thread(1, ActorRef::Agent(0), 400));
    assert_eq!(
        get(&spec, FlagKind::WaitingHuman),
        Some((FlagReason::ThreadTurn(spec.threads[0].id), Millis(400)))
    );
}

/// A Specifying Spec raising every non-terminal kind at once.
fn busy() -> (Item, VecBoard, Observations) {
    let mut item = fixture(ItemType::Spec, Status::Specifying);
    item.deps.push(edge(2, Until::Implement, 150));
    item.auto_approve = Some(DocSet::NONE.with(DocKind::Tasks));
    pending_doc(&mut item, DocKind::Design, 400);
    pending_doc(&mut item, DocKind::Tasks, 450);
    item.assignments[0].pause = Some(Pause {
        at: Millis(500),
        sha: None,
        note: None,
    });
    let mut board = VecBoard::of(&[&item]);
    board.add(2, Status::InProgress);
    (item, board, Observations::default())
}

#[test]
fn severity_order() {
    let (item, board, obs) = busy();
    let kinds: Vec<_> = run(&item, &board, &obs).iter().map(|f| f.kind).collect();
    assert_eq!(
        kinds,
        [
            FlagKind::Attention,
            FlagKind::WaitingHuman,
            FlagKind::WaitingForeman,
            FlagKind::Blocked,
            FlagKind::Paused,
        ]
    );
}

#[test]
fn deterministic() {
    let (item, board, obs) = busy();
    assert_eq!(run(&item, &board, &obs), run(&item, &board, &obs));
}

#[test]
fn dag_cap_waiting_foreman() {
    let mut i = fixture(ItemType::Spec, Status::InProgress);
    assert_eq!(get(&i, FlagKind::WaitingForeman), None);
    let mut d = dag(&[("1", false), ("2", false), ("3", false)]);
    d.coords[0].escalated = Some(Millis(500));
    d.coords[1].escalated = Some(Millis(300));
    // A removed coord's escalation no longer counts.
    d.coords[2].escalated = Some(Millis(200));
    d.coords[2].removed = true;
    i.dag = Some(Box::new(d));
    assert_eq!(
        get(&i, FlagKind::WaitingForeman),
        Some((FlagReason::DagCap, Millis(300)))
    );
    for c in &mut i.dag.as_deref_mut().unwrap().coords {
        c.escalated = None;
    }
    assert_eq!(get(&i, FlagKind::WaitingForeman), None);
}

/// R3.4, R4.2, R9.2: the merge-permission flag follows `own ?? default` for both types.
#[test]
fn merge_permission_follows_resolved() {
    for ty in [ItemType::Spec, ItemType::Task] {
        for own in [None, Some(false), Some(true)] {
            for default in [false, true] {
                let mut item = fixture(ty, Status::Pr);
                item.pr.as_mut().unwrap().permission = None;
                item.auto_merge = own;
                let mut b = VecBoard::of(&[&item]);
                b.auto_merge_default = default;
                let waits = run(&item, &b, &quiet())
                    .get(FlagKind::WaitingHuman)
                    .is_some_and(|f| f.reason == FlagReason::MergePermission);
                let resolved = own.unwrap_or(default);
                assert_eq!(waits, !resolved, "{ty:?} {own:?} {default}");
            }
            // G12: an item follows the default exactly when the default changes its value.
            let mut item = fixture(ty, Status::Pr);
            item.auto_merge = own;
            assert_eq!(
                item.follows_default(),
                item.auto_merge_resolved(true) != item.auto_merge_resolved(false),
                "{ty:?} {own:?}"
            );
        }
    }
}

/// auto-approve-default R3.4: a pending doc routes by the resolved set: own set, else the default.
#[test]
fn doc_flag_follows_resolved() {
    let foreman = Some((FlagReason::DocApproval(DocKind::Design), Millis(400)));
    let one = Some(DocSet::NONE.with(DocKind::Design));
    // (own, default, routes to the foreman)
    for (own, default, fm) in [
        (None, true, true),
        (None, false, false),
        (Some(DocSet::ALL), false, true),
        (Some(DocSet::NONE), true, false),
        (one, false, true),
        (Some(DocSet::NONE.with(DocKind::Tasks)), true, false),
    ] {
        let mut item = fixture(ItemType::Spec, Status::Specifying);
        pending_doc(&mut item, DocKind::Design, 400);
        item.auto_approve = own;
        let mut board = VecBoard::of(&[&item]);
        board.auto_approve_default = default;
        let f = run(&item, &board, &quiet());
        let at = |k| f.get(k).map(|f| (f.reason, f.raised_at));
        let (yes, no) = if fm {
            (FlagKind::WaitingForeman, FlagKind::WaitingHuman)
        } else {
            (FlagKind::WaitingHuman, FlagKind::WaitingForeman)
        };
        assert_eq!(at(yes), foreman, "{own:?} {default}");
        assert_eq!(at(no), None, "{own:?} {default}");
    }
}

/// R4-4: a conflict on the linked PR raises attention at any stage, not only in PR.
#[test]
fn pr_conflict_at_any_stage_with_a_linked_pr() {
    for status in [
        Status::InProgress,
        Status::CodeReview,
        Status::Qa,
        Status::Pr,
    ] {
        let mut item = fixture(ItemType::Task, status);
        let mut pr = fixture(ItemType::Task, Status::Pr).pr.unwrap();
        (pr.merged, pr.conflict) = (None, true);
        item.pr = Some(pr);
        assert_eq!(
            get(&item, FlagKind::Attention),
            Some((FlagReason::PrConflict, item.status_since)),
            "{status:?}"
        );
    }
}

/// `ci-stalled` is raised from its own time; `ci-auth` wins when both hold, also when it is newer.
#[test]
fn ci_auth_wins_over_ci_stalled() {
    let item = fixture(ItemType::Task, Status::InProgress);
    let board = VecBoard::of(&[&item]);
    for (auth, want) in [
        (None, (FlagReason::CiStalled, 100)),
        (Some(Millis(200)), (FlagReason::CiAuth, 200)),
    ] {
        let obs = Observations {
            ci_auth: auth,
            ci_stalled: Some(Millis(100)),
            ..quiet()
        };
        let f = run(&item, &board, &obs)
            .get(FlagKind::Attention)
            .expect("an attention flag");
        assert_eq!((f.reason, f.raised_at.0), want);
    }
}
