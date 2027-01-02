//! The quiet rule (quiet-items R1, R3 to R6, R9, R11). The clock is a number: a [`Rig`] checks
//! every 30 s of it, as the engine does while a timer runs.

mod support;

use pernix_model::*;
use pernix_rules::quiet::{Facts, Judged, Timers, Turn, judge, open_step};
use pernix_rules::{apply, each_flag, flags, stopped_by_dependency};
use support::*;

const MIN: i64 = 60_000;

/// `h:m` of the test day.
const fn at(h: i64, m: i64) -> Millis {
    Millis((h * 60 + m) * MIN)
}

fn hhmm(t: Millis) -> String {
    let m = t.0 / MIN;
    format!("{}:{:02}", m / 60, m % 60)
}

struct Rig {
    item: Item,
    board: VecBoard,
    obs: Observations,
    /// The coordinator's agent; no helper works.
    turn: Turn,
    orca_ok: bool,
    foreman_runs: bool,
    can_wake: bool,
    first: bool,
    now: Millis,
    timers: Timers,
    last: Judged,
    /// Every line written so far, as `15:04 quiet: step`.
    lines: Vec<String>,
    n: u8,
}

impl Rig {
    /// The coordinator works at `now`. Pernix runs for a while already.
    fn new(item: Item, now: Millis) -> Self {
        let mut board = VecBoard::of(&[&item]);
        board.known_no_ci = false;
        let mut rig = Self {
            item,
            board,
            obs: Observations {
                last_heartbeat: Some(Millis(20)),
                ..Observations::default()
            },
            turn: Turn::Works,
            orca_ok: true,
            foreman_runs: true,
            can_wake: true,
            first: true,
            now,
            timers: Timers::default(),
            last: Judged::default(),
            lines: Vec::new(),
            n: 0,
        };
        rig.check();
        rig
    }

    fn apply(&mut self, cmd: Command, actor: &Actor) {
        self.board.put(&self.item);
        self.n += 1;
        let entropy: [u8; 40] = core::array::from_fn(|i| self.n ^ (i as u8).wrapping_mul(7));
        let ctx = pernix_rules::Ctx {
            now: self.now,
            entropy: &entropy,
            ..ctx(&self.board)
        };
        apply(&mut self.item, cmd, actor, &ctx).unwrap();
        self.board.put(&self.item);
    }

    /// A command at `now`, then the check that follows each command.
    fn run(&mut self, kind: CommandKind, actor: &Actor) {
        let key = format!("k{}", self.n);
        self.apply(cmd(&key, kind), actor);
        self.check();
    }

    /// One history line of another kind at `now`: a board change.
    fn change(&mut self) {
        self.log(self.now, Op::Cleanup);
        self.check();
    }

    fn log(&mut self, at: Millis, op: Op) {
        self.n += 1;
        let key = key(&format!("log{}", self.n));
        self.item
            .history
            .append(at, ActorRef::System, Channel::System, key, 0, op);
    }

    fn check(&mut self) {
        let mut all = Vec::new();
        each_flag(&self.item, &self.board, &self.obs, CAP, self.now, |f| {
            all.push(f);
        });
        let coordinator = self.item.assignments.iter().any(|r| r.end.is_none());
        let facts = Facts {
            stopped: match self.turn {
                Turn::Stopped(at) => Some(at),
                _ => None,
            },
            coordinator: coordinator.then_some(self.turn),
            orca_ok: self.orca_ok,
            foreman_runs: self.foreman_runs,
            can_wake: self.can_wake,
            first: self.first,
        };
        self.first = false;
        let timers = core::mem::take(&mut self.timers);
        let j = judge(&self.item, &self.board, &all, &facts, timers, self.now);
        if let Some(line) = j.line.clone() {
            let before = self.item.history.len();
            self.apply(line, &Actor::System);
            for e in &self.item.history.as_slice()[before..] {
                let what = match &e.op {
                    Op::Nudge(n) => format!("{:?}: {}", n.why, n.step),
                    Op::WaitEnded { why } => format!("{why:?}"),
                    op => panic!("{op:?}"),
                };
                self.lines.push(format!("{} {what}", hhmm(self.now)));
            }
        }
        self.timers = j.timers.clone();
        self.last = j;
    }

    /// Checks every 30 s up to `t`, `t` itself too.
    fn to(&mut self, t: Millis) {
        while self.now < t {
            self.now = Millis(self.now.0 + 30_000).min(t);
            self.check();
        }
    }

    fn works(&mut self) {
        self.turn = Turn::Works;
        self.check();
    }

    fn stops(&mut self) {
        self.turn = Turn::Stopped(self.now);
        self.check();
    }

    /// pernixd starts again: only history and item are left.
    fn restart(&mut self) {
        self.timers = Timers::default();
        self.first = true;
        self.check();
    }

    /// The labels of the board (R10.1).
    fn labels(&self) -> Vec<String> {
        let mut out = Vec::new();
        for f in flags(&self.item, &self.board, &self.obs, CAP, self.now).iter() {
            match f.kind {
                FlagKind::Blocked => out.push("Blocked".into()),
                FlagKind::WaitingHuman => out.push("Waiting on you".into()),
                FlagKind::WaitingForeman if self.last.standing.foreman_late => {
                    out.push("Waiting on foreman, red".into());
                }
                FlagKind::WaitingForeman => out.push("Waiting on foreman".into()),
                _ => {}
            }
        }
        let s = &self.last.standing;
        if let Some(since) = s.quiet_since {
            let m = (self.now.0 - since.0) / MIN;
            if m >= 5 {
                out.push(format!("Inactive for {m}m"));
            }
        }
        if let Some((until, what)) = &s.wait
            && **what != *"foreman"
        {
            out.push(format!("Waits until {}", hhmm(*until)));
        }
        match s.red {
            Some((FlagReason::AgentStopped { .. }, _)) => out.push("Agent stopped".into()),
            Some((FlagReason::NoAgent, _)) => out.push("No agent".into()),
            _ => {}
        }
        out
    }

    /// The lines written since the last call.
    fn new_lines(&mut self) -> Vec<String> {
        core::mem::take(&mut self.lines)
    }
}

/// Rows of a worked example: time, event, labels after it, lines written since the row before.
type Row<'a> = (Millis, fn(&mut Rig), &'a [&'a str], &'a [&'a str]);

fn day(rig: &mut Rig, rows: &[Row<'_>]) {
    for (t, event, labels, lines) in rows {
        rig.to(*t);
        event(rig);
        assert_eq!(rig.labels(), *labels, "labels at {}", hhmm(*t));
        assert_eq!(rig.new_lines(), *lines, "lines until {}", hhmm(*t));
    }
}

fn nothing(_: &mut Rig) {}

/// A Spec in Specifying: requirements approved, the design in `gate`, the later docs missing.
fn designing(gate: DocGate) -> Item {
    let mut item = fixture(ItemType::Spec, Status::Specifying);
    let docs = item.docs.as_mut().unwrap();
    docs[DocKind::Design as usize].gate = gate;
    docs[DocKind::Design as usize].approval = None;
    for d in [DocKind::TestCases, DocKind::Tasks] {
        docs[d as usize] = DocState::default();
    }
    item
}

/// An unmerged item in PR with a coordinator: approved and permitted, the merge not requested.
fn in_pr(ci: Ci, ci_at: Millis) -> Item {
    let mut item = fixture(ItemType::Spec, Status::Pr);
    item.assignments = fixture(ItemType::Spec, Status::Qa).assignments;
    let pr = item.pr.as_mut().unwrap();
    pr.merged = None;
    pr.merge_request = None;
    pr.ci = ci;
    pr.ci_at = ci_at;
    pr.checks = Some(Box::new([]));
    item
}

fn post(needs_reply: bool) -> NewPost {
    NewPost {
        body: "text".into(),
        needs_reply,
        images: Box::new([]),
        cites: Box::new([]),
        title: None,
    }
}

fn wait(what: &str, until: Millis) -> CommandKind {
    CommandKind::Wait {
        what: what.into(),
        until,
    }
}

const REQ: DocKind = DocKind::Requirements;

/// R11.1: the day that started this.
#[test]
fn day_of_the_example() {
    let mut rig = Rig::new(designing(DocGate::Draft), at(11, 0));
    let submit = |doc| CommandKind::SubmitDoc { doc };
    rig.to(at(11, 6));
    rig.run(submit(DocKind::Design), &as_());
    day(
        &mut rig,
        &[
            (at(11, 6), nothing, &["Waiting on foreman"], &[]),
            (
                at(11, 9),
                |r| r.run(CommandKind::OpenThread(post(true)), &as_()),
                &["Waiting on you"],
                &[],
            ),
            (
                at(11, 15),
                |r| {
                    let thread = r.item.threads[0].id;
                    let post = post(false);
                    r.run(CommandKind::Reply { thread, post }, &Actor::Human);
                    // The age counts from zero (R3.4).
                    assert_eq!(r.last.timers.steps[0].timer.since, at(11, 15));
                },
                &["Waiting on foreman"],
                &[],
            ),
            (
                at(11, 17),
                |r| {
                    let file = NewAttachment {
                        name: "requirements.md".into(),
                        media: MediaType::Markdown,
                        size: 10,
                        hash: ContentHash([7; 32]),
                        lines: Some(3),
                    };
                    let (doc, cases) = (REQ, None);
                    r.run(CommandKind::UploadDoc { doc, file, cases }, &as_());
                    let design = &r.item.docs.as_ref().unwrap()[DocKind::Design as usize];
                    assert_eq!(design.gate, DocGate::Draft);
                },
                &[],
                &[],
            ),
            (
                at(11, 18),
                |r| {
                    r.run(CommandKind::SubmitDoc { doc: REQ }, &as_());
                    let approve = CommandKind::ApproveDoc {
                        doc: REQ,
                        hash: ContentHash([7; 32]),
                        via: Via::Ui,
                        quote: None,
                    };
                    r.run(approve, &Actor::Human);
                },
                &[],
                &[],
            ),
            (at(11, 50), Rig::stops, &[], &[]),
            (
                at(12, 5),
                nothing,
                &["Inactive for 15m"],
                &["12:05 Quiet: submit design"],
            ),
            (
                at(12, 20),
                nothing,
                &["Agent stopped"],
                &["12:20 AgentStopped: submit design"],
            ),
            // Nothing more comes, however long it lasts (R1.10).
            (at(20, 0), nothing, &["Agent stopped"], &[]),
        ],
    );
    let woken = Some(at(12, 5));
    let red = Some((FlagReason::AgentStopped { woken }, at(11, 50)));
    assert_eq!(rig.last.standing.red, red);
}

fn ends(r: &mut Rig) {
    r.item.assignments[0].end = Some(AssignmentEnd {
        at: r.now,
        reason: EndReason::Dropped,
        cause: None,
    });
    let reason = EndReason::Dropped;
    r.log(r.now, Op::AssignmentEnded { index: 0, reason });
    r.check();
}

fn starts(r: &mut Rig) {
    let mut rec = r.item.assignments[0].clone();
    (rec.started, rec.end) = (r.now, None);
    r.item.assignments.push(rec);
    r.log(r.now, Op::AssignmentStarted { index: 1 });
    r.obs.last_heartbeat = Some(r.now);
    r.works();
}

/// R11.2: the closed terminal has its own line already (R4.3).
#[test]
fn crash_at_night() {
    let mut rig = Rig::new(designing(DocGate::Draft), at(21, 0));
    day(
        &mut rig,
        &[
            (at(22, 0), ends, &[], &[]),
            (at(22, 4), nothing, &[], &[]),
            (at(22, 5), nothing, &["No agent"], &[]),
            (at(30, 0), nothing, &["No agent"], &[]),
            (at(30, 1), starts, &[], &[]),
        ],
    );
}

/// R11.3.
#[test]
fn forgotten_merge() {
    let mut rig = Rig::new(in_pr(Ci::Pending, at(13, 20)), at(13, 20));
    rig.stops();
    day(
        &mut rig,
        &[
            (at(13, 59), nothing, &[], &[]),
            (
                at(14, 0),
                |r| {
                    let pr = r.item.pr.as_mut().unwrap();
                    (pr.ci, pr.ci_at) = (Ci::Green, r.now);
                    r.change();
                },
                &[],
                &[],
            ),
            (
                at(14, 15),
                nothing,
                &["Inactive for 15m"],
                &["14:15 Quiet: request the merge"],
            ),
            (
                at(14, 30),
                nothing,
                &["Agent stopped"],
                &["14:30 AgentStopped: request the merge"],
            ),
        ],
    );
}

/// 2027-01-01-waiting-coordinators R4: an open dependency mutes the wake-up and the red, not the
/// quiet time. Once nothing open blocks the item, it counts from zero.
#[test]
fn blocked_but_work_can_go_on() {
    let rig = || {
        let mut item = designing(DocGate::Missing);
        item.deps.push(Dependency {
            target: id(2),
            until: Until::Implement,
            added_at: Millis(100),
        });
        let mut rig = Rig::new(item, at(10, 0));
        rig.board.add(2, Status::InProgress);
        day(
            &mut rig,
            &[
                (at(10, 0), nothing, &["Blocked"], &[]),
                (at(10, 20), Rig::stops, &["Blocked"], &[]),
                (at(10, 25), nothing, &["Blocked", "Inactive for 5m"], &[]),
                (at(10, 35), nothing, &["Blocked", "Inactive for 15m"], &[]),
                (at(10, 51), nothing, &["Blocked", "Inactive for 31m"], &[]),
            ],
        );
        rig
    };
    let quiet = "Inactive for 15m";
    day(
        &mut rig(),
        &[
            (
                at(11, 0),
                |r| {
                    r.board.add(2, Status::Done);
                    r.check();
                },
                &[],
                &[],
            ),
            (at(11, 14), nothing, &["Inactive for 14m"], &[]),
            (
                at(11, 15),
                nothing,
                &[quiet],
                &["11:15 Quiet: write design"],
            ),
        ],
    );
    // R4.2: a closed terminal is no quiet agent.
    day(
        &mut rig(),
        &[
            (at(11, 0), ends, &["Blocked"], &[]),
            (at(11, 5), nothing, &["Blocked", "No agent"], &[]),
        ],
    );
    // Q1: an abandoned dependency never gets Done, so somebody has to act.
    let step = "remove or replace the abandoned dependency";
    day(
        &mut rig(),
        &[
            (
                at(11, 0),
                |r| {
                    r.board.add(2, Status::Abandoned);
                    r.check();
                },
                &["Blocked"],
                &[],
            ),
            (at(11, 14), nothing, &["Blocked", "Inactive for 14m"], &[]),
            (
                at(11, 15),
                nothing,
                &["Blocked", quiet],
                &[&format!("11:15 Quiet: {step}")],
            ),
            (
                at(11, 30),
                nothing,
                &["Blocked", "Agent stopped"],
                &[&format!("11:30 AgentStopped: {step}")],
            ),
        ],
    );
}

/// A design to write, its coordinator stopped at 10:00.
fn stopped() -> Rig {
    let mut rig = Rig::new(designing(DocGate::Missing), at(9, 59));
    rig.now = at(10, 0);
    rig.stops();
    rig
}

/// R1.5, R1.10: one wake-up; red 15 minutes after the next stop; one message.
#[test]
fn woken_and_stopped_again() {
    let mut rig = stopped();
    day(
        &mut rig,
        &[
            (
                at(10, 15),
                nothing,
                &["Inactive for 15m"],
                &["10:15 Quiet: write design"],
            ),
            (at(10, 16), Rig::works, &[], &[]),
            (at(10, 20), Rig::stops, &[], &[]),
            (at(10, 34), nothing, &["Inactive for 14m"], &[]),
            (
                at(10, 35),
                nothing,
                &["Agent stopped"],
                &["10:35 AgentStopped: write design"],
            ),
            (at(10, 40), Rig::works, &[], &[]),
            (at(10, 45), Rig::stops, &[], &[]),
            (at(11, 0), nothing, &["Agent stopped"], &[]),
            // A board change allows one new wake-up (R1.9), and the agent gets 15 minutes for it.
            (
                at(11, 5),
                Rig::change,
                &["Agent stopped"],
                &["11:05 Quiet: write design"],
            ),
            (
                at(11, 20),
                nothing,
                &["Agent stopped"],
                &["11:20 AgentStopped: write design"],
            ),
        ],
    );
}

/// R9: Pernix can not wake the coordinator, so the foreman hears of it at 15 minutes.
#[test]
fn an_agent_that_can_not_be_woken() {
    let mut rig = stopped();
    rig.can_wake = false;
    rig.to(at(10, 30));
    let lines = [
        "10:15 CannotWake: write design",
        "10:30 AgentStopped: write design",
    ];
    assert_eq!(rig.new_lines(), lines);
    let red = Some((FlagReason::AgentStopped { woken: None }, at(10, 0)));
    assert_eq!(rig.last.standing.red, red);
}

/// R3.1 to R3.4, R3.9, R5.3, R6.5: while an excuse holds nothing counts, after it all counts from
/// zero.
#[test]
fn excuses() {
    type Switch = fn(&mut Rig, bool);
    let edge = |target, until| Dependency {
        target,
        until,
        added_at: Millis(100),
    };
    let full = fixture(ItemType::Spec, Status::Specifying);
    let write = designing(DocGate::Missing);
    let rows: [(&str, &Item, Switch); 6] = [
        ("paused", &write, |r, on| {
            r.item.assignments[0].pause = on.then_some(Pause {
                at: r.now,
                sha: None,
                note: None,
            });
        }),
        ("waiting on you", &write, |r, on| {
            r.obs.agent_waiting = on.then_some(r.now);
        }),
        ("done by a human", &write, |r, on| {
            r.item.assignee = if on {
                Assignee::Human
            } else {
                Assignee::Agent(0)
            };
        }),
        ("stopped by a dependency", &full, |r, on| {
            let status = if on { Status::InProgress } else { Status::Done };
            r.board.add(2, status);
        }),
        ("foreman step", &write, |r, on| {
            // Its timer has a test of its own.
            r.item.qa.held_since = on.then_some(r.now);
            r.foreman_runs = !on;
        }),
        ("CI", &full, |r, on| {
            if on {
                r.item = in_pr(Ci::Pending, r.now);
            } else {
                r.item.pr.as_mut().unwrap().ci = Ci::Green;
            }
        }),
    ];
    for (name, item, switch) in rows {
        let mut item = item.clone();
        item.deps.push(edge(id(2), Until::Implement));
        let mut rig = Rig::new(item, at(9, 59));
        rig.board.add(2, Status::Done);
        rig.now = at(10, 0);
        rig.stops();
        rig.to(at(10, 10));
        assert_eq!(rig.labels(), ["Inactive for 10m"], "{name}");
        switch(&mut rig, true);
        rig.check();
        rig.to(at(11, 0));
        assert_eq!(rig.last.standing.quiet_since, None, "{name}");
        assert_eq!(rig.last.standing.red, None, "{name}");
        switch(&mut rig, false);
        rig.check();
        rig.to(at(11, 14));
        assert_eq!(rig.lines, [""; 0], "{name}");
        rig.to(at(11, 15));
        assert_eq!(rig.lines.len(), 1, "{name}: {:?}", rig.lines);
        assert!(rig.lines[0].starts_with("11:15 Quiet"), "{name}");
        rig.to(at(11, 30));
        assert_eq!(rig.labels(), ["Agent stopped"], "{name}");
    }
}

/// R3.2, R3.3, R3.6: pending CI excuses for 2 hours per head, never in a repo without CI.
#[test]
fn ci_for_two_hours_per_head() {
    let mut rig = Rig::new(in_pr(Ci::Pending, at(10, 0)), at(10, 0));
    rig.stops();
    rig.to(at(11, 59));
    assert_eq!(rig.last.standing.quiet_since, None);
    rig.to(at(12, 0));
    assert_eq!(rig.last.standing.quiet_since, Some(at(12, 0)));
    rig.to(at(12, 15));
    assert_eq!(rig.new_lines(), ["12:15 Quiet: fix CI"]);
    // A new head: a new timer.
    let pr = rig.item.pr.as_mut().unwrap();
    pr.head = sha(9);
    rig.change();
    rig.to(at(14, 14));
    assert_eq!(rig.last.standing.quiet_since, None);
    rig.to(at(14, 30));
    assert_eq!(rig.new_lines(), ["14:30 Quiet: fix CI"]);

    let mut rig = Rig::new(in_pr(Ci::Pending, at(10, 0)), at(10, 0));
    rig.board.known_no_ci = true;
    rig.stops();
    rig.to(at(10, 15));
    assert_eq!(rig.new_lines(), ["10:15 Quiet: fix CI"]);
}

/// R4.4: a wait or pending CI does not hide that nobody is there.
#[test]
fn no_agent_during_a_wait_and_ci() {
    let mut rig = Rig::new(in_pr(Ci::Pending, at(10, 0)), at(10, 0));
    rig.run(wait("load test", at(12, 0)), &as_());
    rig.stops();
    assert_eq!(rig.labels(), ["Waits until 12:00"]);
    ends(&mut rig);
    rig.to(at(10, 5));
    assert_eq!(rig.labels(), ["No agent"]);
    assert_eq!(rig.new_lines(), [""; 0]);
}

/// R4.5: only closing is left, so nobody has to be there.
#[test]
fn no_flag_without_agent_after_the_merge() {
    let merged = fixture(ItemType::Spec, Status::Pr);
    let mut accepted = fixture(ItemType::Spike, Status::InProgress);
    accepted.assignments[0].end = merged.assignments[0].end.clone();
    for item in [merged, accepted] {
        let mut rig = Rig::new(item, at(10, 0));
        rig.to(at(10, 29));
        assert_eq!(rig.labels(), ["Waiting on foreman"]);
        rig.to(at(10, 30));
        assert_eq!(rig.labels(), ["Waiting on foreman, red"]);
        assert_eq!(rig.new_lines(), ["10:15 Late: close the item"]);
    }
}

/// R3.8, R3.9: the dependency excuses only when nothing else is left to do.
#[test]
fn stopped_by_a_dependency() {
    let check_in = |mut item: Item, until, status| {
        item.deps.push(Dependency {
            target: id(2),
            until,
            added_at: Millis(100),
        });
        let mut board = VecBoard::of(&[&item]);
        board.add(2, status);
        stopped_by_dependency(&item, &board)
    };
    let check = |item, until, open: bool| {
        check_in(item, until, if open { Status::Qa } else { Status::Done })
    };
    let (implement, merge) = (Until::Implement, Until::Merge);
    let approved = fixture(ItemType::Spec, Status::Specifying);
    assert!(check(approved.clone(), implement, true));
    assert!(!check(approved.clone(), implement, false));
    // Q1: an abandoned one never gets Done.
    assert!(!check_in(approved.clone(), implement, Status::Abandoned));
    assert!(!check(approved.clone(), merge, true));
    assert!(!check(designing(DocGate::Missing), implement, true));
    let mut decision = approved;
    decision.docs.as_mut().unwrap()[DocKind::Design as usize].outdated = Some(docs::Outdated {
        by: REQ,
        at: Millis(100),
    });
    assert!(!check(decision, implement, true));

    let mut ready = in_pr(Ci::Green, Millis(60));
    ready.pr.as_mut().unwrap().merge_request = fixture(ItemType::Spec, Status::Pr)
        .pr
        .unwrap()
        .merge_request;
    assert!(check(ready.clone(), merge, true));
    assert!(!check(ready.clone(), merge, false));
    assert!(!check(in_pr(Ci::Green, Millis(60)), merge, true));
    ready.pr.as_mut().unwrap().conflict = true;
    assert!(!check(ready, merge, true));
    let coding = fixture(ItemType::Spec, Status::InProgress);
    assert!(!check(coding, merge, true));
}

/// R3.5: sleep and an unreadable Orca add nothing, and take nothing away.
#[test]
fn gaps_do_not_count() {
    let mut rig = stopped();
    rig.to(at(10, 10));
    // Asleep for 8 hours: no check at all.
    rig.now = at(18, 10);
    rig.check();
    assert_eq!(rig.labels(), ["Inactive for 10m"]);
    rig.to(at(18, 14));
    assert_eq!(rig.new_lines(), [""; 0]);
    rig.to(at(18, 15));
    assert_eq!(rig.new_lines(), ["18:15 Quiet: write design"]);
    // Orca off for an hour, and what it said last is old.
    rig.orca_ok = false;
    rig.to(at(19, 15));
    assert_eq!(rig.labels(), ["Inactive for 15m"]);
    rig.orca_ok = true;
    rig.to(at(19, 29));
    assert_eq!(rig.new_lines(), [""; 0]);
    rig.to(at(19, 30));
    assert_eq!(rig.new_lines(), ["19:30 AgentStopped: write design"]);
}

/// R6: the foreman is woken once per step at 15 minutes, red at 30. An excuse sets the age back,
/// but the wake-up stays used.
#[test]
fn foreman_step_is_late() {
    let doc = || {
        let mut rig = Rig::new(designing(DocGate::Draft), at(10, 0));
        let doc = DocKind::Design;
        rig.run(CommandKind::SubmitDoc { doc }, &as_());
        rig.stops();
        rig
    };
    let mut rig = doc();
    day(
        &mut rig,
        &[
            (at(10, 14), nothing, &["Waiting on foreman"], &[]),
            (
                at(10, 15),
                nothing,
                &["Waiting on foreman"],
                &["10:15 Late: approve design"],
            ),
            (at(10, 30), nothing, &["Waiting on foreman, red"], &[]),
            (
                at(10, 31),
                |r| {
                    r.obs.agent_waiting = Some(r.now);
                    r.check();
                    r.obs.agent_waiting = None;
                    r.check();
                },
                &["Waiting on foreman"],
                &[],
            ),
            (at(11, 1), nothing, &["Waiting on foreman, red"], &[]),
        ],
    );
    // R6.6: without a foreman no line. One starts, and the step is still open: now.
    let mut rig = doc();
    rig.foreman_runs = false;
    rig.to(at(10, 30));
    assert_eq!(rig.labels(), ["Waiting on foreman, red"]);
    assert_eq!(rig.new_lines(), [""; 0]);
    rig.foreman_runs = true;
    rig.to(at(10, 31));
    assert_eq!(rig.new_lines(), ["10:30 Late: approve design"]);
}

/// R5.7, R6.7: each wait for the foreman is a step of its own.
#[test]
fn waits_for_the_foreman() {
    let mut rig = stopped();
    rig.run(wait("foreman", at(11, 0)), &as_());
    day(
        &mut rig,
        &[
            (
                at(10, 15),
                nothing,
                &["Waiting on foreman"],
                &["10:15 Late: answer the coordinator"],
            ),
            (
                at(10, 20),
                |r| r.run(wait("foreman", at(12, 0)), &as_()),
                &["Waiting on foreman"],
                &[],
            ),
            (
                at(10, 49),
                nothing,
                &["Waiting on foreman"],
                &["10:35 Late: answer the coordinator"],
            ),
            (at(10, 50), nothing, &["Waiting on foreman, red"], &[]),
        ],
    );
}

fn approval(at: Millis) -> Op {
    let approval = Approval {
        by: Approver::Human,
        via: Via::Verbal,
        quote: Some("yes".into()),
        at,
        hash: ContentHash([1; 32]),
    };
    Op::DocApproved {
        doc: DocKind::Design,
        approval: Box::new(approval),
    }
}

/// it_228d5c8130: the order of it_d67ccd24cc. The coordinator works on and records the wait, the
/// doc is submitted 55 s later and approved 90 s after the wait: no flag and no late line.
#[test]
fn a_foreman_approval_ends_the_wait() {
    let mut rig = Rig::new(designing(DocGate::Missing), at(10, 0));
    rig.run(wait("foreman", at(11, 0)), &as_());
    assert_eq!(rig.labels(), ["Waiting on foreman"]);
    rig.now = Millis(at(10, 0).0 + 55_000);
    rig.log(rig.now, Op::DocSubmitted(DocKind::Design));
    rig.check();
    rig.now = Millis(at(10, 0).0 + 90_000);
    rig.log(rig.now, approval(rig.now));
    rig.works();
    rig.to(at(10, 15));
    assert_eq!(rig.labels(), Vec::<String>::new());
    assert_eq!(rig.new_lines(), Vec::<String>::new());
}

/// it_228d5c8130: an approval before a wait for the foreman does not end it, and an approval does
/// not end a wait for something else.
#[test]
fn an_approval_ends_only_a_wait_for_the_foreman_after_it() {
    let mut rig = Rig::new(designing(DocGate::Missing), at(10, 0));
    rig.log(at(9, 55), approval(at(9, 55)));
    rig.run(wait("foreman", at(11, 0)), &as_());
    assert_eq!(rig.labels(), ["Waiting on foreman"]);

    let mut rig = Rig::new(designing(DocGate::Missing), at(10, 0));
    rig.run(wait("load test", at(11, 0)), &as_());
    rig.to(at(10, 1));
    rig.log(rig.now, approval(rig.now));
    rig.check();
    let running = pernix_rules::wait::running(&rig.item, rig.now).map(|w| w.what);
    assert_eq!(running, Some("load test"));
    assert_eq!(rig.new_lines(), Vec::<String>::new());
}

/// it_228d5c8130: an approval does not hide a new coordinator that stands after the wait.
#[test]
fn an_approval_does_not_hide_a_new_coordinator() {
    let mut rig = Rig::new(designing(DocGate::Missing), at(10, 0));
    rig.run(wait("foreman", at(11, 0)), &as_());
    rig.to(at(10, 1));
    ends(&mut rig);
    let mut rec = rig.item.assignments[0].clone();
    (rec.started, rec.end) = (at(10, 2), None);
    rig.item.assignments.push(rec);
    rig.log(at(10, 2), Op::AssignmentStarted { index: 1 });
    rig.log(at(10, 3), approval(at(10, 3)));
    rig.now = at(10, 3);
    rig.works();
    assert_eq!(rig.new_lines(), ["10:03 NewCoordinator"]);
}

/// it_228d5c8130: a push writes `PrVerdict(Pending)` when the PR had a verdict. That is no answer of
/// the foreman, so the coordinator's own push does not end his wait.
#[test]
fn a_push_does_not_end_a_wait_for_the_foreman() {
    let mut rig = Rig::new(in_pr(Ci::Green, Millis(60)), at(10, 0));
    rig.item.pr.as_mut().unwrap().verdict = PrVerdict::Changes;
    rig.run(wait("foreman", at(11, 0)), &as_());
    rig.to(at(10, 1));
    rig.run(CommandKind::RecordPush { sha: sha(3) }, &as_());
    assert_eq!(rig.labels(), ["Waiting on foreman"]);
    assert!(pernix_rules::wait::running(&rig.item, rig.now).is_some());
    assert_eq!(rig.new_lines(), Vec::<String>::new());
}

/// R10.1, R10.10: an item that waits for the human still says until when its coordinator waits for
/// the foreman. Any other wait, and any other excuse, shows nothing.
#[test]
fn the_wait_for_the_foreman_shows_while_the_human_has_to_act() {
    let until = at(11, 0);
    let shown = |what: &str, switch: fn(&mut Rig)| {
        let mut rig = stopped();
        rig.run(wait(what, until), &as_());
        rig.obs.agent_waiting = Some(rig.now);
        switch(&mut rig);
        rig.check();
        let s = &rig.last.standing;
        assert_eq!((s.quiet_since, s.red, s.foreman_late), (None, None, false));
        s.wait.clone()
    };
    assert_eq!(shown("foreman", |_| {}), Some((until, "foreman".into())));
    assert_eq!(shown("load test", |_| {}), None);
    let human: fn(&mut Rig) = |r| r.item.assignee = Assignee::Human;
    assert_eq!(shown("foreman", human), None, "done by a human");
    let paused: fn(&mut Rig) = |r| {
        r.item.assignments[0].pause = Some(Pause {
            at: r.now,
            sha: None,
            note: None,
        });
    };
    assert_eq!(shown("foreman", paused), None, "paused");
}

/// R5.3, R5.4, R5.8, R5.13, R1.9.
#[test]
fn a_wait_ends() {
    // Runs to its end: from zero, with a new wake-up.
    let mut rig = stopped();
    rig.to(at(10, 15));
    rig.run(wait("load test", at(11, 0)), &as_());
    assert_eq!(rig.labels(), ["Waits until 11:00"]);
    assert_eq!(rig.last.next, Some(at(11, 0)));
    rig.to(at(11, 15));
    let quiet = "Quiet: write design";
    assert_eq!(
        rig.new_lines(),
        [format!("10:15 {quiet}"), format!("11:15 {quiet}")]
    );

    // A later turn ends it: one line, no new wake-up, not even after a restart.
    let mut rig = stopped();
    rig.to(at(10, 15));
    rig.works();
    rig.run(wait("load test", at(14, 0)), &as_());
    rig.to(at(10, 16));
    // The turn that recorded it goes on over a prompt.
    rig.turn = Turn::Prompt;
    rig.check();
    rig.works();
    assert_eq!(rig.new_lines(), [format!("10:15 {quiet}")]);
    rig.stops();
    assert_eq!(rig.labels(), ["Waits until 14:00"]);
    rig.to(at(10, 20));
    rig.works();
    assert_eq!(rig.new_lines(), ["10:20 LaterTurn"]);
    // Everybody stopped: the coordinator is told once, not again after a restart.
    rig.stops();
    assert_eq!(rig.new_lines(), ["10:20 WaitEnded: write design"]);
    rig.restart();
    // A turn that only reads the message ends nothing and gets no second one.
    rig.to(at(10, 21));
    rig.works();
    rig.stops();
    rig.to(at(10, 35));
    assert_eq!(rig.labels(), ["Inactive for 14m"]);
    rig.to(at(10, 40));
    assert_eq!(rig.new_lines(), ["10:36 AgentStopped: write design"]);

    // The later turn records a new wait: no message.
    let mut rig = stopped();
    rig.run(wait("load test", at(14, 0)), &as_());
    rig.to(at(10, 5));
    rig.works();
    rig.run(wait("load test", at(14, 0)), &as_());
    rig.stops();
    rig.to(at(10, 40));
    assert_eq!(rig.labels(), ["Waits until 14:00"]);
    assert_eq!(rig.new_lines(), ["10:05 LaterTurn"]);

    // A new coordinator ends it, once.
    let mut rig = stopped();
    rig.run(wait("load test", at(14, 0)), &as_());
    ends(&mut rig);
    rig.now = at(10, 1);
    starts(&mut rig);
    rig.to(at(10, 5));
    assert_eq!(rig.new_lines(), ["10:01 NewCoordinator"]);
}

/// R3.7: what the history and the item give back after a restart at 12:00.
#[test]
fn first_check_after_a_restart() {
    let nudge = |to, why, step| Op::Nudge(Nudge { to, why, step });
    let (write, foreman) = (OpenStep::WriteDoc(DocKind::Design), NudgeTo::Foreman);
    let woken = nudge(NudgeTo::Coordinator, NudgeWhy::Quiet, write);
    let told = nudge(foreman, NudgeWhy::AgentStopped, write);
    let waits = Op::Waits {
        what: "load test".into(),
        until: at(11, 0),
        again: false,
    };
    let later = Op::WaitEnded {
        why: WaitEnd::LaterTurn,
    };
    // Lines, then: red at once, minutes until red else.
    type Row<'a> = (&'a str, &'a [(Millis, &'a Op)], Option<Millis>, i64);
    let rows: [Row<'_>; 6] = [
        ("nothing", &[], None, 30),
        (
            "told",
            &[(at(9, 0), &woken), (at(9, 15), &told)],
            Some(at(9, 15)),
            0,
        ),
        (
            "told, board change",
            &[
                (at(9, 0), &woken),
                (at(9, 15), &told),
                (at(9, 20), &Op::Cleanup),
            ],
            None,
            30,
        ),
        (
            "told, full wait end",
            &[(at(9, 0), &woken), (at(9, 15), &told), (at(9, 20), &waits)],
            None,
            30,
        ),
        (
            "told, early wait end",
            &[
                (at(9, 0), &woken),
                (at(9, 15), &told),
                (at(9, 20), &waits),
                (at(9, 30), &later),
            ],
            None,
            15,
        ),
        ("woken only", &[(at(9, 0), &woken)], None, 15),
    ];
    for (name, lines, since, minutes) in rows {
        let mut item = designing(DocGate::Missing);
        for (i, (at, op)) in lines.iter().enumerate() {
            let key = key(&format!("h{i}"));
            let (by, via) = (ActorRef::System, Channel::System);
            item.history.append(*at, by, via, key, 0, (*op).clone());
        }
        let mut rig = Rig::new(item, at(8, 0));
        rig.now = at(12, 0);
        rig.turn = Turn::Stopped(at(8, 30));
        rig.new_lines();
        rig.restart();
        let red = |r: &Rig| r.last.standing.red.map(|x| x.1);
        assert_eq!(red(&rig), since, "{name}");
        assert_eq!(rig.new_lines(), [""; 0], "{name}");
        if minutes > 0 {
            rig.to(Millis(at(12, minutes).0 - 30_000));
            assert_eq!(red(&rig), None, "{name}");
            rig.to(at(12, minutes));
            assert_eq!(red(&rig), Some(at(12, 0)), "{name}");
        }
    }

    // A foreman step whose wake-up is 14 or 15 minutes old.
    for (minute, late) in [(46, false), (45, true)] {
        let mut item = designing(DocGate::PendingReview);
        item.docs.as_mut().unwrap()[DocKind::Design as usize].submitted_at = Some(at(11, 0));
        let step = OpenStep::ApproveDoc(DocKind::Design);
        let mut rig = Rig::new(item, at(8, 0));
        rig.log(at(11, minute), nudge(foreman, NudgeWhy::Late, step));
        rig.now = at(12, 0);
        rig.restart();
        assert_eq!(rig.last.standing.foreman_late, late, "11:{minute}");
        rig.to(at(12, 29));
        assert_eq!(rig.new_lines(), [""; 0], "11:{minute}");
    }

    // CI recorded 90 minutes ago: 30 are left.
    let mut rig = Rig::new(in_pr(Ci::Pending, at(10, 30)), at(12, 0));
    rig.stops();
    rig.to(at(12, 29));
    assert_eq!(rig.last.standing.quiet_since, None);
    rig.to(at(12, 30));
    assert_eq!(rig.last.standing.quiet_since, Some(at(12, 30)));
}

/// R12.4: a merge appends the other computer's lines after newer ones of this one.
#[test]
fn history_out_of_time_order() {
    let mut rig = stopped();
    rig.to(at(10, 15));
    assert_eq!(rig.new_lines(), ["10:15 Quiet: write design"]);
    // Synced late, written before the wake-up: changes nothing.
    rig.log(at(10, 5), Op::Cleanup);
    rig.to(at(10, 16));
    assert_eq!(rig.new_lines(), [""; 0]);
    let newest = rig.item.newest(|_| true).map(|e| e.at);
    assert_eq!(newest, Some(at(10, 15)));
    // A post of the other computer after the wake-up, itself followed by an older line.
    let (thread, post) = (ThreadId::from_raw([1; 5]), PostId::from_raw([2; 5]));
    rig.log(at(10, 16), Op::Post { thread, post });
    rig.log(at(10, 4), Op::Cleanup);
    rig.to(at(10, 40));
    let lines = [
        "10:16 Quiet: write design",
        "10:31 AgentStopped: write design",
    ];
    assert_eq!(rig.new_lines(), lines);
}

/// R1.3: the step comes from the item's data.
#[test]
fn open_steps() {
    let step = |item: &Item| open_step(item, &VecBoard::of(&[item])).to_string();
    let spec = |s| fixture(ItemType::Spec, s);
    for (gate, want) in [
        (DocGate::Missing, "write design"),
        (DocGate::Draft, "submit design"),
        (DocGate::ChangesRequested, "rework design"),
        (DocGate::Approved, "write test-cases"),
    ] {
        assert_eq!(step(&designing(gate)), want);
    }
    assert_eq!(step(&spec(Status::Specifying)), "move to In Progress");
    let mut item = spec(Status::InProgress);
    assert_eq!(step(&item), "finish the implementation");
    item.docs.as_mut().unwrap()[DocKind::Design as usize].outdated = Some(docs::Outdated {
        by: REQ,
        at: Millis(1),
    });
    assert_eq!(step(&item), "decide whether design still fits");
    // A doc the item no longer holds: `pernix doc decide` would refuse it.
    let docs = item.docs.as_mut().unwrap();
    docs[DocKind::TestCases as usize].outdated = docs[DocKind::Design as usize].outdated.take();
    assert_eq!(step(&item), "decide whether test-cases still fits");
    item.skips = item.skips.with(Stage::Qa);
    assert_eq!(step(&item), "finish the implementation");
    let facts = Facts {
        stopped: None,
        coordinator: None,
        orca_ok: true,
        foreman_runs: false,
        can_wake: true,
        first: true,
    };
    let board = VecBoard::of(&[&item]);
    let j = judge(&item, &board, &[], &facts, Timers::default(), Millis(2));
    assert_eq!(j.standing.decisions, []);
    let mut item = spec(Status::CodeReview);
    changes_requested(&mut item);
    assert_eq!(step(&item), "fix the review findings");
    item.review.rounds.clear();
    assert_eq!(step(&item), "start the review");
    let mut item = spec(Status::Qa);
    code_fail(&mut item);
    assert_eq!(step(&item), "fix the failed cases");
    item.qa.runs.clear();
    assert_eq!(step(&item), "start the QA run");
    let mut item = in_pr(Ci::Green, Millis(60));
    assert_eq!(step(&item), "request the merge");
    let pr = item.pr.as_mut().unwrap();
    pr.verdict = PrVerdict::Changes;
    assert_eq!(step(&item), "fix the review findings");
    item.pr.as_mut().unwrap().ci = Ci::Red(RedCause::Own);
    assert_eq!(step(&item), "fix CI");
    item.pr.as_mut().unwrap().conflict = true;
    assert_eq!(step(&item), "fix the merge conflict");
    let mut spike = fixture(ItemType::Spike, Status::InProgress);
    spike.spike = Some(Box::default());
    assert_eq!(step(&spike), "write the report");
}
