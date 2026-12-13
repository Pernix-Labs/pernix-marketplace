//! Migrate source parsers, grouping, routing and report (migrate task 4; R4-R8, R10.1,
//! R12.3, R12.4). Pure functions fed from a scratch copy of `tests/fixtures/migrate/`.

use std::fs;
use std::path::{Path, PathBuf};

use pernix_cli::migrate::group::{self, Ctx, Grouped, Record, Route};
use pernix_cli::migrate::plan;
use pernix_cli::migrate::registry;
use pernix_cli::migrate::report::{Collision, ItemLine, Part, PartLine, Report, Skip, Warn};
use pernix_cli::migrate::specs::{self, Entry, FileIn};
use pernix_model::wire::{MigrateItem, MigrateOutcome, MigrateStatus};
use pernix_model::{Assignee, DocGate, DocSet, FILE_MAX, ItemId, ItemType, Millis, Status};

/// Scratch copy of the fixtures, removed on drop.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/migrate")
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dst = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &dst);
        } else {
            fs::copy(e.path(), dst).unwrap();
        }
    }
}

fn scratch(name: &str) -> Scratch {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("migrate-parse-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    // The guard owns `root` before the steps below, which can panic.
    let s = Scratch(root);
    copy(&fixtures(), &s.0);
    // Git keeps no empty dirs: the fixture's empty spec dir is made here.
    fs::create_dir_all(s.0.join("alpha/docs/specs/2026-01-10-empty")).unwrap();
    s
}

impl Scratch {
    /// R12.4: every resolved source path lies under the scratch copy.
    fn path(&self, rel: &str) -> PathBuf {
        let p = self.0.join(rel).canonicalize().unwrap();
        assert!(
            p.starts_with(self.0.canonicalize().unwrap()),
            "{p:?} outside scratch"
        );
        p
    }

    fn read(&self, rel: &str) -> Vec<u8> {
        fs::read(self.path(rel)).unwrap()
    }

    /// Entries of `<repo>/docs/specs` read as the command will: length first, files over
    /// `FILE_MAX` not read.
    fn entries(&self, repo: &str) -> Vec<Entry> {
        let root = self.path(&format!("{repo}/docs/specs"));
        let mut out = Vec::new();
        for e in fs::read_dir(&root).unwrap() {
            let e = e.unwrap();
            let p = self.path(&format!(
                "{repo}/docs/specs/{}",
                e.file_name().to_string_lossy()
            ));
            let name: Box<str> = e.file_name().to_string_lossy().into();
            if !p.is_dir() {
                out.push(Entry::File(name));
                continue;
            }
            let (mut files, mut dirs) = (Vec::new(), Vec::new());
            for f in fs::read_dir(&p).unwrap() {
                let f = f.unwrap();
                let fp = f.path().canonicalize().unwrap();
                assert!(fp.starts_with(&root), "{fp:?}");
                let n: Box<str> = f.file_name().to_string_lossy().into();
                if fp.is_dir() {
                    dirs.push(n);
                    continue;
                }
                let len = fs::metadata(&fp).unwrap().len();
                let bytes = if len > FILE_MAX {
                    Vec::new()
                } else {
                    fs::read(&fp).unwrap()
                };
                files.push(FileIn {
                    name: n,
                    len,
                    bytes,
                });
            }
            out.push(Entry::Dir { name, files, dirs });
        }
        out
    }

    fn run(&self, ctx: &Ctx) -> Grouped {
        let s = specs::parse(&self.entries("alpha"));
        let p = plan::parse(&self.read("foreman/plan.md"));
        let r = registry::parse(&self.read("foreman/registry.md"));
        group::group(&s, Some(&p), Some(&r), ctx)
    }
}

fn outside() -> Ctx {
    Ctx {
        target: "alpha".into(),
        foreman_inside: false,
        foreman_repo: "fleet".into(),
    }
}

fn inside() -> Ctx {
    Ctx {
        foreman_inside: true,
        ..outside()
    }
}

fn rec<'a>(g: &'a Grouped, source: &str) -> &'a MigrateItem {
    &g.records
        .iter()
        .find(|r| &*r.item.source == source)
        .unwrap_or_else(|| panic!("no record {source}"))
        .item
}

fn record<'a>(g: &'a Grouped, source: &str) -> &'a Record {
    g.records
        .iter()
        .find(|r| &*r.item.source == source)
        .unwrap()
}

fn has_skip(g: &Grouped, path: &str, line: Option<u32>, reason: &str) -> bool {
    g.skips.iter().any(|s| {
        &*s.path == path && (line.is_none() || s.line == line) && s.reason.contains(reason)
    })
}

fn has_warn(g: &Grouped, path: &str, text: &str) -> bool {
    g.warnings
        .iter()
        .any(|w| &*w.path == path && w.text.contains(text))
}

fn t(s: &str) -> Millis {
    pernix_store::parse_utc_seconds(s).unwrap()
}

const SP: &str = "docs/specs";

#[test]
fn spec_dir_named_dirs_only() {
    let s = scratch("r41");
    let g = s.run(&outside());
    let specs: Vec<&str> = g
        .records
        .iter()
        .filter(|r| r.item.source.starts_with("spec:"))
        .map(|r| &*r.item.source)
        .collect();
    assert_eq!(
        specs,
        [
            "spec:2026-01-05-done-spec",
            "spec:2026-01-06-draft-only",
            "spec:2026-01-07-pending",
            "spec:2026-01-08-ticked",
            "spec:2026-01-09-bad-front",
            "spec:2026-01-10-empty",
            "spec:2026-01-11-dup",
            "spec:2026-01-12-blob",
            "spec:2026-01-21-live",
            "spec:2026-02-11-dup",
        ]
    );
    assert!(
        g.records
            .iter()
            .filter(|r| r.item.source.starts_with("spec:"))
            .all(|r| r.item.ty == ItemType::Spec)
    );
    assert_eq!(&*rec(&g, "spec:2026-01-05-done-spec").title, "Done spec");
    assert_eq!(&*rec(&g, "spec:2026-01-10-empty").title, "empty");
    for d in ["_templates", "notes", "README.md"] {
        assert!(
            has_skip(&g, &format!("{SP}/{d}"), None, "not a spec dir"),
            "{d}"
        );
    }
}

#[test]
fn spec_dir_docs_attached_with_gates() {
    let s = scratch("r42");
    let g = s.run(&outside());
    let p = rec(&g, "spec:2026-01-07-pending");
    let gates: Vec<Option<DocGate>> = p.docs.iter().map(|d| d.as_ref().map(|d| d.gate)).collect();
    assert_eq!(
        gates,
        [Some(DocGate::Approved), Some(DocGate::PendingReview), None]
    );
    let req = p.docs[0].as_ref().unwrap();
    assert_eq!(
        req.file.text.as_bytes(),
        s.read("alpha/docs/specs/2026-01-07-pending/requirements.md")
    );
    assert_eq!(req.created_at, Some(t("2026-01-07T10:00:00Z")));
    assert_eq!(req.updated_at, Some(t("2026-01-07T11:00:00Z")));
    assert_eq!(req.approved_at, None);
    let d = rec(&g, "spec:2026-01-06-draft-only");
    assert_eq!(d.docs[0].as_ref().unwrap().gate, DocGate::Draft);
    let b = rec(&g, "spec:2026-01-09-bad-front");
    assert_eq!(b.docs[0].as_ref().unwrap().gate, DocGate::Draft);
    assert_eq!(b.docs[1].as_ref().unwrap().gate, DocGate::Draft);
    assert!(has_warn(
        &g,
        &format!("{SP}/2026-01-09-bad-front/requirements.md"),
        "no frontmatter"
    ));
    assert!(has_warn(
        &g,
        &format!("{SP}/2026-01-09-bad-front/design.md"),
        "unknown status \"shipped\""
    ));
    assert!(has_warn(
        &g,
        &format!("{SP}/2026-01-09-bad-front/tasks.md"),
        "updatedAt \"not-a-time\""
    ));
}

#[test]
fn spec_dir_status_from_completed_at_and_docs() {
    let s = scratch("r44");
    let g = s.run(&outside());
    let done = rec(&g, "spec:2026-01-05-done-spec");
    assert_eq!(
        (done.created_status, done.status),
        (Status::Planned, Status::Done)
    );
    assert_eq!(done.outcome, Some(MigrateOutcome::Merged));
    assert_eq!(done.ended, Some(t("2026-01-06T09:00:00Z")));
    assert_eq!(done.created, Some(t("2026-01-05T10:00:00Z")));
    let p = rec(&g, "spec:2026-01-06-draft-only");
    assert_eq!((p.status, p.human_go), (Status::Planned, true));
    let e = rec(&g, "spec:2026-01-10-empty");
    assert_eq!(
        (e.created_status, e.status, e.human_go),
        (Status::Draft, Status::Draft, false)
    );
    assert_eq!(e.created, specs::day("2026-01-10"));
    assert_eq!(&*e.origin, "docs/specs/2026-01-10-empty:1");
}

#[test]
fn spec_dir_journal_attached_verbatim() {
    let s = scratch("r45");
    let g = s.run(&outside());
    let done = rec(&g, "spec:2026-01-05-done-spec");
    let j = done
        .files
        .iter()
        .find(|f| &*f.name == "journal.md")
        .unwrap();
    assert_eq!(
        j.text.as_bytes(),
        s.read("alpha/docs/specs/2026-01-05-done-spec/journal.md")
    );
}

#[test]
fn spec_dir_tasks_parsed_and_warned() {
    let s = scratch("r46");
    let g = s.run(&outside());
    assert!(has_warn(
        &g,
        &format!("{SP}/2026-01-08-ticked/tasks.md"),
        "all boxes ticked, no completedAt"
    ));
    let w = g
        .warnings
        .iter()
        .find(|w| &*w.path == "docs/specs/2026-01-09-bad-front/tasks.md" && w.line == Some(10))
        .expect("parse issue on the broken box line");
    assert!(w.text.contains("line 10"), "{w:?}");
    // Not blocking: both items are still records.
    assert_eq!(rec(&g, "spec:2026-01-08-ticked").status, Status::Planned);
    assert_eq!(
        rec(&g, "spec:2026-01-09-bad-front").docs[2]
            .as_ref()
            .unwrap()
            .gate,
        DocGate::Draft
    );
    assert!(!has_warn(
        &g,
        &format!("{SP}/2026-01-05-done-spec/tasks.md"),
        "all boxes ticked"
    ));
}

#[test]
fn spec_dir_other_files_attached() {
    let s = scratch("r47");
    let g = s.run(&outside());
    let names: Vec<&str> = rec(&g, "spec:2026-01-05-done-spec")
        .files
        .iter()
        .map(|f| &*f.name)
        .collect();
    assert_eq!(names, ["closeout.md", "journal.md", "review-r1.md"]);
    assert!(has_skip(
        &g,
        &format!("{SP}/2026-01-05-done-spec/scripts"),
        None,
        "subdirectory not migrated"
    ));
    assert!(has_skip(
        &g,
        &format!("{SP}/2026-01-12-blob/data.bin"),
        None,
        "not UTF-8"
    ));
    assert!(has_skip(
        &g,
        &format!("{SP}/2026-01-12-blob/diagram.svg"),
        None,
        "SVG not migrated"
    ));
    assert!(rec(&g, "spec:2026-01-12-blob").files.is_empty());
    // A name the store refuses is skipped, never sent.
    let e = [Entry::Dir {
        name: "2026-03-01-names".into(),
        files: vec![FileIn {
            name: "a\\b.md".into(),
            len: 1,
            bytes: b"x".to_vec(),
        }],
        dirs: Vec::new(),
    }];
    let p = specs::parse(&e);
    assert!(p.dirs[0].item.files.is_empty());
    assert_eq!(&*p.skips[0].reason, "file name not allowed");
}

#[test]
fn spec_dir_auto_approve_all_docs() {
    let s = scratch("r48");
    let g = s.run(&outside());
    let r = rec(&g, "spec:2026-01-07-pending");
    let repo = pernix_model::text::parse_repo_key("fixture-repo").unwrap();
    let project = pernix_model::text::parse_project_key("fixture").unwrap();
    let id = pernix_engine::migrate::id_of("fixture-repo", &r.source);
    let item = pernix_engine::migrate::build(r, id, repo, project, None, &[], Millis(0));
    // auto-approve-default R4.4: unset, resolving to all three under the initial default On.
    assert_eq!(item.auto_approve, None);
    assert_eq!(item.auto_approve_resolved(true), DocSet::ALL);
}

#[test]
fn spec_dir_oversize_file_skipped() {
    let s = scratch("r49");
    let big = s.0.join("alpha/docs/specs/2026-01-06-draft-only/design.md");
    let f = fs::File::create(&big).unwrap();
    f.set_len(FILE_MAX + 1).unwrap();
    drop(f);
    let g = s.run(&outside());
    assert!(has_skip(
        &g,
        &format!("{SP}/2026-01-06-draft-only/design.md"),
        None,
        "over FILE_MAX"
    ));
    assert!(
        rec(&g, "spec:2026-01-06-draft-only").docs[1].is_none(),
        "gate missing"
    );
}

#[test]
fn spec_dir_long_heading_cut_to_title_limit() {
    let s = scratch("title");
    let p =
        s.0.join("alpha/docs/specs/2026-01-06-draft-only/requirements.md");
    fs::write(&p, format!("# Requirements: {}\n", "é".repeat(300))).unwrap();
    let g = s.run(&outside());
    let title = &rec(&g, "spec:2026-01-06-draft-only").title;
    assert_eq!(title.chars().count(), 120);
    assert!(pernix_model::text::check_title(title).is_ok());
    fs::write(&p, "# Requirements:   \n").unwrap();
    let g = s.run(&outside());
    assert_eq!(&*rec(&g, "spec:2026-01-06-draft-only").title, "draft-only");
}

#[test]
fn queue_entry_type_from_vehicle() {
    let s = scratch("r51");
    let g = s.run(&outside());
    assert_eq!(rec(&g, "plan:P2").ty, ItemType::Task);
    assert_eq!(rec(&g, "plan:P3").ty, ItemType::Spec);
    assert_eq!(&*rec(&g, "plan:P2").title, "Needs go work");
    assert_eq!(&*rec(&g, "plan:P2").origin, "plan.md:22");
}

#[test]
fn queue_states_map_to_status() {
    let s = scratch("r52");
    let g = s.run(&inside());
    let p2 = rec(&g, "plan:P2");
    assert_eq!((p2.status, p2.human_go), (Status::Draft, false));
    let p5 = record(&g, "plan:P5");
    assert_eq!(
        (p5.item.status, p5.item.human_go, p5.active),
        (Status::Draft, false, false)
    );
    assert!(p5.item.description.contains("### P5 Unscoped work — HOLD"));
    let p3 = record(&g, "plan:P3");
    assert_eq!(
        (p3.item.status, p3.item.human_go, p3.active),
        (Status::Planned, true, true)
    );
    for k in [
        "- task: task_0003",
        "- dispatch: ctx_0003",
        "- worktree: spec-active",
    ] {
        assert!(p3.item.description.contains(k), "{k}");
    }
}

#[test]
fn queue_unknown_state_skipped() {
    let s = scratch("r53");
    let g = s.run(&outside());
    assert!(has_skip(&g, "plan.md", Some(42), "unknown state PAUSED"));
    assert!(!g.records.iter().any(|r| &*r.item.source == "plan:P6"));
}

#[test]
fn queue_dispatched_folded_into_spec_dir_stays_active() {
    let s = scratch("r52fold");
    let g = s.run(&outside());
    let live = record(&g, "spec:2026-01-21-live");
    assert!(live.active, "DD1 fold keeps the Queue entry's active line");
    assert_eq!(
        &*live.item.also,
        [Box::from("plan:P8"), Box::from("task:task_1013")]
    );
    assert!(!g.records.iter().any(|r| &*r.item.source == "plan:P8"));
    assert!(!record(&g, "spec:2026-01-05-done-spec").active);
}

/// R5.2 amendment: HOLD withholds the human go of an unfinished spec dir and keeps its docs;
/// a done one stays Done.
#[test]
fn queue_hold_folded_into_unfinished_spec_dir_is_draft() {
    let s = scratch("r52hold");
    let before = s.run(&outside());
    let plan = s.path("foreman/plan.md");
    let text = fs::read_to_string(&plan).unwrap();
    fs::write(
        &plan,
        text.replace("Live spec work — DISPATCHED", "Live spec work — HOLD"),
    )
    .unwrap();
    let g = s.run(&outside());
    let live = record(&g, "spec:2026-01-21-live");
    assert_eq!(
        (live.item.created_status, live.item.status),
        (Status::Draft, Status::Draft)
    );
    assert!(!live.item.human_go && !live.active);
    assert_eq!(live.item.docs, rec(&before, "spec:2026-01-21-live").docs);
    let done = rec(&g, "spec:2026-01-05-done-spec");
    assert!(done.description.contains("— HOLD"));
    assert_eq!((done.status, done.human_go), (Status::Done, true));
}

/// R5.2 amendment: a DISPATCHED entry on the same spec dir wins over HOLD.
#[test]
fn queue_hold_and_dispatched_folded_into_spec_dir_stays_active() {
    let s = scratch("r52both");
    let plan = s.path("foreman/plan.md");
    let text = fs::read_to_string(&plan).unwrap();
    fs::write(
        &plan,
        text.replace(
            "### P8 ",
            "### P9 Held work — HOLD\n- vehicle: spec, alpha\n\n### P8 ",
        ),
    )
    .unwrap();
    let reg = s.path("foreman/registry.md");
    let rows = fs::read_to_string(&reg).unwrap();
    let row = "| alpha | spec-live | task_1014 | P9 | dispatched |";
    fs::write(&reg, format!("{}\n{row}\n", rows.trim_end())).unwrap();
    let g = s.run(&outside());
    let live = record(&g, "spec:2026-01-21-live");
    for k in ["— HOLD", "— DISPATCHED"] {
        assert!(live.item.description.contains(k), "{k}");
    }
    assert_eq!(
        (live.item.status, live.item.human_go, live.active),
        (Status::Planned, true, true)
    );
}

#[test]
fn queue_entry_stray_lines_reported() {
    let s = scratch("r63stray");
    let g = s.run(&outside());
    for line in [48, 49] {
        assert!(
            has_skip(&g, "plan.md", Some(line), "line not migrated"),
            "{line}"
        );
    }
    assert!(
        !rec(&g, "spec:2026-01-21-live")
            .description
            .contains("Free prose")
    );
}

#[test]
fn spec_dir_frontmatter_warnings_carry_line() {
    let s = scratch("r42line");
    let g = s.run(&outside());
    let line = |file: &str, text: &str| {
        g.warnings
            .iter()
            .find(|w| {
                *w.path == *format!("{SP}/2026-01-09-bad-front/{file}") && w.text.contains(text)
            })
            .unwrap()
            .line
    };
    assert_eq!(line("design.md", "unknown status"), Some(2));
    assert_eq!(line("tasks.md", "updatedAt"), Some(4));
}

#[test]
fn queue_description_verbatim() {
    let s = scratch("r54");
    let g = s.run(&outside());
    assert_eq!(
        &*rec(&g, "plan:P2").description,
        "### P2 Needs go work — NEEDS-GO\n- vehicle: one-off, alpha\n- added: 2026-01-13 (from review)\n- ruling: keep it small\n- thread: fixture-thread-1"
    );
}

#[test]
fn queue_added_sets_created() {
    let s = scratch("r55");
    let g = s.run(&outside());
    assert_eq!(rec(&g, "plan:P2").created, specs::day("2026-01-13"));
    assert_eq!(rec(&g, "plan:P3").created, specs::day("2026-01-14"));
}

#[test]
fn queue_long_description_truncated() {
    let s = scratch("body");
    let p = s.0.join("foreman/plan.md");
    let text = fs::read_to_string(&p).unwrap().replace(
        "- ruling: keep it small",
        &format!("- ruling: {}", "x".repeat(70_000)),
    );
    fs::write(&p, text).unwrap();
    let g = s.run(&outside());
    let d = &rec(&g, "plan:P2").description;
    assert!(d.len() <= group::BODY_MAX);
    assert!(pernix_model::text::check_body(d).is_ok());
    assert!(d.ends_with("[truncated by pernix migrate: over 64 KiB]"));
    assert!(
        g.warnings
            .iter()
            .any(|w| &*w.path == "plan.md" && w.line == Some(22) && w.text.contains("truncated"))
    );
}

#[test]
fn candidates_one_off_drafts() {
    let s = scratch("r61");
    let g = s.run(&inside());
    let c: Vec<&MigrateItem> = g
        .records
        .iter()
        .map(|r| &r.item)
        .filter(|i| i.source.starts_with("cand:"))
        .collect();
    assert_eq!(c.len(), 3, "comment line ignored");
    let titles: Vec<&str> = c.iter().map(|i| &*i.title).collect();
    assert_eq!(
        titles,
        [
            "Dated candidate.",
            "Undated candidate without a date",
            "Multi-line candidate."
        ]
    );
    assert!(
        c.iter()
            .all(|i| i.ty == ItemType::Task && i.status == Status::Draft && !i.human_go)
    );
    assert_eq!(c[0].created, specs::day("2026-01-17"));
    assert_eq!(c[1].created, None);
    assert_eq!(c[2].created, specs::day("2026-01-18"));
    assert_eq!(
        &*c[2].description,
        "- (2026-01-18, from P2) Multi-line candidate. First line\n  continues on a second line\n  and a third."
    );
    // Key = 16 hex Fnv of the normalized bullet: whitespace changes keep it.
    let norm = plan::normalize(&c[2].description);
    let h = pernix_rules::Fnv::new().bytes(norm.as_bytes()).finish();
    assert_eq!(&*c[2].source, format!("cand:{h:016x}"));
    let p = s.0.join("foreman/plan.md");
    let text = fs::read_to_string(&p)
        .unwrap()
        .replace("  and a third.", "      and   a third.");
    fs::write(&p, text).unwrap();
    let g2 = s.run(&inside());
    assert!(g2.records.iter().any(|r| r.item.source == c[2].source));
}

#[test]
fn candidates_long_sentence_cut_to_title_limit() {
    let p = plan::parse(format!("## Candidates\n\n- {}\n", "abcdefgh".repeat(40)).as_bytes());
    let t = &p.bullets[0].item.title;
    assert_eq!(t.chars().count(), 120);
    assert!(pernix_model::text::check_title(t).is_ok());
}

#[test]
fn human_owned_planned_for_human() {
    let s = scratch("r62");
    let g = s.run(&inside());
    let h: Vec<&MigrateItem> = g
        .records
        .iter()
        .map(|r| &r.item)
        .filter(|i| i.source.starts_with("human:"))
        .collect();
    assert_eq!(h.len(), 1);
    let h = h[0];
    assert_eq!(
        (h.ty, h.status, h.human_go, h.assignee),
        (ItemType::Task, Status::Planned, true, Assignee::Human)
    );
    assert_eq!(h.created, specs::day("2026-01-19"));
    assert_eq!(&*h.title, "Rotate the demo credentials.");
}

#[test]
fn other_sections_reported() {
    let s = scratch("r63");
    let g = s.run(&outside());
    let sections: Vec<(&str, Option<u32>, Option<u32>)> = g
        .skips
        .iter()
        .filter(|s| &*s.path == "plan.md" && s.reason.starts_with("section"))
        .map(|s| (&*s.reason, s.line, s.end))
        .collect();
    assert_eq!(
        sections,
        [
            (
                "section \"Foreman plan (synthetic fixture)\" not migrated",
                Some(1),
                Some(5)
            ),
            (
                "section \"Standing rulings\" not migrated",
                Some(12),
                Some(14)
            ),
            ("section \"Archive notes\" not migrated", Some(64), Some(66)),
        ]
    );
}

#[test]
fn registry_rows_read_and_noise_reported() {
    let s = scratch("r71");
    let r = registry::parse(&s.read("foreman/registry.md"));
    assert_eq!(r.rows.len(), 13);
    assert_eq!(
        &*r.rows[0].raw,
        "| alpha | spec-done-spec | task_1001 | P1 | done #11 |"
    );
    let reasons: Vec<(Option<u32>, &str)> = r.skips.iter().map(|s| (s.line, &*s.reason)).collect();
    assert_eq!(
        reasons,
        [
            (Some(1), "not a registry row"),
            (Some(3), "foreman run header"),
            (Some(5), "comment"),
            (Some(8), "table header"),
            (Some(21), "malformed row"),
        ]
    );
    assert_eq!(r.skips[2].end, Some(6));
}

#[test]
fn registry_join_order() {
    let s = scratch("r72");
    let g = s.run(&outside());
    // (a) + DD1: spec dir absorbs its row and the Queue entry of that plan id.
    let done = rec(&g, "spec:2026-01-05-done-spec");
    assert_eq!(
        &*done.also,
        [Box::from("plan:P1"), Box::from("task:task_1001")]
    );
    assert!(!g.records.iter().any(|r| &*r.item.source == "plan:P1"));
    assert!(done.description.contains("### P1 Done spec work — HOLD"));
    // (b): the row joins its Queue entry.
    assert_eq!(&*rec(&g, "plan:P3").also, [Box::from("task:task_1002")]);
    // (c): rows on one plan id share a group keyed by the first row's task.
    let p7 = rec(&g, "task:task_1004");
    assert_eq!(&*p7.also, [Box::from("task:task_1005")]);
    assert!(
        !g.records
            .iter()
            .any(|r| &*r.item.source == "task:task_1005")
    );
    // Ambiguous slug: warning, then (d).
    assert!(has_warn(
        &g,
        "registry.md",
        "worktree spec-dup matches 2026-01-11-dup, 2026-02-11-dup"
    ));
    assert_eq!(rec(&g, "task:task_1011").status, Status::Done);
    assert!(rec(&g, "spec:2026-01-11-dup").also.is_empty());
}

#[test]
fn registry_only_status_from_last_row() {
    let s = scratch("r73");
    let g = s.run(&outside());
    let st = |k: &str| {
        let i = rec(&g, k);
        (i.ty, i.status, i.outcome.clone())
    };
    use MigrateOutcome as O;
    assert_eq!(
        st("task:task_1003"),
        (ItemType::Task, Status::Done, Some(O::Report))
    );
    assert_eq!(
        st("task:task_1011"),
        (ItemType::Task, Status::Done, Some(O::Merged))
    );
    assert_eq!(
        st("task:task_1004"),
        (
            ItemType::Task,
            Status::Abandoned,
            Some(O::Superseded("task:task_1006".into()))
        )
    );
    assert_eq!(
        st("task:task_1006"),
        (ItemType::Task, Status::Abandoned, Some(O::Dropped))
    );
    assert_eq!(
        st("task:task_1007"),
        (ItemType::Task, Status::Abandoned, Some(O::Dropped))
    );
    let f = record(&g, "task:task_1009");
    assert_eq!(
        (f.item.status, f.item.human_go, f.active),
        (Status::Planned, true, true)
    );
    assert!(has_skip(
        &g,
        "registry.md",
        Some(17),
        "unknown status paused"
    ));
    assert!(
        !g.records
            .iter()
            .any(|r| &*r.item.source == "task:task_1008")
    );
    assert_eq!(&*rec(&g, "task:task_1003").title, "fix-a");
    assert_eq!(&*rec(&g, "task:task_1003").origin, "registry.md:12");
}

#[test]
fn registry_status_never_overrides_spec_or_queue() {
    let s = scratch("r74");
    let g = s.run(&outside());
    // Row says "lost in restart"; the spec dir keeps Planned.
    let d = rec(&g, "spec:2026-01-06-draft-only");
    assert_eq!((d.status, d.outcome.clone()), (Status::Planned, None));
    assert_eq!(&*d.also, [Box::from("task:task_1012")]);
    // Spec dir status (tasks completedAt), not the row's.
    assert_eq!(
        rec(&g, "spec:2026-01-05-done-spec").ended,
        Some(t("2026-01-06T09:00:00Z"))
    );
}

#[test]
fn registry_rows_appended_verbatim() {
    let s = scratch("r75");
    let g = s.run(&outside());
    assert_eq!(
        &*rec(&g, "task:task_1004").description,
        "## Registry\n\n| alpha | fix-b | task_1004 | P7 | done #12 |\n| alpha | fix-b-2 | task_1005 | P7 | superseded by fix-c |"
    );
    let p3 = rec(&g, "plan:P3");
    assert!(
        p3.description
            .ends_with("\n\n## Registry\n\n| alpha | spec-active | task_1002 | P3 | dispatched |")
    );
}

#[test]
fn routing_other_repo_skipped() {
    let s = scratch("r82");
    let g = s.run(&outside());
    assert!(has_skip(&g, "plan.md", Some(35), "other repo beta"));
    assert!(has_skip(&g, "registry.md", Some(19), "other repo beta"));
    assert!(
        !g.records
            .iter()
            .any(|r| &*r.item.source == "plan:P4" || &*r.item.source == "task:task_1010")
    );
    assert_eq!(
        group::route_vehicle(Some("spec, alpha"), "alpha"),
        Route::Keep
    );
    assert_eq!(
        group::route_vehicle(Some("one-off (alpha; hotfix)"), "alpha"),
        Route::Keep
    );
    assert_eq!(
        group::route_vehicle(Some("spec, beta"), "alpha"),
        Route::Other("beta".into())
    );
    assert_eq!(
        group::route_vehicle(Some("spec, two words"), "alpha"),
        Route::Unscoped
    );
    assert_eq!(
        group::route_vehicle(Some("one-off"), "alpha"),
        Route::Unscoped
    );
    assert_eq!(group::route_vehicle(None, "alpha"), Route::Unscoped);
}

#[test]
fn routing_unscoped_needs_foreman_inside_repo() {
    let s = scratch("r83");
    // Foreman beside the repo: no-repo parts are reported, never created.
    let out = s.run(&outside());
    for line in [39, 54, 55, 56, 62] {
        assert!(
            has_skip(&out, "plan.md", Some(line), "unscoped: migrate from fleet"),
            "{line}"
        );
    }
    assert!(
        !out.records
            .iter()
            .any(|r| r.item.source.starts_with("cand:") || r.item.source.starts_with("human:"))
    );
    assert!(!out.records.iter().any(|r| &*r.item.source == "plan:P5"));
    let inn = s.run(&inside());
    assert!(inn.records.iter().any(|r| &*r.item.source == "plan:P5"));
    assert_eq!(
        inn.records
            .iter()
            .filter(|r| r.item.source.starts_with("cand:"))
            .count(),
        3
    );
    // D6 helpers: containment and the `.git` walk (no git spawn).
    let repo = s.path("alpha");
    fs::create_dir_all(repo.join("ops/foreman")).unwrap();
    assert!(group::inside(&s.path("alpha/ops/foreman"), &repo));
    assert!(!group::inside(&s.path("foreman"), &repo));
    fs::create_dir_all(s.0.join("fleet/.git")).unwrap();
    fs::create_dir_all(s.0.join("fleet/foreman")).unwrap();
    let has = |p: &Path| p.exists();
    assert_eq!(
        &*group::foreman_repo(&s.path("fleet/foreman"), has),
        "fleet"
    );
    assert_eq!(
        &*group::foreman_repo(&s.path("foreman"), |p: &Path| p.starts_with(&s.0)
            && p.exists()),
        "unknown"
    );
}

#[test]
fn routing_matches_main_checkout_basename() {
    let s = scratch("r84");
    assert_eq!(&*group::target_name(&s.path("alpha")), "alpha");
    let beta = Ctx {
        target: group::target_name(&s.path("beta")),
        ..outside()
    };
    let sp = specs::parse(&s.entries("beta"));
    let g = group::group(
        &sp,
        Some(&plan::parse(&s.read("foreman/plan.md"))),
        Some(&registry::parse(&s.read("foreman/registry.md"))),
        &beta,
    );
    let keys: Vec<&str> = g.records.iter().map(|r| &*r.item.source).collect();
    // DD1: P4 folds into the beta spec dir through its row.
    assert_eq!(keys, ["spec:2026-01-20-beta-spec"]);
    assert_eq!(
        &*rec(&g, "spec:2026-01-20-beta-spec").also,
        [Box::from("plan:P4"), Box::from("task:task_1010")]
    );
    assert!(has_skip(&g, "registry.md", Some(10), "other repo alpha"));
    assert_eq!(group::route_repo("alpha", "alpha"), Route::Keep);
    assert_eq!(
        group::route_repo("Alpha", "alpha"),
        Route::Other("Alpha".into())
    );
}

#[test]
fn determinism_same_input_same_records() {
    let s = scratch("det");
    let a = s.run(&inside());
    let b = s.run(&inside());
    assert_eq!(a, b);
    let mut keys: Vec<&str> = a.records.iter().map(|r| &*r.item.source).collect();
    let n = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), n, "one record per source key");
    // Source order: specs, Queue, Candidates, Human-owned, registry-only.
    let kinds: Vec<&str> = a
        .records
        .iter()
        .map(|r| r.item.source.split(':').next().unwrap())
        .collect();
    let mut sorted = kinds.clone();
    let rank = |k: &str| {
        ["spec", "plan", "cand", "human", "task"]
            .iter()
            .position(|x| *x == k)
            .unwrap()
    };
    sorted.sort_by_key(|k| rank(k));
    assert_eq!(kinds, sorted);
}

#[test]
fn report_text_line_shapes() {
    let id = ItemId::from_raw([1, 2, 3, 4, 5]);
    let r = Report {
        items: vec![
            ItemLine {
                id,
                source: "spec:2026-01-05-done-spec".into(),
                ty: ItemType::Spec,
                status: Status::Done,
                result: MigrateStatus::Created,
                active: false,
            },
            ItemLine {
                id,
                source: "plan:P3".into(),
                ty: ItemType::Task,
                status: Status::Planned,
                result: MigrateStatus::Existing,
                active: true,
            },
            ItemLine {
                id,
                source: "task:task_1".into(),
                ty: ItemType::Task,
                status: Status::Abandoned,
                result: MigrateStatus::Changed,
                active: false,
            },
        ],
        project: vec![],
        collisions: vec![Collision {
            a: "plan:P1".into(),
            b: "task:task_9".into(),
        }],
        skips: vec![
            Skip::new(
                "plan.md",
                Some(7),
                Some(10),
                "section \"Pernix charter\" not migrated",
            ),
            Skip::new("registry.md", Some(21), None, "malformed row"),
            Skip::new("docs/specs/_templates", None, None, "not a spec dir"),
        ],
        warnings: vec![Warn::new("docs/specs/x/tasks.md", Some(4), "line 4: bad")],
    };
    let hex = id.to_string();
    assert_eq!(
        r.text(),
        format!(
            "{hex}  spec:2026-01-05-done-spec  spec  done  created\n\
             {hex}  plan:P3  task  planned  existing  active\n\
             {hex}  task:task_1  task  abandoned  changed\n\
             id collision: plan:P1 / task:task_9\n\
             skip  plan.md:7-10  section \"Pernix charter\" not migrated\n\
             skip  registry.md:21  malformed row\n\
             skip  docs/specs/_templates  not a spec dir\n\
             warn  docs/specs/x/tasks.md:4  line 4: bad\n\
             created 1 existing 1 changed 1 collisions 1 skipped 3 warnings 1\n"
        )
    );
    let j = r.json();
    assert_eq!(j["items"][1]["type"], "task");
    assert_eq!(j["items"][1]["active"], true);
    assert_eq!(j["items"][0]["result"], "created");
    assert_eq!(j["collisions"][0]["b"], "task:task_9");
    assert_eq!(j["skips"][0]["end"], 10);
    assert_eq!(j["warnings"][0]["text"], "line 4: bad");
    assert_eq!(j["counts"]["skipped"], 3);
    assert_eq!(
        Report::default().text(),
        "created 0 existing 0 changed 0 collisions 0 skipped 0 warnings 0\n"
    );
    // Project parts (project-store D10): one line each, counts line additions.
    let line = |part, result, line, end| PartLine {
        part,
        result,
        line,
        end,
    };
    let p = Report {
        project: vec![
            line(Part::Charter, MigrateStatus::Created, 7, Some(10)),
            line(Part::Ruling, MigrateStatus::Existing, 14, None),
            line(Part::Ruling, MigrateStatus::Created, 15, None),
        ],
        ..Report::default()
    };
    assert_eq!(
        p.text(),
        "project charter created (plan.md:7-10)\n\
         project ruling existing (plan.md:14)\n\
         project ruling created (plan.md:15)\n\
         created 0 existing 0 changed 0 collisions 0 skipped 0 warnings 0 \
         charter created, rulings 1 created 1 existing\n"
    );
    let j = p.json();
    assert_eq!(j["project"][0]["part"], "charter");
    assert_eq!(j["project"][1]["result"], "existing");
    assert_eq!(j["counts"]["charter"], "created");
    assert_eq!(j["counts"]["rulingsCreated"], 1);
    assert_eq!(j["counts"]["rulingsExisting"], 1);
    let only = Report {
        project: vec![line(Part::Ruling, MigrateStatus::Created, 3, None)],
        ..Report::default()
    };
    assert!(
        only.text()
            .ends_with(" charter none, rulings 1 created 0 existing\n")
    );
}

const PROJECT_PLAN: &str = "\
# Plan

## Pernix charter (draft)

<!-- kept: the charter keeps HTML comments -->
- K1 one board item per planned item.
<!--
  multi-line comment
-->
- K8 done items are sealed.

## Standing human rulings (2026-11-20)

- Tests use scratch directories only.
  Continuation keeps its indent.

- Remote branches stay.
NEXT: not a ruling
- 
- Third ruling.
<!-- a comment is no ruling -->

## Standing human rulings, undated

- Undated ruling.
";

/// R10.1: the charter section body is saved verbatim, HTML comment lines included; the section
/// is no longer reported skipped.
#[test]
fn plan_charter_section_verbatim() {
    let p = plan::parse(PROJECT_PLAN.as_bytes());
    let c = p.charter.expect("charter");
    assert_eq!((c.start, c.end), (3, 10));
    assert_eq!(
        &*c.text,
        "\n<!-- kept: the charter keeps HTML comments -->\n\
         - K1 one board item per planned item.\n<!--\n  multi-line comment\n-->\n\
         - K8 done items are sealed."
    );
    assert!(
        p.skips.iter().all(|s| !s.reason.contains("charter")),
        "{:?}",
        p.skips
    );
    // CRLF and a BOM change nothing but the line ends.
    let crlf = format!("\u{feff}{}", PROJECT_PLAN.replace('\n', "\r\n"));
    assert_eq!(plan::parse(crlf.as_bytes()).charter, Some(c));
}

/// R10.2: each top-level `- ` bullet plus its indented continuation lines is one ruling, quote
/// verbatim without the marker, `given` = heading date at midnight UTC else `None`; every
/// other line, an HTML comment outside a bullet included, is a `line not migrated` skip by line
/// number.
#[test]
fn plan_rulings_bullets_given_date_skips() {
    let p = plan::parse(PROJECT_PLAN.as_bytes());
    let day = specs::day("2026-11-20");
    assert_eq!(day, Some(t("2026-11-20T00:00:00Z")));
    let got: Vec<(u32, &str, Option<Millis>)> = p
        .rulings
        .iter()
        .map(|r| (r.line, &*r.quote, r.given))
        .collect();
    assert_eq!(
        got,
        [
            (
                14,
                "Tests use scratch directories only.\n  Continuation keeps its indent.",
                day
            ),
            (17, "Remote branches stay.", day),
            (20, "Third ruling.", day),
            (25, "Undated ruling.", None),
        ]
    );
    let skips: Vec<(Option<u32>, &str)> = p.skips.iter().map(|s| (s.line, &*s.reason)).collect();
    assert_eq!(
        skips,
        [
            (Some(1), "section \"Plan\" not migrated"),
            (Some(18), "line not migrated"),
            (Some(19), "line not migrated"),
            (Some(21), "line not migrated"),
        ]
    );
    // A malformed heading date is no date.
    let bad = plan::parse(b"## Standing human rulings (2026-13-01)\n- R\n");
    assert_eq!(bad.rulings[0].given, None);
}

#[test]
fn report_paths_relative_never_absolute() {
    let s = scratch("rel");
    let g = s.run(&inside());
    let root = s.0.to_string_lossy().into_owned();
    let paths = g
        .skips
        .iter()
        .map(|s| &*s.path)
        .chain(g.warnings.iter().map(|w| &*w.path))
        .chain(g.records.iter().map(|r| &*r.item.origin));
    for p in paths {
        assert!(
            !p.starts_with('/') && !p.contains(&root) && !p.contains(":\\"),
            "{p}"
        );
        assert!(
            p.starts_with("docs/specs") || p.starts_with("plan.md") || p.starts_with("registry.md"),
            "{p}"
        );
    }
}

#[test]
fn fixtures_synthetic_and_complete() {
    let s = scratch("r123");
    // No home path, user name or token-shaped literal in any fixture file.
    fn walk(d: &Path, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out)
            } else {
                out.push(p)
            }
        }
    }
    let mut files = Vec::new();
    walk(&s.0, &mut files);
    let banned = [
        "/Users/",
        "/home/",
        "C:\\Users",
        "ghp_",
        "gho_",
        "github_pat_",
        "sk-",
        "xox",
        "AKIA",
        "BEGIN ",
        "@",
    ];
    for f in &files {
        let text = String::from_utf8_lossy(&fs::read(f).unwrap()).into_owned();
        for b in banned {
            assert!(!text.contains(b), "{f:?} holds {b:?}");
        }
        // Long opaque runs look like tokens.
        let run = text
            .split(|c: char| !c.is_ascii_alphanumeric())
            .map(str::len)
            .max()
            .unwrap_or(0);
        assert!(run < 32, "{f:?} holds a token-shaped run");
    }
    // Two repos, and every R4-R7 state the parsers map.
    assert!(s.path("beta/docs/specs/2026-01-20-beta-spec").is_dir());
    let g = s.run(&inside());
    let statuses: Vec<(Status, bool)> = g
        .records
        .iter()
        .map(|r| (r.item.status, r.active))
        .collect();
    for want in [
        (Status::Draft, false),
        (Status::Planned, false),
        (Status::Planned, true),
        (Status::Done, false),
        (Status::Abandoned, false),
    ] {
        assert!(statuses.contains(&want), "{want:?}");
    }
    let outcomes: Vec<Option<MigrateOutcome>> =
        g.records.iter().map(|r| r.item.outcome.clone()).collect();
    for o in [
        MigrateOutcome::Merged,
        MigrateOutcome::Report,
        MigrateOutcome::Dropped,
        MigrateOutcome::Superseded("task:task_1006".into()),
    ] {
        assert!(outcomes.contains(&Some(o.clone())), "{o:?}");
    }
    let gates: Vec<DocGate> = g
        .records
        .iter()
        .flat_map(|r| r.item.docs.iter().flatten().map(|d| d.gate))
        .collect();
    for gate in [DocGate::Draft, DocGate::PendingReview, DocGate::Approved] {
        assert!(gates.contains(&gate), "{gate:?}");
    }
    let plan = String::from_utf8(s.read("foreman/plan.md")).unwrap();
    for state in [
        "— NEEDS-GO",
        "— HOLD",
        "— DISPATCHED",
        "— PAUSED",
        "## Candidates",
        "## Human-owned",
        "<!--",
    ] {
        assert!(plan.contains(state), "{state}");
    }
    let reg = String::from_utf8(s.read("foreman/registry.md")).unwrap();
    for st in [
        "done #",
        "| done |",
        "superseded by fix-c",
        "superseded by nowhere",
        "lost in restart",
        "| dispatched |",
        "paused",
        "foreman run:",
        "| beta |",
        "| — |",
    ] {
        assert!(reg.contains(st), "{st}");
    }
    for w in [
        "no frontmatter",
        "unknown status",
        "all boxes ticked",
        "matches",
    ] {
        assert!(g.warnings.iter().any(|x| x.text.contains(w)), "{w}");
    }
    for r in [
        "not UTF-8",
        "SVG not migrated",
        "malformed row",
        "subdirectory not migrated",
        "not a spec dir",
    ] {
        assert!(g.skips.iter().any(|x| x.reason.contains(r)), "{r}");
    }
}

/// Review r1 #9 (K1): a Done spec dir folded with a DISPATCHED Queue entry is not active.
#[test]
fn done_spec_dir_with_dispatched_queue_not_active() {
    let s = scratch("k1done");
    let plan = s.path("foreman/plan.md");
    let text = fs::read_to_string(&plan).unwrap();
    fs::write(
        &plan,
        text.replace(
            "### P1 Done spec work — HOLD",
            "### P1 Done spec work — DISPATCHED",
        ),
    )
    .unwrap();
    let g = s.run(&outside());
    let done = record(&g, "spec:2026-01-05-done-spec");
    assert_eq!(done.item.status, Status::Done);
    assert!(done.item.also.iter().any(|a| &**a == "plan:P1"));
    assert!(!done.active);
}

/// F3, R10.2: a comment inside a bullet's continuation stays verbatim in the quote; a comment
/// block between bullets is one skip with its line range.
#[test]
fn ruling_quote_keeps_inner_comment_verbatim() {
    let src = "## Standing human rulings\n\
               - Keep X.\n  <!-- why: incident 12 -->\n  Applies to Y.\n\
               <!--\n- retired ruling\n-->\n\
               - Next.\n";
    let p = plan::parse(src.as_bytes());
    let got: Vec<(u32, &str)> = p.rulings.iter().map(|r| (r.line, &*r.quote)).collect();
    assert_eq!(
        got,
        [
            (2, "Keep X.\n  <!-- why: incident 12 -->\n  Applies to Y."),
            (8, "Next."),
        ]
    );
    let skips: Vec<(Option<u32>, Option<u32>, &str)> = p
        .skips
        .iter()
        .map(|s| (s.line, s.end, &*s.reason))
        .collect();
    assert_eq!(skips, [(Some(5), Some(7), "line not migrated")]);
}

/// F11: the first `Pernix charter` section is the charter; a later one is reported.
#[test]
fn second_charter_section_reported() {
    let src = "## Pernix charter\n\nFirst.\n\n## Pernix charter (again)\n\nSecond.\n";
    let p = plan::parse(src.as_bytes());
    assert_eq!(p.charter.expect("charter").text.trim(), "First.");
    let skips: Vec<(Option<u32>, Option<u32>, &str)> = p
        .skips
        .iter()
        .map(|s| (s.line, s.end, &*s.reason))
        .collect();
    assert_eq!(
        skips,
        [(Some(5), Some(7), "second charter section not migrated")]
    );
}

/// F11: a ruling over 8192 B or a charter over 64 KiB is a skip; the rest still migrates.
#[test]
fn oversized_ruling_skipped_rest_migrated() {
    let big = "q".repeat(8193);
    let src = format!(
        "## Standing human rulings\n- {big}\n- {}\n- After.\n",
        &big[1..]
    );
    let p = plan::parse(src.as_bytes());
    let lines: Vec<u32> = p.rulings.iter().map(|r| r.line).collect();
    assert_eq!(lines, [3, 4]);
    let skips: Vec<(Option<u32>, &str)> = p.skips.iter().map(|s| (s.line, &*s.reason)).collect();
    assert_eq!(skips, [(Some(2), "ruling over 8192 B not migrated")]);

    let src = format!(
        "## Pernix charter\n{}\n## Standing human rulings\n- Kept.\n",
        "c".repeat(65537)
    );
    let p = plan::parse(src.as_bytes());
    assert_eq!(p.charter, None);
    assert_eq!(p.rulings.len(), 1);
    let skips: Vec<(Option<u32>, Option<u32>, &str)> = p
        .skips
        .iter()
        .map(|s| (s.line, s.end, &*s.reason))
        .collect();
    assert_eq!(
        skips,
        [(Some(1), Some(2), "charter over 65536 B not migrated")]
    );
}
