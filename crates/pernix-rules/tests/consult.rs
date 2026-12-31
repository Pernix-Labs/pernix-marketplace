//! Consultation lines, the turn rule and an open turn's state (experts D6a, D11, A.5).

mod support;

use pernix_model::text::{parse_handle, parse_machine_name, parse_project_key};
use pernix_model::*;
use pernix_rules::consult::{
    Accept, AgentRow, End, Ended, Live, Refusal, RowState, check, live, turn_end,
};
use pernix_rules::project::fold;
use support::*;

const CS: ConsultId = ConsultId::from_raw([0x3f, 0x9a, 0x12, 0xbc, 0x04]);
const T: &str = "term_e1";

fn pe(n: u8) -> ProjectEventId {
    ProjectEventId::from_raw([0, 0, 0, 0, n])
}

fn expert_ev(n: u8, at: i64, of: Option<u8>, live: bool) -> ProjectEvent {
    let def = live.then(|| ExpertDef {
        name: ExpertName::parse("PostgreSQL DBA").unwrap(),
        description: "Indexes".into(),
        persona: "You are a DBA.".into(),
        agent: RoleAgent::builtin(),
        reason: None,
    });
    ProjectEvent {
        id: pe(n),
        k: key(&format!("k{n}")),
        at: Millis(at),
        by: H,
        project: parse_project_key("pernix").unwrap(),
        op: ProjectOp::Expert {
            expert: of.map(pe),
            def,
            reason: None,
        },
        origin: None,
    }
}

fn started(turn: u32, by: Actor) -> ConsultLine {
    ConsultLine::Started {
        id: CS,
        turn,
        at: Millis(10),
        by,
        expert: ExpertRef::Project(pe(1)),
        rev: Some(pe(1)),
        name: "PostgreSQL DBA".into(),
        agent: RoleAgent::builtin(),
        machine: parse_machine_name("mac-7f3a").unwrap(),
        terminal: parse_handle(T).unwrap(),
        q: "Which index?".into(),
        files: Vec::new(),
    }
}

fn sent(turn: u32) -> ConsultLine {
    ConsultLine::Sent {
        id: CS,
        turn,
        sent_at: Millis(20),
        git: None,
    }
}

fn stop(turn: u32, by: Actor) -> ConsultLine {
    ConsultLine::Stop {
        id: CS,
        turn,
        at: Millis(30),
        by,
    }
}

fn ended(turn: u32, a: &str) -> ConsultLine {
    ConsultLine::Ended {
        id: CS,
        turn,
        at: Millis(40),
        outcome: TurnOutcome::Answered {
            a: a.into(),
            cut: false,
        },
        ms: 30,
        changed_while_working: None,
        whole_wait: true,
    }
}

/// `line` against `lines` with expert pe(1) live, or removed by pe(2).
fn run<'l>(
    line: &ConsultLine,
    status: Status,
    lines: &'l [ConsultLine],
    removed: bool,
) -> Result<Accept<'l>, Refusal> {
    let mut evs = vec![expert_ev(1, 1, None, true)];
    if removed {
        evs.push(expert_ev(2, 2, Some(1), false));
    }
    let f = fold(evs.iter(), [].iter(), &parse_project_key("pernix").unwrap());
    check(
        line,
        &fixture(ItemType::Task, status),
        lines,
        &f.experts,
        &Default::default(),
    )
}

/// `line` against `lines` with project experts pe(1) and pe(3) live and `global` as this
/// computer's global events.
fn run_global<'l>(
    line: &ConsultLine,
    lines: &'l [ConsultLine],
    global: &[ProjectEvent],
) -> Result<Accept<'l>, Refusal> {
    let key = parse_project_key("pernix").unwrap();
    let evs = [expert_ev(1, 1, None, true), expert_ev(3, 3, None, true)];
    let f = fold(evs.iter(), [].iter(), &key);
    let g = fold(global.iter(), [].iter(), &key);
    check(
        line,
        &fixture(ItemType::Task, Status::InProgress),
        lines,
        &f.experts,
        &g,
    )
}

/// A `started` line of `turn` asking the global expert of `rev`.
fn started_global(turn: u32, rev: Option<u8>) -> ConsultLine {
    let mut line = started(turn, as_());
    if let ConsultLine::Started { expert, rev: r, .. } = &mut line {
        *expert = ExpertRef::Global;
        *r = rev.map(pe);
    }
    line
}

fn ok(line: &ConsultLine, lines: &[ConsultLine]) -> Result<(), Refusal> {
    run(line, Status::InProgress, lines, false).map(|a| assert_eq!(a, Accept::Append))
}

#[test]
fn line_order() {
    let s1 = started(1, as_());
    assert_eq!(ok(&sent(1), &[]), Err(Refusal::NoOpenTurn));
    assert_eq!(ok(&ended(1, "a"), &[]), Err(Refusal::NoOpenTurn));
    assert_eq!(ok(&started(2, as_()), &[]), Err(Refusal::TurnOrder));
    assert_eq!(ok(&s1, &[]), Ok(()));
    assert_eq!(ok(&s1, std::slice::from_ref(&s1)), Err(Refusal::TurnOrder));
    assert_eq!(ok(&sent(1), std::slice::from_ref(&s1)), Ok(()));
    let done = [s1, sent(1), ended(1, "a")];
    assert_eq!(ok(&sent(1), &done), Err(Refusal::NoOpenTurn));
    assert_eq!(ok(&stop(1, H), &done), Err(Refusal::NoOpenTurn));
    assert_eq!(ok(&started(3, as_()), &done), Err(Refusal::TurnOrder));
    assert_eq!(ok(&started(2, as_()), &done), Ok(()));
}

#[test]
fn sealed_item_refuses_every_line() {
    let lines = [started(1, as_())];
    for line in [started(1, as_()), sent(1), stop(1, H), ended(1, "a")] {
        let got = run(&line, Status::Done, &lines, false);
        assert_eq!(got, Err(Refusal::Sealed), "{line:?}");
    }
}

#[test]
fn removed_expert_refuses_start_accepts_end() {
    let lines = [started(1, as_()), sent(1)];
    assert_eq!(
        run(&started(1, as_()), Status::InProgress, &[], true),
        Err(Refusal::ExpertGone)
    );
    assert_eq!(
        run(&ended(1, "a"), Status::InProgress, &lines, true),
        Ok(Accept::Append)
    );
}

#[test]
fn stop_by_asker_foreman_or_human_only() {
    let lines = [started(1, as_()), sent(1)];
    for by in [as_(), fm(), H] {
        assert_eq!(ok(&stop(1, by), &lines), Ok(()), "{by:?}");
    }
    for by in [rv(), ag(), SYS] {
        assert_eq!(ok(&stop(1, by), &lines), Err(Refusal::StopWho), "{by:?}");
    }
}

/// F1: a stop of an answered chat checks who stops first: another agent is refused, the asker
/// gets `NoOpenTurn`.
#[test]
fn stop_of_answered_chat_checks_who_first() {
    let answered = [started(1, as_()), sent(1), ended(1, "a")];
    assert_eq!(ok(&stop(1, rv()), &answered), Err(Refusal::StopWho));
    assert_eq!(ok(&stop(1, as_()), &answered), Err(Refusal::NoOpenTurn));
}

#[test]
fn one_open_turn_per_session() {
    let lines = [started(1, as_()), sent(1)];
    assert_eq!(ok(&started(2, as_()), &lines), Err(Refusal::TurnOpen));
}

#[test]
fn first_ended_wins() {
    let lines = [started(1, as_()), sent(1), ended(1, "first")];
    let got = run(&ended(1, "second"), Status::InProgress, &lines, false);
    assert_eq!(got, Ok(Accept::Recorded(&lines[2])));
}

fn row(state: RowState, started_at: i64, a: &'static str) -> AgentRow<'static> {
    AgentRow {
        address: T,
        state,
        state_started_at: Millis(started_at),
        last_assistant_message: a,
        program_kind: None,
        program_message: None,
    }
}

/// The first row of `rows` that ends the turn sent at `sent_at`, as a reader sees them in order.
fn first_end(rows: &[AgentRow<'static>], sent_at: i64) -> Option<Ended<'static>> {
    rows.iter().find_map(|r| turn_end(r, T, Millis(sent_at)))
}

fn answer(a: &'static str) -> Option<Ended<'static>> {
    Some(Ended::Answered(End { a, cut: false }))
}

/// D8: blank text after trim is no answer; text is one, whatever its spaces.
#[test]
fn turn_end_blank_is_no_answer() {
    for blank in ["", " ", "\n\t "] {
        let rows = [row(RowState::Done, 5, blank)];
        assert_eq!(first_end(&rows, 0), Some(Ended::NoAnswer), "{blank:?}");
    }
    assert_eq!(
        first_end(&[row(RowState::Done, 5, " Yes. ")], 0),
        answer(" Yes. ")
    );
}

/// A.5 C2: the boot `done` before the send is no answer.
#[test]
fn turn_end_first_question() {
    let a = "QUILL: The package name is `pernix-cli`.";
    let rows = [
        row(RowState::Done, -18_655, ""),
        row(RowState::Working, 516, ""),
        row(RowState::Done, 3394, a),
    ];
    assert_eq!(first_end(&rows, 0), answer(a));
    // Another terminal's row never ends this turn.
    let other = AgentRow {
        address: "term_e2",
        ..rows[2]
    };
    assert_eq!(turn_end(&other, T, Millis(0)), None);
}

/// A.5 C3: right after a follow-up the row still says `done` with the old answer.
#[test]
fn turn_end_old_done_after_send() {
    let a = "QUILL: Backwards, the package name is `ilc-xilrep`.";
    let rows = [
        row(
            RowState::Done,
            -3714,
            "QUILL: The package name is `pernix-cli`.",
        ),
        row(RowState::Working, 403, ""),
        row(RowState::Done, 1210, a),
    ];
    assert_eq!(first_end(&rows[..2], 0), None);
    assert_eq!(first_end(&rows, 0), answer(a));
}

/// A.5 C6: a person's message merged into the turn; the first `done` read is recorded.
#[test]
fn turn_end_merged_turn() {
    let rows = [
        row(RowState::Working, 60, ""),
        row(RowState::Working, 60, ""),
        row(RowState::Done, 1889, "QUILL:  1. one 2. two"),
        row(RowState::Done, 1889, "PERSON"),
    ];
    assert_eq!(first_end(&rows, 0), answer("QUILL:  1. one 2. two"));
}

/// A.5 C9: the boot `done` comes after create; the send after the idle wait skips it.
#[test]
fn turn_end_boot_done() {
    let a = "QUILL: The package name is `pernix-model`.";
    let rows = [
        row(RowState::Done, 1134, ""),
        row(RowState::Working, 2450, ""),
        row(RowState::Done, 5293, a),
    ];
    // Question as a start argument (sent at create): the boot row has no text, so it ends no-answer.
    assert_eq!(first_end(&rows, 0), Some(Ended::NoAnswer));
    // Typed after the idle wait.
    assert_eq!(first_end(&rows, 1500), answer(a));
}

/// Global-experts D5: a global expert is live when its `rev` leads to it, also an older rev
/// after an edit; no `rev` names none.
#[test]
fn global_expert_live() {
    let global = [expert_ev(5, 5, None, true), expert_ev(6, 6, Some(5), true)];
    assert_eq!(
        run_global(&started_global(1, Some(5)), &[], &global),
        Ok(Accept::Append)
    );
    assert_eq!(
        run_global(&started_global(1, None), &[], &global),
        Err(Refusal::ExpertGone)
    );
}

/// R1.8: a removed global expert takes no new turn.
#[test]
fn global_expert_removed() {
    let global = [expert_ev(5, 5, None, true), expert_ev(6, 6, Some(5), false)];
    assert_eq!(
        run_global(&started_global(1, Some(5)), &[], &global),
        Err(Refusal::ExpertGone)
    );
}

/// R3.7, D7: turn 2 with another expert than the chat's is refused, project experts too.
#[test]
fn turn_two_with_another_expert() {
    let global = [expert_ev(5, 5, None, true)];
    let lines = [started(1, as_()), sent(1), ended(1, "a")];
    assert_eq!(
        run_global(&started_global(2, Some(5)), &lines, &global),
        Err(Refusal::OtherExpert)
    );
    let mut other = started(2, as_());
    if let ConsultLine::Started { expert, .. } = &mut other {
        *expert = ExpertRef::Project(pe(3));
    }
    assert_eq!(
        run_global(&other, &lines, &global),
        Err(Refusal::OtherExpert)
    );
    assert_eq!(
        run_global(&started(2, as_()), &lines, &global),
        Ok(Accept::Append)
    );
}

/// R3.2, R10.5, D7: a chat begun on a global expert goes on in its project with the same id;
/// another id is `OtherExpert`.
#[test]
fn turn_two_in_project_same_id() {
    let key = parse_project_key("pernix").unwrap();
    let global = [expert_ev(5, 5, None, true), expert_ev(6, 6, Some(5), false)];
    let g = fold(global.iter(), [].iter(), &key);
    let project = [expert_ev(3, 3, None, true), expert_ev(5, 6, None, true)];
    let f = fold(project.iter(), [].iter(), &key);
    let lines = [started_global(1, Some(5)), sent(1), ended(1, "a")];
    let turn_two = |id: u8| {
        let mut line = started(2, as_());
        if let ConsultLine::Started { expert, rev, .. } = &mut line {
            *expert = ExpertRef::Project(pe(id));
            *rev = Some(pe(id));
        }
        check(
            &line,
            &fixture(ItemType::Task, Status::InProgress),
            &lines,
            &f.experts,
            &g,
        )
    };
    assert_eq!(turn_two(5), Ok(Accept::Append));
    assert_eq!(turn_two(3), Err(Refusal::OtherExpert));
}

/// Review CTR-10: Orca's cap counts UTF-16 units: an answer of emoji is cut at 4000 of them.
#[test]
fn turn_end_cut_counts_utf16_units() {
    let emoji: &'static str = "\u{1F600}".repeat(ORCA_ANSWER_CAP / 2).leak();
    assert!(matches!(
        turn_end(&row(RowState::Done, 5, emoji), T, Millis(0)),
        Some(Ended::Answered(End { cut: true, .. }))
    ));
}

/// Review DRY-2: Orca's state words.
#[test]
fn row_state_words() {
    for (w, s) in [
        ("working", RowState::Working),
        ("done", RowState::Done),
        ("waiting", RowState::Waiting),
        ("blocked", RowState::Blocked),
        ("idle", RowState::Other),
    ] {
        assert_eq!(RowState::parse(w), s, "{w}");
    }
}

#[test]
fn turn_end_cut_at_orca_cap() {
    let long: &'static str = "x".repeat(ORCA_ANSWER_CAP).leak();
    assert!(matches!(
        turn_end(&row(RowState::Done, 5, long), T, Millis(0)),
        Some(Ended::Answered(End { cut: true, .. }))
    ));
    let short = &long[1..];
    assert!(matches!(
        turn_end(&row(RowState::Done, 5, short), T, Millis(0)),
        Some(Ended::Answered(End { cut: false, .. }))
    ));
}

/// A.5 C7: a permission question waits for a person.
#[test]
fn live_waiting_permission() {
    let msg = "approve Bash: touch /tmp/pernix-expert-probe.txt";
    let w = AgentRow {
        program_kind: Some("permission"),
        program_message: Some(msg),
        ..row(RowState::Waiting, 2700, "")
    };
    assert_eq!(live(&w), Live::Waiting(Some("permission"), Some(msg)));
    assert_eq!(live(&row(RowState::Working, 400, "")), Live::Answering);
}
