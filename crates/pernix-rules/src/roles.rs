//! Actor to `RoleSet` on an item (R4), and the per-item actor intern table (design D6).

use pernix_model::{Actor, ActorRef, AgentActor, Assignee, Handle, Item, Role, RoleSet};

/// The acting actor as handlers see it.
#[allow(dead_code)] // `actor` and `aref` are read by the task 4-6 handlers
#[derive(Clone, Copy, Debug)]
pub struct By<'a> {
    pub actor: &'a Actor,
    pub roles: RoleSet,
    /// The actor's existing ref on the item. None for an agent that has not acted on it yet.
    pub aref: Option<ActorRef>,
}

impl<'a> By<'a> {
    pub fn new(item: &Item, actor: &'a Actor) -> Self {
        Self {
            actor,
            roles: roles(item, actor),
            aref: find_ref(item, actor),
        }
    }
}

const HUMAN: RoleSet = RoleSet::of(Role::H).with(Role::FM);

/// Roles of `actor` on `item`. H also holds FM (R4.3). AS = agent whose handle is the
/// current assignee, so a human assignee blocks agent AS moves (R4.5). RV = reviewer of
/// the current round. QA = recorder of the case review or of the current run.
pub fn roles(item: &Item, actor: &Actor) -> RoleSet {
    let a = match actor {
        Actor::Human => return HUMAN,
        Actor::System => return RoleSet::of(Role::SYS),
        Actor::Agent(a) => a,
    };
    let is = |r: Option<ActorRef>| r.and_then(|r| handle_of(item, r)) == Some(a.handle);
    let mut set = RoleSet::of(Role::AG);
    if a.foreman {
        set = set.with(Role::FM);
    }
    if let Assignee::Agent(i) = item.assignee
        && is(Some(ActorRef::Agent(i)))
    {
        set = set.with(Role::AS);
    }
    if is(item.review.rounds.last().and_then(|r| r.reviewer)) {
        set = set.with(Role::RV);
    }
    if is(item.qa.case_review.map(|(by, _)| by)) || is(item.qa.runs.last().map(|r| r.by)) {
        set = set.with(Role::QA);
    }
    set
}

/// Roles at creation, before any item exists.
pub fn creation_roles(actor: &Actor) -> RoleSet {
    match actor {
        Actor::Human => HUMAN,
        Actor::System => RoleSet::of(Role::SYS),
        Actor::Agent(a) if a.foreman => RoleSet::of(Role::AG).with(Role::FM),
        Actor::Agent(_) => RoleSet::of(Role::AG),
    }
}

/// The role named in `ActorNotAllowed`: the most specific one held.
pub fn primary(roles: RoleSet) -> Role {
    [Role::H, Role::SYS, Role::FM, Role::AS, Role::RV, Role::QA]
        .into_iter()
        .find(|r| roles.contains(*r))
        .unwrap_or(Role::AG)
}

pub fn handle_of(item: &Item, r: ActorRef) -> Option<Handle> {
    match r {
        ActorRef::Agent(i) => item.actors.get(usize::from(i)).map(|a| a.handle),
        ActorRef::Human | ActorRef::System => None,
    }
}

/// Existing ref of `actor` on `item`, without interning.
pub fn find_ref(item: &Item, actor: &Actor) -> Option<ActorRef> {
    match actor {
        Actor::Human => Some(ActorRef::Human),
        Actor::System => Some(ActorRef::System),
        Actor::Agent(a) => item
            .actors
            .iter()
            .position(|x| x == a)
            .and_then(|i| u16::try_from(i).ok())
            .map(ActorRef::Agent),
    }
}

/// Ref of `actor`, appending an agent to `item.actors` on first use.
pub fn intern(item: &mut Item, actor: &Actor) -> ActorRef {
    match actor {
        Actor::Human => ActorRef::Human,
        Actor::System => ActorRef::System,
        Actor::Agent(a) => ActorRef::Agent(intern_agent(item, a)),
    }
}

/// shortcut: an item with more than 65 535 distinct agents aliases the last index; upgrade the index type if that ever happens.
pub fn intern_agent(item: &mut Item, a: &AgentActor) -> u16 {
    let i = item.actors.iter().position(|x| x == a).unwrap_or_else(|| {
        item.actors.push(*a);
        item.actors.len() - 1
    });
    u16::try_from(i).unwrap_or(u16::MAX)
}
