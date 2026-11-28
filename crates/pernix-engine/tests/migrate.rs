//! migrate D1: `Via::Migrated` and `Approver::System` are written only by the migrate route,
//! never accepted from a client (DQ1 O1).

#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use pernix_engine::verify::via_ok;
use pernix_model::*;
use pernix_rules::apply;
use rules::*;

const VIAS: [Via; 5] = [
    Via::Ui,
    Via::Cli,
    Via::Verbal,
    Via::AutoApprove,
    Via::Migrated,
];

/// Spec item with Requirements pending review at hash `[1; 32]`; `auto` puts it in Auto Approve.
fn pending(auto: bool) -> Item {
    let mut i = fixture(ItemType::Spec, Status::Specifying);
    i.docs = Some(Box::default());
    i.auto_approve = if auto {
        DocSet::NONE.with(DocKind::Requirements)
    } else {
        DocSet::NONE
    };
    let b = VecBoard::of(&[]);
    let file = NewAttachment {
        name: "requirements.md".into(),
        media: MediaType::Markdown,
        size: 3,
        hash: ContentHash([1; 32]),
        lines: Some(1),
    };
    let doc = DocKind::Requirements;
    for (k, kind) in [
        ("u", CommandKind::UploadDoc { doc, file }),
        ("s", CommandKind::SubmitDoc { doc }),
    ] {
        apply(&mut i, cmd(k, kind), &H, &ctx(&b)).unwrap();
    }
    i
}

fn approve(item: &mut Item, via: Via, quote: Option<&str>, actor: &Actor) -> Result<(), RuleError> {
    let b = VecBoard::of(&[]);
    let kind = CommandKind::ApproveDoc {
        doc: DocKind::Requirements,
        hash: ContentHash([1; 32]),
        via,
        quote: quote.map(Into::into),
    };
    apply(item, cmd("a", kind), actor, &ctx(&b)).map(|_| ())
}

#[test]
fn via_migrated_refused_from_clients() {
    for ch in [
        Channel::Ui,
        Channel::CliHuman,
        Channel::CliTerminal,
        Channel::System,
        Channel::Unknown,
    ] {
        assert!(!via_ok(Via::Migrated, ch), "{ch:?}");
    }
    for (role, actor) in role_pool() {
        for auto in [false, true] {
            for quote in [None, Some("ship it")] {
                let mut i = pending(auto);
                let before = i.clone();
                let r = approve(&mut i, Via::Migrated, quote, &actor);
                assert!(r.is_err(), "{role:?} auto={auto} quote={quote:?}");
                assert_eq!(i, before, "{role:?}");
            }
        }
    }
}

#[test]
fn system_approver_refused_from_clients() {
    let mut approved = 0;
    for (role, actor) in role_pool() {
        for via in VIAS {
            for auto in [false, true] {
                for quote in [None, Some("ship it")] {
                    let mut i = pending(auto);
                    if approve(&mut i, via, quote, &actor).is_err() {
                        continue;
                    }
                    let a = i.docs.as_ref().unwrap()[DocKind::Requirements as usize]
                        .approval
                        .clone()
                        .unwrap();
                    assert_ne!(a.by, Approver::System, "{role:?} {via:?}");
                    assert_ne!(a.via, Via::Migrated, "{role:?}");
                    approved += 1;
                }
            }
        }
    }
    assert!(
        approved > 0,
        "no client approval succeeded; the check is vacuous"
    );
    // SYS never approves at all (existing `ActorNotAllowed` path).
    for via in VIAS {
        let mut i = pending(true);
        assert!(matches!(
            approve(&mut i, via, None, &SYS),
            Err(RuleError::ActorNotAllowed { .. })
        ));
    }
}
