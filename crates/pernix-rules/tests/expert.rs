//! Which expert a name means (global-experts R3, D5, D6): one table over `find`.

mod support;

use pernix_model::text::{parse_handle, parse_machine_name, parse_project_key};
use pernix_model::*;
use pernix_rules::expert::{Found, find};
use pernix_rules::project::{ExpertMiss, fold};
use support::*;

const NAME: &str = "PostgreSQL DBA";
const CS: ConsultId = ConsultId::from_raw([0x3f, 0x9a, 0x12, 0xbc, 0x04]);

fn pk() -> ProjectKey {
    parse_project_key("pernix").unwrap()
}

fn gk() -> ProjectKey {
    parse_project_key("global").unwrap()
}

fn pe(n: u8) -> ProjectEventId {
    ProjectEventId::from_raw([0, 0, 0, 0, n])
}

fn ev(n: u8, at: i64, project: ProjectKey, op: ProjectOp) -> ProjectEvent {
    ProjectEvent {
        id: pe(n),
        k: key(&format!("k{n}")),
        at: Millis(at),
        by: H,
        project,
        op,
        origin: None,
    }
}

fn add(n: u8, at: i64, project: ProjectKey, name: &str) -> ProjectEvent {
    let def = ExpertDef {
        name: ExpertName::parse(name).unwrap(),
        description: "Indexes".into(),
        persona: "You are a DBA.".into(),
        agent: RoleAgent::builtin(),
        reason: None,
    };
    let op = ProjectOp::Expert {
        expert: None,
        def: Some(def),
        reason: None,
    };
    ev(n, at, project, op)
}

/// An `off` line of expert `of`: `machine` keeps its own copy, git is off here (expert-projects D1).
fn off(n: u8, at: i64, of: u8, machine: &str) -> ProjectEvent {
    let op = ProjectOp::Expert {
        expert: Some(pe(of)),
        def: None,
        reason: None,
    };
    ProjectEvent {
        origin: Some(format!(r#"{{"place":"off","machine":"{machine}"}}"#).into()),
        ..ev(n, at, pk(), op)
    }
}

fn rm(n: u8, at: i64, project: ProjectKey, of: u8) -> ProjectEvent {
    let op = ProjectOp::Expert {
        expert: Some(pe(of)),
        def: None,
        reason: None,
    };
    ev(n, at, project, op)
}

/// A global `started` line of `NAME`: `rev` is the expert it names, `machine` where it ran.
fn line(rev: u8, machine: &str) -> ConsultLine {
    ConsultLine::Started {
        id: CS,
        turn: 1,
        at: Millis(30),
        by: H,
        expert: ExpertRef::Global,
        rev: Some(pe(rev)),
        name: NAME.into(),
        agent: RoleAgent::builtin(),
        machine: parse_machine_name(machine).unwrap(),
        terminal: parse_handle("term_e1").unwrap(),
        q: "Which index?".into(),
        files: Vec::new(),
    }
}

/// A project `started` line of expert `of` (its add event), asked from `machine`.
fn project_line(of: u8, machine: &str) -> ConsultLine {
    ConsultLine::Started {
        id: CS,
        turn: 1,
        at: Millis(30),
        by: H,
        expert: ExpertRef::Project(pe(of)),
        rev: None,
        name: NAME.into(),
        agent: RoleAgent::builtin(),
        machine: parse_machine_name(machine).unwrap(),
        terminal: parse_handle("term_e1").unwrap(),
        q: "Which index?".into(),
        files: Vec::new(),
    }
}

fn label(r: Result<Found<'_>, ExpertMiss>) -> String {
    match r {
        Ok(Found::Project(_)) => "project".into(),
        Ok(Found::Global(_)) => "global".into(),
        Ok(Found::Elsewhere(e)) => format!("elsewhere:{}", e.machine),
        Err(ExpertMiss::Ambiguous) => "ambiguous".into(),
        Err(ExpertMiss::Missing) => "missing".into(),
    }
}

/// (case, project events, global events, item's lines, this machine, expected label).
type Row = (
    &'static str,
    Vec<ProjectEvent>,
    Vec<ProjectEvent>,
    Vec<ConsultLine>,
    &'static str,
    &'static str,
);

fn rows() -> Vec<Row> {
    vec![
        (
            "project wins",
            vec![add(1, 10, pk(), NAME)],
            vec![add(2, 10, gk(), NAME)],
            vec![],
            "mac-here",
            "project",
        ),
        (
            "global after project removal",
            vec![add(1, 10, pk(), NAME), rm(2, 20, pk(), 1)],
            vec![add(3, 10, gk(), NAME)],
            vec![],
            "mac-here",
            "global",
        ),
        (
            "two project experts never fall to global",
            vec![add(1, 10, pk(), NAME), add(2, 11, pk(), "postgresql dba")],
            vec![add(3, 10, gk(), NAME)],
            vec![],
            "mac-here",
            "ambiguous",
        ),
        (
            "elsewhere",
            vec![],
            vec![],
            vec![line(99, "mac-7f3a")],
            "mac-here",
            "elsewhere:mac-7f3a",
        ),
        (
            "name here beats elsewhere",
            vec![],
            vec![add(3, 10, gk(), NAME)],
            vec![line(99, "mac-7f3a")],
            "mac-here",
            "global",
        ),
        (
            "own line after machine rename is not elsewhere",
            vec![],
            vec![add(3, 10, gk(), NAME), rm(4, 20, gk(), 3)],
            vec![line(3, "mac-old")],
            "mac-new",
            "missing",
        ),
        (
            "unknown rev from this machine is not elsewhere",
            vec![],
            vec![],
            vec![line(99, "mac-here")],
            "mac-here",
            "missing",
        ),
        (
            "elsewhere before the first chat",
            vec![add(1, 10, pk(), NAME), off(2, 20, 1, "mac-7f3a")],
            vec![],
            vec![],
            "mac-here",
            "elsewhere:mac-7f3a",
        ),
        (
            "removed, with an old chat from another computer: missing",
            vec![add(1, 10, pk(), NAME), rm(2, 20, pk(), 1)],
            vec![],
            vec![project_line(1, "mac-b")],
            "mac-here",
            "missing",
        ),
        (
            "chat from mac-c, git off on mac-b: elsewhere on mac-b",
            vec![add(1, 10, pk(), NAME), off(2, 20, 1, "mac-b")],
            vec![],
            vec![project_line(1, "mac-c")],
            "mac-here",
            "elsewhere:mac-b",
        ),
        (
            "git off here only: removed, not elsewhere",
            vec![add(1, 10, pk(), NAME), off(2, 20, 1, "mac-here")],
            vec![],
            vec![],
            "mac-here",
            "missing",
        ),
        (
            "two computers switched git off: elsewhere on the newer one",
            vec![
                add(1, 10, pk(), NAME),
                off(2, 20, 1, "mac-b"),
                off(3, 30, 1, "mac-c"),
            ],
            vec![],
            vec![],
            "mac-here",
            "elsewhere:mac-c",
        ),
    ]
}

#[test]
fn name_meaning_table() {
    for (case, project, global, lines, here, want) in rows() {
        let pf = fold(project.iter(), [].iter(), &pk());
        let gf = fold(global.iter(), [].iter(), &gk());
        let here = parse_machine_name(here).unwrap();
        let got = label(find(NAME, &pf, &gf, &lines, &[], Some(here)));
        assert_eq!(got, want, "{case}");
    }
}
