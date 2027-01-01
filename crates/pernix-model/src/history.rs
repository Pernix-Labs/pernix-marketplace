//! Append-only item history (R17). Append-only holds by type: no remove, truncate or `&mut` access.

use serde::{Deserialize, Serialize};

use crate::actor::ActorRef;
use crate::assignment::EndReason;
use crate::dag::DagChange;
use crate::docs::{Approval, DocKind, DocSet, DocState};
use crate::error::Field;
use crate::expert_assign::{ItemPart, MissingExpert};
use crate::id::{AttachmentId, NoteId, PostId, ProjectEventId, SubmissionId, ThreadId};
use crate::item::{Assignee, Dependency, Effort, Outcome, SpikeAccept};
use crate::note::Note;
use crate::pr::{Check, Ci, MergeRefusal, PrVerdict};
use crate::qa::Waiver;
use crate::review::Verdict;
use crate::status::{Category, ItemType, Priority, Size, Skips, Stage, Status};
use crate::text::{AgentName, DispatchId, GitSha, Handle, IdemKey, MachineName, ModelName};
use crate::time::Millis;
use crate::wire::{WaitKind, WaitRole};

/// How the actor reached the daemon (P5 R4.12). `System` = store-made events. 1 B.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum Channel {
    Ui,
    CliHuman,
    CliTerminal,
    System,
    /// History written before P5 (no channel recorded).
    Unknown,
}

/// One accepted mutation. `key` and `fingerprint` identify the command (design D9).
/// `channel` is not part of the fingerprint, so a retry from another channel replays (P5 DE7).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// Per-clone position derived from file order at load (1, 2, 3, ...); never an identity and never persisted. Key on the idempotency key and group index instead (P3 D17).
    pub seq: u32,
    pub at: Millis,
    pub actor: ActorRef,
    pub channel: Channel,
    pub key: IdemKey,
    pub fingerprint: u64,
    pub op: Op,
}

/// One variant per command effect (R17.3). Edits carry `from` and `to`. Added
/// records are referenced by id or index into the item; removed data moves in.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Op {
    Created {
        status: Status,
        quote: Option<Box<str>>,
    },
    Status {
        from: Status,
        to: Status,
        reason: Option<Box<str>>,
        quote: Option<Box<str>>,
    },
    Outcome(Outcome),
    Assignee {
        from: Assignee,
        to: Assignee,
    },
    Title {
        from: Box<str>,
        to: Box<str>,
    },
    Description {
        from: Box<str>,
        to: Box<str>,
    },
    /// Boxed: two `(agent, model)` pairs would push `Event` past 128 B.
    AgentModel(Box<AgentModelChange>),
    Effort {
        from: Option<Effort>,
        to: Option<Effort>,
    },
    /// `docs` holds the Spec docs a change to Task or Spike drops (R2.2).
    Type {
        from: ItemType,
        to: ItemType,
        docs: Option<Box<[DocState; 4]>>,
    },
    DependencyAdded(Dependency),
    DependencyRemoved(Dependency),
    Skips {
        from: Skips,
        to: Skips,
        reason: Box<str>,
    },
    // `None` = Use default.
    AutoApprove {
        from: Option<DocSet>,
        to: Option<DocSet>,
    },
    // `None` = Use default.
    AutoMerge {
        from: Option<bool>,
        to: Option<bool>,
    },
    MergeGranted,
    MergeRevoked,
    AttachmentAdded(AttachmentId),
    DocUploaded {
        doc: DocKind,
        attachment: AttachmentId,
    },
    DocSubmitted(DocKind),
    DocApproved {
        doc: DocKind,
        approval: Box<Approval>,
    },
    /// Approval moved to history by a new version or request changes (R8.4, D7).
    DocReset {
        doc: DocKind,
        previous: Box<Approval>,
    },
    /// `doc` is Some when the target is a Spec doc (R8.9).
    ChangesRequested {
        submission: SubmissionId,
        doc: Option<DocKind>,
    },
    NoteAdded(NoteId),
    NoteEdited {
        note: NoteId,
        from: Box<str>,
        to: Box<str>,
    },
    NoteDeleted(Box<Note>),
    ThreadOpened {
        thread: ThreadId,
        post: PostId,
    },
    Post {
        thread: ThreadId,
        post: PostId,
    },
    ThreadResolved {
        thread: ThreadId,
        note: Option<Box<str>>,
    },
    ThreadReopened(ThreadId),
    /// Index into `Item.assignments`.
    AssignmentStarted {
        index: u16,
    },
    AssignmentEnded {
        index: u16,
        reason: EndReason,
    },
    Paused {
        index: u16,
        sha: Option<GitSha>,
        note: Option<Box<str>>,
    },
    Resumed {
        index: u16,
    },
    Branch {
        from: Option<Box<str>>,
        to: Box<str>,
    },
    Push(GitSha),
    ReviewOpened {
        round: u16,
    },
    ReviewReport {
        round: u16,
        verdict: Verdict,
    },
    /// `paths` are the case files the attachment lists (R10.2).
    QaCases {
        attachment: AttachmentId,
        paths: Box<[Box<str>]>,
    },
    QaCaseReview(Verdict),
    /// Index into `QaState.runs`.
    QaRun {
        index: u16,
    },
    /// `previous` is the waiver this one replaced.
    Waiver {
        run: u16,
        case: u16,
        previous: Option<Box<Waiver>>,
    },
    PrOpened {
        number: u32,
        head: GitSha,
    },
    /// `checks`/`run_url` are thin boxes so `Event` stays <= 128 bytes; same JSON and TS.
    #[allow(clippy::box_collection)]
    PrCi {
        head: GitSha,
        ci: Ci,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        checks: Option<Box<Vec<Check>>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        run_url: Option<Box<String>>,
    },
    PrConflict(bool),
    PrVerdict(PrVerdict),
    Merged(GitSha),
    Cleanup,
    Override {
        of: OverrideOf,
        reason: Box<str>,
    },
    Ruling {
        quote: Box<str>,
    },
    /// A store merge resolved two edits of one item by last writer wins (P3 D8).
    Lww(Box<LwwLoss>),
    StartRequested {
        agent: AgentName,
        model: ModelName,
        #[serde(default)]
        restart: bool,
    },
    StartRequestCancelled {
        reason: Option<Box<str>>,
    },
    /// Spec DAG change (spec-engine D6).
    Dag(Box<DagChange>),
    MergeRequested,
    MergeRefused(Box<MergeRefusal>),
    /// Task QA declaration; `from` None = undeclared.
    QaDeclared {
        from: Option<bool>,
        to: bool,
    },
    SpikeReport(AttachmentId),
    /// Boxed so `Event` stays <= 128 B.
    SpikeAccepted(Box<SpikeAccept>),
    /// Agent of a role on this item, or for one start (it_59e90fcbf6). Boxed: <= 128 B.
    RoleAgent(Box<crate::role_agent::RoleAgentChange>),
    Priority {
        from: Option<Priority>,
        to: Priority,
        quote: Option<Box<str>>,
    },
    Size {
        from: Option<Size>,
        to: Size,
    },
    Category {
        from: Option<Category>,
        to: Category,
    },
    /// The linked PR closed without a merge (`true`) or open again (`false`). Written by the
    /// CI loop only; no command or view names it (it_a420aa4cb8).
    PrClosed(bool),
    /// An approved or waiting doc whose earlier doc changed (R7.1, R7.2). `asked` is true when the
    /// doc stays approved and one decision is open; false when it goes back to draft.
    DocOutdated {
        doc: DocKind,
        by: DocKind,
        asked: bool,
    },
    /// The coordinator's answer to a doc decision (R7.4, R7.9). Pushed before a `DocReset` it
    /// causes (R7.8).
    DocDecided {
        doc: DocKind,
        fits: bool,
        reason: Box<str>,
    },
    /// Pernix woke an agent, or told the foreman (quiet-items C3).
    Nudge(Nudge),
    /// The coordinator waits for `what` until `until` (quiet-items R5.1). `again`: the second wait
    /// in a row, the one the foreman is told about (R5.10).
    Waits {
        what: Box<str>,
        until: Millis,
        again: bool,
    },
    /// A wait ended before its time (quiet-items R5.13).
    WaitEnded {
        #[cfg_attr(feature = "ts", ts(inline))]
        why: WaitEnd,
    },
    /// Expert assignment, shown in the item History (it_6ecb454421 D7). Built from
    /// `experts.jsonl` by the item view; the `history.jsonl` writer refuses these four.
    ExpertAssigned {
        expert: ProjectEventId,
        name: Box<str>,
        part: ItemPart,
        // Absent: not required (required-consult D7).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[cfg_attr(feature = "ts", ts(type = "boolean", optional))]
        required: bool,
    },
    /// `from` is the expert the row held before.
    ExpertChanged {
        from: ProjectEventId,
        from_name: Box<str>,
        expert: ProjectEventId,
        name: Box<str>,
        part: ItemPart,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[cfg_attr(feature = "ts", ts(type = "boolean", optional))]
        required: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[cfg_attr(feature = "ts", ts(type = "boolean", optional))]
        was_required: bool,
    },
    ExpertUnassigned {
        expert: ProjectEventId,
        name: Box<str>,
    },
    /// A doc approved while these required experts had no answer (required-consult D7).
    DocApprovedWithout {
        doc: DocKind,
        experts: Vec<MissingExpert>,
    },
    /// A start failed while its agent waited (wait-permission D15). Built from `starts.jsonl` by
    /// the item view; the `history.jsonl` writer refuses it. Boxed: <= 128 B for `Event`.
    StartBlocked(#[cfg_attr(feature = "ts", ts(inline))] Box<StartBlockedOp>),
}

/// One line by Pernix about an item where nobody works or the foreman is late.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Nudge {
    #[cfg_attr(feature = "ts", ts(inline))]
    pub to: NudgeTo,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub why: NudgeWhy,
    pub step: OpenStep,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NudgeTo {
    Coordinator,
    Foreman,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NudgeWhy {
    /// Nobody works: the wake-up (R1.1).
    Quiet,
    /// Still nobody (R1.4).
    AgentStopped,
    /// Nobody works and Pernix can not wake the coordinator (R9.1).
    CannotWake,
    /// A foreman step is open for too long (R6.1).
    Late,
    /// The coordinator's wait ended (R3.1).
    WaitEnded,
}

/// Why a wait ended early (R5.8).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WaitEnd {
    LaterTurn,
    NewCoordinator,
}

/// What has to be done next on an item. `Display` is its text in watch lines: no free text.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpenStep {
    // Coordinator.
    DecideDoc(DocKind),
    WriteDoc(DocKind),
    SubmitDoc(DocKind),
    ReworkDoc(DocKind),
    StartWork,
    Implement,
    StartReview,
    FixReview,
    StartQa,
    FixCases,
    FixConflict,
    FixCi,
    RequestMerge,
    WriteReport,
    // Foreman.
    ApproveDoc(DocKind),
    Verdict,
    RoundCap(Stage),
    DagCap,
    QaEnv,
    AcceptReport,
    StartAgent,
    Answer,
    Close,
    /// An item this one waits for was abandoned (ruling Q1).
    AbandonedDependency,
}

impl core::fmt::Display for OpenStep {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::DecideDoc(d) => return write!(f, "decide whether {} still fits", d.name()),
            Self::WriteDoc(d) => return write!(f, "write {}", d.name()),
            Self::SubmitDoc(d) => return write!(f, "submit {}", d.name()),
            Self::ReworkDoc(d) => return write!(f, "rework {}", d.name()),
            Self::ApproveDoc(d) => return write!(f, "approve {}", d.name()),
            Self::StartWork => "move to In Progress",
            Self::Implement => "finish the implementation",
            Self::StartReview => "start the review",
            Self::FixReview => "fix the review findings",
            Self::StartQa => "start the QA run",
            Self::FixCases => "fix the failed cases",
            Self::FixConflict => "fix the merge conflict",
            Self::FixCi => "fix CI",
            Self::RequestMerge => "request the merge",
            Self::WriteReport => "write the report",
            Self::Verdict => "give the PR verdict",
            Self::RoundCap(Stage::CodeReview) => "decide on one more review round",
            Self::RoundCap(_) => "decide on one more QA round",
            Self::DagCap => "decide on the escalated task",
            Self::QaEnv => "decide on the failed QA environment",
            Self::AcceptReport => "accept the report",
            Self::StartAgent => "start the agent",
            Self::Answer => "answer the coordinator",
            Self::Close => "close the item",
            Self::AbandonedDependency => "remove or replace the abandoned dependency",
        })
    }
}

/// Payload of `Op::StartBlocked` (wait-permission D15). Same JSON as the fields of the variant.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartBlockedOp {
    pub role: WaitRole,
    pub agent: AgentName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub dispatch: Option<DispatchId>,
    pub reason: Box<str>,
    pub kind: WaitKind,
    pub terminal: Handle,
}

/// One line of `items/<id>/starts.jsonl` (wait-permission D14): a start that failed while its
/// agent waited. `key` is `sb-` plus 16 hex of `fnv(item, dispatch)`, else of `fnv(item, lease
/// token)` for a line without a dispatch, so a repeat writes nothing.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartBlockedLine {
    pub key: IdemKey,
    pub at: Millis,
    pub role: WaitRole,
    pub agent: AgentName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub dispatch: Option<DispatchId>,
    pub reason: Box<str>,
    pub kind: WaitKind,
    pub terminal: Handle,
}

/// The losing side of a last-writer-wins merge, kept verbatim (P3 D8).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LwwLoss {
    pub won_at: Millis,
    pub lost_at: Millis,
    pub item_md: Box<str>,
    pub state: Box<str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub fields: Option<Box<[Field]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub won_on: Option<MachineName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub lost_on: Option<MachineName>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentModelChange {
    pub from: (Option<AgentName>, Option<ModelName>),
    pub to: (Option<AgentName>, Option<ModelName>),
}

/// What an override lifted.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OverrideOf {
    RoundCap(Stage),
    Capacity,
}

/// Persisted history failed `seq` continuity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryError {
    /// The first event's `seq` is not 1.
    BadStart { found: u32 },
    /// `seq` did not go up by 1.
    Gap { expected: u32, found: u32 },
}

/// Append-only event list, `seq` = 1, 2, 3, ...
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History(Vec<Event>);

impl History {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// Appends with `seq = last + 1` (first = 1) and returns that `seq`.
    pub fn append(
        &mut self,
        at: Millis,
        actor: ActorRef,
        channel: Channel,
        key: IdemKey,
        fingerprint: u64,
        op: Op,
    ) -> u32 {
        let seq = self.0.last().map_or(1, |e| e.seq + 1);
        self.0.push(Event {
            seq,
            at,
            actor,
            channel,
            key,
            fingerprint,
            op,
        });
        seq
    }

    pub fn as_slice(&self) -> &[Event] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn reserve(&mut self, additional: usize) {
        self.0.reserve(additional);
    }

    /// Loads stored events, rejecting a non-1 start or a gap.
    pub fn from_persisted(events: Vec<Event>) -> Result<Self, HistoryError> {
        for (expected, e) in (1u32..).zip(&events) {
            if e.seq != expected {
                return Err(if expected == 1 {
                    HistoryError::BadStart { found: e.seq }
                } else {
                    HistoryError::Gap {
                        expected,
                        found: e.seq,
                    }
                });
            }
        }
        Ok(Self(events))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> IdemKey {
        crate::text::parse_idem_key("k1").unwrap()
    }

    fn event(seq: u32) -> Event {
        Event {
            seq,
            at: Millis(0),
            actor: ActorRef::Human,
            channel: Channel::Ui,
            key: key(),
            fingerprint: 0,
            op: Op::Cleanup,
        }
    }

    #[test]
    fn append_numbers_from_one() {
        let mut h = History::new();
        assert!(h.is_empty());
        assert_eq!(
            h.append(
                Millis(1),
                ActorRef::System,
                Channel::System,
                key(),
                7,
                Op::Cleanup
            ),
            1
        );
        assert_eq!(
            h.append(
                Millis(2),
                ActorRef::Human,
                Channel::Ui,
                key(),
                7,
                Op::MergeGranted
            ),
            2
        );
        let seqs: Vec<_> = h.as_slice().iter().map(|e| e.seq).collect();
        assert_eq!(seqs, [1, 2]);
        assert_eq!(h.len(), 2);
    }

    #[test]
    fn from_persisted_checks_continuity() {
        assert_eq!(History::from_persisted(vec![]), Ok(History::new()));
        let ok = History::from_persisted(vec![event(1), event(2), event(3)]).unwrap();
        assert_eq!(ok.len(), 3);
        assert_eq!(
            History::from_persisted(vec![event(2)]),
            Err(HistoryError::BadStart { found: 2 })
        );
        assert_eq!(
            History::from_persisted(vec![event(1), event(3)]),
            Err(HistoryError::Gap {
                expected: 2,
                found: 3
            })
        );
        let mut h = ok;
        assert_eq!(
            h.append(
                Millis(9),
                ActorRef::Human,
                Channel::CliHuman,
                key(),
                0,
                Op::Cleanup
            ),
            4
        );
    }

    #[test]
    fn sizes() {
        assert!(size_of::<Event>() <= 128, "Event {}", size_of::<Event>());
        assert_eq!(size_of::<Channel>(), 1);
    }

    #[test]
    fn channel_kebab() {
        for (c, s) in [
            (Channel::Ui, "\"ui\""),
            (Channel::CliHuman, "\"cli-human\""),
            (Channel::CliTerminal, "\"cli-terminal\""),
            (Channel::System, "\"system\""),
            (Channel::Unknown, "\"unknown\""),
        ] {
            assert_eq!(serde_json::to_string(&c).unwrap(), s);
            assert_eq!(serde_json::from_str::<Channel>(s).unwrap(), c);
        }
    }
}
