//! Comment threads (R14). Post images become item attachments in the same apply (R15.4).
//!
//! Commands: OpenThread, Reply, ResolveThread, ReopenThread.

use pernix_model::{
    Action, ActorRef, AttachmentId, CommandKind, Item, NewPost, Op, Origin, Post, PostId, Role,
    RuleError, TextError, TextField, Thread, ThreadId, ThreadState,
    text::{check_body, check_title},
};

use crate::attachments::{build, check_new};
use crate::board::{Board, Ctx, Stamp, mint_scoped};
use crate::body_error;
use crate::roles::{By, primary};

pub enum Plan {
    Open(ThreadId, Minted),
    Reply(usize, Minted),
    Resolve(usize),
    Reopen(usize),
}

/// Ids minted for one post and its images.
pub struct Minted {
    post: PostId,
    images: Box<[AttachmentId]>,
}

/// Checks one of this module's commands against `item` without mutating it.
/// Any actor may post, reply and reopen (requirements D9).
pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    use CommandKind as C;
    Ok(match kind {
        C::OpenThread(p) => {
            if let Some(t) = &p.title {
                thread_title(t)?;
            }
            check_post(p, ctx)?;
            let thread: ThreadId = mint_scoped(item, ctx, 0)?;
            Plan::Open(thread, mint_post(item, ctx, p, 1, Some(thread.raw()))?)
        }
        C::Reply { thread, post } => {
            let i = find(item, *thread)?;
            if is_resolved(item, i) {
                return Err(RuleError::ThreadResolved);
            }
            if post.title.is_some() {
                return Err(title_shape());
            }
            check_post(post, ctx)?;
            Plan::Reply(i, mint_post(item, ctx, post, 0, None)?)
        }
        C::ResolveThread { thread, note } => {
            let i = find(item, *thread)?;
            let author = item.threads.get(i).map(|t| t.opened_by);
            if !by.roles.contains(Role::H) && (by.aref.is_none() || by.aref != author) {
                return Err(RuleError::ActorNotAllowed {
                    role: primary(by.roles),
                    action: Action::ResolveThread,
                });
            }
            if is_resolved(item, i) {
                return Err(RuleError::ThreadResolved);
            }
            if let Some(n) = note {
                check_body(n).map_err(body_error)?;
            }
            Plan::Resolve(i)
        }
        C::ReopenThread { thread } => Plan::Reopen(find(item, *thread)?),
        // lib.rs dispatches only the kinds above.
        _ => return Err(RuleError::NothingHeld),
    })
}

/// Applies a checked plan. Infallible: no `?`, no early return (design D1).
pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    use CommandKind as C;
    match (plan, kind) {
        (Plan::Open(thread, m), C::OpenThread(p)) => {
            let post = m.post;
            let title = p.title.as_deref().map(|t| t.trim().into());
            let first = new_post(item, thread, m, p, st);
            item.threads.push(Thread {
                id: thread,
                opened_by: st.actor,
                at: st.at,
                state: ThreadState::Open,
                posts: vec![first],
                title,
            });
            st.push(item, Op::ThreadOpened { thread, post });
        }
        (Plan::Reply(i, m), C::Reply { thread, post: p }) => {
            let post = m.post;
            let reply = new_post(item, thread, m, p, st);
            if let Some(t) = item.threads.get_mut(i) {
                t.posts.push(reply);
            }
            st.push(item, Op::Post { thread, post });
        }
        (Plan::Resolve(i), C::ResolveThread { thread, note }) => {
            if let Some(t) = item.threads.get_mut(i) {
                t.state = ThreadState::Resolved {
                    by: st.actor,
                    at: st.at,
                    note: note.clone(),
                };
            }
            st.push(item, Op::ThreadResolved { thread, note });
        }
        (Plan::Reopen(i), C::ReopenThread { thread }) => {
            if let Some(t) = item.threads.get_mut(i) {
                t.state = ThreadState::Open;
            }
            st.push(item, Op::ThreadReopened(thread));
        }
        _ => {}
    }
}

fn title_shape() -> RuleError {
    RuleError::Text(TextError::Shape {
        field: TextField::Title,
    })
}

/// `check_title` plus no control chars (design DD2: thread titles only).
fn thread_title(t: &str) -> Result<&str, RuleError> {
    let t = check_title(t)?;
    if t.chars().any(char::is_control) {
        return Err(title_shape());
    }
    Ok(t)
}

fn find(item: &Item, thread: ThreadId) -> Result<usize, RuleError> {
    item.threads
        .iter()
        .position(|t| t.id == thread)
        .ok_or(RuleError::UnknownThread(thread))
}

fn is_resolved(item: &Item, i: usize) -> bool {
    item.threads
        .get(i)
        .is_some_and(|t| matches!(t.state, ThreadState::Resolved { .. }))
}

/// Body limit, images only (R15.3), cited items exist (R14.6).
fn check_post<B: Board>(p: &NewPost, ctx: &Ctx<'_, B>) -> Result<(), RuleError> {
    check_body(&p.body).map_err(body_error)?;
    p.images.iter().try_for_each(|a| check_new(a, true))?;
    match p.cites.iter().find(|c| ctx.board.index(**c).is_none()) {
        Some(c) => Err(RuleError::UnknownItem(*c)),
        None => Ok(()),
    }
}

/// Post id at entropy slot `first`, image ids after it. `taken`: the thread id minted
/// by this command; ids minted together must differ too.
fn mint_post<B: Board>(
    item: &Item,
    ctx: &Ctx<'_, B>,
    p: &NewPost,
    first: usize,
    taken: Option<[u8; 5]>,
) -> Result<Minted, RuleError> {
    let post: PostId = mint_scoped(item, ctx, first)?;
    let images = (0..p.images.len())
        .map(|n| mint_scoped(item, ctx, first + 1 + n))
        .collect::<Result<Box<[AttachmentId]>, _>>()?;
    let mut raws: Vec<[u8; 5]> = images.iter().map(|a| a.raw()).collect();
    raws.push(post.raw());
    raws.extend(taken);
    raws.sort_unstable();
    if raws.windows(2).any(|w| w.first() == w.get(1)) {
        return Err(RuleError::IdCollision);
    }
    Ok(Minted { post, images })
}

/// Builds the post and stores its images as item attachments with origin `{ thread, post }`,
/// one `AttachmentAdded` event each, ahead of the post event.
fn new_post(item: &mut Item, thread: ThreadId, m: Minted, p: NewPost, st: &Stamp) -> Post {
    let NewPost {
        body,
        needs_reply,
        images,
        cites,
        ..
    } = p;
    let origin = Origin::Post {
        thread,
        post: m.post,
    };
    for (a, &id) in images.into_vec().into_iter().zip(m.images.iter()) {
        item.attachments.push(build(id, a, origin, st));
        st.push(item, Op::AttachmentAdded(id));
    }
    Post {
        id: m.post,
        author: st.actor,
        at: st.at,
        body,
        needs_reply,
        images: m.images,
        cites,
    }
}

/// Whose turn a thread is (R14.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Nobody,
    Human,
    Agents,
}

/// Turn of a thread and the agent post that opened its open question, if the turn is the
/// human's. A human post decides: `needs_reply` -> agents, else nobody. An agent post with
/// `needs_reply` asks the human. A later agent post without it keeps that question open, but
/// an agent post without it right after a human post answers the human: nobody.
pub fn turn_at(thread: &Thread) -> (Turn, Option<&Post>) {
    thread
        .posts
        .iter()
        .filter(|p| p.author != ActorRef::System)
        .fold((Turn::Nobody, None), |(turn, asked), p| match p.author {
            ActorRef::Human => (
                if p.needs_reply {
                    Turn::Agents
                } else {
                    Turn::Nobody
                },
                None,
            ),
            _ if p.needs_reply => (Turn::Human, Some(p)),
            _ if turn == Turn::Agents => (Turn::Nobody, None),
            _ => (turn, asked),
        })
}

/// Turn of `thread` (R14.4).
pub fn turn(thread: &Thread) -> Turn {
    turn_at(thread).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::{Millis, Post, PostId, ThreadId, ThreadState};

    fn post(author: ActorRef, needs_reply: bool) -> Post {
        Post {
            id: PostId::from_raw([0; 5]),
            author,
            at: Millis(0),
            body: "x".into(),
            needs_reply,
            images: Box::new([]),
            cites: Box::new([]),
        }
    }

    #[test]
    fn turn_table() {
        let t = |posts: Vec<Post>| {
            turn(&Thread {
                id: ThreadId::from_raw([0; 5]),
                opened_by: ActorRef::Human,
                at: Millis(0),
                state: ThreadState::Open,
                posts,
                title: None,
            })
        };
        let (h, a, s) = (ActorRef::Human, ActorRef::Agent(0), ActorRef::System);
        assert_eq!(t(vec![]), Turn::Nobody);
        assert_eq!(t(vec![post(h, true)]), Turn::Agents);
        assert_eq!(t(vec![post(a, true)]), Turn::Human);
        assert_eq!(t(vec![post(a, false)]), Turn::Nobody);
        assert_eq!(t(vec![post(h, true), post(s, false)]), Turn::Agents);
        assert_eq!(t(vec![post(a, true), post(s, true)]), Turn::Human);
        // An agent's no-reply post keeps its open question; only a human post clears it.
        assert_eq!(t(vec![post(a, true), post(a, false)]), Turn::Human);
        assert_eq!(
            t(vec![post(a, true), post(a, false), post(s, false)]),
            Turn::Human
        );
        assert_eq!(t(vec![post(a, true), post(h, false)]), Turn::Nobody);
        assert_eq!(t(vec![post(a, true), post(h, true)]), Turn::Agents);
        // An agent's answer to the human ends the turn.
        assert_eq!(t(vec![post(h, true), post(a, false)]), Turn::Nobody);
        assert_eq!(t(vec![post(h, true), post(a, true)]), Turn::Human);
        assert_eq!(
            t(vec![post(a, true), post(h, true), post(a, false)]),
            Turn::Nobody
        );
    }
}
