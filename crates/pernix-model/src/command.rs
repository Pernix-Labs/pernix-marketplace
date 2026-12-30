//! Typed commands (R19). Payloads are owned `Box<str>` / `Box<[T]>` so commit moves them in (design D3).
//! The idempotency fingerprint is written field by field in `pernix-rules` (never `derive(Hash)`).

use serde::{Deserialize, Serialize};

use crate::actor::AgentActor;
use crate::assignment::{EndReason, WorktreeFate};
use crate::attachment::MediaType;
use crate::dag::DagCommand;
use crate::docs::{DocKind, DocSet, Via};
use crate::history::{Nudge, WaitEnd};
use crate::id::{AttachmentId, ItemId, NoteId, ThreadId};
use crate::item::{Effort, Until};
use crate::note::LineRange;
use crate::pr::{Check, Ci, PrVerdict};
use crate::qa::{CaseResult, Waiver};
use crate::review::Verdict;
use crate::role_agent::{AgentRole, RoleAgent};
use crate::status::{Category, ItemType, Priority, Size, Skips, Status};
use crate::text::{
    AgentName, ContentHash, DispatchId, GitSha, IdemKey, ModelName, ProjectKey, RepoKey, TaskId,
};
use crate::time::Millis;

/// A command on an existing item. Every command carries an idempotency key (R19.3).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub key: IdemKey,
    pub kind: CommandKind,
}

/// Item creation, rows T1/T2.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateItem {
    #[serde(rename = "type")]
    pub ty: ItemType,
    /// Draft (T1) or Planned (T2).
    pub status: Status,
    pub title: Box<str>,
    pub description: Box<str>,
    pub project: ProjectKey,
    pub repo: RepoKey,
    pub agent: Option<AgentName>,
    pub model: Option<ModelName>,
    pub effort: Option<Effort>,
    /// None = Use default on a Spec (auto-approve-default R1.1); ignored on a Task or Spike.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub auto_approve: Option<DocSet>,
    // Absent or null = Use default (auto-merge-default R1.1).
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub auto_merge: Option<bool>,
    pub relates_to: Box<[ItemId]>,
    /// Human quote when FM creates in Planned (T2).
    pub quote: Option<Box<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub deps: Option<Box<[NewDependency]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub skips: Option<Skips>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub skips_reason: Option<Box<str>>,
    /// Task only. Absent or null = QA need undeclared.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub needs_qa: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub priority: Option<Priority>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub size: Option<Size>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub category: Option<Category>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewDependency {
    pub target: ItemId,
    pub until: Until,
}

/// The effort an agent and model edit sets with them; absent keeps the stored one.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EffortEdit {
    Set(Effort),
    /// `--effort none`.
    Clear,
}

impl EffortEdit {
    /// The effort after an edit, given the stored one.
    pub fn resolve(edit: Option<Self>, stored: Option<Effort>) -> Option<Effort> {
        match edit {
            None => stored,
            Some(Self::Set(e)) => Some(e),
            Some(Self::Clear) => None,
        }
    }
}

/// One variant per command in design "Command actors", plus moves.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum CommandKind {
    Move(MoveArgs),
    Start(StartArgs),
    /// Lifts a held round cap (R5.5).
    Override {
        reason: Box<str>,
    },
    EditTitle {
        title: Box<str>,
    },
    EditDescription {
        description: Box<str>,
    },
    EditAgentModel {
        agent: Option<AgentName>,
        model: Option<ModelName>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        effort: Option<EffortEdit>,
    },
    EditEffort {
        effort: Option<Effort>,
    },
    EditType {
        #[serde(rename = "type")]
        ty: ItemType,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        size: Option<Size>,
    },
    AddDependency {
        target: ItemId,
        until: Until,
    },
    RemoveDependency {
        target: ItemId,
    },
    SetSkips {
        skips: Skips,
        reason: Box<str>,
    },
    // `None` = Use default. `null` accepted, a missing `set` refused (R1.8).
    SetAutoApprove {
        #[serde(deserialize_with = "Option::deserialize")]
        set: Option<DocSet>,
    },
    // `None` = Use default. `null` accepted, a missing `on` refused (review F4).
    SetAutoMerge {
        #[serde(deserialize_with = "Option::deserialize")]
        on: Option<bool>,
    },
    GrantMerge,
    RevokeMerge,
    AddAttachment(NewAttachment),
    UploadDoc {
        doc: DocKind,
        file: NewAttachment,
        /// Test-cases ids parsed from `file` by the engine; a client value is overwritten.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        cases: Option<Box<[Box<str>]>>,
    },
    SubmitDoc {
        doc: DocKind,
    },
    ApproveDoc {
        doc: DocKind,
        /// Hash reviewed (R8.5).
        hash: ContentHash,
        via: Via,
        quote: Option<Box<str>>,
    },
    /// `target` None: a note on the item description.
    AddNote {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        target: Option<AttachmentId>,
        lines: LineRange,
        body: Box<str>,
        /// The marked words; on the description the daemon fills the lines' text when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        quote: Option<Box<str>>,
    },
    EditNote {
        note: NoteId,
        body: Box<str>,
    },
    DeleteNote {
        note: NoteId,
    },
    /// Sends the actor's draft notes on `target` (R16.5), or only `note`; `target` None = the description.
    RequestChanges {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        target: Option<AttachmentId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        note: Option<NoteId>,
    },
    OpenThread(NewPost),
    Reply {
        thread: ThreadId,
        post: NewPost,
    },
    ResolveThread {
        thread: ThreadId,
        note: Option<Box<str>>,
    },
    ReopenThread {
        thread: ThreadId,
    },
    RecordBranch {
        branch: Box<str>,
    },
    RecordPush {
        sha: GitSha,
    },
    RecordReview {
        report: NewAttachment,
        verdict: Verdict,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        findings: Option<u16>,
        /// The head the reviewer read; must be the open round's `to` (R4-7). Optional on the
        /// wire (R7.1); the rules refuse a record without it (`HeadRequired`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        head: Option<GitSha>,
    },
    RecordRun {
        report: NewAttachment,
        head: GitSha,
        cases: Box<[CaseResult]>,
    },
    WaiveCase {
        /// Index into `QaState.runs`.
        run: u16,
        case: Box<str>,
        waiver: Waiver,
    },
    RecordCi {
        head: GitSha,
        ci: Ci,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        checks: Option<Box<[Check]>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        run_url: Option<Box<str>>,
    },
    RecordConflict {
        conflict: bool,
    },
    RecordMerged {
        sha: GitSha,
    },
    RecordVerdict {
        verdict: PrVerdict,
    },
    /// One fate per assignment record without one, in record order (R11.7, AM10).
    RecordCleanup {
        fates: Box<[WorktreeFate]>,
    },
    EndAssignment {
        reason: EndReason,
        cause: Option<Box<str>>,
    },
    Pause {
        sha: Option<GitSha>,
        note: Option<Box<str>>,
    },
    Resume,
    RecordRuling {
        quote: Box<str>,
    },
    RequestStart,
    CancelStartRequest {
        reason: Option<Box<str>>,
    },
    /// Ends the open record `failed` with `cause` and records a new one; status unchanged (Q7 b1).
    Restart(RestartArgs),
    // Spec DAG command. TS carries only `override` (project-store D11).
    Dag(Box<DagCommand>),
    /// A later dispatch for the item (a follow-up to a finished worker): ends the open record
    /// `superseded`, if any, and opens one. From FM its terminal becomes the assignee, unless the
    /// human or the caller itself is; the status is unchanged (E5).
    RecordDispatch(AssignmentStart),
    /// The item's open PR, recorded before the move to PR (E8).
    RecordPr {
        number: u32,
    },
    /// AS or FM asks the daemon to merge when ready (R8.2).
    RequestMerge,
    /// SYS: GitHub refused the daemon's merge of `head` (R8.7).
    RecordMergeRefused {
        head: GitSha,
        message: Box<str>,
    },
    /// Task QA declaration: sets `needs_qa` and the QA skip bit.
    DeclareQa {
        needs: bool,
    },
    RecordSpikeReport {
        report: NewAttachment,
    },
    /// `no_follow_up` is the reason no follow-up item is created.
    AcceptSpike {
        no_follow_up: Option<Box<str>>,
    },
    /// Item-level agent of a role; `entry` None unsets it. The Coordinator's is the item's
    /// agent, model and effort. `quote`: the human's words, needed to change a human-set entry.
    /// `once`: history of a `pernix role start` with its own agent; the item's entry stays.
    SetRoleAgent {
        role: AgentRole,
        entry: Option<RoleAgent>,
        quote: Option<Box<str>>,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        once: bool,
    },
    EditPriority {
        priority: Priority,
        /// The human's words; needed to change a human-set priority (R2.3).
        quote: Option<Box<str>>,
    },
    EditSize {
        size: Size,
    },
    EditCategory {
        category: Category,
    },
    /// Written by the CI loop when the linked PR closes unmerged (`true`) or opens again (`false`).
    RecordClosed {
        closed: bool,
    },
    /// The coordinator records what he waits for (quiet-items R5.1). `what` `foreman` is the
    /// foreman, anything else is his own words.
    Wait {
        what: Box<str>,
        until: Millis,
    },
    /// Pernix only: a wake-up or a message to the foreman (quiet-items C3).
    RecordNudge(Nudge),
    /// Pernix only: a wait ended before its time (quiet-items R5.13).
    RecordWaitEnd {
        #[cfg_attr(feature = "ts", ts(inline))]
        why: WaitEnd,
    },
    /// The coordinator answers an open doc decision (R7.4). `fits` false is "it matters".
    DecideDoc {
        doc: DocKind,
        fits: bool,
        reason: Box<str>,
    },
}

/// Status move. Optional inputs per row (design `Inputs`).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveArgs {
    pub to: Status,
    pub reason: Option<Box<str>>,
    pub quote: Option<Box<str>>,
    pub superseded_by: Option<ItemId>,
    /// PR number when the move enters PR (R11.1).
    pub pr: Option<u32>,
}

/// T4/T5 start.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartArgs {
    pub assignee: StartAssignee,
    /// Reason for overriding `CapacityFull` (R5.9).
    pub capacity_override: Option<Box<str>>,
    /// The human's words for a start the foreman makes for the human (R12.2), kept in history.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub quote: Option<Box<str>>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StartAssignee {
    Agent(AssignmentStart),
    Human,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestartArgs {
    pub cause: Box<str>,
    pub start: AssignmentStart,
}

/// Assignment record input (R12.1). Start time is `Ctx.now`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentStart {
    pub dispatch: DispatchId,
    pub task: TaskId,
    pub worktree: Box<str>,
    pub actor: AgentActor,
    /// Agent chosen for this start only, recorded in history (it_59e90fcbf6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub once: Option<Box<crate::role_agent::OnceAgent>>,
}

/// Attachment metadata from the caller. Rules mint the id and set kind, origin, by, at.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAttachment {
    pub name: Box<str>,
    pub media: MediaType,
    pub size: u64,
    pub hash: ContentHash,
    pub lines: Option<u32>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPost {
    pub body: Box<str>,
    pub needs_reply: bool,
    pub images: Box<[NewAttachment]>,
    pub cites: Box<[ItemId]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub title: Option<Box<str>>,
}
