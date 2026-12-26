//! Expert assignment rules: fold of the lines, parts per item type, suggestions (it_6ecb454421
//! D2, D8, D9, D12).

mod support;

use pernix_model::text::parse_agent_name;
use pernix_model::*;
use pernix_rules::expert_assign::{Candidate, Row, fold, parts_of, suggest};
use support::*;

fn pe(n: u8) -> ProjectEventId {
    ProjectEventId::from_raw([0, 0, 0, 0, n])
}

fn assigned(k: &str, at: i64, expert: u8, name: &str, part: ItemPart) -> ExpertAssignLine {
    ExpertAssignLine::Assigned {
        key: key(k),
        at: Millis(at),
        by: H,
        channel: Channel::Ui,
        expert: pe(expert),
        name: name.into(),
        agent: parse_agent_name("claude").unwrap(),
        model: None,
        part,
        computer: None,
    }
}

fn unassigned(k: &str, at: i64, expert: u8) -> ExpertAssignLine {
    ExpertAssignLine::Unassigned {
        key: key(k),
        at: Millis(at),
        by: H,
        channel: Channel::Ui,
        expert: pe(expert),
        name: "PostgreSQL DBA".into(),
    }
}

/// Rows compared by expert and part only: the rest is the line that set them.
fn held(rows: &[Row]) -> Vec<(ProjectEventId, ItemPart)> {
    rows.iter().map(|r| (r.expert, r.part)).collect()
}

#[test]
fn fold_change_moves_the_row_and_unassign_drops_it() {
    let lines = [
        assigned("k1", 10, 1, "PostgreSQL DBA", ItemPart::Whole),
        ExpertAssignLine::Changed {
            key: key("k2"),
            at: Millis(20),
            by: H,
            channel: Channel::Ui,
            from: pe(1),
            from_name: "PostgreSQL DBA".into(),
            expert: pe(2),
            name: "Mongo DBA".into(),
            agent: parse_agent_name("claude").unwrap(),
            model: None,
            part: ItemPart::Design,
            computer: None,
        },
    ];
    let rows = fold(&lines);
    assert_eq!(held(&rows), [(pe(2), ItemPart::Design)]);
    assert_eq!(&*rows[0].name, "Mongo DBA");

    let mut gone = lines.to_vec();
    gone.push(unassigned("k3", 30, 2));
    assert_eq!(fold(&gone), []);
}

#[test]
fn fold_two_computers_one_row_last_line_wins() {
    // Lines arrive in file order, not time order: the later time wins, then the key.
    let lines = [
        assigned("k9", 50, 1, "PostgreSQL DBA", ItemPart::Tasks),
        assigned("k1", 40, 1, "PostgreSQL DBA", ItemPart::Design),
        assigned("k2", 50, 1, "PostgreSQL DBA", ItemPart::Requirements),
    ];
    let rows = fold(&lines);
    assert_eq!(held(&rows), [(pe(1), ItemPart::Tasks)]);
}

#[test]
fn parts_follow_the_item_type_and_qa() {
    let mut spec = fixture(ItemType::Spec, Status::InProgress);
    assert_eq!(
        parts_of(&spec),
        [
            ItemPart::Whole,
            ItemPart::Requirements,
            ItemPart::Design,
            ItemPart::TestCases,
            ItemPart::Tasks,
        ]
    );
    spec.skips = spec.skips.with(Stage::Qa);
    assert_eq!(
        parts_of(&spec),
        [
            ItemPart::Whole,
            ItemPart::Requirements,
            ItemPart::Design,
            ItemPart::Tasks,
        ]
    );

    // The Task fixture declares QA; undeclared QA has no Test cases part.
    let mut task = fixture(ItemType::Task, Status::InProgress);
    task.needs_qa = None;
    assert_eq!(parts_of(&task), [ItemPart::Whole]);
    task.needs_qa = Some(true);
    assert_eq!(parts_of(&task), [ItemPart::Whole, ItemPart::TestCases]);

    let spike = fixture(ItemType::Spike, Status::InProgress);
    assert_eq!(parts_of(&spike), [ItemPart::Whole]);
}

fn cands<'a>() -> [Candidate<'a>; 2] {
    [
        Candidate {
            expert: pe(1),
            name: "PostgreSQL DBA",
            about: "Indexes and queries",
            agent: "claude",
        },
        Candidate {
            expert: pe(2),
            name: "Cache Reviewer",
            about: "Cache layers, TTLs",
            agent: "claude",
        },
    ]
}

#[test]
fn suggest_skips_everyday_words() {
    let got = suggest(
        "Use the plan with it",
        "for all of our new things",
        &[Candidate {
            expert: pe(3),
            name: "The Planner",
            about: "with it",
            agent: "claude",
        }],
        &[],
    );
    assert_eq!(got, []);
}

#[test]
fn suggest_matches_whole_words_only() {
    // "Caching" is not "cache", and "layer" is not "layers".
    let got = suggest("Caching layer", "The MongoDB review", &cands(), &[]);
    assert_eq!(got, []);
    let got = suggest("Caching layer", "The dba review", &cands(), &[]);
    assert_eq!(got.len(), 1);
    assert_eq!(&*got[0].reason.word, "dba");
    assert_eq!(&*got[0].reason.place, "description");
}

#[test]
fn suggest_title_first_and_word_as_in_the_item() {
    let got = suggest("CACHE sizing", "cache and dba", &cands(), &[]);
    assert_eq!(got.len(), 2);
    assert_eq!(got[1].expert, pe(2));
    assert_eq!(&*got[1].reason.word, "CACHE");
    assert_eq!(&*got[1].reason.place, "title");
    assert_eq!(&*got[0].reason.word, "dba");
    assert_eq!(&*got[0].reason.place, "description");
}

#[test]
fn suggest_leaves_out_assigned_experts() {
    let got = suggest("cache", "dba", &cands(), &[pe(2)]);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].expert, pe(1));
}
