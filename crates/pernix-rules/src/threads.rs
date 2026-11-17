//! Comment threads (R14) (task 4). Stub: `apply` dispatches here; task 4 replaces the bodies.
//!
//! Commands: OpenThread, Reply, ResolveThread, ReopenThread.

use pernix_model::{ActorRef, CommandKind, Item, RuleError, Thread};

use crate::board::{Board, Ctx, Stamp};
use crate::roles::By;

/// Checked plan for this module's commands. Task 4 gives it variants.
pub enum Plan {}

/// Checks one of this module's commands against `item` without mutating it.
pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    let _ = (item, kind, by, ctx);
    todo!("task 4")
}

/// Applies a checked plan. Infallible: no `?`, no early return (design D1).
pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    let _ = (item, plan, kind, st);
}

/// Whose turn a thread is (R14.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Nobody,
    Human,
    Agents,
}

/// The last non-system post decides: H with `needs_reply` -> agents, an agent with
/// `needs_reply` -> the human, `needs_reply` false -> nobody.
pub fn turn(thread: &Thread) -> Turn {
    match thread
        .posts
        .iter()
        .rev()
        .find(|p| p.author != ActorRef::System)
    {
        Some(p) if p.needs_reply && p.author == ActorRef::Human => Turn::Agents,
        Some(p) if p.needs_reply => Turn::Human,
        _ => Turn::Nobody,
    }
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
            })
        };
        let (h, a, s) = (ActorRef::Human, ActorRef::Agent(0), ActorRef::System);
        assert_eq!(t(vec![]), Turn::Nobody);
        assert_eq!(t(vec![post(h, true)]), Turn::Agents);
        assert_eq!(t(vec![post(a, true)]), Turn::Human);
        assert_eq!(t(vec![post(a, false)]), Turn::Nobody);
        assert_eq!(t(vec![post(h, true), post(s, false)]), Turn::Agents);
        assert_eq!(t(vec![post(a, true), post(s, true)]), Turn::Human);
    }
}
