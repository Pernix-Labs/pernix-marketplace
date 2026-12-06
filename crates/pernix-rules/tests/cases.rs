//! Test-cases case id grammar (R7.1, Q2): `### TC<n> <title>` headings, each with a `Covers:`
//! line, unique ids, at least one case, fenced code skipped.

use core::fmt::Write as _;

use pernix_rules::cases::parse_case_ids;
use proptest::prelude::*;

const VALID: &str = "\
# Test cases

## Shared preconditions

Daemon running with fakes. Covers: nothing here (outside a case).

### TC1 Upload refused on bad grammar

Covers: R3.2, R7.1

1. Upload a file without ids.

### TC2 Approve then run

- Steps first.
Covers: R5.1-R5.3, R5.4

### TC999 Last case
Covers: R1.1
";

#[test]
fn valid_file() {
    assert_eq!(parse_case_ids(VALID), Ok(vec!["TC1", "TC2", "TC999"]));
}

#[test]
fn missing_covers_names_the_case_heading() {
    let md =
        "### TC1 First\nCovers: R1.1\n### TC2 Second\nno covers\n### TC3 Third\nCovers: R1.2\n";
    assert_eq!(parse_case_ids(md), Err(3));
    assert_eq!(parse_case_ids("### TC1 Only\n\ntext\n"), Err(1));
    // A `##` heading ends the case too.
    assert_eq!(parse_case_ids("### TC1 A\n## Next\nCovers: R1.1\n"), Err(1));
}

#[test]
fn bad_covers_names_its_line() {
    for bad in [
        "Covers:",
        "Covers: R1",
        "Covers: 1.1",
        "Covers: R1.1,",
        "Covers: R1.1-",
        "Covers: R1.x",
    ] {
        assert_eq!(
            parse_case_ids(&format!("### TC1 A\n{bad}\n")),
            Err(2),
            "{bad}"
        );
    }
}

#[test]
fn duplicate_id() {
    let md = "### TC1 A\nCovers: R1.1\n### TC1 B\nCovers: R1.2\n";
    assert_eq!(parse_case_ids(md), Err(3));
}

#[test]
fn id_range() {
    for bad in [
        "### TC0 Zero",
        "### TC01 Lead",
        "### TC1000 Big",
        "### TC1",
        "### TC1 ",
        "### TC1  two spaces",
        "### TCx Letter",
        "### TC1-x",
    ] {
        assert_eq!(
            parse_case_ids(&format!("{bad}\nCovers: R1.1\n")),
            Err(1),
            "{bad}"
        );
    }
    for ok in ["### TC1 A", "### TC10 A", "### TC999 A"] {
        assert!(
            parse_case_ids(&format!("{ok}\nCovers: R1.1\n")).is_ok(),
            "{ok}"
        );
    }
}

#[test]
fn heading_in_fence_does_not_count() {
    let md = "### TC1 A\nCovers: R1.1\n```md\n### TC1 Example\n## Not a heading\n```\n~~~\n### TC2 B\n~~~\n";
    assert_eq!(parse_case_ids(md), Ok(vec!["TC1"]));
    // Covers inside a fence does not count either.
    assert_eq!(
        parse_case_ids("### TC1 A\n```\nCovers: R1.1\n```\n"),
        Err(1)
    );
}

#[test]
fn preconditions_before_first_case() {
    let md = "Intro.\n\n## Preconditions\n### Setup\nFree text.\n### TC4 Case\nCovers: R2.1\n";
    assert_eq!(parse_case_ids(md), Ok(vec!["TC4"]));
}

#[test]
fn no_case_is_an_error() {
    assert_eq!(parse_case_ids(""), Err(1));
    assert_eq!(parse_case_ids("# Title\n\ntext\n"), Err(3));
}

proptest! {
    /// Ids come back in file order, whatever their numbers.
    #[test]
    fn ids_in_file_order(ns in prop::collection::btree_set(1u16..1000, 1..20), seed in any::<u64>()) {
        let mut ns: Vec<u16> = ns.into_iter().collect();
        // Deterministic shuffle so file order differs from numeric order.
        let len = ns.len();
        for i in 0..len {
            let j = (seed.rotate_left(i as u32) as usize) % len;
            ns.swap(i, j);
        }
        let mut md = String::new();
        for n in &ns {
            writeln!(md, "### TC{n} Case {n}\n\nCovers: R{n}.1\n").unwrap();
        }
        let want: Vec<String> = ns.iter().map(|n| format!("TC{n}")).collect();
        prop_assert_eq!(parse_case_ids(&md).unwrap(), want);
    }
}
