//! Project-store D2: `<login>/project/events.jsonl` load, append and two-clone merge (R5).

#[allow(dead_code)]
mod support;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::text::{parse_idem_key, parse_project_key};
use pernix_model::{
    Actor, AgentName, AgentRole, ContextTarget, Effort, ExpertDef, ExpertName, ItemId, Millis,
    ModelName, ProjectEvent, ProjectEventId, ProjectOp, RoleAgent, RulingSource,
};
use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts, StoreError};
use support::testutil::Scratch;

const FIXTURE: &str = include_str!("fixtures/project/events.jsonl");
const REL: &str = "alice/project/events.jsonl";

/// Push allowed to the scratch remote.
struct Push;
impl PushPolicy for Push {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        true
    }
}

fn open(s: &Scratch, main: &Path, now: i64) -> Repo {
    let (clear, set) = s.env();
    let o = RepoOpts {
        path: main,
        login: Some("alice"),
        own_logins: &[],
        policy: &Push,
        git: GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        },
        crash_at: None,
    };
    let (repo, errs) = Repo::open(&o, Millis(now)).unwrap();
    assert!(errs.is_empty(), "{errs:?}");
    repo
}

fn pe(n: u8) -> ProjectEventId {
    ProjectEventId::from_raw([0, 0, 0, 0xa0, n])
}

fn ev(n: u8, project: &str, op: ProjectOp) -> ProjectEvent {
    ProjectEvent {
        id: pe(n),
        k: parse_idem_key(&format!("k-{n}")).unwrap(),
        at: Millis(1_764_352_800_000 + i64::from(n) * 1000),
        by: Actor::Human,
        project: parse_project_key(project).unwrap(),
        op,
        origin: None,
    }
}

fn ruling(n: u8, quote: &str) -> ProjectEvent {
    ev(
        n,
        "pernix-marketplace",
        ProjectOp::Ruling {
            quote: quote.into(),
            given: Millis(1_763_856_000_000),
            source: RulingSource::Verbal,
            item: Some(ItemId::from_raw([0, 0, 0, 0, 1])),
        },
    )
}

fn context(n: u8, path: &str) -> ProjectEvent {
    ev(
        n,
        "pernix-marketplace",
        ProjectOp::Context {
            target: ContextTarget::Path(path.into()),
            why: "notes".into(),
        },
    )
}

fn charter(n: u8, v: u32, base: Option<ProjectEventId>, text: &str) -> ProjectEvent {
    ev(
        n,
        "pernix-marketplace",
        ProjectOp::Charter {
            v,
            base,
            resolves: Box::new([]),
            text: text.into(),
        },
    )
}

fn file(r: &Repo) -> PathBuf {
    r.data_dir().join(REL)
}

fn ids(r: &Repo) -> BTreeSet<ProjectEventId> {
    r.project_events().unwrap().iter().map(|e| e.id).collect()
}

/// A (with item data pushed to `origin`) and B, a clone of the same remote, both login alice.
fn two_clones(s: &Scratch) -> (Repo, Repo) {
    let bare = s.bare("remote.git");
    let a_main = s.repo("a");
    s.ok(
        &a_main,
        &["remote", "add", "origin", bare.to_str().unwrap()],
    );
    s.ok(&a_main, &["push", "-q", "origin", "main"]);
    let mut a = open(s, &a_main, 0);
    a.append_project(&[context(1, "docs/base.md")], Millis(1))
        .unwrap();
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open(s, &b_main, 3);
    b.sync(Millis(4)).unwrap();
    assert_eq!(ids(&b), BTreeSet::from([pe(1)]));
    (a, b)
}

/// Both sides wrote, then A pushes, B merges and pushes, A fetches. Nothing reported or
/// quarantined, both files hold the same lines.
fn sync_both(s: &Scratch, a: &mut Repo, b: &mut Repo) {
    for (r, now) in [(&mut *a, 400_000), (&mut *b, 400_000)] {
        let out = r.sync(Millis(now)).unwrap();
        assert!(out.reports.is_empty(), "{out:?}");
    }
    let out = a.sync(Millis(800_000)).unwrap();
    assert!(out.reports.is_empty(), "{out:?}");
    for r in [&*a, &*b] {
        let data = r.data_dir();
        assert!(
            !s.ok(data, &["ls-files"]).contains("quarantine"),
            "quarantined"
        );
        assert_eq!(s.ok(data, &["status", "--porcelain"]), "");
    }
    let lines = |r: &Repo| {
        let t = fs::read_to_string(file(r)).unwrap();
        t.lines().map(str::to_owned).collect::<BTreeSet<_>>()
    };
    assert_eq!(lines(a), lines(b));
}

/// R5.2: fixture loaded, saved line by line, loaded and saved again: byte-identical.
#[test]
fn project_file_round_trip_bytes() {
    let s = Scratch::new();
    let r = open(&s, &s.repo("r"), 0);
    fs::create_dir_all(file(&r).parent().unwrap()).unwrap();
    fs::write(file(&r), FIXTURE).unwrap();
    let events = r.project_events().unwrap();
    assert_eq!(events.len(), FIXTURE.lines().count());

    let mut saved = open(&s, &s.repo("saved"), 0);
    for (i, e) in (1..).zip(&events) {
        saved
            .append_project(std::slice::from_ref(e), Millis(i))
            .unwrap();
    }
    assert_eq!(fs::read_to_string(file(&saved)).unwrap(), FIXTURE);
    let again = saved.project_events().unwrap();
    assert_eq!(again, events);

    let mut twice = open(&s, &s.repo("twice"), 0);
    for (i, e) in (1..).zip(&again) {
        twice
            .append_project(std::slice::from_ref(e), Millis(i))
            .unwrap();
    }
    assert_eq!(fs::read(file(&twice)).unwrap(), FIXTURE.as_bytes());
    // The appends are staged and commit as store writes, nothing foreign.
    let out = twice.commit(Millis(10_000)).unwrap();
    assert!(out.reports.is_empty(), "{out:?}");
    assert_eq!(s.ok(twice.data_dir(), &["status", "--porcelain"]), "");
    assert!(s.ok(twice.data_dir(), &["ls-files"]).contains(REL));
}

/// R5.3: rulings and context written on two clones between syncs: both sides kept.
#[test]
fn two_clones_rulings_context_union() {
    let s = Scratch::new();
    let (mut a, mut b) = two_clones(&s);
    a.append_project(&[ruling(2, "from a")], Millis(10))
        .unwrap();
    a.append_project(&[context(3, "docs/a.md")], Millis(11))
        .unwrap();
    b.append_project(&[ruling(4, "from b")], Millis(12))
        .unwrap();
    b.append_project(&[context(5, "docs/b.md")], Millis(13))
        .unwrap();
    let retire = ev(6, "pernix-marketplace", ProjectOp::Retire { ruling: pe(4) });
    b.append_project(std::slice::from_ref(&retire), Millis(14))
        .unwrap();
    sync_both(&s, &mut a, &mut b);
    let all = BTreeSet::from([pe(1), pe(2), pe(3), pe(4), pe(5), pe(6)]);
    assert_eq!(ids(&a), all);
    assert_eq!(ids(&b), all);
}

/// R5.4: two clones save the charter from one base: both versions survive, no quarantine,
/// and both clones fold the same current charter by `(v, id)`.
#[test]
fn two_clones_charter_no_quarantine() {
    let s = Scratch::new();
    let (mut a, mut b) = two_clones(&s);
    a.append_project(&[charter(2, 1, None, "# v1\n")], Millis(10))
        .unwrap();
    sync_both(&s, &mut a, &mut b);
    a.append_project(&[charter(3, 2, Some(pe(2)), "# from a\n")], Millis(20))
        .unwrap();
    b.append_project(&[charter(4, 2, Some(pe(2)), "# from b\n")], Millis(21))
        .unwrap();
    sync_both(&s, &mut a, &mut b);
    let key = parse_project_key("pernix-marketplace").unwrap();
    for r in [&a, &b] {
        let events = r.project_events().unwrap();
        let f = pernix_rules::project::fold(events.iter(), std::iter::empty(), &key);
        assert_eq!(f.charter.map(|e| e.id), Some(pe(4)));
        assert_eq!(
            f.conflicts.iter().map(|e| e.id).collect::<Vec<_>>(),
            [pe(3)]
        );
        assert!(events.iter().any(|e| matches!(
            &e.op,
            ProjectOp::Charter { text, .. } if &**text == "# from a\n"
        )));
    }
}

/// R5.8: the file path holds no project key, whatever projects the events name.
#[test]
fn paths_carry_no_project_key() {
    let s = Scratch::new();
    let mut r = open(&s, &s.repo("r"), 0);
    for (n, key) in [(1, "zzkey-one"), (2, "zzkey/two"), (3, "zzkey:three")] {
        let e = ev(n, key, ProjectOp::Remove { context: pe(9) });
        r.append_project(std::slice::from_ref(&e), Millis(i64::from(n)))
            .unwrap();
    }
    r.commit(Millis(10_000)).unwrap();
    let files = s.ok(r.data_dir(), &["ls-files"]);
    assert!(files.lines().any(|l| l == REL), "{files}");
    assert!(!files.contains("zzkey"), "{files}");
    assert_eq!(r.project_events().unwrap().len(), 3);
}

/// D16 store part: one bad line fails the repo's project data as `Corrupt` at that file.
#[test]
fn bad_line_is_corrupt() {
    let s = Scratch::new();
    let r = open(&s, &s.repo("r"), 0);
    fs::create_dir_all(file(&r).parent().unwrap()).unwrap();
    let first = FIXTURE.lines().next().unwrap();
    for bad in [
        format!("{first}\n{}\n", first.replace(r#""op""#, r#""x":1,"op""#)),
        format!("{}\n", first.replace(r#","base":null"#, "")),
        format!(
            "{}\n",
            first.replace(r#""v":1"#, r#""v":1,"ruling":"pe_0000000001""#)
        ),
        first.to_owned(),
    ] {
        fs::write(file(&r), bad).unwrap();
        match r.project_events() {
            Err(StoreError::Corrupt { path, .. }) => assert!(path.ends_with(REL), "{path:?}"),
            other => panic!("{other:?}"),
        }
    }
}

/// F1, R3.3 on read: a context line with a non-http link, a `..` path, an over-cap target or a
/// two-line `why` fails the file as `Corrupt`.
#[test]
fn context_line_shape_checked_on_read() {
    let s = Scratch::new();
    let r = open(&s, &s.repo("r"), 0);
    fs::create_dir_all(file(&r).parent().unwrap()).unwrap();
    let head = r#"{"id":"pe_00000000a1","k":"c-1","at":"2026-11-28T18:00:00.000Z","by":"human","project":"p","op":"context""#;
    let long = format!("docs/{}", "x".repeat(4096));
    for tail in [
        r#","link":"javascript:alert(1)","why":"w"}"#.to_owned(),
        r#","path":"../../etc/passwd","why":"w"}"#.to_owned(),
        r#","path":"docs/x.md","why":"two\nlines"}"#.to_owned(),
        r#","path":"docs/x.md","why":"cr\rx"}"#.to_owned(),
        format!(r#","path":"{long}","why":"w"}}"#),
    ] {
        fs::write(file(&r), format!("{head}{tail}\n")).unwrap();
        match r.project_events() {
            Err(StoreError::Corrupt { path, .. }) => assert!(path.ends_with(REL), "{path:?}"),
            other => panic!("{tail}: {other:?}"),
        }
    }
    fs::write(
        file(&r),
        format!("{head}{}\n", r#","link":"https://x.test/a","why":"w"}"#),
    )
    .unwrap();
    assert_eq!(r.project_events().unwrap().len(), 1);
}

#[test]
fn note_lines_round_trip_and_shape() {
    let s = Scratch::new();
    let r = open(&s, &s.repo("r"), 0);
    fs::create_dir_all(file(&r).parent().unwrap()).unwrap();
    let head = r#"{"id":"pe_00000000a1","k":"n-1","at":"2026-11-28T18:00:00.000Z","by":"human","project":"p","op":"context""#;
    let good = format!(
        "{head}{}\n{}\n",
        r#","text":"Run bin/pnpm.mjs.\nWith node 22.","why":"pnpm"}"#,
        r#"{"id":"pe_00000000a2","k":"n-2","at":"2026-11-28T18:01:00.000Z","by":"human","project":"p","op":"context","text":"Run bin/pnpm.mjs.","why":"pnpm","machine":"mac-1","replaces":"pe_00000000a1"}"#
    );
    fs::write(file(&r), &good).unwrap();
    let events = r.project_events().unwrap();
    assert_eq!(
        events[1].op,
        ProjectOp::Context {
            target: ContextTarget::Note {
                text: "Run bin/pnpm.mjs.".into(),
                machine: Some("mac-1".into()),
                replaces: Some(ProjectEventId::from_raw([0, 0, 0, 0, 0xa1])),
            },
            why: "pnpm".into(),
        }
    );
    let mut saved = open(&s, &s.repo("saved"), 0);
    saved.append_project(&events, Millis(1)).unwrap();
    assert_eq!(fs::read_to_string(file(&saved)).unwrap(), good);
    for tail in [
        r#","why":"w","text":"x","path":"docs/x.md"}"#,
        r#","why":"w","text":"x","machine":"two\nlines"}"#,
        r#","why":"w","text":""}"#,
        r#","why":"w","path":"docs/x.md","machine":"m"}"#,
        r#","why":"w","text":"x","replaces":"it_0000000001"}"#,
        // A note title is one line of at most 120 B, as the rules check it on write.
        r#","text":"x","why":"two\tparts"}"#,
        &format!(r#","text":"x","why":"{}"}}"#, "t".repeat(121)),
    ] {
        fs::write(file(&r), format!("{head}{tail}\n")).unwrap();
        match r.project_events() {
            Err(StoreError::Corrupt { path, .. }) => assert!(path.ends_with(REL), "{path:?}"),
            other => panic!("{tail}: {other:?}"),
        }
    }
}

#[test]
fn role_agent_lines_round_trip_and_shape() {
    let s = Scratch::new();
    let r = open(&s, &s.repo("r"), 0);
    fs::create_dir_all(file(&r).parent().unwrap()).unwrap();
    let head = r#"{"id":"pe_00000000a1","k":"r-1","at":"2026-12-18T10:00:00.000Z","by":"human","project":"p","op":"role-agent""#;
    let good = format!(
        "{head}{}\n{}\n",
        r#","role":"qa","agent":"opencode","model":"gpt-6","effort":"low"}"#,
        r#"{"id":"pe_00000000a2","k":"r-2","at":"2026-12-18T10:01:00.000Z","by":"human","project":"p","op":"role-agent","quote":"back to the default","role":"qa"}"#
    );
    fs::write(file(&r), &good).unwrap();
    let events = r.project_events().unwrap();
    assert_eq!(
        events[0].op,
        ProjectOp::RoleAgent {
            role: AgentRole::Qa,
            entry: Some(RoleAgent {
                agent: AgentName::new("opencode").unwrap(),
                model: ModelName::new("gpt-6"),
                effort: Some(Effort::Low),
            }),
            quote: None,
        }
    );
    assert_eq!(
        events[1].op,
        ProjectOp::RoleAgent {
            role: AgentRole::Qa,
            entry: None,
            quote: Some("back to the default".into()),
        }
    );
    let mut saved = open(&s, &s.repo("saved"), 0);
    saved.append_project(&events, Millis(1)).unwrap();
    assert_eq!(fs::read_to_string(file(&saved)).unwrap(), good);
    for tail in [
        r#","role":"foreman","agent":"claude"}"#,
        r#","agent":"claude"}"#,
        r#","role":"qa","model":"opus"}"#,
        r#","role":"qa","agent":"claude","why":"w"}"#,
        r#","role":"qa","agent":"claude","effort":"Bad"}"#,
    ] {
        fs::write(file(&r), format!("{head}{tail}\n")).unwrap();
        match r.project_events() {
            Err(StoreError::Corrupt { path, .. }) => assert!(path.ends_with(REL), "{path:?}"),
            other => panic!("{tail}: {other:?}"),
        }
    }
}

const EXPERTS: &str = "alice/project/experts.jsonl";

fn expert(n: u8, of: Option<u8>, name: Option<&str>) -> ProjectEvent {
    ev(
        n,
        "pernix-marketplace",
        ProjectOp::Expert {
            expert: of.map(pe),
            def: name.map(|name| ExpertDef {
                name: ExpertName::parse(name).unwrap(),
                description: "Schema design \"and\" indexes".into(),
                persona: "You are a DBA.\nAnswer short.".into(),
                agent: RoleAgent::builtin(),
                reason: n
                    .is_multiple_of(2)
                    .then(|| "design runs on PostgreSQL".into()),
            }),
            reason: name.is_none().then(|| "the project left PostgreSQL".into()),
        },
    )
}

/// experts D4, D10: expert events go to `experts.jsonl`, never `events.jsonl`, and read back
/// equal from their exact bytes.
#[test]
fn experts_file_round_trip() {
    let s = Scratch::new();
    let mut r = open(&s, &s.repo("r"), 0);
    let evs = [
        context(1, "docs/a.md"),
        expert(2, None, Some("PostgreSQL DBA")),
        expert(3, Some(2), Some("Postgres DBA")),
        expert(4, Some(2), None),
    ];
    r.append_project(&evs, Millis(1)).unwrap();
    assert_eq!(r.project_events().unwrap(), evs);
    let events = fs::read_to_string(file(&r)).unwrap();
    assert_eq!(events.lines().count(), 1);
    let experts = fs::read_to_string(r.data_dir().join(EXPERTS)).unwrap();
    let want = concat!(
        r#"{"id":"pe_000000a002","k":"k-2","at":"2025-11-28T18:00:02.000Z","by":"human","project":"pernix-marketplace","op":"expert","agent":"claude","model":"opus","effort":"medium","name":"PostgreSQL DBA","description":"Schema design \"and\" indexes","persona":"You are a DBA.\nAnswer short.","reason":"design runs on PostgreSQL"}"#,
        "\n",
        r#"{"id":"pe_000000a003","k":"k-3","at":"2025-11-28T18:00:03.000Z","by":"human","project":"pernix-marketplace","op":"expert","agent":"claude","model":"opus","effort":"medium","expert":"pe_000000a002","name":"Postgres DBA","description":"Schema design \"and\" indexes","persona":"You are a DBA.\nAnswer short."}"#,
        "\n",
        r#"{"id":"pe_000000a004","k":"k-4","at":"2025-11-28T18:00:04.000Z","by":"human","project":"pernix-marketplace","op":"expert","expert":"pe_000000a002","reason":"the project left PostgreSQL"}"#,
        "\n",
    );
    assert_eq!(experts, want);
    // An add without a definition is no line this store wrote.
    let bad = r#"{"id":"pe_000000a005","k":"k-5","at":"2025-11-28T18:00:05.000Z","by":"human","project":"p","op":"expert"}"#;
    fs::write(r.data_dir().join(EXPERTS), format!("{bad}\n")).unwrap();
    match r.project_events() {
        Err(StoreError::Corrupt { path, .. }) => assert!(path.ends_with(EXPERTS), "{path:?}"),
        other => panic!("{other:?}"),
    }
}

/// global experts D1: one expert event to a JSON object and back; any other op is refused.
#[test]
fn expert_json_round_trip() {
    for e in [
        expert(2, None, Some("PostgreSQL DBA")),
        expert(3, Some(2), Some("Postgres DBA")),
        expert(4, Some(2), None),
    ] {
        let v = pernix_store::expert_to_json(&e).unwrap();
        assert!(v.is_object(), "{v}");
        assert_eq!(pernix_store::expert_from_json(&v).unwrap(), e);
    }
    let c = context(1, "docs/a.md");
    assert!(pernix_store::expert_to_json(&c).is_err());
}

/// experts D4: experts added on two clones between syncs: both kept by line union.
#[test]
fn two_clones_experts_union() {
    let s = Scratch::new();
    let (mut a, mut b) = two_clones(&s);
    a.append_project(&[expert(2, None, Some("A"))], Millis(10))
        .unwrap();
    b.append_project(&[expert(3, None, Some("B"))], Millis(11))
        .unwrap();
    b.append_project(&[expert(4, Some(3), None)], Millis(12))
        .unwrap();
    sync_both(&s, &mut a, &mut b);
    let all = BTreeSet::from([pe(1), pe(2), pe(3), pe(4)]);
    assert_eq!(ids(&a), all);
    assert_eq!(ids(&b), all);
    let lines = |r: &Repo| fs::read_to_string(r.data_dir().join(EXPERTS)).unwrap();
    assert_eq!(lines(&a).lines().count(), 3);
    assert_eq!(
        lines(&a).lines().collect::<BTreeSet<_>>(),
        lines(&b).lines().collect::<BTreeSet<_>>()
    );
}

const EXPERT_PLACES: &str = include_str!("fixtures/expert-places.jsonl");

/// Keys of the v0.0.31 line DTO (`git show v0.0.31:crates/pernix-store/src/project.rs`, `struct Line`).
const V0031_KEYS: &[&str] = &[
    "id",
    "k",
    "at",
    "by",
    "project",
    "op",
    "v",
    "base",
    "resolves",
    "text",
    "quote",
    "given",
    "source",
    "item",
    "ruling",
    "path",
    "link",
    "why",
    "context",
    "machine",
    "replaces",
    "role",
    "agent",
    "model",
    "effort",
    "expert",
    "name",
    "description",
    "persona",
    "reason",
    "origin",
];

/// One expert line: `expert` names the add it edits, `def` false is a removal.
fn place(n: u8, expert: Option<u8>, def: bool, origin: Option<&str>) -> ProjectEvent {
    let mut e = ev(
        n,
        "pernix-marketplace",
        ProjectOp::Expert {
            expert: expert.map(pe),
            def: def.then(|| ExpertDef {
                name: ExpertName::parse("PostgreSQL DBA").unwrap(),
                description: "Schema design".into(),
                persona: "You are a DBA.".into(),
                agent: RoleAgent::builtin(),
                reason: None,
            }),
            reason: (!def).then(|| "the project left PostgreSQL".into()),
        },
    );
    e.origin = origin.map(Into::into);
    e
}

/// experts D1: one line per row of the table, written by the writer, and one ruling in
/// `events.jsonl`. Each line has only keys v0.0.31 reads, and all of them are read back.
#[test]
fn expert_place_lines_v0031_shape() {
    let s = Scratch::new();
    let mut r = open(&s, &s.repo("r"), 0);
    let on_first =
        r#"{"place":"on","rev":"pe_000000a002","at":"2025-11-28T18:00:02.000Z","by":"human"}"#;
    let off = r#"{"place":"off","machine":"m-7f3a"}"#;
    // First add in another project: the expert's id, the place choice's time and key.
    let mut added_elsewhere = place(3, None, true, Some(on_first));
    added_elsewhere.id = pe(2);
    added_elsewhere.project = parse_project_key("other-project").unwrap();
    let experts = [
        place(2, None, true, None),
        added_elsewhere,
        place(4, Some(2), true, Some(on_first)),
        place(5, Some(2), false, Some(off)),
        place(6, Some(2), false, None),
        place(7, Some(2), true, None),
    ];
    r.append_project(&experts, Millis(1)).unwrap();
    r.append_project(&[ruling(8, "keep the places")], Millis(2))
        .unwrap();

    assert_eq!(
        fs::read_to_string(r.data_dir().join(EXPERTS)).unwrap(),
        EXPERT_PLACES
    );
    let mut count = 0;
    for path in [EXPERTS, REL] {
        for l in fs::read_to_string(r.data_dir().join(path)).unwrap().lines() {
            let v: serde_json::Value = serde_json::from_str(l).unwrap();
            for k in v.as_object().unwrap().keys() {
                assert!(V0031_KEYS.contains(&k.as_str()), "{path}: {k}");
            }
            count += 1;
        }
    }
    assert_eq!(count, 7);
    assert_eq!(
        ids(&r),
        BTreeSet::from([pe(2), pe(4), pe(5), pe(6), pe(7), pe(8)])
    );
}
