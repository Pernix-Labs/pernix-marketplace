//! Typed rule errors and precondition reports (R19.5, design D8, "Error Handling").

use serde::{Deserialize, Serialize};

use core::fmt;

use crate::actor::Role;
use crate::chat::ChatRefusal;
use crate::dag::DagRefusal;
use crate::docs::{DocGate, DocKind};
use crate::id::{AttachmentId, IdError, ItemId, NoteId, ThreadId};
use crate::item::Until;
use crate::own_model::{self, OWN_MODELS};
use crate::role_agent::AI_HELP_AGENTS;
use crate::status::{ItemType, Stage, Status};
use crate::text::{AgentName, DispatchId, GitSha, ModelName, TextError};
use crate::time::Millis;
use crate::wire::ListenRefusal;

/// Every rule failure. Data only; `Display` renders one English line.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum RuleError {
    ItemTerminal,
    InvalidTransition {
        ty: ItemType,
        from: Status,
        to: Status,
    },
    ActorNotAllowed {
        role: Role,
        action: Action,
    },
    HumanOnly {
        action: Action,
    },
    FieldLocked {
        field: Field,
        status: Status,
    },
    Preconditions(PreconditionReport),
    NotIndependent {
        role: IndependenceRole,
    },
    /// Only heap-carrying variant.
    DependencyCycle {
        path: Box<[ItemId]>,
    },
    DocHashMismatch {
        doc: DocKind,
    },
    DocOrder {
        doc: DocKind,
        needs: DocKind,
    },
    ReportExists {
        round: u16,
    },
    CasePathInvalid,
    FailUnclassified,
    WaiverInvalid,
    AssignmentOpen,
    ThreadResolved,
    NoteSent,
    NoNotes,
    LineRangeInvalid,
    NotMarkdown,
    NothingHeld,
    BodyTooLarge {
        limit: u32,
    },
    ImageRejected {
        reason: ImageReject,
    },
    AttachmentTooLarge {
        limit: u32,
    },
    Text(TextError),
    Id(IdError),
    UnknownItem(ItemId),
    UnknownThread(ThreadId),
    UnknownNote(NoteId),
    UnknownAttachment(AttachmentId),
    IdempotencyConflict,
    IdCollision,
    EntropyExhausted,
    /// QA cases on a Spec item before `doc` is approved (R8.12).
    DocNotApproved {
        doc: DocKind,
    },
    /// Stage-bound command outside its stage or without the round/PR state it needs.
    WrongStage {
        action: Action,
        status: Status,
    },
    NoOpenAssignment {
        action: Action,
    },
    /// CI result or review verdict for a head other than the item's or the round's (R11.2, R4-7).
    StaleHead {
        head: GitSha,
    },
    /// Worktree fates are already recorded (R12.5).
    CleanupRecorded,
    /// One fate per assignment record without one (R11.7, AM10).
    FatesMismatch {
        expected: u32,
        got: u32,
    },
    /// No edge to this target (R7.6).
    UnknownDependency(ItemId),
    AlreadyPaused,
    NotPaused,
    /// Merge permission after the PR merged.
    AlreadyMerged {
        action: Action,
    },
    /// Submit or approve in a doc gate that does not allow it (R8).
    DocGateInvalid {
        doc: DocKind,
        gate: DocGate,
    },
    /// Verbal approval without the human's quote (R8.7).
    QuoteRequired,
    /// Auto-approve carries no quote (R8.7).
    QuoteNotAllowed,
    /// Markdown attachment without its line count (R15.3, R16).
    LineCountRequired,
    /// Waiver names a run or case the item does not have (R10.7).
    UnknownCase,
    /// Waiver for a case that passed (R10.7).
    CasePassed,
    /// Spec-only command on a Task or Spike: doc commands, Auto Approve (R2.1).
    SpecOnly {
        action: Action,
    },
    /// `Start` reuses a dispatch id already on the item: the store keys assignments by it.
    DuplicateDispatch {
        dispatch: DispatchId,
    },
    /// Spec DAG refusal (spec-engine "Refusals and exit codes").
    Dag(Box<DagRefusal>),
    /// Task-only command on a Spec or Spike: QA declaration (R4).
    TaskOnly {
        action: Action,
    },
    /// A Task's QA need changes only by declaration, and only a Spike skips every stage (R4.4).
    QaByDeclaration,
    /// Test-cases upload whose text breaks the case id grammar at `line` (1-based, R7.1).
    CasesInvalid {
        line: u32,
    },
    /// QA run names an id not in the approved test cases, names one twice, or misses one (R5.3).
    CaseMismatch {
        case: Box<str>,
    },
    /// Test-cases command on a Spec with QA skipped or a Task without QA (R3.4, R3.5).
    NoTestCases,
    /// Auto Approve or a role start names a doc this item type does not hold (R3.6).
    DocNotAllowed {
        doc: DocKind,
    },
    /// A review verdict without the head it was recorded for (R4-7).
    HeadRequired,
    /// Listen-address add, remove or pair refused (listen-addresses DD7).
    Listen {
        code: ListenRefusal,
    },
    /// An agent acts on a role agent or priority the human set, or on a role agent only the human
    /// sets, without the human's quote (it_59e90fcbf6, it_f18cf41106).
    HumanWordRequired,
    /// A quote with an agent start: the quote is the human's words for the human's start only.
    QuoteOnAgentStart,
    /// Size not allowed for the item type (R1.4, R3.3, R4.2).
    SizeNotAllowed {
        ty: ItemType,
    },
    /// The foreman creates without a category (R3.6).
    CategoryRequired,
    /// A foreman message step the message's state does not allow.
    Message {
        code: MessageRefusal,
    },
    /// An expert write by anyone but the human or the foreman (experts D7, Appendix B).
    ExpertsWho,
    /// A consultation line or expert start the session's state or the caller does not allow
    /// (experts D6a, D9).
    Consult {
        code: ConsultRefusal,
    },
    /// Agents of the project are paused: no start (pause-agents C3). `reason` as stored. Boxed
    /// to keep the enum at 40 bytes.
    ProjectPaused {
        project: Box<str>,
        reason: Option<Box<str>>,
    },
    /// Pause of a project already paused (pause-agents C2). Named apart from the assignment
    /// `AlreadyPaused`.
    ProjectAlreadyPaused {
        project: Box<str>,
    },
    /// Resume of a project not paused (pause-agents C2).
    ProjectNotPaused {
        project: Box<str>,
    },
    /// Assign, change or unassign by anyone but the human or the foreman (it_6ecb454421 R1.6).
    ExpertAssignWho,
    /// The expert is already assigned to the item, on any part (R1.3, R1.7). `name` as stored.
    ExpertAlreadyAssigned {
        name: Box<str>,
    },
    /// The expert is not assigned to the item any more (R1.4, R1.5).
    ExpertNotAssigned {
        name: Box<str>,
    },
    /// The expert was removed from the project (R1.7).
    ExpertRemoved,
    /// The item is Done or Abandoned: its experts can't change (R1.8).
    ExpertItemClosed,
    /// The item has no such part (R1.2).
    PartNotOnItem,
    /// The Form help setting names an agent, model or effort not allowed (assist-agent D6).
    /// Boxed to keep the enum at 40 bytes. Last: unions grow at the end.
    AiHelp {
        code: Box<AiHelpRefusal>,
    },
    /// An own-model name or effort the agent does not take (custom-models D2).
    OwnModel(OwnModelRefusal),
    /// A model token this computer has no name for yet: its dictionary line has not synced
    /// (custom-models D6, R8). `token` as stored.
    ModelNotKnown {
        token: Box<str>,
    },
    /// An earlier doc changed after `doc` was approved, and its decision is open: submit, approve
    /// or move to a working status is refused until `pernix doc decide` answers it (R7.6). `doc`
    /// is the doc with the decision, `by` the doc that changed. `item` is the item the command names.
    DocDecisionOpen {
        item: ItemId,
        doc: DocKind,
        by: DocKind,
    },
    /// Refusals of `pernix item wait` (quiet-items R5.2): nothing named, the time is over, too far
    /// ahead, or no work runs on the item.
    WaitForNothing,
    WaitTimePassed,
    WaitTooLong {
        latest: Millis,
    },
    WaitNotActive {
        status: Status,
    },
    /// `pernix doc decide` on a doc with no open decision (R7.5, R7.12).
    NoDocDecision {
        doc: DocKind,
    },
    /// A refused help chat action: its code and text (Help chats 1, section 3). Boxed to keep the
    /// enum at 40 bytes. Last: unions grow at the end.
    Chat(Box<ChatRefusal>),
}

impl From<TextError> for RuleError {
    fn from(e: TextError) -> Self {
        Self::Text(e)
    }
}

impl From<IdError> for RuleError {
    fn from(e: IdError) -> Self {
        Self::Id(e)
    }
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ItemTerminal => f.write_str("item is Done or Abandoned and cannot change"),
            Self::InvalidTransition { ty, from, to } => {
                write!(f, "{ty:?} item cannot move from {from:?} to {to:?}")
            }
            Self::ActorNotAllowed { role, action } => {
                write!(f, "role {role:?} may not perform {action:?}")
            }
            Self::HumanOnly { action } => write!(f, "only the human may perform {action:?}"),
            Self::FieldLocked { field, status } => {
                write!(f, "field {field:?} is locked in {status:?}")
            }
            Self::Preconditions(r) => write!(
                f,
                "{:?} preconditions failed ({} of {}): {:?}",
                r.row,
                r.failed.len(),
                r.checked.len(),
                r.primary
            ),
            Self::NotIndependent { role } => {
                write!(f, "actor is not independent: same agent as the {role:?}")
            }
            Self::DependencyCycle { path } => {
                f.write_str("dependency would create a cycle:")?;
                path.iter().try_for_each(|id| write!(f, " {id}"))
            }
            Self::DocHashMismatch { doc } => {
                write!(f, "{doc:?} changed since it was reviewed (hash mismatch)")
            }
            Self::DocOrder { doc, needs } => {
                write!(
                    f,
                    "{doc:?} cannot be submitted or approved before {needs:?} is approved"
                )
            }
            Self::ReportExists { round } => write!(f, "round {round} already has a report"),
            Self::CasePathInvalid => f.write_str(
                "QA case path must be under docs/test-cases/product/ or docs/test-cases/feature/",
            ),
            Self::FailUnclassified => f.write_str("every FAIL needs a class: code, case or env"),
            Self::WaiverInvalid => {
                f.write_str("waiver needs a reason and an existing follow-up item")
            }
            Self::AssignmentOpen => f.write_str("an assignment is already open"),
            Self::ThreadResolved => f.write_str("thread is resolved"),
            Self::NoteSent => f.write_str("note was already sent"),
            Self::NoNotes => f.write_str("no draft notes to send"),
            Self::LineRangeInvalid => f.write_str("line range is outside the file"),
            Self::NotMarkdown => f.write_str("attachment is not markdown"),
            Self::NothingHeld => f.write_str("no round cap is held"),
            Self::BodyTooLarge { limit } => write!(f, "body exceeds {limit} bytes"),
            Self::ImageRejected { reason } => write!(f, "image rejected: {reason:?}"),
            Self::AttachmentTooLarge { limit } => write!(f, "attachment exceeds {limit} bytes"),
            Self::Text(e) => write!(f, "invalid text: {e:?}"),
            Self::Id(e) => write!(f, "invalid id: {e:?}"),
            Self::UnknownItem(id) => write!(f, "unknown item {id}"),
            Self::UnknownThread(id) => write!(f, "unknown thread {id}"),
            Self::UnknownNote(id) => write!(f, "unknown note {id}"),
            Self::UnknownAttachment(id) => write!(f, "unknown attachment {id}"),
            Self::IdempotencyConflict => {
                f.write_str("idempotency key was already used for a different command")
            }
            Self::IdCollision => f.write_str("generated id collides with an existing id"),
            Self::EntropyExhausted => f.write_str("not enough random bytes to mint ids"),
            Self::DocNotApproved { doc } => write!(f, "{doc:?} is not approved"),
            Self::WrongStage { action, status } => {
                write!(
                    f,
                    "{action:?} is not possible in {status:?} in the item's current state"
                )
            }
            Self::NoOpenAssignment { action } => {
                write!(f, "{action:?} needs an open assignment")
            }
            Self::StaleHead { head } => write!(f, "{head} is a stale head"),
            Self::CleanupRecorded => f.write_str("worktree cleanup is already recorded"),
            Self::FatesMismatch { expected, got } => {
                write!(f, "cleanup needs {expected} worktree fates, got {got}")
            }
            Self::UnknownDependency(id) => write!(f, "no dependency on {id}"),
            Self::AlreadyPaused => f.write_str("assignment is already paused"),
            Self::NotPaused => f.write_str("assignment is not paused"),
            Self::AlreadyMerged { action } => {
                write!(f, "{action:?} is not possible after the PR merged")
            }
            Self::DocGateInvalid { doc, gate } => write!(f, "{doc:?} is {gate:?}"),
            Self::QuoteRequired => f.write_str("verbal approval needs the human's quote"),
            Self::QuoteNotAllowed => f.write_str("auto-approve takes no quote"),
            Self::HumanWordRequired => f.write_str(
                "the human set this value, or only the human sets it: act only on the human's word, passed verbatim with --quote",
            ),
            Self::ExpertsWho => {
                f.write_str("Only the human or the foreman can change experts. Ask the foreman.")
            }
            Self::ExpertAssignWho => {
                f.write_str("Only the human or the foreman can assign experts. Ask the foreman.")
            }
            Self::ExpertAlreadyAssigned { name } => write!(
                f,
                "\"{name}\" is already assigned to this item. Change it instead."
            ),
            Self::ExpertNotAssigned { name } => {
                write!(f, "\"{name}\" is not assigned to this item any more.")
            }
            Self::ExpertRemoved => f.write_str("This expert was removed. Pick another one."),
            Self::ExpertItemClosed => {
                f.write_str("This item is closed. Its experts can't be changed.")
            }
            Self::PartNotOnItem => f.write_str("This item has no such part. Pick another one."),
            Self::QuoteOnAgentStart => {
                f.write_str("a quote goes only with the human's start: pass --human")
            }
            Self::SizeNotAllowed { ty } => f.write_str(match ty {
                ItemType::Task => "size of a task must be tiny: pass --size",
                ItemType::Spec => "size of a spec must be small, medium or large: pass --size",
                ItemType::Spike => {
                    "size of a spike must be tiny, small, medium or large: pass --size"
                }
            }),
            Self::CategoryRequired => f.write_str(
                "the foreman names a category, feature, bug, nfr or chore: pass --category",
            ),
            Self::LineCountRequired => f.write_str("markdown attachment needs its line count"),
            Self::UnknownCase => f.write_str("no such QA run or case"),
            Self::CasePassed => f.write_str("a passed case cannot be waived"),
            Self::SpecOnly { action } => write!(f, "{action:?} does not apply to this item type"),
            Self::DuplicateDispatch { dispatch } => {
                write!(f, "dispatch {dispatch} already has an assignment record")
            }
            Self::Dag(r) => r.fmt(f),
            Self::TaskOnly { action } => write!(f, "{action:?} applies to Task items only"),
            Self::QaByDeclaration => f.write_str(
                "a Task's QA need is set by declaration, and only a Spike skips every stage",
            ),
            Self::CasesInvalid { line } => {
                write!(f, "test cases break the case id grammar at line {line}")
            }
            Self::CaseMismatch { case } => {
                write!(f, "run cases differ from the approved test cases at {case}")
            }
            Self::NoTestCases => {
                f.write_str("this item has no test cases (QA skipped or not needed)")
            }
            Self::DocNotAllowed { doc } => write!(
                f,
                "{doc:?} does not apply to this item type: a Task holds only test cases"
            ),
            Self::HeadRequired => f.write_str("a review verdict needs the head it reviewed"),
            Self::Listen { code } => fmt::Display::fmt(code, f),
            Self::Message { code } => fmt::Display::fmt(code, f),
            Self::Consult { code } => fmt::Display::fmt(code, f),
            Self::ProjectPaused { project, reason } => match reason {
                Some(reason) => write!(
                    f,
                    "Agents are paused in {project}: {reason}. Resume the project first."
                ),
                None => write!(f, "Agents are paused in {project}. Resume the project first."),
            },
            Self::ProjectAlreadyPaused { project } => {
                write!(f, "project {project} is already paused")
            }
            Self::ProjectNotPaused { project } => write!(f, "project {project} is not paused"),
            Self::AiHelp { code } => write!(f, "{code}"),
            Self::OwnModel(code) => write!(f, "{code}"),
            Self::ModelNotKnown { token } => {
                write!(f, "model name not known on this computer yet: {token}")
            }
            Self::DocDecisionOpen { item, doc, by } => write!(
                f,
                "{} waits for a decision: {} changed after it was approved. Decide first: pernix doc decide {item} {} --fits|--matters --reason <why>",
                doc.name(),
                by.name(),
                doc.name(),
            ),
            Self::WaitForNothing => f.write_str("say who or what you wait for"),
            Self::WaitTimePassed => f.write_str("the time has passed"),
            Self::WaitTooLong { latest } => {
                let min = latest.0.div_euclid(60_000).rem_euclid(24 * 60);
                write!(
                    f,
                    "at most 4 hours ahead: {:02}:{:02} UTC",
                    min / 60,
                    min % 60
                )
            }
            Self::WaitNotActive { status } => write!(f, "the item is {status:?}"),
            Self::NoDocDecision { doc } => {
                write!(f, "no decision is open on {}", doc.name())
            }
            Self::Chat(code) => write!(f, "{code}"),
        }
    }
}

impl std::error::Error for RuleError {}

/// Why a message step was refused (foreman-messages "Error handling").
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MessageRefusal {
    /// Ask, answer or finish on a message that is already done.
    Done,
    /// Ask while a question is open.
    QuestionOpen,
    /// Answer with no open question.
    NoQuestion,
}

impl fmt::Display for MessageRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Done => "the message is already done",
            Self::QuestionOpen => "a question is open: wait for the answer",
            Self::NoQuestion => "no open question to answer",
        })
    }
}

/// Why a consultation line or an expert start was refused (experts D6a, D9).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConsultRefusal {
    /// `started` whose turn is not the session's next one.
    TurnOrder,
    /// `started` while the session's last turn is still open.
    TurnOpen,
    /// `sent`, `stop` or `ended` without an open turn.
    NoOpenTurn,
    /// `stop` by someone other than the turn's asker, the foreman or the human.
    StopWho,
    /// An expert terminal asks for an expert start (experts Q3, D9).
    ExpertAsksExpert,
    /// A turn of a chat whose name now means another expert (global-experts D7).
    OtherExpert,
}

impl fmt::Display for ConsultRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TurnOrder => "not the session's next turn",
            Self::TurnOpen => "still answering",
            Self::NoOpenTurn => "no open turn",
            Self::StopWho => "only the asker, the foreman or the human can stop",
            Self::ExpertAsksExpert => "an expert can't ask another expert",
            Self::OtherExpert => {
                "This chat was with another expert. Leave out --session to start a new one."
            }
        })
    }
}

/// Why a Form help setting was refused (assist-agent D6, R2.2, R2.3).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum AiHelpRefusal {
    /// An agent outside `AI_HELP_AGENTS`.
    Agent { agent: Box<str> },
    /// A model the agent does not offer.
    Model { agent: Box<str>, model: Box<str> },
    /// An effort the model does not offer.
    Effort { model: Box<str>, effort: Box<str> },
}

impl fmt::Display for AiHelpRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Agent { agent } => write!(
                f,
                "Form help can't run on {agent}. Choose {}.",
                AI_HELP_AGENTS.join(" or ")
            ),
            Self::Model { agent, model } => {
                write!(f, "{agent} doesn't offer the model \"{model}\".")
            }
            Self::Effort { model, effort } => {
                write!(f, "{model} doesn't offer the effort \"{effort}\".")
            }
        }
    }
}

/// Why an own-model name or effort was refused (custom-models D2). `Copy`, no heap. `Display`
/// is the web text; `cli` the CLI text.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum OwnModelRefusal {
    /// The name does not match the agent's pattern, or is a stored token.
    Pattern { agent: AgentName },
    /// The effort is not one the agent takes (none for OpenCode).
    Effort { agent: AgentName },
    /// The name ends in an effort suffix and an effort is given too.
    Suffix { model: ModelName },
}

impl OwnModelRefusal {
    pub fn kind(&self) -> OwnModelKind {
        match self {
            Self::Pattern { .. } => OwnModelKind::Pattern,
            Self::Effort { .. } => OwnModelKind::Effort,
            Self::Suffix { .. } => OwnModelKind::Suffix,
        }
    }

    /// The CLI form of the refusal: the pattern in code marks, other refusals as the web.
    pub fn cli(&self) -> String {
        match self {
            Self::Pattern { agent } => match own_model::of(agent.as_str()) {
                Some(row) => format!("{} takes `{}`", row.agent, row.pattern),
                None => self.to_string(),
            },
            _ => self.to_string(),
        }
    }
}

/// The kind of an own-model refusal, one byte: what `PreFailure` carries (custom-models Q5 O1).
/// Inline in `PreFailure`, no file of its own.
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OwnModelKind {
    Pattern,
    Effort,
    Suffix,
}

impl OwnModelKind {
    /// The full refusal of this kind for `agent`. `model` names a `Suffix` refusal; without one
    /// the kind is `Effort`.
    pub fn refusal(self, agent: AgentName, model: Option<ModelName>) -> OwnModelRefusal {
        match (self, model) {
            (Self::Pattern, _) => OwnModelRefusal::Pattern { agent },
            (Self::Suffix, Some(model)) => OwnModelRefusal::Suffix { model },
            (Self::Effort | Self::Suffix, _) => OwnModelRefusal::Effort { agent },
        }
    }
}

/// `a, b or c`.
fn or_list(items: &[&str]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, init)) => format!("{} or {last}", init.join(", ")),
    }
}

impl fmt::Display for OwnModelRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pattern { agent } => match own_model::of(agent.as_str()) {
                Some(row) => write!(f, "{} takes {}", row.label, row.hint),
                None => f.write_str("model name refused"),
            },
            Self::Effort { agent } => match own_model::of(agent.as_str()) {
                Some(row) if row.efforts.is_empty() => write!(f, "{} takes no effort", row.agent),
                Some(row) => write!(f, "{} takes effort {}", row.agent, or_list(row.efforts)),
                None => f.write_str("effort refused"),
            },
            Self::Suffix { model } => {
                let name = model.as_str();
                let base = OWN_MODELS
                    .iter()
                    .flat_map(|row| row.suffixes.iter().copied())
                    .find_map(|s| name.strip_suffix(s))
                    .unwrap_or(name);
                write!(
                    f,
                    "{name} names an effort already: choose no effort, or {base}"
                )
            }
        }
    }
}

/// The command or move an actor attempted.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    Create,
    Move(Status),
    Start,
    Override,
    EditTitle,
    EditDescription,
    EditAgentModel,
    EditEffort,
    EditType,
    AddDependency,
    RemoveDependency,
    SetSkips,
    SetAutoApprove,
    SetAutoMerge,
    GrantMerge,
    RevokeMerge,
    AddAttachment,
    UploadDoc,
    SubmitDoc,
    ApproveDoc,
    AddNote,
    EditNote,
    DeleteNote,
    RequestChanges,
    OpenThread,
    Reply,
    ResolveThread,
    ReopenThread,
    RecordBranch,
    RecordPush,
    RecordReview,
    RecordRun,
    WaiveCase,
    RecordCi,
    RecordConflict,
    RecordMerged,
    RecordVerdict,
    RecordCleanup,
    EndAssignment,
    Pause,
    Resume,
    RecordRuling,
    // Human-only routes outside the command table (R5, R6.3, R6.7).
    MintSession,
    RevokeSession,
    SetPushPolicy,
    BindLogin,
    SetLogins,
    /// `pernix spec` materialize and events.
    SpecDag,
    SpecDagOverride,
    /// Project store writes (project-store D7).
    EditCharter,
    AddRuling,
    RetireRuling,
    EditContext,
    /// Appended after the main-era list (api-gaps R12 additive rule).
    RecordDispatch,
    RecordPr,
    RequestMerge,
    RecordMergeRefused,
    DeclareQa,
    RecordSpikeReport,
    AcceptSpike,
    /// Listen addresses (listen-addresses C3).
    SetListenAddrs,
    /// Cards per column (cards-per-column C2).
    SetCardsPerColumn,
    /// Agent of a role (it_59e90fcbf6).
    SetRoleAgent,
    /// Priority of an item (it_f18cf41106).
    EditPriority,
    EditSize,
    EditCategory,
    /// Foreman ask, answer or finish on a message (foreman-messages C2).
    HandleMessage,
    /// Pause or resume agents of a project (pause-agents C2).
    PauseAgents,
    RecordClosed,
    DecideDoc,
    Wait,
    RecordNudge,
    RecordWaitEnd,
    /// Help chats: a chat route of an agent that is not Help or the foreman (Help chats 1, R7.5).
    Chat,
}

/// Field named by the lock table (R2.3).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Field {
    Type,
    Project,
    Repo,
    Agent,
    Model,
    Effort,
    Assignee,
    Title,
    Description,
    Dependency,
    Skip(Stage),
    AutoApprove(DocKind),
    AutoMerge,
    NeedsQa,
    Priority,
    Size,
    Category,
}

impl Field {
    pub const ALL: [Self; 22] = [
        Self::Type,
        Self::Project,
        Self::Repo,
        Self::Agent,
        Self::Model,
        Self::Effort,
        Self::Assignee,
        Self::Title,
        Self::Description,
        Self::Dependency,
        Self::Skip(Stage::CodeReview),
        Self::Skip(Stage::Qa),
        Self::Skip(Stage::Pr),
        Self::AutoApprove(DocKind::Requirements),
        Self::AutoApprove(DocKind::Design),
        Self::AutoApprove(DocKind::TestCases),
        Self::AutoApprove(DocKind::Tasks),
        Self::AutoMerge,
        Self::NeedsQa,
        Self::Priority,
        Self::Size,
        Self::Category,
    ];
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IndependenceRole {
    Implementer,
    CaseAuthor,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImageReject {
    MediaType,
    TooLarge,
}

/// Transition table row (requirements R3).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum RowId {
    T1 = 1,
    T2,
    T3,
    T4,
    T5,
    T6,
    T7,
    T8,
    T9,
    T10,
    T11,
    T12,
    T13,
    T14,
    T15,
    T16,
    T17,
    T18,
    T19,
}

/// One precondition of a row (R3 table, R5).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum Pre {
    TitleValid,
    DescriptionSet,
    AgentSet,
    ModelSet,
    HumanQuote,
    AssigneeResolved,
    StartEdges,
    ImplementEdges,
    Capacity,
    DocsApproved,
    BranchRecorded,
    HeadRecorded,
    RoundCap,
    ReportPresent,
    VerdictChangesRequested,
    VerdictPass,
    CodeFail,
    CodeReviewNotSkipped,
    HeadChanged,
    CasesReviewedPass,
    RunOnHead,
    CasesPassOrWaived,
    Reason,
    MergedRecorded,
    CleanupDone,
    AssignmentEnded,
    AssignmentEndedDone,
    SupersededBy,
    /// PR number given when a move enters PR (R11.1).
    PrRef,
    /// Merge readiness (R11.5).
    CiGreen,
    NoConflict,
    VerdictApproved,
    MergePermission,
    MergeEdges,
    /// Spec: every non-removed DAG coord approved (T7, RG2).
    DagComplete,
    /// Merge readiness: verdict recorded on the PR head (R8.3).
    VerdictOnHead,
    /// Merge readiness: `pernix pr merge` sent (R8.2).
    MergeRequested,
    /// Task: QA need declared (T5, R4).
    QaDeclared,
    /// Spike: report recorded (T15).
    SpikeReport,
    SpikeAccepted,
    /// Spike: a follow-up relates to it, or acceptance gave a no-follow-up reason.
    FollowUp,
    /// Code Review: the last round passed on the current head (T9, R4-7).
    ReviewOnHead,
    /// Done without a pull request (T19): no pull request is linked to the item.
    PrNotLinked,
}

impl Pre {
    pub const ALL: [Self; 43] = [
        Self::TitleValid,
        Self::DescriptionSet,
        Self::AgentSet,
        Self::ModelSet,
        Self::HumanQuote,
        Self::AssigneeResolved,
        Self::StartEdges,
        Self::ImplementEdges,
        Self::Capacity,
        Self::DocsApproved,
        Self::BranchRecorded,
        Self::HeadRecorded,
        Self::RoundCap,
        Self::ReportPresent,
        Self::VerdictChangesRequested,
        Self::VerdictPass,
        Self::CodeFail,
        Self::CodeReviewNotSkipped,
        Self::HeadChanged,
        Self::CasesReviewedPass,
        Self::RunOnHead,
        Self::CasesPassOrWaived,
        Self::Reason,
        Self::MergedRecorded,
        Self::CleanupDone,
        Self::AssignmentEnded,
        Self::AssignmentEndedDone,
        Self::SupersededBy,
        Self::PrRef,
        Self::CiGreen,
        Self::NoConflict,
        Self::VerdictApproved,
        Self::MergePermission,
        Self::MergeEdges,
        Self::DagComplete,
        Self::VerdictOnHead,
        Self::MergeRequested,
        Self::QaDeclared,
        Self::SpikeReport,
        Self::SpikeAccepted,
        Self::FollowUp,
        Self::ReviewOnHead,
        Self::PrNotLinked,
    ];
}

/// `u64` bitset of `Pre`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PreSet(u64);

impl PreSet {
    pub const EMPTY: Self = Self(0);

    pub const fn of(p: Pre) -> Self {
        Self(1 << p as u8)
    }

    #[must_use]
    pub const fn with(self, p: Pre) -> Self {
        Self(self.0 | Self::of(p).0)
    }

    pub const fn contains(self, p: Pre) -> bool {
        self.0 & Self::of(p).0 != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn len(self) -> u32 {
        self.0.count_ones()
    }

    /// Members in declaration order.
    pub fn iter(self) -> impl Iterator<Item = Pre> {
        Pre::ALL.into_iter().filter(move |p| self.contains(*p))
    }
}

/// The specific failure shown first (design D8). `Copy`, no heap.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum PreFailure {
    TitleInvalid,
    DescriptionMissing,
    AgentMissing,
    ModelMissing,
    QuoteRequired,
    AssigneeRequired,
    DependencyUnresolved {
        target: ItemId,
        until: Until,
    },
    /// Repo is the item's own `repo` (a `RepoKey` would push the report past 32 B).
    CapacityFull {
        running: u16,
        cap: u16,
    },
    DocNotApproved {
        doc: DocKind,
    },
    BranchMissing,
    HeadMissing,
    RoundCapReached {
        stage: Stage,
    },
    ReportMissing,
    VerdictNotChangesRequested,
    VerdictNotPass,
    NoCodeFail,
    CodeReviewSkipped,
    HeadUnchanged,
    CasesNotReviewed,
    RunNotOnHead,
    CaseNotPassed,
    ReasonRequired,
    NotMerged,
    CleanupPending,
    AssignmentNotEnded,
    AssignmentNotDone,
    SupersededByInvalid,
    PrRefMissing,
    CiNotGreen,
    Conflict,
    VerdictNotApproved,
    MergePermissionMissing,
    DagIncomplete {
        open: u16,
        total: u16,
    },
    VerdictStale,
    MergeNotRequested,
    QaUndeclared,
    SpikeReportMissing,
    SpikeNotAccepted,
    FollowUpMissing,
    ReviewNotOnHead,
    PrLinked,
    /// An own-model name or effort refused before the start (custom-models D14). One byte: the
    /// full refusal is `RuleError::OwnModel`, built with `OwnModelKind::refusal`.
    OwnModel {
        #[cfg_attr(feature = "ts", ts(inline))]
        kind: OwnModelKind,
    },
}

/// Every precondition of `row` with pass/fail (R5.7): passed = `checked` minus `failed`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreconditionReport {
    pub row: RowId,
    pub checked: PreSet,
    pub failed: PreSet,
    pub primary: PreFailure,
}

crate::ts_as!(PreSet => Vec<Pre>);

/// Wire form: list of precondition names.
impl Serialize for PreSet {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.iter())
    }
}

impl<'de> Deserialize<'de> for PreSet {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Vec::<Pre>::deserialize(d)?
            .into_iter()
            .fold(Self::EMPTY, Self::with))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert!(
            size_of::<PreconditionReport>() <= 32,
            "PreconditionReport {}",
            size_of::<PreconditionReport>()
        );
        assert!(
            size_of::<RuleError>() <= 40,
            "RuleError {}",
            size_of::<RuleError>()
        );
    }

    #[test]
    fn pre_set_fits_and_iterates() {
        assert!(Pre::ALL.len() <= 64);
        for (i, p) in Pre::ALL.into_iter().enumerate() {
            assert_eq!(p as usize, i);
        }
        let s = PreSet::of(Pre::Capacity).with(Pre::StartEdges);
        assert_eq!(s.len(), 2);
        assert_eq!(
            s.iter().collect::<Vec<_>>(),
            [Pre::StartEdges, Pre::Capacity]
        );
    }

    #[test]
    fn display_one_line() {
        let e = RuleError::Preconditions(PreconditionReport {
            row: RowId::T4,
            checked: PreSet::of(Pre::AssigneeResolved).with(Pre::Capacity),
            failed: PreSet::of(Pre::AssigneeResolved),
            primary: PreFailure::AssigneeRequired,
        });
        let s = e.to_string();
        assert_eq!(s, "T4 preconditions failed (1 of 2): AssigneeRequired");
        assert!(!RuleError::ItemTerminal.to_string().contains('\n'));
    }

    /// R6-3: the order refusal covers a submit as well as an approval.
    #[test]
    fn doc_order_names_submit_and_approve() {
        let e = RuleError::DocOrder {
            doc: DocKind::Tasks,
            needs: DocKind::TestCases,
        };
        assert_eq!(
            e.to_string(),
            "Tasks cannot be submitted or approved before TestCases is approved"
        );
    }
}
