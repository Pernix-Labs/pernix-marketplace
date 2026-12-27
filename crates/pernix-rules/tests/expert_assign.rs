//! Expert assignment rules: fold of the lines, parts per item type, suggestions (it_6ecb454421
//! D2, D8, D9, D12).

mod support;

use pernix_model::text::parse_agent_name;
use pernix_model::*;
use pernix_rules::expert_assign::{Candidate, Row, fold, missing, parts_of, suggest};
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
        required: false,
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
            required: false,
            was_required: false,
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

/// An assigned row as the item view shows it.
fn shown(n: u8, part: ItemPart, required: bool, answered: bool, asked: u32) -> AssignedExpert {
    AssignedExpert {
        expert: pe(n),
        name: "PostgreSQL DBA".into(),
        description: "".into(),
        agent: "claude".into(),
        model: None,
        part,
        by: H,
        at: Millis(10),
        state: ExpertRowState::RemovedProject,
        computer: None,
        asked: ExpertAsked {
            count: asked,
            last_by: None,
            last_role: None,
            last_at: None,
        },
        required,
        answered,
    }
}

/// A spec item whose `doc` waits for approval; the others are drafts.
fn waiting(doc: DocKind) -> Item {
    let mut item = fixture(ItemType::Spec, Status::InProgress);
    let mut docs: [DocState; 4] = Default::default();
    docs[doc as usize].gate = DocGate::PendingReview;
    item.docs = Some(Box::new(docs));
    item
}

fn named(doc: DocKind, n: u8) -> MissingExperts {
    MissingExperts {
        doc,
        experts: vec![MissingExpert {
            expert: pe(n),
            name: "PostgreSQL DBA".into(),
        }],
    }
}

#[test]
fn fold_keeps_and_clears_the_mark() {
    let set = with_mark(
        assigned("k1", 10, 1, "PostgreSQL DBA", ItemPart::Design),
        true,
    );
    let change = |k: &str, required: bool| ExpertAssignLine::Changed {
        key: key(k),
        at: Millis(20),
        by: H,
        channel: Channel::Ui,
        from: pe(1),
        from_name: "PostgreSQL DBA".into(),
        expert: pe(1),
        name: "PostgreSQL DBA".into(),
        agent: parse_agent_name("claude").unwrap(),
        model: None,
        part: ItemPart::Design,
        computer: None,
        required,
        was_required: true,
    };
    assert!(fold(&[set.clone(), change("k2", true)])[0].required);
    assert!(!fold(&[set.clone(), change("k2", false)])[0].required);
    // The record of an approval holds no row.
    let record = ExpertAssignLine::ApprovedWithout {
        key: key("k3"),
        at: Millis(30),
        by: H,
        channel: Channel::Ui,
        doc: DocKind::Design,
        experts: vec![MissingExpert {
            expert: pe(1),
            name: "PostgreSQL DBA".into(),
        }],
    };
    let rows = fold(&[set, record]);
    assert_eq!(held(&rows), [(pe(1), ItemPart::Design)]);
    assert!(rows[0].required);
}

/// `line` with its mark set to `required`.
fn with_mark(mut line: ExpertAssignLine, required: bool) -> ExpertAssignLine {
    if let ExpertAssignLine::Assigned { required: r, .. } = &mut line {
        *r = required;
    }
    line
}

#[test]
fn missing_doc_part_and_whole_item() {
    let design = waiting(DocKind::Design);
    let doc_part = [shown(1, ItemPart::Design, true, false, 0)];
    assert_eq!(missing(&design, &doc_part), [named(DocKind::Design, 1)]);
    let whole = [shown(1, ItemPart::Whole, true, false, 0)];
    assert_eq!(missing(&design, &whole), [named(DocKind::Design, 1)]);
    // Another doc's part is not this doc's.
    let other = [shown(1, ItemPart::Requirements, true, false, 0)];
    assert_eq!(missing(&design, &other), []);
    // Asked without an answer is still missing.
    let asked = [shown(1, ItemPart::Design, true, false, 1)];
    assert_eq!(missing(&design, &asked), [named(DocKind::Design, 1)]);
}

#[test]
fn missing_skips_unmarked_answered_and_docs_not_waiting() {
    let design = waiting(DocKind::Design);
    assert_eq!(
        missing(&design, &[shown(1, ItemPart::Design, false, false, 0)]),
        []
    );
    assert_eq!(
        missing(&design, &[shown(1, ItemPart::Design, true, true, 1)]),
        []
    );
    // The mark counts on a waiting doc only.
    let draft = fixture(ItemType::Spec, Status::InProgress);
    assert_eq!(
        missing(&draft, &[shown(1, ItemPart::Design, true, false, 0)]),
        []
    );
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
