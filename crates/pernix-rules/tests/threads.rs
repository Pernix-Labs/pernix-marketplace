//! Threads: open, reply, resolve, reopen, post images as item attachments, cites, turn (R14, R15.4).

mod support;

use pernix_model::*;
use pernix_rules::{Ctx, Turn, apply, turn};
use support::*;

/// Applies with entropy starting at id slot `slot`, so successive commands mint fresh ids.
fn run(item: &mut Item, kind: CommandKind, actor: &Actor, slot: usize) -> Result<(), RuleError> {
    let mut b = VecBoard::of(&[&*item]);
    b.add(2, Status::Planned);
    let c = Ctx {
        entropy: &ENTROPY[slot * 5..],
        ..ctx(&b)
    };
    let before = item.clone();
    let k = format!("k{}", item.history.len());
    let r = apply(item, cmd(&k, kind), actor, &c).map(|_| ());
    if r.is_err() {
        assert_eq!(*item, before);
    }
    r
}

fn post(body: &str, needs_reply: bool) -> NewPost {
    NewPost {
        body: body.into(),
        needs_reply,
        images: Box::new([]),
        cites: Box::new([]),
        title: None,
    }
}

fn image(media: MediaType, size: u64) -> NewAttachment {
    NewAttachment {
        name: "shot.png".into(),
        media,
        size,
        hash: ContentHash([3; 32]),
        lines: None,
    }
}

fn raw(slot: u8) -> [u8; 5] {
    let b = 0x10 * (slot + 1);
    [b, b + 1, b + 2, b + 3, b + 4]
}

fn open(item: &mut Item, actor: &Actor) -> ThreadId {
    run(item, CommandKind::OpenThread(post("hello", true)), actor, 0).unwrap();
    item.threads.last().unwrap().id
}

fn reply(thread: ThreadId, p: NewPost) -> CommandKind {
    CommandKind::Reply { thread, post: p }
}

fn last_op(item: &Item) -> &Op {
    &item.history.as_slice().last().unwrap().op
}

#[test]
fn any_actor_opens_a_thread_with_first_post() {
    for (_, actor) in role_pool() {
        let mut i = fixture(ItemType::OneOff, Status::Draft);
        let th = open(&mut i, &actor);
        let t = &i.threads[0];
        assert_eq!(th.raw(), raw(0));
        assert_eq!(t.state, ThreadState::Open);
        assert_eq!(t.at, NOW);
        assert_eq!(t.posts.len(), 1);
        let p = &t.posts[0];
        assert_eq!(p.id.raw(), raw(1));
        assert_eq!(
            (&*p.body, p.needs_reply, p.author),
            ("hello", true, t.opened_by)
        );
        assert_eq!(
            *last_op(&i),
            Op::ThreadOpened {
                thread: th,
                post: p.id
            }
        );
    }
}

#[test]
fn replies_post_in_open_threads_only() {
    let mut i = fixture(ItemType::OneOff, Status::InProgress);
    let th = open(&mut i, &H);
    run(&mut i, reply(th, post("agent here", false)), &as_(), 2).unwrap();
    let t = &i.threads[0];
    assert_eq!(t.posts.len(), 2);
    assert_eq!(t.posts[1].author, ActorRef::Agent(0));
    assert_eq!(
        *last_op(&i),
        Op::Post {
            thread: th,
            post: t.posts[1].id
        }
    );

    let unknown = ThreadId::from_raw([1; 5]);
    assert_eq!(
        run(&mut i, reply(unknown, post("x", true)), &H, 3),
        Err(RuleError::UnknownThread(unknown))
    );

    let resolve = CommandKind::ResolveThread {
        thread: th,
        note: None,
    };
    run(&mut i, resolve, &H, 3).unwrap();
    assert_eq!(
        run(&mut i, reply(th, post("late", true)), &ag(), 3),
        Err(RuleError::ThreadResolved)
    );
}

/// Post images become item attachments with origin `{ thread, post }` in the same apply,
/// listed together with directly added files (R15.4, R15.5).
#[test]
fn post_images_are_item_attachments() {
    let mut i = fixture(ItemType::OneOff, Status::InProgress);
    let file = NewAttachment {
        name: "log.txt".into(),
        media: MediaType::Other("text/plain".into()),
        size: 5,
        hash: ContentHash([1; 32]),
        lines: None,
    };
    run(&mut i, CommandKind::AddAttachment(file), &H, 0).unwrap();
    let mut p = post("see shots", true);
    p.images = Box::new([image(MediaType::Png, 10), image(MediaType::Webp, IMAGE_MAX)]);
    run(&mut i, CommandKind::OpenThread(p), &as_(), 1).unwrap();

    let t = &i.threads[0];
    let po = &t.posts[0];
    assert_eq!(i.attachments.len(), 3);
    assert_eq!(i.attachments[0].origin, Origin::Item);
    let origin = Origin::Post {
        thread: t.id,
        post: po.id,
    };
    let from_post: Vec<_> = i.attachments[1..].iter().map(|a| a.id).collect();
    assert_eq!(&from_post[..], &po.images[..]);
    for a in &i.attachments[1..] {
        assert_eq!(a.origin, origin);
        assert_eq!(a.kind, AttachmentKind::Image);
        assert_eq!(a.by, ActorRef::Agent(0));
    }
    // One apply: attachment events then the thread event, all with one seq run.
    let ops: Vec<_> = i.history.as_slice()[1..].iter().map(|e| &e.op).collect();
    assert_eq!(
        ops,
        [
            &Op::AttachmentAdded(from_post[0]),
            &Op::AttachmentAdded(from_post[1]),
            &Op::ThreadOpened {
                thread: t.id,
                post: po.id
            }
        ]
    );
}

#[test]
fn post_image_rejects() {
    let cases = [
        (image(MediaType::Gif, IMAGE_MAX + 1), ImageReject::TooLarge),
        (image(MediaType::Markdown, 1), ImageReject::MediaType),
        (
            image(MediaType::Other("image/bmp".into()), 1),
            ImageReject::MediaType,
        ),
    ];
    for (img, reason) in cases {
        let mut i = fixture(ItemType::OneOff, Status::Draft);
        let mut p = post("x", true);
        p.images = Box::new([img]);
        assert_eq!(
            run(&mut i, CommandKind::OpenThread(p), &H, 0),
            Err(RuleError::ImageRejected { reason })
        );
    }
}

#[test]
fn cites_must_exist_and_body_is_bounded() {
    let mut i = fixture(ItemType::OneOff, Status::Draft);
    let mut p = post("see it_2", true);
    p.cites = Box::new([id(2), id(9)]);
    assert_eq!(
        run(&mut i, CommandKind::OpenThread(p), &H, 0),
        Err(RuleError::UnknownItem(id(9)))
    );
    let mut p = post("see it_2", true);
    p.cites = Box::new([id(2)]);
    run(&mut i, CommandKind::OpenThread(p), &H, 0).unwrap();
    assert_eq!(&*i.threads[0].posts[0].cites, &[id(2)]);

    let big = post(&"x".repeat(65_537), true);
    assert_eq!(
        run(&mut i, CommandKind::OpenThread(big), &H, 2),
        Err(RuleError::BodyTooLarge { limit: 65_536 })
    );
}

/// Resolve: H or the thread author, optional note. Reopen: any actor (R14.3).
#[test]
fn resolve_and_reopen_actors() {
    let resolve = |thread, note: Option<&str>| CommandKind::ResolveThread {
        thread,
        note: note.map(Into::into),
    };
    let mut i = fixture(ItemType::OneOff, Status::InProgress);
    let th = open(&mut i, &as_());
    for actor in [fm(), rv(), ag(), SYS] {
        assert!(matches!(
            run(&mut i, resolve(th, None), &actor, 2),
            Err(RuleError::ActorNotAllowed {
                action: Action::ResolveThread,
                ..
            })
        ));
    }
    run(&mut i, resolve(th, Some("fixed in abc")), &as_(), 2).unwrap();
    assert_eq!(
        i.threads[0].state,
        ThreadState::Resolved {
            by: ActorRef::Agent(0),
            at: NOW,
            note: Some("fixed in abc".into())
        }
    );
    assert!(matches!(*last_op(&i), Op::ThreadResolved { thread, .. } if thread == th));
    assert_eq!(
        run(&mut i, resolve(th, None), &H, 2),
        Err(RuleError::ThreadResolved)
    );

    run(&mut i, CommandKind::ReopenThread { thread: th }, &ag(), 2).unwrap();
    assert_eq!(i.threads[0].state, ThreadState::Open);
    assert_eq!(*last_op(&i), Op::ThreadReopened(th));
    run(&mut i, resolve(th, None), &H, 2).unwrap();
}

/// Turn after posts through `apply`: H × needsReply, agent × needsReply, system posts.
#[test]
fn turn_table_through_apply() {
    let rows: [(Actor, bool, Turn); 4] = [
        (H, true, Turn::Agents),
        (as_(), true, Turn::Human),
        (H, false, Turn::Nobody),
        (ag(), false, Turn::Nobody),
    ];
    for (actor, needs_reply, want) in rows {
        let mut i = fixture(ItemType::OneOff, Status::InProgress);
        run(
            &mut i,
            CommandKind::OpenThread(post("q", needs_reply)),
            &actor,
            0,
        )
        .unwrap();
        assert_eq!(turn(&i.threads[0]), want);
        // A system post does not change turn, whatever its needsReply.
        let th = i.threads[0].id;
        run(&mut i, reply(th, post("ci red", !needs_reply)), &SYS, 2).unwrap();
        assert_eq!(turn(&i.threads[0]), want);
    }
}

/// R17.1: reopen clears the resolve note, so the resolve event carries it.
#[test]
fn resolve_event_carries_note() {
    let mut i = fixture(ItemType::OneOff, Status::InProgress);
    let th = open(&mut i, &as_());
    let note = Some(Box::from("fixed in abc"));
    let resolve = CommandKind::ResolveThread {
        thread: th,
        note: note.clone(),
    };
    run(&mut i, resolve, &H, 1).unwrap();
    assert_eq!(*last_op(&i), Op::ThreadResolved { thread: th, note });
    run(&mut i, CommandKind::ReopenThread { thread: th }, &H, 2).unwrap();
    assert_eq!(i.threads[0].state, ThreadState::Open);
}

/// R1.6: the title is in the fingerprint; a missing title adds nothing to it.
#[test]
fn open_thread_title_in_fingerprint() {
    let titled = |t: Option<&str>| {
        CommandKind::OpenThread(NewPost {
            title: t.map(Into::into),
            ..post("hello", true)
        })
    };
    let mut i = fixture(ItemType::OneOff, Status::Draft);
    let b = VecBoard::of(&[&i]);
    let c = ctx(&b);
    apply(&mut i, cmd("t", titled(Some(" Retry budget "))), &H, &c).unwrap();
    assert_eq!(i.threads[0].title.as_deref(), Some("Retry budget"));
    let after = i.clone();
    for other in [titled(Some("Other topic")), titled(None)] {
        let got = apply(&mut i, cmd("t", other), &H, &c);
        assert_eq!(got, Err(RuleError::IdempotencyConflict));
        assert_eq!(i, after);
    }
    let again = apply(&mut i, cmd("t", titled(Some(" Retry budget "))), &H, &c);
    assert!(again.unwrap().replayed);
    assert_eq!(i, after);
    assert_ne!(
        pernix_rules::fingerprint(&titled(None)),
        pernix_rules::fingerprint(&titled(Some("")))
    );
}
