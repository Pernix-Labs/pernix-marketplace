//! Attachments: shape, image and file byte limits, markdown line count, origin (R15).

mod support;

use pernix_model::*;
use pernix_rules::{Ctx, apply};
use support::*;

fn new(media: MediaType, size: u64) -> NewAttachment {
    NewAttachment {
        name: "shot.png".into(),
        lines: (media == MediaType::Markdown).then_some(12),
        media,
        size,
        hash: ContentHash([7; 32]),
    }
}

fn add(item: &mut Item, a: NewAttachment, actor: &Actor) -> Result<(), RuleError> {
    let b = VecBoard::of(&[&*item]);
    let before = item.clone();
    let k = format!("k{}", item.history.len());
    let r = apply(
        item,
        cmd(&k, CommandKind::AddAttachment(a)),
        actor,
        &ctx(&b),
    )
    .map(|_| ());
    if r.is_err() {
        assert_eq!(*item, before);
    }
    r
}

const IMAGES: [MediaType; 4] = [
    MediaType::Png,
    MediaType::Jpeg,
    MediaType::Gif,
    MediaType::Webp,
];

#[test]
fn any_actor_adds_with_origin_item() {
    for (_, actor) in role_pool() {
        let mut i = fixture(ItemType::OneOff, Status::InProgress);
        add(&mut i, new(MediaType::Png, 10), &actor).unwrap();
        let a = &i.attachments[0];
        assert_eq!(a.id, AttachmentId::from_raw([0x10, 0x11, 0x12, 0x13, 0x14]));
        assert_eq!(a.kind, AttachmentKind::Image);
        assert_eq!(a.origin, Origin::Item);
        assert_eq!((a.size, a.at), (10, NOW));
        assert_eq!(
            i.history.as_slice().last().unwrap().op,
            Op::AttachmentAdded(a.id)
        );
    }
    let mut i = fixture(ItemType::OneOff, Status::Draft);
    add(
        &mut i,
        new(MediaType::Other("application/pdf".into()), 10),
        &H,
    )
    .unwrap();
    assert_eq!(i.attachments[0].kind, AttachmentKind::File);
    assert_eq!(i.attachments[0].by, ActorRef::Human);
}

#[test]
fn image_limit_10_mib() {
    assert_eq!(IMAGE_MAX, 10_485_760);
    for media in IMAGES {
        let mut i = fixture(ItemType::OneOff, Status::Draft);
        add(&mut i, new(media.clone(), IMAGE_MAX), &H).unwrap();
        assert_eq!(
            add(&mut i, new(media, IMAGE_MAX + 1), &H),
            Err(RuleError::ImageRejected {
                reason: ImageReject::TooLarge
            })
        );
    }
}

#[test]
fn file_limit_5_mib() {
    assert_eq!(FILE_MAX, 5_242_880);
    for media in [MediaType::Markdown, MediaType::Other("text/plain".into())] {
        let mut i = fixture(ItemType::OneOff, Status::Draft);
        add(&mut i, new(media.clone(), FILE_MAX), &H).unwrap();
        assert_eq!(
            add(&mut i, new(media, FILE_MAX + 1), &H),
            Err(RuleError::AttachmentTooLarge { limit: 5_242_880 })
        );
    }
}

#[test]
fn markdown_needs_lines_and_names_are_checked() {
    let mut i = fixture(ItemType::OneOff, Status::Draft);
    let mut md = new(MediaType::Markdown, 100);
    md.lines = None;
    assert_eq!(add(&mut i, md, &H), Err(RuleError::LineCountRequired));
    for name in ["", "a/b.md", "a\\b.md"] {
        let mut a = new(MediaType::Png, 1);
        a.name = name.into();
        assert!(matches!(add(&mut i, a, &H), Err(RuleError::Text(_))));
    }
}

#[test]
fn minted_id_must_be_free_and_entropy_present() {
    let mut i = fixture(ItemType::OneOff, Status::Draft);
    add(&mut i, new(MediaType::Png, 1), &H).unwrap();
    // Same entropy again mints the same id.
    let b = VecBoard::of(&[&i]);
    let before = i.clone();
    let kind = CommandKind::AddAttachment(new(MediaType::Png, 1));
    assert_eq!(
        apply(&mut i, cmd("k2", kind.clone()), &H, &ctx(&b)),
        Err(RuleError::IdCollision)
    );
    let short = Ctx {
        entropy: &[1, 2],
        ..ctx(&b)
    };
    assert_eq!(
        apply(&mut i, cmd("k3", kind), &H, &short),
        Err(RuleError::EntropyExhausted)
    );
    assert_eq!(i, before);
}
