//! Pernix domain model: ids, items, statuses, commands, events, errors and flags (the wire vocabulary).
//!
//! Pure value types. No I/O, no clock, no RNG. Third-party normal dependencies: `serde`
//! (wire DTOs, P1 D1, P5), `serde_json` (expert marks) and `sha2` (own-model names).

#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)
)]

/// `TS` for a type with a hand-written serde impl: same TS as `$as`, the serde wire form.
macro_rules! ts_as {
    ([$($g:tt)*] $ty:ty => $as:ty) => {
        #[cfg(feature = "ts")]
        impl<$($g)*> ts_rs::TS for $ty {
            type WithoutGenerics = Self;
            type OptionInnerType = Self;
            fn name(cfg: &ts_rs::Config) -> String {
                <$as as ts_rs::TS>::name(cfg)
            }
            fn inline(cfg: &ts_rs::Config) -> String {
                <$as as ts_rs::TS>::inline(cfg)
            }
            fn visit_generics(v: &mut impl ts_rs::TypeVisitor)
            where
                Self: 'static,
            {
                <$as as ts_rs::TS>::visit_generics(v);
            }
        }
    };
    ($ty:ty => $as:ty) => {
        $crate::ts_as!([] $ty => $as);
    };
}
pub(crate) use ts_as;

pub mod actor;
pub mod assignment;
pub mod attachment;
pub mod chat;
pub mod command;
pub mod consult;
pub mod dag;
pub mod docs;
pub mod error;
pub mod expert;
pub mod expert_assign;
pub mod expert_mark;
pub mod expert_run;
pub mod flag;
pub mod history;
pub mod id;
pub mod item;
pub mod line_text;
pub mod message;
pub mod models;
pub mod note;
pub mod own_model;
pub mod pr;
pub mod project;
pub mod qa;
pub mod review;
pub mod role_agent;
pub mod shell;
pub mod status;
pub mod text;
pub mod thread;
pub mod time;
pub mod toml;
pub mod wire;

pub use actor::{Actor, ActorRef, AgentActor, Role, RoleSet};
pub use assignment::{AssignmentEnd, AssignmentRecord, EndReason, Pause, WorktreeFate};
pub use attachment::{Attachment, AttachmentKind, FILE_MAX, IMAGE_MAX, MediaType, Origin};
pub use chat::{
    AgentFile, Author, ChatAnswer, ChatChange, ChatEntry, ChatEvent, ChatFile, ChatHead, ChatNote,
    ChatQuestion, ChatRefusal, ChatReply, ChatSource, ChatView, EntryFile, HelpAgent, HelpEvent,
    HelpState, HelpView, Hit, HitWhere, NoAnswerReason, ReplySource, SentFile, Taken, Turn,
    TurnFile, TurnState,
};
pub use command::{
    AssignmentStart, Command, CommandKind, CreateItem, EffortEdit, MoveArgs, NewAttachment,
    NewDependency, NewPost, RestartArgs, StartArgs, StartAssignee,
};
pub use consult::{
    ConsultFile, ConsultLine, ConsultPost, ExpertRef, FailReason, GitFile, GitSnapshot,
    ORCA_ANSWER_CAP, QUESTION_MAX, TurnOutcome,
};
pub use dag::{
    Coord, Dag, DagChange, DagCommand, DagCoord, DagRefusal, DagVerdict, IssueLevel,
    MaterializeResult, Pick, Round, TaskIssue, VerifyMode, parse_coord,
};
pub use docs::{Approval, Approver, DocGate, DocKind, DocSet, DocState, Via};
pub use error::{
    Action, AiHelpRefusal, ConsultRefusal, Field, ImageReject, IndependenceRole, MessageRefusal,
    OwnModelRefusal, Pre, PreFailure, PreSet, PreconditionReport, RowId, RuleError,
};
pub use expert::{EXPERT_AGENTS, ExpertDef, ExpertName, PERSONA_MAX, same_name};
pub use expert_assign::{
    AssignedExpert, ExpertAsked, ExpertAssignLine, ExpertAssignPost, ExpertChoice, ExpertRowState,
    ItemExperts, ItemPart, MissingExpert, MissingExperts, SuggestReason, SuggestedExpert,
};
pub use expert_mark::{ExpertMark, mark_of};
pub use flag::{
    DispatchHealth, Flag, FlagKind, FlagReason, FlagSet, Liveness, Observations, SealCheck,
};
pub use history::{
    AgentModelChange, Channel, Event, History, HistoryError, LwwLoss, Nudge, NudgeTo, NudgeWhy, Op,
    OpenStep, OverrideOf, StartBlockedLine, StartBlockedOp, WaitEnd,
};
pub use id::{
    AttachmentId, ConsultId, Id, IdError, ItemId, MessageId, NoteId, PostId, ProjectEventId,
    SubmissionId, ThreadId,
};
pub use item::{
    Assignee, Dependency, Effort, Item, OtherEffort, Outcome, SpikeAccept, SpikeState,
    StartRequest, Until,
};
pub use message::{
    Message, MessageAnswer, MessageAsk, MessageImage, MessageKind, MessageResult, MessageState,
};
pub use note::{LineRange, Note, Submission};
pub use pr::{Check, CheckState, Ci, MergeRefusal, MergeRequest, PrState, PrVerdict, RedCause};
pub use project::{ContextTarget, NOTES_MAX, ProjectEvent, ProjectOp, RulingSource};
pub use qa::{CaseOutcome, CaseResult, CaseReview, FailClass, QaPhase, QaState, RunReport, Waiver};
pub use review::{ReviewRound, ReviewState, Verdict};
pub use role_agent::{
    AI_HELP_AGENTS, AgentRole, AiHelpSet, HELP_CHAT_AGENTS, OnceAgent, RoleAgent, RoleAgentChange,
    RoleAgentLevel, RoleAgentSet, RoleAgentView,
};
pub use status::{Category, ItemType, Priority, Size, Skips, Stage, Status, StatusSet};
pub use text::{
    AgentName, ContentHash, DispatchId, GitSha, Handle, IdemKey, InlineStr, MachineName, ModelName,
    ProjectKey, RepoKey, TaskId, TextError, TextField,
};
pub use thread::{Post, Thread, ThreadState};
pub use time::Millis;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-model");
    }

    /// Reported in review; `Event`, `Flag`, `PreconditionReport`, `RuleError` are bounded in their modules.
    #[test]
    fn sizes() {
        for (name, size) in [
            ("Item", size_of::<Item>()),
            ("Event", size_of::<Event>()),
            ("Command", size_of::<Command>()),
            ("RuleError", size_of::<RuleError>()),
        ] {
            println!("size_of {name} = {size}");
        }
    }
}
