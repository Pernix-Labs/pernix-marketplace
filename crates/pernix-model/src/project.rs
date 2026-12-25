//! Project store events (project-store D2, D8): one append-only line per change.

use serde::{Deserialize, Serialize};

use crate::actor::Actor;
use crate::id::{ItemId, ProjectEventId};
use crate::text::{IdemKey, ProjectKey};
use crate::time::Millis;

/// One stored project event. Entity id = id of its adding event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectEvent {
    pub id: ProjectEventId,
    pub k: IdemKey,
    pub at: Millis,
    pub by: Actor,
    pub project: ProjectKey,
    pub op: ProjectOp,
    /// Migrate source, e.g. `plan.md:7-41`.
    pub origin: Option<Box<str>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectOp {
    Charter {
        v: u32,
        /// Rev this save was edited from.
        base: Option<ProjectEventId>,
        /// Conflicting revs this save settles (D4).
        resolves: Box<[ProjectEventId]>,
        text: Box<str>,
    },
    Ruling {
        quote: Box<str>,
        given: Millis,
        source: RulingSource,
        item: Option<ItemId>,
    },
    Retire {
        ruling: ProjectEventId,
    },
    Context {
        target: ContextTarget,
        why: Box<str>,
    },
    Remove {
        context: ProjectEventId,
    },
    /// Project-level agent of a role; `entry` None unsets it (it_59e90fcbf6).
    RoleAgent {
        role: crate::role_agent::AgentRole,
        entry: Option<crate::role_agent::RoleAgent>,
        quote: Option<Box<str>>,
    },
    /// Expert change (experts D4): `expert` None adds; Some with `def` edits; Some without removes.
    /// Stored in `experts.jsonl`, never in `events.jsonl` (D10).
    Expert {
        expert: Option<ProjectEventId>,
        def: Option<crate::expert::ExpertDef>,
        /// A removal's reason; an add or edit carries its own in `def`.
        reason: Option<Box<str>>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextTarget {
    Path(Box<str>),
    Link(Box<str>),
    /// Practical note; the entry's `why` is its title.
    Note {
        text: Box<str>,
        /// Label of the one machine the note holds for.
        machine: Option<Box<str>>,
        /// Note this one changes; the fold removes it.
        replaces: Option<ProjectEventId>,
    },
}

/// Most active notes per project, so the notes stay short.
pub const NOTES_MAX: usize = 30;

/// Where the human gave a ruling. Wire text is inline in TS (D8), so no `TS` derive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RulingSource {
    Ui,
    Thread,
    Verbal,
    Migrated,
}
