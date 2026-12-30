//! Project store fold and write checks (project-store D3, D4, D7; R1-R5).

mod support;

use pernix_model::text::parse_project_key;
use pernix_model::wire::ProjectCommand;
use pernix_model::*;
use pernix_rules::project::{ExpertMiss, Fold, NAME_TAKEN, Place, Refusal, check, fold};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::*;

fn pk() -> ProjectKey {
    parse_project_key("pernix").unwrap()
}

fn pe(n: u8) -> ProjectEventId {
    ProjectEventId::from_raw([0, 0, 0, 0, n])
}

fn ev(n: u8, at: i64, op: ProjectOp) -> ProjectEvent {
    ProjectEvent {
        id: pe(n),
        k: key(&format!("k{n}")),
        at: Millis(at),
        by: H,
        project: pk(),
        op,
        origin: None,
    }
}

fn charter(n: u8, v: u32, base: Option<u8>, resolves: &[u8]) -> ProjectEvent {
    ev(
        n,
        i64::from(n),
        ProjectOp::Charter {
            v,
            base: base.map(pe),
            resolves: resolves.iter().copied().map(pe).collect(),
            text: format!("text {n}").into(),
        },
    )
}

fn ruling(n: u8, at: i64, given: i64) -> ProjectEvent {
    ev(
        n,
        at,
        ProjectOp::Ruling {
            quote: format!("quote {n}").into(),
            given: Millis(given),
            source: RulingSource::Verbal,
            item: None,
        },
    )
}

fn context(n: u8, at: i64) -> ProjectEvent {
    ev(
        n,
        at,
        ProjectOp::Context {
            target: ContextTarget::Path(format!("docs/{n}.md").into()),
            why: "why".into(),
        },
    )
}

fn folded(evs: &[ProjectEvent]) -> Fold<'_> {
    fold(evs.iter(), [].iter(), &pk())
}

fn run(f: &Fold<'_>, cmd: &ProjectCommand, actor: &Actor) -> Result<ProjectOp, Refusal> {
    check(f, cmd, actor, Channel::CliHuman, NOW)
}

fn save(base: Option<ProjectEventId>, text: &str) -> ProjectCommand {
    ProjectCommand::SaveCharter {
        base,
        text: text.into(),
        resolves: None,
    }
}

fn add_ruling(quote: &str, item: Option<&str>) -> ProjectCommand {
    ProjectCommand::AddRuling {
        quote: quote.into(),
        given: None,
        source: None,
        item: item.map(Into::into),
    }
}

fn add_path(p: &str, why: &str) -> ProjectCommand {
    ProjectCommand::AddContext {
        path: Some(p.into()),
        link: None,
        why: why.into(),
    }
}

fn add_link(l: &str) -> ProjectCommand {
    ProjectCommand::AddContext {
        path: None,
        link: Some(l.into()),
        why: "why".into(),
    }
}

fn not_allowed(role: Role, action: Action) -> Refusal {
    Refusal::Rule(RuleError::ActorNotAllowed { role, action })
}

fn human_only(action: Action) -> Refusal {
    Refusal::Rule(RuleError::HumanOnly { action })
}

/// Agents of every role hold only AG outside an item; System holds SYS.
fn role_at_project(r: Role) -> Role {
    match r {
        Role::H | Role::FM | Role::SYS => r,
        _ => Role::AG,
    }
}

#[test]
fn charter_human_only() {
    let f = Fold::default();
    for (role, who) in role_pool() {
        let got = run(&f, &save(None, "# Charter"), &who);
        if role == Role::H {
            assert!(
                matches!(
                    got,
                    Ok(ProjectOp::Charter {
                        v: 1,
                        base: None,
                        ..
                    })
                ),
                "{got:?}"
            );
        } else {
            assert_eq!(got, Err(human_only(Action::EditCharter)), "{role:?}");
        }
    }
}

#[test]
fn charter_over_64k_bad_request() {
    let f = Fold::default();
    let ok = "x".repeat(65536);
    assert!(run(&f, &save(None, &ok), &H).is_ok());
    let big = "x".repeat(65537);
    assert_eq!(
        run(&f, &save(None, &big), &H),
        Err(Refusal::BadRequest("text"))
    );
    // Role before shape (D7).
    assert_eq!(
        run(&f, &save(None, &big), &fm()),
        Err(human_only(Action::EditCharter))
    );
}

#[test]
fn stale_base_refused_version_named() {
    let evs = [charter(1, 1, None, &[]), charter(2, 2, Some(1), &[])];
    let f = folded(&evs);
    for base in [None, Some(pe(1)), Some(pe(9))] {
        assert_eq!(
            run(&f, &save(base, "t"), &H),
            Err(Refusal::StaleCharter {
                current: Some((2, pe(2)))
            }),
            "{base:?}"
        );
    }
    assert!(matches!(
        run(&f, &save(Some(pe(2)), "t"), &H),
        Ok(ProjectOp::Charter { v: 3, base: Some(b), .. }) if b == pe(2)
    ));
    assert_eq!(
        run(&Fold::default(), &save(Some(pe(1)), "t"), &H),
        Err(Refusal::StaleCharter { current: None })
    );
}

#[test]
fn rulings_active_oldest_first_fields() {
    let mut r3 = ruling(3, 30, 5);
    r3.by = fm();
    let ProjectOp::Ruling { item, source, .. } = &mut r3.op else {
        unreachable!()
    };
    *item = Some(id(7));
    *source = RulingSource::Thread;
    let evs = [
        ruling(1, 10, 20),
        ruling(2, 20, 20),
        r3.clone(),
        ruling(4, 40, 1),
        ev(5, 50, ProjectOp::Retire { ruling: pe(4) }),
    ];
    let f = folded(&evs);
    // Oldest first by (given, id); retired 4 leaves the active list.
    let active: Vec<_> = f.active_rulings().map(|e| e.id).collect();
    assert_eq!(active, [pe(3), pe(1), pe(2)]);
    let first = f.active_rulings().next().unwrap();
    assert_eq!(first, &r3);
    assert_eq!(f.rulings.len(), 4);
    let gone = f.rulings.iter().find(|r| r.ev.id == pe(4)).unwrap();
    assert_eq!(gone.retired.map(|e| e.id), Some(pe(5)));
    // Retire of an unknown id stays in history and changes no state.
    let mut evs = evs.to_vec();
    evs.push(ev(6, 60, ProjectOp::Retire { ruling: pe(99) }));
    let f2 = folded(&evs);
    assert_eq!(f2.active_rulings().count(), 3);
    assert_eq!(f2.history.first().map(|e| e.id), Some(pe(6)));
}

#[test]
fn ruling_bad_quote_or_item_refused() {
    let f = Fold::default();
    let long = "q".repeat(8193);
    for (cmd, field) in [
        (add_ruling("", None), "quote"),
        (add_ruling(&long, None), "quote"),
        (add_ruling("ok", Some("it_123")), "item"),
        (add_ruling("ok", Some("th_3f9a01c2d4")), "item"),
    ] {
        assert_eq!(
            run(&f, &cmd, &H),
            Err(Refusal::BadRequest(field)),
            "{cmd:?}"
        );
    }
    let quote = "  exact \"words\"\n kept  ";
    assert_eq!(
        run(&f, &add_ruling(quote, Some("it_3f9a01c2d4")), &H),
        Ok(ProjectOp::Ruling {
            quote: quote.into(),
            given: NOW,
            source: RulingSource::Thread,
            item: Some(ItemId::parse("it_3f9a01c2d4").unwrap()),
        })
    );
}

#[test]
fn ruling_source_by_channel() {
    let f = Fold::default();
    let with = |source| ProjectCommand::AddRuling {
        quote: "q".into(),
        given: Some(Millis(7)),
        source,
        item: None,
    };
    let src = |r: Result<ProjectOp, Refusal>| match r {
        Ok(ProjectOp::Ruling { source, given, .. }) => {
            assert_eq!(given, Millis(7));
            Ok(source)
        }
        Ok(op) => panic!("{op:?}"),
        Err(e) => Err(e),
    };
    let ui = |c| src(check(&f, &c, &H, Channel::Ui, NOW));
    let cli = |c| src(check(&f, &c, &H, Channel::CliHuman, NOW));
    assert_eq!(ui(with(None)), Ok(RulingSource::Ui));
    assert_eq!(
        ui(with(Some(RulingSource::Verbal))),
        Err(Refusal::BadRequest("source"))
    );
    assert_eq!(cli(with(None)), Ok(RulingSource::Verbal));
    assert_eq!(
        cli(with(Some(RulingSource::Thread))),
        Ok(RulingSource::Thread)
    );
    for s in [RulingSource::Ui, RulingSource::Migrated] {
        assert_eq!(cli(with(Some(s))), Err(Refusal::BadRequest("source")));
    }
}

#[test]
fn ruling_actor_table() {
    let evs = [ruling(1, 1, 1)];
    let f = folded(&evs);
    let retire = ProjectCommand::RetireRuling { id: pe(1) };
    for (role, who) in role_pool() {
        let add = run(&f, &add_ruling("q", None), &who);
        let ret = run(&f, &retire, &who);
        match role {
            Role::H => {
                assert!(add.is_ok(), "{add:?}");
                assert_eq!(ret, Ok(ProjectOp::Retire { ruling: pe(1) }));
            }
            Role::FM => {
                assert!(add.is_ok(), "{add:?}");
                assert_eq!(ret, Err(human_only(Action::RetireRuling)));
            }
            _ => {
                assert_eq!(
                    add,
                    Err(not_allowed(role_at_project(role), Action::AddRuling)),
                    "{role:?}"
                );
                assert_eq!(ret, Err(human_only(Action::RetireRuling)), "{role:?}");
            }
        }
    }
    // Unknown or retired -> not found (DV5).
    let evs = [
        ruling(1, 1, 1),
        ev(2, 2, ProjectOp::Retire { ruling: pe(1) }),
    ];
    let f = folded(&evs);
    for id in [pe(1), pe(9)] {
        assert_eq!(
            run(&f, &ProjectCommand::RetireRuling { id }, &H),
            Err(Refusal::NoEntry("ruling"))
        );
    }
}

#[test]
fn context_add_order_fields() {
    let mut link = context(3, 30);
    link.op = ProjectOp::Context {
        target: ContextTarget::Link("https://example.test/a".into()),
        why: "spec".into(),
    };
    link.by = fm();
    let evs = [
        context(2, 20),
        link.clone(),
        context(1, 20),
        context(4, 40),
        ev(5, 50, ProjectOp::Remove { context: pe(4) }),
    ];
    let f = folded(&evs);
    let order: Vec<_> = f.active_context().map(|e| e.id).collect();
    assert_eq!(order, [pe(1), pe(2), pe(3)]);
    assert_eq!(f.active_context().nth(2), Some(&link));
    let gone = f.context.iter().find(|c| c.ev.id == pe(4)).unwrap();
    assert_eq!(gone.removed.map(|e| e.id), Some(pe(5)));
    for id in [pe(4), pe(9)] {
        assert_eq!(
            run(&f, &ProjectCommand::RemoveContext { id }, &H),
            Err(Refusal::NoEntry("context"))
        );
    }
}

#[test]
fn context_target_and_why_rules() {
    let f = Fold::default();
    for (p, field) in [
        ("/etc/x", "path"),
        ("C:/x", "path"),
        ("docs/../x", "path"),
        ("..", "path"),
        ("docs\\x", "path"),
        ("docs/\u{1}x", "path"),
        ("", "path"),
    ] {
        assert_eq!(
            run(&f, &add_path(p, "why"), &H),
            Err(Refusal::BadRequest(field)),
            "{p:?}"
        );
    }
    let long_path = format!("docs/{}", "x".repeat(4092));
    assert_eq!(
        run(&f, &add_path(&long_path, "why"), &H),
        Err(Refusal::BadRequest("path"))
    );
    assert!(run(&f, &add_path(&long_path[1..], "why"), &H).is_ok());
    let long_link = format!("https://{}", "x".repeat(4089));
    assert_eq!(
        run(&f, &add_link(&long_link), &H),
        Err(Refusal::BadRequest("link"))
    );
    assert!(run(&f, &add_link(&long_link[..4096]), &H).is_ok());
    for l in ["ftp://x", "example.test", "file:///x", "https://a\nb"] {
        assert_eq!(
            run(&f, &add_link(l), &H),
            Err(Refusal::BadRequest("link")),
            "{l:?}"
        );
    }
    for why in ["", "   ", "two\nlines", "cr\rx"] {
        assert_eq!(
            run(&f, &add_path("docs/x.md", why), &H),
            Err(Refusal::BadRequest("why")),
            "{why:?}"
        );
    }
    let long = "w".repeat(2049);
    assert_eq!(
        run(&f, &add_path("docs/x.md", &long), &H),
        Err(Refusal::BadRequest("why"))
    );
    for (path, link) in [(None, None), (Some("a"), Some("https://b"))] {
        let c = ProjectCommand::AddContext {
            path: path.map(Into::into),
            link: link.map(Into::into),
            why: "why".into(),
        };
        assert_eq!(run(&f, &c, &H), Err(Refusal::BadRequest("target")));
    }
    assert_eq!(
        run(&f, &add_path("docs/a b.md", "one line"), &H),
        Ok(ProjectOp::Context {
            target: ContextTarget::Path("docs/a b.md".into()),
            why: "one line".into(),
        })
    );
    assert_eq!(
        run(&f, &add_link("http://x.test/p?q=1"), &H),
        Ok(ProjectOp::Context {
            target: ContextTarget::Link("http://x.test/p?q=1".into()),
            why: "why".into(),
        })
    );
}

#[test]
fn context_actor_table() {
    let evs = [context(1, 1)];
    let f = folded(&evs);
    let rm = ProjectCommand::RemoveContext { id: pe(1) };
    for (role, who) in role_pool() {
        let add = run(&f, &add_path("docs/x.md", "why"), &who);
        let del = run(&f, &rm, &who);
        if matches!(role, Role::H | Role::FM) {
            assert!(add.is_ok(), "{add:?}");
            assert_eq!(del, Ok(ProjectOp::Remove { context: pe(1) }));
        } else {
            let want = Err(not_allowed(role_at_project(role), Action::EditContext));
            assert_eq!(add, want, "{role:?}");
            assert_eq!(del, want, "{role:?}");
        }
    }
    // Role before shape (D7).
    assert_eq!(
        run(&f, &add_path("/abs", ""), &ag()),
        Err(not_allowed(Role::AG, Action::EditContext))
    );
}

#[test]
fn charter_order_version_then_id() {
    // Two clones both saved v2 from v1: the higher id wins, the other is a conflict.
    let evs = [
        charter(1, 1, None, &[]),
        charter(7, 2, Some(1), &[]),
        charter(4, 2, Some(1), &[]),
    ];
    let f = folded(&evs);
    assert_eq!(f.charter.map(|e| e.id), Some(pe(7)));
    let conflicts: Vec<_> = f.conflicts.iter().map(|e| e.id).collect();
    assert_eq!(conflicts, [pe(4)]);
    // Version beats id and wall clock: v3 written earliest still wins.
    let mut v3 = charter(2, 3, Some(4), &[]);
    v3.at = Millis(0);
    let evs = [evs[0].clone(), evs[1].clone(), evs[2].clone(), v3];
    let f = folded(&evs);
    assert_eq!(f.charter.map(|e| e.id), Some(pe(2)));
    assert_eq!(
        f.conflicts.iter().map(|e| e.id).collect::<Vec<_>>(),
        [pe(7)]
    );
    // Every version stays in history.
    assert_eq!(f.history.len(), 4);
}

#[test]
fn resolves_settles_conflict() {
    let base = [
        charter(1, 1, None, &[]),
        charter(7, 2, Some(1), &[]),
        charter(4, 2, Some(1), &[]),
    ];
    let f = folded(&base);
    let settle = |resolves: &[u8]| ProjectCommand::SaveCharter {
        base: Some(pe(7)),
        text: "merged".into(),
        resolves: Some(resolves.iter().copied().map(pe).collect()),
    };
    // Naming a rev that is not a conflict is a bad request.
    for bad in [&[1u8][..], &[7], &[9], &[4, 1]] {
        assert_eq!(
            run(&f, &settle(bad), &H),
            Err(Refusal::BadRequest("resolves")),
            "{bad:?}"
        );
    }
    let op = run(&f, &settle(&[4]), &H).unwrap();
    assert_eq!(
        op,
        ProjectOp::Charter {
            v: 3,
            base: Some(pe(7)),
            resolves: Box::new([pe(4)]),
            text: "merged".into(),
        }
    );
    let mut evs = base.to_vec();
    evs.push(ev(9, 9, op));
    let f = folded(&evs);
    assert_eq!(f.charter.map(|e| e.id), Some(pe(9)));
    assert!(f.conflicts.is_empty(), "{:?}", f.conflicts);
    assert_eq!(f.history.len(), 4);
}

#[test]
fn fold_filters_key_and_dedups_ids() {
    let mut other = ruling(2, 2, 2);
    other.project = parse_project_key("other").unwrap();
    let evs = [ruling(1, 1, 1), ruling(1, 1, 1), other];
    let f = folded(&evs);
    assert_eq!(f.rulings.len(), 1);
    assert_eq!(f.history.len(), 1);
    assert_eq!(f.keys.get(&key("k1")), Some(&pe(1)));
}

fn arb_events() -> impl Strategy<Value = Vec<ProjectEvent>> {
    let op = prop_oneof![
        (
            1u32..4,
            proptest::option::of(0u8..12),
            proptest::collection::vec(0u8..12, 0..2)
        )
            .prop_map(|(v, base, resolves)| ProjectOp::Charter {
                v,
                base: base.map(pe),
                resolves: resolves.into_iter().map(pe).collect(),
                text: "t".into(),
            }),
        (0i64..4).prop_map(|g| ProjectOp::Ruling {
            quote: "q".into(),
            given: Millis(g),
            source: RulingSource::Verbal,
            item: None,
        }),
        (0u8..12).prop_map(|r| ProjectOp::Retire { ruling: pe(r) }),
        Just(ProjectOp::Context {
            target: ContextTarget::Link("https://x".into()),
            why: "w".into(),
        }),
        (0u8..12).prop_map(|c| ProjectOp::Remove { context: pe(c) }),
    ];
    proptest::collection::vec((0u8..12, 0i64..4, 0u8..3, op), 0..16).prop_map(|rows| {
        rows.into_iter()
            .map(|(n, at, k, op)| ProjectEvent {
                k: key(&format!("k{k}")),
                ..ev(n, at, op)
            })
            .collect()
    })
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 256,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x5052_4e58),
        ..ProptestConfig::default()
    })]

    /// R4.4, R5.3, R5.4: any order of one event set, duplicates included, folds equal.
    #[test]
    fn fold_order_independent(evs in arb_events(), seed in any::<u64>()) {
        // Same id means same event on every clone (D2), so keep the first line per id.
        let mut uniq: Vec<ProjectEvent> = Vec::new();
        for e in evs {
            if !uniq.iter().any(|u| u.id == e.id) {
                uniq.push(e);
            }
        }
        let mut shuffled: Vec<ProjectEvent> = uniq.iter().chain(uniq.iter()).cloned().collect();
        // Fisher-Yates with a seeded LCG, so the permutation is reproducible.
        let mut s = seed | 1;
        for i in (1..shuffled.len()).rev() {
            s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let j = usize::try_from(s >> 33).unwrap() % (i + 1);
            shuffled.swap(i, j);
        }
        prop_assert_eq!(folded(&uniq), folded(&shuffled));
    }
}

fn add_note(title: &str, text: &str, replaces: Option<u8>) -> ProjectCommand {
    ProjectCommand::AddNote {
        title: title.into(),
        text: text.into(),
        machine: None,
        replaces: replaces.map(pe),
    }
}

fn note(n: u8, at: i64, replaces: Option<u8>) -> ProjectEvent {
    ev(
        n,
        at,
        ProjectOp::Context {
            target: ContextTarget::Note {
                text: format!("text {n}").into(),
                machine: None,
                replaces: replaces.map(pe),
            },
            why: format!("title {n}").into(),
        },
    )
}

#[test]
fn notes_add_change_remove_and_cap() {
    // A change removes the note it replaces; a path entry is no note.
    let evs = [context(1, 1), note(2, 2, None), note(3, 3, Some(2))];
    let f = folded(&evs);
    let active: Vec<_> = f.active_context().map(|e| e.id).collect();
    assert_eq!(active, [pe(1), pe(3)]);
    // A synced note whose `replaces` names a path leaves the path active.
    let evs = [context(1, 1), note(2, 2, Some(1))];
    let active: Vec<_> = folded(&evs).active_context().map(|e| e.id).collect();
    assert_eq!(active, [pe(1), pe(2)]);
    // Two clones changed note 2 apart: both stay active, each still names note 2.
    let evs = [note(2, 2, None), note(3, 3, Some(2)), note(4, 4, Some(2))];
    let active: Vec<_> = folded(&evs).active_context().map(|e| e.id).collect();
    assert_eq!(active, [pe(3), pe(4)]);
    let evs = [context(1, 1), note(2, 2, None), note(3, 3, Some(2))];
    let f = folded(&evs);
    assert_eq!(
        run(&f, &add_note("t", "x", Some(2)), &fm()),
        Err(Refusal::NoEntry("note"))
    );
    assert_eq!(
        run(&f, &add_note("t", "x", Some(1)), &fm()),
        Err(Refusal::NoEntry("note"))
    );
    let mut cmd = add_note("pnpm here", "Run bin/pnpm.mjs.", Some(3));
    if let ProjectCommand::AddNote { machine, .. } = &mut cmd {
        *machine = Some("mac-1".into());
    }
    assert_eq!(
        run(&f, &cmd, &fm()),
        Ok(ProjectOp::Context {
            target: ContextTarget::Note {
                text: "Run bin/pnpm.mjs.".into(),
                machine: Some("mac-1".into()),
                replaces: Some(pe(3)),
            },
            why: "pnpm here".into(),
        })
    );
    // Shape.
    for (c, field) in [
        (add_note("", "x", None), "title"),
        (add_note("two\nlines", "x", None), "title"),
        (add_note(&"t".repeat(121), "x", None), "title"),
        (add_note("t", " ", None), "text"),
        (add_note("t", &"x".repeat(2049), None), "text"),
    ] {
        assert!(
            matches!(run(&f, &c, &H), Err(Refusal::BadValue { field: got, .. }) if got == field),
            "{c:?}"
        );
    }
    assert!(run(&f, &add_note(&"t".repeat(120), &"x".repeat(2048), None), &H).is_ok());
    // Role: human or foreman, as context.
    assert_eq!(
        run(&f, &add_note("t", "x", None), &ag()),
        Err(not_allowed(Role::AG, Action::EditContext))
    );
    // Cap: 30 active notes refuse a new one, a change still works, a removal frees a place.
    let mut evs: Vec<ProjectEvent> = (1..=30).map(|n| note(n, i64::from(n), None)).collect();
    let f = folded(&evs);
    assert_eq!(
        run(&f, &add_note("t", "x", None), &H),
        Err(Refusal::NotesFull)
    );
    assert!(run(&f, &add_note("t", "x", Some(30)), &H).is_ok());
    evs.push(ev(31, 31, ProjectOp::Remove { context: pe(30) }));
    let f = folded(&evs);
    assert!(run(&f, &add_note("t", "x", None), &H).is_ok());
}

fn def(name: &str) -> ExpertDef {
    ExpertDef {
        name: ExpertName::parse(name).unwrap(),
        description: "Indexes".into(),
        persona: "You are a DBA.".into(),
        agent: RoleAgent::builtin(),
        reason: None,
    }
}

fn expert(n: u8, at: i64, of: Option<u8>, d: Option<&str>) -> ProjectEvent {
    ev(
        n,
        at,
        ProjectOp::Expert {
            expert: of.map(pe),
            def: d.map(def),
            reason: None,
        },
    )
}

fn add_expert(name: &str) -> ProjectCommand {
    ProjectCommand::AddExpert {
        name: name.into(),
        description: "Indexes".into(),
        instructions: "You are a DBA.".into(),
        agent: None,
        reason: None,
        git: Some(true),
    }
}

/// experts D4: last event per expert by `(at, id)`, in any input order.
#[test]
fn experts_fold_add_edit_remove() {
    let mut evs = vec![
        expert(1, 10, None, Some("DBA")),
        expert(2, 20, Some(1), Some("DBA two")),
        expert(3, 15, None, Some("GCP")),
        expert(4, 30, Some(3), None),
        // A change of an expert never added is ignored.
        expert(5, 40, Some(9), Some("Ghost")),
    ];
    for _ in 0..2 {
        let f = folded(&evs);
        let names: Vec<_> = f
            .experts
            .iter()
            .map(|x| (x.id(), x.def().unwrap().name.as_str(), x.live()))
            .collect();
        assert_eq!(
            names,
            [(pe(1), "DBA two", true), (pe(3), "GCP", false)],
            "removed keeps its last definition"
        );
        assert_eq!(f.expert("dba TWO").map(|x| x.id()), Ok(pe(1)));
        assert_eq!(f.expert("GCP").err(), Some(ExpertMiss::Missing));
        evs.reverse();
    }
}

/// Two machines add one name: both live, a lookup is ambiguous; the add check refuses a third.
#[test]
fn experts_same_name_ambiguous_and_unique() {
    let evs = [
        expert(1, 10, None, Some("PostgreSQL DBA")),
        expert(2, 10, None, Some("postgresql dba")),
    ];
    let f = folded(&evs);
    assert_eq!(f.live_experts().count(), 2);
    assert_eq!(
        f.expert("PostgreSQL DBA").err(),
        Some(ExpertMiss::Ambiguous)
    );
    let taken = Err(Refusal::BadValue {
        field: "name",
        reason: NAME_TAKEN,
    });
    assert_eq!(run(&f, &add_expert("POSTGRESQL dba"), &H), taken);
    // Rename onto another live name is refused; onto its own name in other case is not.
    let one = [
        expert(1, 10, None, Some("A")),
        expert(2, 11, None, Some("B")),
    ];
    let f = folded(&one);
    let rename = |to: &str| ProjectCommand::EditExpert {
        expert: pe(1),
        name: Some(to.into()),
        description: None,
        instructions: None,
        agent: None,
        reason: None,
    };
    assert_eq!(run(&f, &rename("b"), &H), taken);
    assert!(run(&f, &rename("a"), &H).is_ok());
    // A removed name is free again; edit and remove need a live expert.
    let gone = [expert(1, 10, None, Some("A")), expert(2, 11, Some(1), None)];
    let f = folded(&gone);
    assert!(run(&f, &add_expert("a"), &H).is_ok());
    let rm = ProjectCommand::RmExpert {
        expert: pe(1),
        reason: None,
    };
    assert_eq!(run(&f, &rm, &H), Err(Refusal::NoEntry("expert")));
}

/// experts D7: human or foreman only, role before shape; only `claude` has a start command.
#[test]
fn experts_who_may_write() {
    let evs = [expert(1, 10, None, Some("A"))];
    let f = folded(&evs);
    // A removal keeps its reason (design CLI `pernix expert rm <name> --reason`).
    let rm = ProjectCommand::RmExpert {
        expert: pe(1),
        reason: Some("not needed any more".into()),
    };
    for (role, who) in role_pool() {
        let add = run(&f, &add_expert("B"), &who);
        let del = run(&f, &rm, &who);
        if matches!(role, Role::H | Role::FM) {
            let want = ProjectOp::Expert {
                expert: None,
                def: Some(def("B")),
                reason: None,
            };
            assert_eq!(add, Ok(want), "{role:?}");
            let gone = ProjectOp::Expert {
                expert: Some(pe(1)),
                def: None,
                reason: Some("not needed any more".into()),
            };
            assert_eq!(del, Ok(gone), "{role:?}");
        } else {
            let want = Err(Refusal::Rule(RuleError::ExpertsWho));
            assert_eq!(add, want, "{role:?}");
            assert_eq!(del, want, "{role:?}");
        }
    }
    assert_eq!(
        run(&f, &add_expert("bad/name"), &ag()),
        Err(Refusal::Rule(RuleError::ExpertsWho))
    );
    assert_eq!(
        RuleError::ExpertsWho.to_string(),
        "Only the human or the foreman can change experts. Ask the foreman."
    );
    // Review CTR-8: a short description with a tab or line break gets its own reason.
    for (d, why) in [
        ("a\tb", "Keep it on one line."),
        ("a\nb", "Keep it on one line."),
        (&*"d".repeat(201), "Keep it under 200 characters."),
    ] {
        let cmd = ProjectCommand::AddExpert {
            name: "D".into(),
            description: d.into(),
            instructions: "p".into(),
            agent: None,
            reason: None,
            git: Some(true),
        };
        assert_eq!(
            run(&f, &cmd, &H),
            Err(Refusal::BadValue {
                field: "description",
                reason: why
            }),
            "{d:?}"
        );
    }
    let other = ProjectCommand::AddExpert {
        name: "C".into(),
        description: "d".into(),
        instructions: "p".into(),
        agent: Some(RoleAgent {
            agent: text::parse_agent_name("cursor").unwrap(),
            model: None,
            effort: None,
        }),
        reason: None,
        git: Some(true),
    };
    assert_eq!(run(&f, &other, &H), Err(Refusal::BadRequest("agent")));
}

fn marked(mut e: ProjectEvent, origin: &str) -> ProjectEvent {
    e.origin = Some(origin.into());
    e
}

/// Add line of expert 1. `k` parts two of them (L2).
fn add(k: &str, at: i64, text: &str) -> ProjectEvent {
    let mut e = expert(1, at, None, Some(text));
    e.k = key(k);
    e
}

fn edit(n: u8, at: i64, text: &str) -> ProjectEvent {
    expert(n, at, Some(1), Some(text))
}

fn rm(n: u8, at: i64) -> ProjectEvent {
    expert(n, at, Some(1), None)
}

fn off(n: u8, at: i64, machine: &str) -> ProjectEvent {
    let machine = text::parse_machine_name(machine).unwrap();
    marked(rm(n, at), &ExpertMark::Off { machine }.to_string())
}

/// `e` as a place choice that repeats the text of edit `rev`, made at `at` by the foreman.
fn on(e: ProjectEvent, rev: u8, at: i64) -> ProjectEvent {
    let mark = ExpertMark::On {
        rev: pe(rev),
        at: Millis(at),
        by: fm(),
    };
    marked(e, &mark.to_string())
}

/// Place, computers and text of expert 1.
fn placed(f: &Fold<'_>) -> String {
    let Some(x) = f.experts.iter().find(|x| x.id() == pe(1)) else {
        return "none".into();
    };
    let place = match &x.place {
        Place::Git => "git".into(),
        Place::Local => "local".into(),
        Place::Removed => "removed".into(),
        Place::Off { computers } => {
            let names: Vec<_> = computers.iter().map(|m| m.as_str()).collect();
            format!("off[{}]", names.join(","))
        }
    };
    assert_eq!(x.live(), matches!(x.place, Place::Git | Place::Local));
    format!("{place} {}", x.def().map_or("-", |d| d.name.as_str()))
}

/// Every order of `0..n` (Heap).
fn orders(n: usize) -> Vec<Vec<usize>> {
    fn go(k: usize, v: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if k <= 1 {
            return out.push(v.clone());
        }
        for i in 0..k {
            go(k - 1, v, out);
            v.swap(if k.is_multiple_of(2) { i } else { 0 }, k - 1);
        }
    }
    let mut out = Vec::new();
    go(n, &mut (0..n).collect(), &mut out);
    out
}

/// (case, repo lines, local lines, expected place and text).
type PlaceRow = (
    &'static str,
    Vec<ProjectEvent>,
    Vec<ProjectEvent>,
    &'static str,
);

fn place_rows() -> Vec<PlaceRow> {
    // expert-projects D1, evidence A1 to B4: each case adds a line to the one before.
    let a = [
        on(add("a", 10, "v1"), 9, 5),
        rm(2, 20),
        edit(3, 30, "v2"),
        on(edit(4, 40, "v2"), 3, 30),
        edit(5, 50, "v3"),
        rm(6, 60),
    ];
    let b = [
        add("a", 10, "v1"),
        off(2, 20, "m-a"),
        edit(3, 30, "v2"),
        edit(4, 40, "v3"),
        on(edit(5, 50, "v3"), 4, 40),
    ];
    let v1 = || add("a", 10, "v1");
    // Text line that a git off at 20 writes to the local store: same id as its `off` line.
    let kept = |n: u8, at: i64| on(edit(n, at, "v1"), 1, 10);
    let (off_a, off_b) = (|| off(2, 20, "m-a"), || off(3, 21, "m-b"));
    vec![
        ("A1", a[..1].to_vec(), vec![], "git v1"),
        ("A2", a[..3].to_vec(), vec![], "removed v2"),
        ("A3", a[..4].to_vec(), vec![], "git v2"),
        ("A4", a[..5].to_vec(), vec![], "git v3"),
        ("A5", a.to_vec(), vec![], "removed v3"),
        ("B1", b[..2].to_vec(), vec![], "off[m-a] v1"),
        ("B2", b[..3].to_vec(), vec![], "off[m-a] v2"),
        ("B3", b[..4].to_vec(), vec![], "off[m-a] v3"),
        ("B4", b.to_vec(), vec![], "git v3"),
        (
            "L2: two add lines, the older line has the newer text",
            vec![on(add("a", 10, "v2"), 9, 6), on(add("b", 20, "v1"), 8, 5)],
            vec![],
            "git v2",
        ),
        (
            "L2: a removal between two add lines",
            vec![v1(), rm(2, 15), on(add("b", 20, "v1"), 1, 10)],
            vec![],
            "git v1",
        ),
        (
            "L2: one time, two keys",
            vec![v1(), add("b", 10, "v2")],
            vec![],
            "git v2",
        ),
        (
            "git off here",
            vec![v1(), off_a()],
            vec![kept(2, 20)],
            "local v1",
        ),
        (
            "two blind git offs, first computer",
            vec![v1(), off_a(), off_b()],
            vec![kept(2, 20)],
            "local v1",
        ),
        (
            "two blind git offs, second computer",
            vec![v1(), off_a(), off_b()],
            vec![kept(3, 21)],
            "local v1",
        ),
        (
            "two blind git offs, third computer",
            vec![v1(), off_a(), off_b()],
            vec![],
            "off[m-b,m-a] v1",
        ),
        (
            "off here, on again, off on another computer",
            vec![
                v1(),
                off_a(),
                on(edit(4, 30, "v1"), 1, 10),
                off(5, 40, "m-b"),
            ],
            vec![kept(2, 20)],
            "off[m-b] v1",
        ),
        (
            "added here with git off, blind to git on",
            vec![v1()],
            vec![add("b", 20, "v1")],
            "git v1",
        ),
        (
            "local copy and git removal at one time: the higher id",
            vec![v1(), rm(2, 20)],
            vec![on(edit(3, 20, "v1"), 1, 10)],
            "local v1",
        ),
        (
            "local removal and git off at one time: the higher id",
            vec![v1(), off(2, 20, "m-a")],
            vec![rm(3, 20)],
            "removed v1",
        ),
        (
            "the same, then off elsewhere, add here newer than on",
            vec![v1(), off(3, 30, "m-b")],
            vec![add("b", 20, "v1")],
            "local v1",
        ),
        (
            "the same, add here older than on",
            vec![v1(), off(3, 30, "m-b")],
            vec![add("b", 5, "v1")],
            "off[m-b] v1",
        ),
        (
            "git off here, newer blind removal",
            vec![v1(), off_a(), rm(4, 25)],
            vec![kept(2, 20)],
            "removed v1",
        ),
        (
            "git off here, older blind removal",
            vec![v1(), off_a(), rm(4, 15)],
            vec![kept(2, 20)],
            "local v1",
        ),
        (
            "older blind removal, another computer",
            vec![v1(), off_a(), rm(4, 15)],
            vec![],
            "off[m-a] v1",
        ),
        (
            "stop after the local copy was stored",
            vec![v1()],
            vec![kept(2, 20)],
            "git v1",
        ),
        (
            "then another computer switches git off",
            vec![v1(), off(3, 30, "m-b")],
            vec![kept(2, 20)],
            "local v1",
        ),
        (
            "local only, edited",
            vec![],
            vec![v1(), edit(2, 20, "v2")],
            "local v2",
        ),
        (
            "local only, removed, then an edit",
            vec![],
            vec![v1(), rm(2, 20), edit(3, 30, "v2")],
            "removed v2",
        ),
        (
            "local copy removed after git off",
            vec![v1(), off_a()],
            vec![kept(2, 20), rm(4, 30)],
            "removed v1",
        ),
        (
            "local copy removed, then off elsewhere",
            vec![v1(), off_a(), off(5, 40, "m-b")],
            vec![kept(2, 20), rm(4, 30)],
            "off[m-b,m-a] v1",
        ),
        (
            "local copy has its own text",
            vec![v1(), off_a(), edit(5, 40, "v3")],
            vec![kept(2, 20), edit(4, 30, "v2")],
            "local v2",
        ),
        (
            "copy in git has its own text",
            vec![v1(), off_a(), on(edit(5, 40, "v2"), 4, 30)],
            vec![kept(2, 20), edit(6, 50, "v9")],
            "git v2",
        ),
        (
            "blind on and off at one time: the higher id",
            vec![v1(), on(edit(2, 20, "v1"), 1, 10), off(3, 20, "m-b")],
            vec![],
            "off[m-b] v1",
        ),
        (
            "the same, ids swapped",
            vec![v1(), off(2, 20, "m-b"), on(edit(3, 20, "v1"), 1, 10)],
            vec![],
            "git v1",
        ),
        (
            "blind edits at one time: the higher id",
            vec![v1(), edit(2, 20, "v2"), edit(3, 20, "v3")],
            vec![],
            "git v3",
        ),
        (
            "a newer place choice does not make its text newer",
            vec![v1(), edit(2, 30, "v2"), on(edit(3, 50, "v1"), 1, 10)],
            vec![],
            "git v2",
        ),
        (
            "bad origin on an add",
            vec![marked(v1(), "plan.md:7-41")],
            vec![],
            "git v1",
        ),
        (
            "bad on mark is a plain edit",
            vec![
                v1(),
                rm(2, 20),
                marked(edit(3, 30, "v2"), r#"{"place":"on"}"#),
            ],
            vec![],
            "removed v2",
        ),
        (
            "bad off mark is a plain removal",
            vec![v1(), marked(rm(2, 20), r#"{"place":"off"}"#)],
            vec![],
            "removed v1",
        ),
        (
            "marks that do not fit the line",
            vec![
                v1(),
                marked(edit(2, 20, "v2"), r#"{"place":"off","machine":"m-a"}"#),
                on(rm(3, 30), 1, 10),
            ],
            vec![],
            "removed v2",
        ),
        (
            "removal without its add",
            vec![rm(2, 20)],
            vec![],
            "removed -",
        ),
        ("off without its add", vec![off_a()], vec![], "off[m-a] -"),
        (
            "edit without its add",
            vec![edit(2, 20, "v2")],
            vec![],
            "none",
        ),
    ]
}

/// expert-projects D2: place and text of each line set, the same in every order.
#[test]
fn expert_place_and_text_table() {
    for (case, repo, local, want) in place_rows() {
        let lines: Vec<_> = repo
            .iter()
            .map(|e| (e, false))
            .chain(local.iter().map(|e| (e, true)))
            .collect();
        assert!(lines.len() <= 6, "{case}");
        let first = fold(repo.iter(), local.iter(), &pk());
        for order in orders(lines.len()) {
            let of = |store: bool| {
                let picked = order.iter().map(|&i| lines[i]);
                picked.filter(move |l| l.1 == store).map(|l| l.0)
            };
            let f = fold(of(false), of(true), &pk());
            assert_eq!(placed(&f), want, "{case} {order:?}");
            assert_eq!(f, first, "{case} {order:?}");
        }
    }
}

/// expert-projects D2: version, author and time of a marked text, and what local events add.
#[test]
fn expert_text_version_and_local_events() {
    let repo = [add("a", 10, "v1"), off(2, 20, "m-a"), rm(7, 5)];
    let local = [
        on(edit(2, 20, "v2"), 9, 8),
        edit(4, 30, "v3"),
        ruling(5, 40, 40),
    ];
    let f = fold(repo.iter(), local.iter(), &pk());
    let x = &f.experts[0];
    assert_eq!((x.rev(), x.changed()), (pe(4), (H, Millis(30))));
    assert!(x.text_in_repo());
    let name = |rev| f.expert_rev(pe(1), rev).map(|d| d.name.as_str());
    assert_eq!(name(pe(1)), Some("v1"));
    assert_eq!(name(pe(9)), Some("v2"), "the version a mark names");
    assert_eq!(name(pe(4)), Some("v3"));
    assert_eq!(name(pe(2)), None, "id of a place choice is no version");
    assert_eq!(f.expert_rev(pe(3), pe(4)), None, "another expert");
    // One row for the two lines of the git off, the repo's one. No ruling from local events.
    let ids: Vec<_> = f.history.iter().map(|e| (e.id, e.at.0)).collect();
    assert_eq!(ids, [(pe(4), 30), (pe(2), 20), (pe(1), 10), (pe(7), 5)]);
    assert!(f.history[1].origin.as_deref().unwrap().contains("off"));
    assert!(f.rulings.is_empty());

    let f = fold(repo.iter(), local[..1].iter(), &pk());
    assert_eq!(f.experts[0].rev(), pe(9));
    assert_eq!(f.experts[0].changed(), (fm(), Millis(8)));
    let f = fold([].iter(), local.iter(), &pk());
    assert!(!f.experts[0].text_in_repo());
}
