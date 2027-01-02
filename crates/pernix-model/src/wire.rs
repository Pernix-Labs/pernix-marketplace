//! P5 API wire DTOs (P1 D1): requests `Deserialize`, responses `Serialize`. Every DTO the CLI
//! sends or reads derives both, since it encodes requests and decodes responses (P6 AM1).
//! Views borrow from engine state (`Cow::Borrowed`), so responses serialize without copies.
//! `CreateItem` and `CommandKind` are the bodies of the item routes (P5 DE9).

use std::borrow::Cow;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::actor::Actor;
use crate::assignment::{AssignmentEnd, Pause, WorktreeFate};
use crate::attachment::{AttachmentKind, MediaType, Origin};
use crate::command::{CommandKind, NewAttachment};
use crate::dag::{Coord, DagVerdict, IssueLevel, Pick, TaskIssue, VerifyMode};
use crate::docs::{DocGate, DocKind, DocSet, DocState};
use crate::error::{Field, RuleError};
use crate::expert_assign::MissingExperts;
use crate::flag::{Flag, FlagReason, FlagSet};
use crate::history::{Channel, Op};
use crate::id::{
    AttachmentId, ItemId, MessageId, NoteId, PostId, ProjectEventId, SubmissionId, ThreadId,
};
use crate::item::{Assignee, Dependency, Effort, Outcome, SpikeState};
use crate::message::{MessageKind, MessageState};
use crate::note::LineRange;
use crate::pr::PrState;
use crate::project::RulingSource;
use crate::qa::{CaseResult, CaseReview, QaPhase};
use crate::review::Verdict;
use crate::role_agent::AgentRole;
use crate::status::{Category, ItemType, Priority, Size, Skips, Status};
use crate::text::{
    AgentName, ContentHash, DispatchId, GitSha, Handle, IdemKey, ModelName, ProjectKey, RepoKey,
    TaskId,
};
use crate::time::Millis;

/// Boot ids are random `u64`: hex text, since JSON numbers lose bits past 2^53.
#[allow(clippy::trivially_copy_pass_by_ref)] // serde `serialize_with` signature
fn hex_u64<S: Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(&format_args!("{v:016x}"))
}

fn unhex_u64<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    let s = <&str>::deserialize(d)?;
    u64::from_str_radix(s, 16).map_err(serde::de::Error::custom)
}

// ---- requests ----

/// `GET /api/board?project=&repo=` (R2.6).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardQuery {
    pub project: Option<ProjectKey>,
    pub repo: Option<RepoKey>,
}

/// `GET /api/events?since=<boot hex>-<pos>` (R3.5).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct EventsQuery {
    pub since: Option<Box<str>>,
}

/// `POST /api/session`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct SessionExchange {
    pub token: Box<str>,
}

/// Redacted: the token is live (R5.12).
impl std::fmt::Debug for SessionExchange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SessionExchange(..)")
    }
}

/// `POST /api/render`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderRequest {
    pub markdown: Box<str>,
    pub item: Option<ItemId>,
}

/// `POST /api/repos/push-policy`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushPolicyRequest {
    pub repo: RepoKey,
    pub on: bool,
}

/// `POST /api/repos/sync`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoRequest {
    pub repo: RepoKey,
}

/// `POST /api/repos/login`; the engine validates and lowercases the login (R6.7).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginRequest {
    pub repo: RepoKey,
    pub login: Box<str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub machine: Option<Box<str>>,
}

// `POST /api/items/{id}/threads/{th}/read` body.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkRead {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub up_to: Option<PostId>,
}

// Mark-read response.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadMark {
    pub item: ItemId,
    pub thread: ThreadId,
    pub up_to: PostId,
}

/// `PUT /api/logins`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginsRequest {
    pub logins: Box<[Box<str>]>,
}

/// `PUT /api/limit` (assignee-start C16).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetLimit {
    pub in_progress_limit: u16,
}

/// `PUT /api/settings/auto-merge` (auto-merge-default C1).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetAutoMergeDefault {
    pub on: bool,
}

/// The Auto Merge default: `GET /api/settings/auto-merge` and `settings.json` (D7, D8).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoMergeDefault {
    pub on: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub changed_at: Option<Millis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub changed_by: Option<Channel>,
}

/// Cards shown per board column before "Show n more": the answer of `GET` and `PUT` on
/// `/api/settings/cards-per-column` (cards-per-column C3, foreman-messages C10). Unset reads 7;
/// the board carries the same value as `cardsPerColumn`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CardsPerColumn {
    pub cards_per_column: u16,
    /// Every change with a quote, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<CardsPerColumnSet>>", optional))]
    pub history: Vec<CardsPerColumnSet>,
}

/// A stored change of the cards per column on the human's word (foreman-messages C10).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardsPerColumnSet {
    pub cards_per_column: u16,
    pub at: Millis,
    pub by: Actor,
    pub quote: Box<str>,
}

/// A stored pause or resume of one project (pause-agents C1). The last change of a project counts.
/// Stored in `settings.json` under `projectPauses`, not on the wire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPauseChange {
    pub project: String,
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub at: Millis,
    pub by: Actor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
}

/// Who paused a project (pause-agents C1, R7.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PauseBy {
    Human,
    Foreman,
}

/// A paused project as the board, the CLI and the watch show it (pause-agents C7).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PauseView {
    pub project: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = r#""human" | "foreman""#))]
    pub by: PauseBy,
    pub at: Millis,
}

/// `POST /api/pauses` body (pause-agents C7). `quote`: the human's words, needed from the foreman.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PauseRequest {
    pub projects: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quote: Option<String>,
}

/// `POST /api/pauses/resume` body (pause-agents C7).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResumeRequest {
    pub projects: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quote: Option<String>,
}

/// Answer of both pause routes: the paused projects after the change (pause-agents C7).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pauses {
    pub pauses: Vec<PauseView>,
}

/// Who an agent of the restart view is (pause-agents C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentWho {
    Agent,
    Worker,
    Foreman,
    Other,
}

/// Orca's view of an agent in the restart view (pause-agents C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentState {
    Working,
    Waiting,
    Unseen,
}

/// One agent that is not idle, for the restart view (pause-agents C9, R9). `project` is the
/// paused project it counts for; absent for any other agent on this computer.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSeen {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub project: Option<String>,
    #[cfg_attr(
        feature = "ts",
        ts(type = r#""agent" | "worker" | "foreman" | "other""#)
    )]
    pub who: AgentWho,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub title: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = r#""working" | "waiting" | "unseen""#))]
    pub state: AgentState,
}

/// One pause or resume watch line (pause-agents C5): the frame data of `pause` lines. `n` is the
/// change's index in `projectPauses`, its watch identity `pz<n>`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PauseEvent {
    pub n: u32,
    pub project: String,
    pub name: String,
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = r#""human" | "foreman""#))]
    pub by: PauseBy,
    pub at: Millis,
}

/// Who an upgrade line is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewsRole {
    Coordinator,
    Foreman,
}

/// Upgrade lines: number, who gets it, text. Numbers are never reused: `up<n>` is the watch
/// identity, `n` the key in `upgradeNews` of `settings.json`.
pub const UPGRADE_NEWS: [(u32, NewsRole, &str); 2] = [
    (
        1,
        NewsRole::Coordinator,
        r#"pernix upgrade: You end a turn while waiting for anything? pernix item wait <id> --for "<foreman|what>" --until <YYYY-MM-DDTHH:MM:SSZ> (max 4h). Any later turn ends it, also this one: record it again. The human must act? Open a thread with --needs-reply instead."#,
    ),
    (
        2,
        NewsRole::Foreman,
        r#"pernix upgrade: You tell an agent to hold for another item? pernix item dep add <id> <target> --until <implement|merge>. On "Agent stopped", first check if it holds on purpose: then do not restart it, see that the wait is recorded."#,
    ),
];

/// One upgrade line: the frame data of `news` lines. `n` and `text` are of [`UPGRADE_NEWS`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewsEvent {
    pub n: u32,
    pub text: Box<str>,
    pub at: Millis,
}

/// `PUT /api/settings/cards-per-column` body (foreman-messages C10). `quote`: the human's words,
/// needed from the foreman.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetCardsPerColumn {
    pub cards_per_column: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quote: Option<Box<str>>,
}

/// UI listener only (D9): the item's own value (`None` = Use default) and the default.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoMergeSetting {
    pub own: Option<bool>,
    pub default: bool,
}

/// `PUT /api/settings/auto-approve` (auto-approve-default C1).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetAutoApproveDefault {
    pub on: bool,
}

/// `POST /api/terminal/focus` (p110 C3): UI-only, 204 or 503 `unavailable` `orca`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FocusTerminal {
    pub handle: Handle,
}

/// The Auto Approve default (On = all four docs): `GET /api/settings/auto-approve` and `settings.json` (D7, D8).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoApproveDefault {
    pub on: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub changed_at: Option<Millis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub changed_by: Option<Channel>,
}

/// One `settings.json` `listenAddrs` entry (listen-addresses C2). Not sent to the web.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListenAddr {
    pub addr: std::net::IpAddr,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_unencrypted: bool,
}

/// An added address's listener state (listen-addresses D3).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ListenState {
    Serving,
    Absent,
    AddrInUse,
    PermissionDenied,
    BindFailed,
    /// No `allowUnencrypted`, and the interface holding the address is not Tailscale-named:
    /// not bound, entry kept (re-review F1, RL15).
    NotTailscale,
}

/// A configured address as `GET /api/settings/listen` and `/api/system` serve it.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListenEntry {
    /// Canonical `IpAddr` text.
    pub addr: Box<str>,
    /// `http://<addr>:<port>`, IPv6 bracketed.
    pub url: Box<str>,
    pub iface: Option<Box<str>>,
    pub tailscale: bool,
    pub allow_unencrypted: bool,
    pub state: ListenState,
}

/// An interface address not yet configured.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListenCandidate {
    pub addr: Box<str>,
    pub iface: Box<str>,
    pub tailscale: bool,
}

/// `GET /api/settings/listen` and the add and remove replies.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListenView {
    pub port: u16,
    pub loopback: Box<str>,
    pub addrs: Vec<ListenEntry>,
    pub candidates: Vec<ListenCandidate>,
    /// The request may change addresses: not an added listener, not a remote session.
    pub desk: bool,
}

/// `POST /api/settings/listen`. `addr` is text so a bad address is `invalid-address` (DD11).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddListenAddr {
    pub addr: Box<str>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub allow_unencrypted: bool,
}

/// `POST /api/settings/listen/pair`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PairRequest {
    pub addr: Box<str>,
}

/// Pairing link: one-use open token bound to one address, and its QR rows (`'1'` = dark).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairLink {
    pub url: Box<str>,
    pub expires_at: Millis,
    pub qr: Vec<Box<str>>,
}

/// Redacted: `url` and `qr` carry the live open token (R4.9).
impl std::fmt::Debug for PairLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairLink")
            .field("url", &"..")
            .field("expires_at", &self.expires_at)
            .field("qr", &"..")
            .finish()
    }
}

/// Listen-address refusals, carried by `RuleError::Listen` (DD7).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ListenRefusal {
    AlreadyOn,
    LoopbackFixed,
    InvalidAddress,
    AddressNotAllowed,
    Duplicate,
    TooMany,
    UnencryptedNotAllowed,
    LoopbackOnly,
    NotServing,
    NotConfigured,
}

/// The user text, shown alike by CLI and UI (G6).
impl std::fmt::Display for ListenRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::AlreadyOn => "Loopback is always on.",
            Self::LoopbackFixed => "Loopback can't be removed.",
            Self::InvalidAddress => "Enter an IPv4 or IPv6 address, like 192.168.1.20.",
            Self::AddressNotAllowed => "This address can't be used for listening.",
            Self::Duplicate => "This address is already added.",
            Self::TooMany => "At most 16 addresses. Remove one first.",
            Self::UnencryptedNotAllowed => {
                "Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session."
            }
            Self::LoopbackOnly => "Change network access from the computer running Pernix.",
            Self::NotServing => "This address isn't serving now, so a phone can't reach it.",
            Self::NotConfigured => "This address isn't added.",
        })
    }
}

/// UI listener only, Spec only (D9): the item's own set (`None` = Use default) and the default.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoApproveSetting {
    pub own: Option<DocSet>,
    pub default: bool,
}

/// In-progress item count and limit (R13.10): `GET`/`PUT /api/limit`, board, system status.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InProgressView {
    pub count: u16,
    pub limit: u16,
}

// ---- small responses ----

/// `GET /healthz` (R7).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct Health<'a> {
    pub app: &'a str,
    pub version: &'a str,
    pub protocol: u32,
    pub pid: u32,
    #[serde(serialize_with = "hex_u64", deserialize_with = "unhex_u64")]
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub boot: u64,
    pub ui: UiState,
}

/// UI listener state: `ok` or the typed bind error (R5.2).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UiState {
    Ok,
    AddrInUse,
    PermissionDenied,
    BindFailed,
}

/// Web app the daemon serves: the embedded build or the placeholder page (R6.9).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WebState {
    Embedded,
    Placeholder,
}

/// `POST /api/session/token`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct SessionToken<'a> {
    pub url: &'a str,
    pub expires_at: Millis,
}

/// Redacted: `url` carries the live open token (R5.12).
impl std::fmt::Debug for SessionToken<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionToken")
            .field("url", &"..")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// `DELETE /api/session`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revoked {
    pub revoked: u32,
}

/// `.../rendered` (`lines` = source line count) and `POST /api/render` (`lines` absent).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct Rendered<'a> {
    pub html: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub lines: Option<u32>,
}

/// `POST /api/repos/push-policy` response: effective policy.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct PushPolicy<'a> {
    pub repo: &'a str,
    pub push: bool,
}

/// `POST /api/repos/sync` response (202): the fetch is queued and `ciReads` PR/CI reads of the
/// repo's open PRs are due now (PF26), or later when `ciWait` is set.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct RepoSynced<'a> {
    pub synced: &'a str,
    pub ci_reads: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub ci_wait: Option<CiWait>,
}

/// Why a sync does not start every PR/CI read at once: a GitHub rate limit, else a forced read
/// less than 30 s ago. `next` is when the last one starts; `null`: the recorder has stopped.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CiWait {
    pub rate_limited: bool,
    pub next: Option<Millis>,
}

/// `POST /api/repos/login` response.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct LoginBound<'a> {
    pub repo: &'a str,
    pub login: &'a str,
    pub own_logins: Cow<'a, [Box<str>]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub machine: Option<&'a str>,
}

/// `PUT /api/logins` response.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct OwnLogins<'a> {
    pub own_logins: Cow<'a, [Box<str>]>,
}

/// `POST /api/items/{id}/uploads` response.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Staged {
    pub hash: ContentHash,
    pub size: u64,
    pub lines: Option<u32>,
    pub media: MediaType,
}

// ---- actors ----

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub enum ActorView<'a> {
    Human,
    System,
    Agent {
        handle: &'a str,
        agent: &'a str,
        model: Option<&'a str>,
        foreman: bool,
    },
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub enum AssigneeView<'a> {
    None,
    Human,
    Agent {
        handle: &'a str,
        agent: &'a str,
        model: Option<&'a str>,
    },
}

// ---- commands ----

/// Result of a create or command route.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct Applied<'a> {
    pub item: ItemId,
    pub replayed: bool,
    pub events: Cow<'a, [EventView<'a>]>,
    pub item_view: Option<ItemView<'a>>,
}

/// One tag per `CommandKind` variant plus `Create`; indexes the engine channel table (P5 R4.13).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum CmdTag {
    Create,
    Move,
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
    RequestStart,
    CancelStartRequest,
    Restart,
    Dag,
    RecordDispatch,
    RecordPr,
    RequestMerge,
    RecordMergeRefused,
    DeclareQa,
    RecordSpikeReport,
    AcceptSpike,
    SetRoleAgent,
    EditPriority,
    EditSize,
    EditCategory,
    RecordClosed,
    DecideDoc,
    Wait,
    RecordNudge,
    RecordWaitEnd,
}

impl CmdTag {
    pub const COUNT: usize = Self::RecordWaitEnd as usize + 1;

    /// Every tag, declaration order (`ALL[i] as usize == i`).
    pub const ALL: [Self; Self::COUNT] = [
        Self::Create,
        Self::Move,
        Self::Start,
        Self::Override,
        Self::EditTitle,
        Self::EditDescription,
        Self::EditAgentModel,
        Self::EditEffort,
        Self::EditType,
        Self::AddDependency,
        Self::RemoveDependency,
        Self::SetSkips,
        Self::SetAutoApprove,
        Self::SetAutoMerge,
        Self::GrantMerge,
        Self::RevokeMerge,
        Self::AddAttachment,
        Self::UploadDoc,
        Self::SubmitDoc,
        Self::ApproveDoc,
        Self::AddNote,
        Self::EditNote,
        Self::DeleteNote,
        Self::RequestChanges,
        Self::OpenThread,
        Self::Reply,
        Self::ResolveThread,
        Self::ReopenThread,
        Self::RecordBranch,
        Self::RecordPush,
        Self::RecordReview,
        Self::RecordRun,
        Self::WaiveCase,
        Self::RecordCi,
        Self::RecordConflict,
        Self::RecordMerged,
        Self::RecordVerdict,
        Self::RecordCleanup,
        Self::EndAssignment,
        Self::Pause,
        Self::Resume,
        Self::RecordRuling,
        Self::RequestStart,
        Self::CancelStartRequest,
        Self::Restart,
        Self::Dag,
        Self::RecordDispatch,
        Self::RecordPr,
        Self::RequestMerge,
        Self::RecordMergeRefused,
        Self::DeclareQa,
        Self::RecordSpikeReport,
        Self::AcceptSpike,
        Self::SetRoleAgent,
        Self::EditPriority,
        Self::EditSize,
        Self::EditCategory,
        Self::RecordClosed,
        Self::DecideDoc,
        Self::Wait,
        Self::RecordNudge,
        Self::RecordWaitEnd,
    ];

    /// Exhaustive: a new `CommandKind` variant fails to compile here.
    pub const fn of(kind: &CommandKind) -> Self {
        use CommandKind as K;
        match kind {
            K::Move(_) => Self::Move,
            K::Start(_) => Self::Start,
            K::Override { .. } => Self::Override,
            K::EditTitle { .. } => Self::EditTitle,
            K::EditDescription { .. } => Self::EditDescription,
            K::EditAgentModel { .. } => Self::EditAgentModel,
            K::EditEffort { .. } => Self::EditEffort,
            K::EditType { .. } => Self::EditType,
            K::AddDependency { .. } => Self::AddDependency,
            K::RemoveDependency { .. } => Self::RemoveDependency,
            K::SetSkips { .. } => Self::SetSkips,
            K::SetAutoApprove { .. } => Self::SetAutoApprove,
            K::SetAutoMerge { .. } => Self::SetAutoMerge,
            K::GrantMerge => Self::GrantMerge,
            K::RevokeMerge => Self::RevokeMerge,
            K::AddAttachment(_) => Self::AddAttachment,
            K::UploadDoc { .. } => Self::UploadDoc,
            K::SubmitDoc { .. } => Self::SubmitDoc,
            K::ApproveDoc { .. } => Self::ApproveDoc,
            K::DecideDoc { .. } => Self::DecideDoc,
            K::Wait { .. } => Self::Wait,
            K::RecordNudge(_) => Self::RecordNudge,
            K::RecordWaitEnd { .. } => Self::RecordWaitEnd,
            K::AddNote { .. } => Self::AddNote,
            K::EditNote { .. } => Self::EditNote,
            K::DeleteNote { .. } => Self::DeleteNote,
            K::RequestChanges { .. } => Self::RequestChanges,
            K::OpenThread(_) => Self::OpenThread,
            K::Reply { .. } => Self::Reply,
            K::ResolveThread { .. } => Self::ResolveThread,
            K::ReopenThread { .. } => Self::ReopenThread,
            K::RecordBranch { .. } => Self::RecordBranch,
            K::RecordPush { .. } => Self::RecordPush,
            K::RecordReview { .. } => Self::RecordReview,
            K::RecordRun { .. } => Self::RecordRun,
            K::WaiveCase { .. } => Self::WaiveCase,
            K::RecordCi { .. } => Self::RecordCi,
            K::RecordConflict { .. } => Self::RecordConflict,
            K::RecordMerged { .. } => Self::RecordMerged,
            K::RecordVerdict { .. } => Self::RecordVerdict,
            K::RecordCleanup { .. } => Self::RecordCleanup,
            K::EndAssignment { .. } => Self::EndAssignment,
            K::Pause { .. } => Self::Pause,
            K::Resume => Self::Resume,
            K::RecordRuling { .. } => Self::RecordRuling,
            K::RequestStart => Self::RequestStart,
            K::CancelStartRequest { .. } => Self::CancelStartRequest,
            K::Restart(_) => Self::Restart,
            K::RecordDispatch(_) => Self::RecordDispatch,
            K::RecordPr { .. } => Self::RecordPr,
            K::Dag(_) => Self::Dag,
            K::RequestMerge => Self::RequestMerge,
            K::RecordMergeRefused { .. } => Self::RecordMergeRefused,
            K::DeclareQa { .. } => Self::DeclareQa,
            K::RecordSpikeReport { .. } => Self::RecordSpikeReport,
            K::AcceptSpike { .. } => Self::AcceptSpike,
            K::SetRoleAgent { .. } => Self::SetRoleAgent,
            K::EditPriority { .. } => Self::EditPriority,
            K::EditSize { .. } => Self::EditSize,
            K::EditCategory { .. } => Self::EditCategory,
            K::RecordClosed { .. } => Self::RecordClosed,
        }
    }
}

// ---- board ----

/// `GET /api/board`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct Board<'a> {
    pub entries: Vec<BoardEntry<'a>>,
    pub at: Millis,
    #[serde(
        rename = "inProgress",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub in_progress: Option<InProgressView>,
    /// Absent from an older daemon: the UI reads 7 (cards-per-column C4).
    #[serde(
        rename = "cardsPerColumn",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cards_per_column: Option<u16>,
    /// Unanswered foreman-message questions; human viewers only, absent when 0 (foreman-messages C8).
    #[serde(
        rename = "messageQuestions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub message_questions: Option<u32>,
    /// Paused projects, absent when none is paused (pause-agents C7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pauses: Option<Vec<PauseView>>,
    /// Agents on this computer that are not idle while a project is paused, absent otherwise
    /// (pause-agents C9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub restart: Option<Vec<AgentSeen>>,
}

/// Role of an agent that waits for the person (wait-permission D12).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WaitRole {
    Coordinator,
    Product,
    Architect,
    Teamlead,
    Qa,
    Expert,
    Worker,
}

/// A built-in role's wait name. Exhaustive: a new `AgentRole` fails to compile until it is named here.
impl From<AgentRole> for WaitRole {
    fn from(r: AgentRole) -> Self {
        match r {
            AgentRole::Coordinator => Self::Coordinator,
            AgentRole::Product => Self::Product,
            AgentRole::Architect => Self::Architect,
            AgentRole::Teamlead => Self::Teamlead,
            AgentRole::Qa => Self::Qa,
        }
    }
}

/// What an agent waits for (wait-permission D4).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WaitKind {
    Trust,
    Permission,
    SignIn,
    Other,
}

impl WaitKind {
    /// What an agent waited for, as the History says it (wait-permission D15).
    pub const fn text(self) -> &'static str {
        match self {
            Self::Trust => "trust",
            Self::Permission => "permission",
            Self::SignIn => "sign-in",
            Self::Other => "an answer",
        }
    }
}

/// One agent of an item that waits for the person (wait-permission D12).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentWait {
    pub role: WaitRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub name: Option<Box<str>>,
    pub agent: AgentName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub model: Option<ModelName>,
    pub kind: WaitKind,
    pub since: Millis,
    pub terminal: Handle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub dispatch: Option<DispatchId>,
}

/// One board card (R2.5).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct BoardEntry<'a> {
    pub id: ItemId,
    #[serde(rename = "type")]
    pub ty: ItemType,
    pub title: &'a str,
    pub status: Status,
    pub status_since: Millis,
    pub assignee: AssigneeView<'a>,
    pub agent: Option<&'a str>,
    pub model: Option<&'a str>,
    pub repo: &'a str,
    pub project: &'a str,
    pub login: &'a str,
    pub gates: Option<[DocGate; 4]>,
    pub seal: SealView,
    pub flags: FlagSet,
    pub writable: bool,
    pub error: Option<&'a str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub moves: Option<[MoveView<'a>; 9]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub skips: Option<Skips>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub liveness: Option<LivenessState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub outcome: Option<Outcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub priority: Option<Priority>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub size: Option<Size>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub category: Option<Category>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub start_agent: Option<StartAgent>,
    // The oldest wait of the item, for the card and "Needs you" (wait-permission D12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub wait: Option<AgentWait>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub standing: Option<Standing>,
}

/// Who has to act while nobody works on an item (quiet-items C6). Absent when there is nothing to
/// show, and on a computer that did not start the item's agent (R12.6).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    /// Nobody works since then, not red yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quiet_since: Option<Millis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub wait: Option<StandingWait>,
    /// True: a foreman step is open for 30 minutes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub foreman_late: Option<bool>,
    /// `agent-stopped` or `no-agent`, also when another red reason holds the one place (R10.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub red: Option<Flag>,
    /// Approved docs that wait for a decision (R7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub decisions: Option<Vec<DocKind>>,
}

/// The coordinator's running wait (quiet-items R5).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StandingWait {
    pub until: Millis,
    /// `foreman`, or the agent's own words.
    pub what: Box<str>,
}

/// The agent a board card shows for its item: the next start's entry, or the agent that
/// really started (R3, R5.1). The three options are always sent, `null` when empty.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartAgent {
    pub state: StartAgentState,
    pub agent: Option<AgentName>,
    pub model: Option<ModelName>,
    pub effort: Option<Effort>,
}

/// State of a card's `StartAgent`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StartAgentState {
    /// Entry of the next start.
    Planned,
    /// The agent that really started.
    Started,
    /// The next start has no usable agent.
    Missing,
}

/// Seal state of the item's committed files (P3 seals).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SealView {
    Unchecked,
    Match,
    Mismatch,
}

// ---- item ----

/// `GET /api/items/{id}` (R6.2). `ActorRef`s are resolved; `Op` details keep raw
/// actor indices, resolvable through `actors`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ItemView<'a> {
    pub id: ItemId,
    #[serde(rename = "type")]
    pub ty: ItemType,
    pub status: Status,
    pub status_since: Millis,
    pub title: &'a str,
    pub description: &'a str,
    pub description_html: &'a str,
    pub project: &'a str,
    pub repo: &'a str,
    pub login: &'a str,
    pub agent: Option<&'a str>,
    pub model: Option<&'a str>,
    pub effort: Option<Effort>,
    pub assignee: AssigneeView<'a>,
    pub deps: Cow<'a, [Dependency]>,
    pub skips: Skips,
    pub auto_approve: DocSet,
    pub auto_merge: bool,
    pub docs: Option<Cow<'a, [DocState; 4]>>,
    pub branch: Option<&'a str>,
    pub head: Option<GitSha>,
    pub review: ReviewView<'a>,
    pub qa: QaView<'a>,
    pub pr: Option<Cow<'a, PrState>>,
    pub assignments: Vec<AssignmentView<'a>>,
    pub attachments: Vec<AttachmentView<'a>>,
    pub threads: Vec<ThreadView<'a>>,
    pub notes: Vec<NoteView<'a>>,
    pub submissions: Vec<SubmissionView<'a>>,
    pub actors: Vec<ActorView<'a>>,
    pub created_by: ActorView<'a>,
    pub human_go: bool,
    pub relates_to: Cow<'a, [ItemId]>,
    pub outcome: Option<Outcome>,
    pub history: Vec<HistoryView<'a>>,
    pub moves: [MoveView<'a>; 9],
    pub flags: FlagSet,
    pub seal: SealView,
    pub writable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub locks: Option<Vec<Field>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pr_url: Option<Box<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub tampered: Option<Vec<SealPathView<'a>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub start_request: Option<StartRequestView<'a>>,
    // Spec DAG progress (spec-engine C7); absent before materialize with no lost task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub dag: Option<DagView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub auto_merge_setting: Option<AutoMergeSetting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub auto_approve_setting: Option<AutoApproveSetting>,
    // Task only; absent = undeclared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub needs_qa: Option<bool>,
    // Spike only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub spike: Option<Cow<'a, SpikeState>>,
    // Chosen agent of each built-in role and its level, for the next start (it_59e90fcbf6).
    // Absent from an older pernixd.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub role_agents: Option<Vec<crate::role_agent::RoleAgentView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub priority: Option<Priority>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub size: Option<Size>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub category: Option<Category>,
    // Agents of this item that wait for the person, oldest first; absent when none (wait-permission D12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub waits: Option<Vec<AgentWait>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub standing: Option<Standing>,
    /// Docs that wait for approval while a required expert has no answer (required-consult D4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub missing_experts: Option<Vec<MissingExperts>>,
    // First failed try of a merge that pernixd tries again: the merge waits for GitHub (it_abec27b9b0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub merge_waiting: Option<Millis>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct StartRequestView<'a> {
    #[serde(borrow)]
    pub by: ActorView<'a>,
    pub at: Millis,
    #[serde(default)]
    pub restart: bool,
}

/// One history event, ordered by `(at, file order)` (R3.3).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct HistoryView<'a> {
    pub id: EventId<'a>,
    pub at: Millis,
    pub actor: ActorView<'a>,
    pub channel: Channel,
    pub op: Cow<'a, Op>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct AttachmentView<'a> {
    pub id: AttachmentId,
    pub name: &'a str,
    pub media: Cow<'a, MediaType>,
    pub size: u64,
    pub hash: ContentHash,
    pub lines: Option<u32>,
    pub kind: AttachmentKind,
    pub origin: Origin,
    pub by: ActorView<'a>,
    pub at: Millis,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ThreadView<'a> {
    pub id: ThreadId,
    pub opened_by: ActorView<'a>,
    pub at: Millis,
    pub state: ThreadStateView<'a>,
    pub posts: Vec<PostView<'a>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub title: Option<&'a str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub unread: Option<bool>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub enum ThreadStateView<'a> {
    Open,
    Resolved {
        by: ActorView<'a>,
        at: Millis,
        note: Option<&'a str>,
    },
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct PostView<'a> {
    pub id: PostId,
    pub author: ActorView<'a>,
    pub at: Millis,
    pub body: &'a str,
    pub body_html: &'a str,
    pub needs_reply: bool,
    pub images: Cow<'a, [AttachmentId]>,
    pub cites: Cow<'a, [ItemId]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub unread: Option<bool>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct SubmissionView<'a> {
    pub id: SubmissionId,
    pub by: ActorView<'a>,
    pub at: Millis,
    /// None: the item description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub target: Option<AttachmentId>,
    pub notes: Cow<'a, [NoteId]>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ReviewView<'a> {
    pub rounds: Vec<RoundView<'a>>,
    pub rejections: u8,
    pub overrides: u8,
    pub held_since: Option<Millis>,
    pub last_reviewed: Option<GitSha>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cap: Option<u8>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct RoundView<'a> {
    pub n: u16,
    pub from: Option<GitSha>,
    pub to: GitSha,
    pub report: Option<AttachmentId>,
    pub reviewer: Option<ActorView<'a>>,
    pub verdict: Option<Verdict>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub findings: Option<u16>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct QaView<'a> {
    pub phase: QaPhase,
    pub case_author: Option<ActorView<'a>>,
    pub cases: Option<AttachmentId>,
    pub case_reviewer: Option<ActorView<'a>>,
    pub case_verdict: Option<Verdict>,
    pub runs: Vec<RunView<'a>>,
    pub rejections: u8,
    pub overrides: u8,
    pub held_since: Option<Millis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cap: Option<u8>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<CaseReview>>", optional))]
    pub case_reviews: Cow<'a, [CaseReview]>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct RunView<'a> {
    pub attachment: AttachmentId,
    pub by: ActorView<'a>,
    pub head: GitSha,
    pub at: Millis,
    pub cases: Cow<'a, [CaseResult]>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct AssignmentView<'a> {
    pub dispatch: DispatchId,
    pub task: TaskId,
    pub worktree: &'a str,
    pub actor: ActorView<'a>,
    pub started: Millis,
    pub end: Option<Cow<'a, AssignmentEnd>>,
    pub last_pushed: Option<GitSha>,
    pub pause: Option<Cow<'a, Pause>>,
    pub worktree_fate: Option<Cow<'a, WorktreeFate>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub liveness: Option<LivenessView>,
    // Time of the latest push of `last_pushed` within this record (project-store D12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pushed_at: Option<Millis>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LivenessState {
    Working,
    Idle,
    Blocked,
    Gone,
    Unknown,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivenessView {
    pub state: LivenessState,
    pub since: Millis,
    pub heartbeat: Option<Millis>,
    pub observed_age_ms: Option<u64>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MatrixSource {
    Orca,
    AgentsOnly,
    Stale,
    Unavailable,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct AgentMatrixView<'a> {
    pub source: MatrixSource,
    pub read_at: Option<Millis>,
    #[serde(borrow)]
    pub reason: Option<Cow<'a, str>>,
    #[serde(borrow)]
    pub agents: Vec<AgentEntryView<'a>>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct AgentEntryView<'a> {
    pub name: &'a str,
    #[serde(borrow)]
    pub label: Cow<'a, str>,
    pub is_default: bool,
    /// Whether experts can run on this agent (`EXPERT_AGENTS`).
    #[serde(default)]
    pub expert: bool,
    #[serde(borrow)]
    pub models: Vec<ModelEntryView<'a>>,
    /// Set for an own-model agent: what its names take (custom-models D15).
    pub own: Option<OwnModelView>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ModelEntryView<'a> {
    pub id: &'a str,
    #[serde(borrow)]
    pub label: Cow<'a, str>,
    pub is_default: bool,
    pub efforts: Vec<Effort>,
    pub recommended: bool,
    /// A name the human saved for its agent (`ownModels`), not one Orca lists.
    #[serde(default)]
    pub saved: bool,
}

/// What an own-model agent takes, for its name field (custom-models D1, D15). `efforts` empty
/// for OpenCode.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnModelView {
    pub placeholder: String,
    pub hint: String,
    pub pattern: String,
    pub efforts: Vec<Effort>,
}

/// The saved names of one own-model agent, in order of adding. Inline in `OwnModelsView`: no
/// file of its own.
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnModelNames {
    pub agent: String,
    pub names: Vec<String>,
}

/// `GET /api/settings/models`, and the answer of `POST` and `DELETE` (custom-models D20).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnModelsView {
    #[cfg_attr(feature = "ts", ts(inline))]
    pub agents: Vec<OwnModelNames>,
}

/// `POST` (add) or `DELETE` (remove) `/api/settings/models`. The human, or the foreman with the
/// human's `quote` (custom-models D20).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnModelChange {
    pub agent: Box<str>,
    pub name: Box<str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quote: Option<Box<str>>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct MatrixStatusView<'a> {
    pub source: MatrixSource,
    pub read_at: Option<Millis>,
    #[serde(borrow)]
    pub reason: Option<Cow<'a, str>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartFlowRequest {
    pub key: IdemKey,
    pub capacity_override: Option<Box<str>>,
    /// Set: the start restarts the open assignment with this cause (Q7 b1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart_cause: Option<Box<str>>,
    /// Agent for this start only (`--use-agent`), with the human's quote when needed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub once: Option<crate::role_agent::OnceAgent>,
    #[serde(flatten)]
    pub phase: StartPhase,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "phase",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum StartPhase {
    Check,
    Record {
        lease: Option<Box<str>>,
        #[cfg_attr(feature = "ts", ts(inline))]
        receipt: StartReceipt,
    },
    Abort {
        lease: Box<str>,
        #[cfg_attr(feature = "ts", ts(inline))]
        reason: StartAbort,
        /// Orca's `blockedReason` of a start that failed while it waited (wait-permission D13).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        blocked: Option<Box<str>>,
        /// Terminal of that start, from the failed `worker-start` reply (wait-permission D13).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        terminal: Option<Handle>,
        /// Dispatch of that start, from the failed `worker-start` reply (wait-permission D13).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        dispatch: Option<DispatchId>,
    },
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StartAbort {
    OrcaMissing,
    Failed,
    Timeout,
    BadReceipt,
    PromptFile,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartReceipt {
    pub dispatch: DispatchId,
    pub task: TaskId,
    pub terminal: Handle,
    pub state: Box<str>,
    /// Built-in role the agent started with (`coordinator`); absent: a start without a role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Box<str>>,
    /// Orca id of the worktree this start created for a role start (Orca reports it as
    /// `reused`); also kept in `<data>/created-worktrees/<dispatch>` for `pernix worker`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_worktree: Option<Box<str>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartPlan {
    pub item: ItemId,
    pub lease: Box<str>,
    pub agent: Box<str>,
    pub model: Box<str>,
    pub worker_model: Option<Box<str>>,
    pub effort: Option<Effort>,
    pub pass_effort: bool,
    /// Effort set but not passed: why (D21).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort_note: Option<Box<str>>,
    pub repo_path: Box<str>,
    pub placement: Placement,
    pub base_branch: Option<Box<str>>,
    pub name: Box<str>,
    pub task_title: Box<str>,
    pub prompt: Box<str>,
    /// Set: start the agent with this built-in role (two-step start); absent: one `worker-start`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Box<str>>,
    /// The caller's current Orca handle, `--from`; absent: the environment handle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Handle>,
}

/// `POST /api/items/{id}/role-start`: what `pernix role start` asks before it starts anything.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RoleStartRequest {
    pub role: crate::role_agent::AgentRole,
    /// Agent for this start only (`--use-agent`), with the human's quote when needed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub once: Option<crate::role_agent::OnceAgent>,
}

/// The role's agent for this start and the Coordinator's own worktree, where it starts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleStartPlan {
    pub entry: crate::role_agent::RoleAgent,
    /// Orca id of the caller's worktree.
    pub worktree: Box<str>,
    pub worktree_path: Box<str>,
    /// The caller's current Orca handle, `--from`; absent: the environment handle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Handle>,
    /// Start lines of the experts of the role's part and of the whole item (R5.1, R5.2).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub experts: Vec<Box<str>>,
    /// The experts file can't be read: the start goes on without lines, and the CLI says so.
    #[serde(default)]
    pub experts_unread: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Placement {
    NewChild,
    NewTopLevel,
}

// ---- spec DAG (spec-engine C7, C8) ----

/// `ItemView.dag`: one row per coord in document order, removed kept (R9.1).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DagView {
    /// None when only lost tasks are known (no DAG on this clone).
    pub from: Option<AttachmentId>,
    pub at: Option<Millis>,
    pub approved: u16,
    /// Coords not removed.
    pub total: u16,
    pub coords: Vec<DagCoordView>,
    /// Tasks of a `dag` record lost to last-writer-wins, absent from this DAG (ruling a).
    pub lost: Vec<DagLostView>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DagCoordView {
    pub coord: Coord,
    pub title: Box<str>,
    pub state: DagState,
    pub round: u16,
    pub verdict: Option<DagVerdict>,
    pub rework: u8,
    pub task: TaskId,
    pub rework_task: Option<TaskId>,
    pub removed: bool,
    pub escalated_at: Option<Millis>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DagState {
    AwaitingImpl,
    Verifying,
    Approved,
    Escalated,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DagLostView {
    pub coord: Coord,
    pub task: TaskId,
}

/// `pernix spec validate --json` (R3.2).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TasksCheck {
    pub tasks: u32,
    pub depth: u32,
    pub issues: Vec<TaskIssue>,
}

impl TasksCheck {
    pub fn errors(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.level == IssueLevel::Error)
            .count()
    }
}

/// `POST /api/items/{id}/dag` body (CLI listener only).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DagRequest {
    /// Key of the commit this request makes (check commit or record).
    pub key: IdemKey,
    #[serde(flatten)]
    pub phase: DagPhase,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "phase",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum DagPhase {
    Check { op: DagOp },
    Record { lease: Box<str>, rec: DagRecord },
    Abort { lease: Box<str>, reason: Box<str> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum DagOp {
    Materialize {
        dry_run: bool,
    },
    ImplDone {
        coord: Coord,
        sha: GitSha,
        note: Option<Box<str>>,
    },
    VerifyDone {
        coord: Coord,
        verdict: DagVerdict,
        requests: Option<Box<str>>,
    },
}

/// Check phase answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub enum DagStep<'a> {
    /// Committed in check, or a replay.
    Done {
        applied: Box<Applied<'a>>,
        outcome: DagOutcome,
    },
    /// Lease None when `dry_run`.
    Plan(MaterializePlan),
    Mint {
        lease: Box<str>,
        kind: MintKind,
        coord: Coord,
        /// Verify round, or rework number.
        round: u16,
        spec: Box<str>,
        pick: Pick,
        isolation: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum DagOutcome {
    Approved,
    ReplayVerify { task: TaskId },
    ReplayVerdict { verdict: DagVerdict },
    Escalated { rejects: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MintKind {
    Verify,
    Rework,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterializePlan {
    pub lease: Option<Box<str>>,
    pub from: AttachmentId,
    /// Topological order.
    pub coords: Vec<PlanCoord>,
    /// Previous tasks to block: coords gone from Tasks, then lost tasks (ruling a).
    pub orphans: Vec<(Coord, TaskId)>,
    pub lease_until: Option<Millis>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanCoord {
    pub coord: Coord,
    pub title: Box<str>,
    pub spec: Box<str>,
    pub deps: Box<[Coord]>,
    pub pick: Pick,
    pub verify: VerifyMode,
    pub isolation: bool,
    pub prev: Option<Prev>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prev {
    pub task: TaskId,
    pub spec_hash: u64,
    pub removed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum DagRecord {
    Materialize {
        results: Vec<CoordResult>,
        orphans: Vec<OrphanResult>,
        failed: Option<(Coord, Box<str>)>,
        interrupted: bool,
    },
    Mint {
        task: TaskId,
    },
}

/// `pernix_rules::dag::Decision` as data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CoordAction {
    Unchanged,
    Create,
    Reintroduce,
    Replace,
    WarnCompleted,
    WarnDispatched,
    WarnUnknown,
}

/// `pernix_rules::dag::Orphan` as data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OrphanAction {
    Block,
    KeptCompleted,
    WarnDispatched,
    WarnUnknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordResult {
    pub coord: Coord,
    pub action: CoordAction,
    /// The task created (create, reintroduce, replace).
    pub task: Option<TaskId>,
    /// Dep task ids passed to `task-create` (or the current ones when unchanged).
    pub deps: Box<[TaskId]>,
    /// The previous task blocked (replace).
    pub blocked: Option<TaskId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrphanResult {
    pub coord: Coord,
    pub task: TaskId,
    pub action: OrphanAction,
}

/// `pernix_rules::MoveOption` as data (model cannot depend on rules).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct MoveView<'a> {
    pub to: Status,
    pub verdict: MoveVerdictView<'a>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub enum MoveVerdictView<'a> {
    Unreachable,
    Allowed {
        needs: Needs,
    },
    Rejected {
        error: Cow<'a, RuleError>,
        needs: Needs,
    },
}

/// `pernix_rules::Inputs` as data: inputs the caller must supply for the move.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Needs {
    pub reason: bool,
    pub quote: bool,
    #[serde(rename = "override")]
    pub override_: bool,
    pub confirm_drop: bool,
    pub superseded_by: bool,
    pub pr_ref: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub assignee: Option<bool>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHits {
    pub ids: Vec<ItemId>,
    pub at: Millis,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SealChange {
    Changed,
    Added,
    Removed,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealPathView<'a> {
    pub path: Cow<'a, str>,
    pub change: SealChange,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobInfo {
    pub size: u64,
    pub oid: GitSha,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealPathDiff {
    pub path: Box<str>,
    pub change: SealChange,
    pub text: Option<String>,
    pub truncated: bool,
    pub sealed: Option<BlobInfo>,
    pub current: Option<BlobInfo>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SealChanges {
    pub item: ItemId,
    pub sealed_commit: GitSha,
    pub paths: Vec<SealPathDiff>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Restored {
    pub item: ItemId,
    pub paths: Vec<SealPathView<'static>>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ItemPath<'a> {
    pub path: &'a str,
}

// ---- notes ----

/// `GET /api/items/{id}/attachments/{at}/notes` (R10.2), or `.../description/notes`: then
/// `attachment` is absent and `file` is `description`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct Notes<'a> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub attachment: Option<AttachmentId>,
    pub file: &'a str,
    pub notes: Vec<NoteView<'a>>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct NoteView<'a> {
    pub id: NoteId,
    pub number: u16,
    /// Attachment name; `description` for a note on the item description.
    pub file: &'a str,
    /// None: the item description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub target: Option<AttachmentId>,
    pub lines: LineRange,
    /// The lines' current text.
    pub excerpt: &'a str,
    /// The marked words, when the note has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quote: Option<&'a str>,
    pub author: ActorView<'a>,
    pub at: Millis,
    pub body: &'a str,
    pub body_html: &'a str,
    pub state: NoteState,
    pub submission: Option<SubmissionId>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoteState {
    Draft,
    Sent,
}

// ---- messages (foreman-messages C1, C5) ----

/// `GET /api/messages`: the foreman's state, then the messages, question, waiting.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Messages {
    pub foreman: ForemanState,
    pub messages: Vec<MessageView>,
}

/// Whether a foreman is running; `unknown` while Orca cannot tell.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ForemanState {
    Running,
    None,
    Unknown,
}

/// One foreman message. `path` on an image is set only on the CLI listener.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageView {
    pub id: MessageId,
    pub kind: MessageKind,
    pub state: MessageState,
    pub at: Millis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub project: Option<ProjectKey>,
    pub text: String,
    pub text_html: String,
    pub images: Vec<MessageImageView>,
    pub asks: Vec<MessageAskView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub result: Option<MessageResultView>,
}

/// An image of a message: `n` is its 1-based place.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageImageView {
    pub n: u32,
    pub name: String,
    pub media: MediaType,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub path: Option<String>,
}

/// A question of a message, with its answer when given.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageAskView {
    pub at: Millis,
    pub text: String,
    pub html: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub answer: Option<MessageAnswerView>,
}

/// The human's answer to a question.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageAnswerView {
    pub at: Millis,
    pub text: String,
}

/// The foreman's finish of a message.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageResultView {
    pub at: Millis,
    pub text: String,
    pub html: String,
    pub items: Vec<ItemId>,
}

/// `POST /api/messages`: a new message. Each image is checked against its staged record.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitMessage {
    pub kind: MessageKind,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub project: Option<ProjectKey>,
    pub images: Vec<NewAttachment>,
}

/// `POST /api/messages/{id}/answer`. `ask` is the question it answers, 1-based.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerMessage {
    pub ask: u32,
    pub text: String,
}

/// `POST /api/messages/{id}/ask`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskMessage {
    pub text: String,
}

/// `POST /api/messages/{id}/finish`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishMessage {
    pub text: String,
    pub items: Vec<ItemId>,
}

/// Kind of a message watch line: a new message, or an answer to one.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MessageEventKind {
    Message,
    MessageAnswer,
}

/// One message watch line (foreman-messages C3, C7). `n` is 0 for the message, else the answer's
/// number.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageEvent {
    pub id: MessageId,
    pub n: u32,
    pub at: Millis,
    pub kind: MessageEventKind,
    pub summary: String,
}

// ---- events ----

/// Event identity; no `seq` anywhere (R3.2).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct EventId<'a> {
    pub item: ItemId,
    pub key: &'a str,
    pub group: u16,
}

/// One live event (SSE `data:`).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct EventView<'a> {
    pub id: EventId<'a>,
    pub pos: u64,
    #[serde(serialize_with = "hex_u64", deserialize_with = "unhex_u64")]
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub boot: u64,
    pub at: Millis,
    pub actor: ActorView<'a>,
    pub channel: Channel,
    pub kind: EventKind,
    #[serde(borrow)]
    pub summary: Cow<'a, str>,
    pub detail: EventDetail<'a>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub thread: Option<ThreadId>,
}

// ---- watch (P7) ----

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EventIdent {
    pub item: ItemId,
    pub key: IdemKey,
    pub group: u16,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
#[serde(bound(deserialize = "'de: 'a"))]
#[allow(
    clippy::large_enum_variant,
    reason = "one line at a time, never stored in bulk"
)]
pub enum WatchLine<'a> {
    Event {
        event: EventView<'a>,
    },
    State {
        state: WatchState<'a>,
    },
    Message {
        message: MessageEvent,
    },
    Pause {
        pause: PauseEvent,
    },
    #[cfg_attr(feature = "ts", ts(skip))] // the web reads no watch lines
    News {
        news: NewsEvent,
    },
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub enum WatchState<'a> {
    DaemonUnavailable {
        #[serde(borrow)]
        reason: Cow<'a, str>,
    },
    DaemonOk,
    Replaced,
    StateReset,
    ProtocolMismatch {
        daemon: u32,
        cli: u32,
    },
    NotVerified {
        #[serde(borrow)]
        reason: Cow<'a, str>,
    },
    Exit {
        #[serde(borrow)]
        signal: Cow<'a, str>,
    },
    Resumed {
        since: Millis,
        items: u32,
        threads: u32,
        board: bool,
        sample: Cow<'a, [ItemId]>,
    },
    /// End of a drain's replay; the daemon sends nothing after it (doorbell R5.3).
    CaughtUp,
    /// A replay could not load `item`; its owed events are acked undelivered (doorbell R5.1).
    Unreadable {
        item: ItemId,
    },
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchHello {
    #[serde(serialize_with = "hex_u64", deserialize_with = "unhex_u64")]
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub watch: u64,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct WatchAck<'a> {
    #[serde(serialize_with = "hex_u64", deserialize_with = "unhex_u64")]
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub watch: u64,
    pub events: Cow<'a, [EventIdent]>,
    // Sent by `pernix watch --drain` with the ack of its last burst (doorbell R5.4).
    #[serde(default, rename = "caughtUp")]
    pub caught_up: bool,
}

/// A string that borrows unless escaped; serde borrows a bare `Cow<str>` field only, not one
/// inside `Option` or a sequence.
#[derive(Deserialize)]
struct CowStr<'a>(#[serde(borrow)] Cow<'a, str>);

fn opt_cow<'de: 'a, 'a, D: Deserializer<'de>>(d: D) -> Result<Option<Cow<'a, str>>, D::Error> {
    Ok(Option::<CowStr<'a>>::deserialize(d)?.map(|s| s.0))
}

/// Event kind, mapped from `Op` by the engine (design "Event kinds").
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EventKind {
    Created,
    Status,
    Field,
    Assign,
    Attach,
    Doc,
    ChangesRequested,
    Note,
    ThreadOpen,
    ThreadPost,
    ThreadState,
    Review,
    Qa,
    Pr,
    Override,
    Ruling,
    Lww,
    Report,
    /// Dead-worker watch line (assignee-start Q7 a2), not history.
    Attention,
    Dag,
    /// A consultation line (experts D11), not history.
    Consultation,
    /// Expert assignment lines (it_6ecb454421 D2): UI streams only, no doorbell.
    ItemExperts,
    /// A start failed while its agent waited (wait-permission D15), an item event.
    StartBlocked,
    /// An agent of the item started to wait for the person (wait-permission R9), not history.
    Wait,
    /// The item's agent waits changed (wait-permission R1.1, R3.1): UI streams only, not history.
    ItemWaits,
    /// Pernix woke an agent, or a wait was recorded or ended (quiet-items C3).
    Nudge,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub enum EventDetail<'a> {
    Op(Cow<'a, Op>),
    /// `read` = `pernix item notes <item id> <file name>`, or `--description`.
    ChangesRequested {
        op: Cow<'a, Op>,
        /// None: notes on the item description (`file` is `description`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        attachment: Option<AttachmentId>,
        #[serde(borrow)]
        file: Cow<'a, str>,
        submission: SubmissionId,
        notes: u16,
        #[serde(borrow)]
        read: Cow<'a, str>,
    },
    /// Item-scoped store report (R12.5), not history.
    Report(StoreErrorView<'a>),
    /// Dead worker of open record `dispatch` (assignee-start Q7 a2), not history.
    Attention {
        reason: FlagReason,
        dispatch: DispatchId,
    },
    /// A consultation line was recorded (experts D11), not history: UI streams only.
    Consultation {
        consultation: crate::id::ConsultId,
    },
    /// The item's expert assignments changed (it_6ecb454421 D7): UI streams only, not history.
    ItemExperts {
        item: ItemId,
    },
    /// An agent of the item started to wait for the person (wait-permission R9): a watch note, not history.
    Wait {
        wait: AgentWait,
    },
    /// The item's agent waits changed (wait-permission R1.1, R3.1): UI streams only, not history.
    ItemWaits {
        item: ItemId,
    },
}

// ---- system status (R15) ----

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct SystemStatus<'a> {
    pub daemon: DaemonInfo<'a>,
    pub orca: OrcaView<'a>,
    pub sync: SyncView<'a>,
    pub repos: Vec<RepoRow<'a>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub projects: Option<Vec<ProjectRow<'a>>>,
    #[serde(default, borrow, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub agents: Option<MatrixStatusView<'a>>,
    #[serde(
        rename = "inProgress",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub in_progress: Option<InProgressView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub footprint: Option<Footprint>,
}

/// Daemon self-measurement and watchdog state (footprint-soak R1.5). Integers only.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Footprint {
    /// Parts per million of one core over the newest span of at least 15 min (or since start).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cpu_ppm15: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cpu_span_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cpu_ppm1: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub rss_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub rss_peak_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub sample_age_ms: Option<u64>,
    pub limits: FootprintLimits,
    pub cpu: LimitState,
    pub rss: LimitState,
    /// Absent when `pernixd` runs without the counting allocator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub idle_tick_allocs: Option<u32>,
    pub items: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cold_scan_ms: Option<u64>,
    /// Never present together with `restored_at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub slowed: Option<Slowed>,
    /// Last time all rungs were restored; absent while slowed or if never slowed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub restored_at: Option<Millis>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FootprintLimits {
    pub cpu_ppm: u32,
    pub rss_bytes: u64,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub over_since: Option<Millis>,
    /// ppm for CPU, bytes for memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub peak: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub last: Option<EndedBreach>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndedBreach {
    pub start: Millis,
    pub end: Millis,
    pub peak: u64,
}

/// Orca tiers stepped slower by the watchdog.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slowed {
    /// 1-5, not shown in UI.
    pub rungs: u8,
    /// When the offset left 0; kept across further steps and partial restores.
    pub since: Millis,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ProjectRow<'a> {
    pub key: &'a str,
    pub name: &'a str,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct DaemonInfo<'a> {
    pub version: &'a str,
    pub build: &'a str,
    pub uptime_ms: u64,
    pub ui_addr: &'a str,
    pub ui: UiState,
    pub cli_socket: &'a str,
    /// `null` when no service is installed.
    pub starts_at_login: Option<StartsAtLogin>,
    pub orca_install_dir: Option<&'a str>,
    /// Watch journal found damaged at start and moved aside (R5.9); absent when it loaded clean.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub watch_journal: Option<JournalDamage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub read_marks: Option<JournalDamage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub web: Option<WebState>,
    // Machine host name read once at start; absent when the OS gives none (project-store D12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub host: Option<&'a str>,
    /// Added listen addresses and their states (listen-addresses C9); absent from older daemons.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<ListenEntry>>", optional))]
    pub listen: Vec<ListenEntry>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ServiceManager {
    Launchd,
    TaskScheduler,
    RunKey,
    Systemd,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartsAtLogin {
    pub manager: ServiceManager,
    /// `false` for `run-key`.
    pub crash_restart: bool,
}

/// When the damage was found and how many bytes were moved aside.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalDamage {
    pub at: Millis,
    pub bytes: u64,
}

/// `OrcaState` + ages + counts (model cannot depend on orca, R14.5).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct OrcaView<'a> {
    pub state: OrcaStateView<'a>,
    pub last_good_read: Option<u64>,
    pub terminals: u32,
    pub projects: u32,
    pub sections: [SectionAge<'a>; 9],
    // Orca runtime socket path (Windows: pipe name) last discovered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub socket: Option<Cow<'a, str>>,
    // Distinct terminals holding an open assignment record; absent when Orca is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub terminals_with_items: Option<u32>,
}

/// Method, reason and partial names are the orca enums' kebab names.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub enum OrcaStateView<'a> {
    Connected {
        app_version: &'a str,
        runtime_id: &'a str,
        protocol: Option<u32>,
        // Other hosts whose terminals Orca did not read; absent = none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        unread_hosts: Option<u32>,
        last_read: u64,
    },
    Degraded {
        app_version: &'a str,
        protocol: Option<u32>,
        cli: Vec<CliRouted<'a>>,
        off: Vec<MethodReason<'a>>,
        // Lists Orca cut short.
        partial: Vec<PartialList<'a>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        unread_hosts: Option<u32>,
        last_read: u64,
    },
    Unsupported {
        app_version: Option<&'a str>,
        reasons: Vec<MethodReason<'a>>,
    },
    Unavailable {
        reason: &'a str,
        since: u64,
    },
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct CliRouted<'a> {
    pub method: &'a str,
    pub reason: &'a str,
    pub floor_s: u32,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct MethodReason<'a> {
    pub method: &'a str,
    pub reason: &'a str,
}

/// A list Orca cut short: rows shown, and its total when Orca sent one. `reason` is always
/// "partial", kept so clients that read a `MethodReason` here still parse it.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct PartialList<'a> {
    pub method: &'a str,
    pub reason: &'a str,
    pub shown: u32,
    pub total: Option<u32>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct SectionAge<'a> {
    pub section: &'a str,
    pub path: ReadPath,
    pub age_ms: Option<u64>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReadPath {
    Socket,
    Cli,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct SyncView<'a> {
    pub repos_scanned: u32,
    pub last_push: Option<Millis>,
    pub last_fetch: Option<Millis>,
    pub commits_waiting: u32,
    pub own_logins: Cow<'a, [Box<str>]>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct RepoRow<'a> {
    /// Orca repo id: what route bodies name as `repo`.
    pub repo: &'a str,
    /// Orca display name (the id when Orca does not list the repo).
    pub name: &'a str,
    /// Main checkout path of the clone (AM4).
    pub path: &'a str,
    pub project: Option<&'a str>,
    pub login: Option<&'a str>,
    pub last_push: Option<Millis>,
    pub last_fetch: Option<Millis>,
    pub items: u32,
    pub state: RepoState<'a>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub machine: Option<&'a str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub ci: Option<CiStatusView<'a>>,
}

// CI recorder status of one repo (ci-recorder R8).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct CiStatusView<'a> {
    pub state: CiRecState,
    // eligible items in this repo
    pub items: u32,
    pub head_mismatch: u32,
    pub last_ok: Option<Millis>,
    pub next: Option<Millis>,
    // rate-limited only
    pub until: Option<Millis>,
    // gh-missing, and auth-failed once signing in is needed
    pub command: Option<&'a str>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CiRecState {
    Polling,
    Offline,
    AuthFailed,
    /// `gh` did not answer the token read in time, or was killed.
    GhStalled,
    GhMissing,
    RateLimited,
    NoAccess,
    BadOutput,
}

/// Screen 12 repo state (R15.2). `command` = the git command the human runs where helpers may prompt.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub enum RepoState<'a> {
    InSync,
    LocalCommitsOnly,
    PushFailing { reason: &'a str },
    PushNeedsCredentials { command: &'a str },
    FetchFailing { reason: &'a str },
    FetchNeedsCredentials { command: &'a str },
    NeedsLogin,
    SkippedNotGit,
    Unreadable { reason: &'a str },
}

// ---- errors (R6.5) ----

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct Error<'a> {
    pub kind: ErrorKind,
    pub detail: ErrorDetail<'a>,
    pub message: &'a str,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorKind {
    Rule,
    Store,
    Auth,
    NotVerified,
    ChannelNotAllowed,
    BadRequest,
    NotFound,
    TooLarge,
    Unavailable,
    /// A prompt-box run is open for another form (expert-settings D4).
    DraftBusy,
    /// The agent is not found on this computer (expert-settings D2, assist-agent D4).
    AgentMissing,
    /// The Form help agent is not in the list any more (assist-agent D7).
    AiHelpAgent,
    /// An expert save was refused; its code is in the detail (expert-projects D6).
    ExpertSave,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub enum ErrorDetail<'a> {
    Rule(Cow<'a, RuleError>),
    Store(StoreErrorView<'a>),
    NotVerified {
        reason: VerifyReason,
        data_age_ms: Option<u64>,
    },
    ChannelNotAllowed {
        kind: CmdTag,
        channel: Channel,
    },
    BadRequest {
        field: &'a str,
        /// The parser error of a body that failed to deserialize (TextError/IdError).
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        reason: Option<&'a str>,
    },
    NotFound {
        id: &'a str,
    },
    TooLarge {
        limit: u64,
    },
    Auth(AuthReason),
    Unavailable {
        reason: &'a str,
    },
    ExpertSave(ExpertSaveRefusal),
}

/// `pernix_store::StoreError` as data (model cannot depend on store): `code` = kebab variant name.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct StoreErrorView<'a> {
    pub code: &'a str,
    pub item: Option<ItemId>,
    #[serde(borrow, default, deserialize_with = "opt_cow")]
    pub path: Option<Cow<'a, str>>,
}

/// Why a CLI actor was not verified (R4).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum VerifyReason {
    NoRow,
    PaneMismatch,
    AmbiguousKey,
    /// Placeholder tab id.
    TabNotOpen,
    WorktreeMismatch,
    OrcaUnavailable,
    /// Terminals section is CLI-routed (R4.4).
    Stale,
    /// Peer is inside an Orca terminal and sent no complete claim: it is an agent, or its pane is
    /// not in `terminal.list`; `handle` when known.
    InOrcaTerminalWithoutClaim {
        handle: Option<Handle>,
    },
    PeerUnknown,
    /// Agent rows not fresh, read failed, Orca unavailable, partial read missing the pane's worktree
    /// (R3.2), or a cut `terminal.list` missing the handle (orca-reader R4.5).
    AgentStateUnknown,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuthReason {
    MissingToken,
    BadToken,
    /// design.md 401 `session-ended`.
    #[serde(rename = "session-ended")]
    NoSession,
    LinkInvalid,
    BadOrigin,
}

/// `POST /api/repos/migrate` body (migrate D3): one item per request, CLI only, no `ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrateRequest {
    pub repo: RepoKey,
    pub project: ProjectKey,
    pub dry_run: bool,
    pub item: MigrateItem,
}

/// One planned item grouped from the migrate sources (migrate "Data Models").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrateItem {
    /// Source key (migrate D2), e.g. `spec:<dir>` or `plan:<PlanId>`.
    pub source: Box<str>,
    /// Absorbed source keys.
    pub also: Box<[Box<str>]>,
    /// `<path>:<line>` for the Created quote.
    pub origin: Box<str>,
    pub ty: ItemType,
    pub created_status: Status,
    pub status: Status,
    pub human_go: bool,
    pub assignee: Assignee,
    pub title: Box<str>,
    pub description: Box<str>,
    pub outcome: Option<MigrateOutcome>,
    pub created: Option<Millis>,
    pub ended: Option<Millis>,
    pub docs: [Option<MigrateDoc>; 3],
    /// Non-doc files, name order.
    pub files: Box<[MigrateFile]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrateDoc {
    pub file: MigrateFile,
    pub gate: DocGate,
    pub created_at: Option<Millis>,
    pub updated_at: Option<Millis>,
    pub approved_at: Option<Millis>,
}

/// UTF-8 file bytes; media is derived from `name`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrateFile {
    pub name: Box<str>,
    pub text: Box<str>,
}

/// `Outcome` with `superseded` naming a source key; the daemon resolves it to an id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MigrateOutcome {
    Merged,
    Report,
    Dropped,
    Superseded(Box<str>),
}

/// `POST /api/repos/migrate` reply (migrate D3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrateResult {
    pub id: ItemId,
    pub result: MigrateStatus,
    pub warnings: Box<[Box<str>]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MigrateStatus {
    Created,
    Existing,
    Changed,
    Collision,
}

// ---- project store (project-store D8) ----

/// `?project=<key>[&retired=true][&before=<event id>][&limit=<n>]` of the project routes.
/// `before` and `limit` page `GET /api/project/history`. CLI and api only, no `ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectQuery {
    pub project: ProjectKey,
    pub retired: Option<bool>,
    pub before: Option<ProjectEventId>,
    pub limit: Option<u32>,
}

/// History rows per page when `limit` is absent.
pub const HISTORY_PAGE: u32 = 50;
/// Largest `limit` of `GET /api/project/history`.
pub const HISTORY_PAGE_MAX: u32 = 200;
/// A history page ends before the row that would pass this many bytes; one row at least.
pub const HISTORY_PAGE_BYTES: usize = 4 << 20;

/// `GET /api/project`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ProjectView<'a> {
    pub project: &'a str,
    #[serde(default, borrow, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub charter: Option<CharterView<'a>>,
    /// Charter versions off the current chain and not yet resolved (D4).
    pub conflicts: Vec<CharterView<'a>>,
    pub rulings: Vec<RulingView<'a>>,
    pub context: Vec<ContextView<'a>>,
    /// Open repos of the project on this clone.
    pub repos: u32,
    /// Display names of repos whose project data failed to parse (D16).
    pub unreadable: Vec<&'a str>,
    /// Project-level role agents, the last change of each role (it_59e90fcbf6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub role_agents: Option<Vec<crate::role_agent::RoleAgentSet>>,
    /// Live project experts, add order (experts D4). Instructions per D7a. Always set by
    /// pernixd; optional as `roleAgents` is.
    #[serde(default, borrow, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub experts: Option<Vec<ExpertView<'a>>>,
    /// The pause of this project, absent when it is not paused (pause-agents C7, R7.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pause: Option<PauseView>,
}

/// One consultation of an item: its turns, oldest first (experts D11).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ConsultSessionView<'a> {
    pub id: crate::id::ConsultId,
    /// Expert name as its first turn recorded it.
    pub expert_name: Cow<'a, str>,
    /// Agent of the expert as its first turn recorded it (`claude`, `antigravity`).
    #[serde(default)]
    pub expert_agent: Cow<'a, str>,
    /// Machine whose terminal runs the expert: that of the last turn's `started` line.
    pub machine: &'a str,
    /// Model of the expert's agent unit, as its first turn recorded it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub expert_model: Option<Cow<'a, str>>,
    pub turns: Vec<ConsultTurnView<'a>>,
    /// State of the open turn, from the last Orca row read; None when no turn is open.
    pub live: Option<ConsultLive>,
    /// The expert's terminal handle, only on its own machine while it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub terminal: Option<&'a str>,
    /// Computer of a global expert's chat when it is not this one (global experts D12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub from: Option<&'a str>,
}

/// One question and its end.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ConsultTurnView<'a> {
    pub turn: u32,
    pub at: Millis,
    /// Who asked this turn: any agent may follow up (D16).
    pub asker: ActorView<'a>,
    /// `coordinator` when the asker is the item's current assignee; derived at read time, so
    /// an old turn loses it when the coordinator is replaced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub asker_role: Option<crate::role_agent::AgentRole>,
    pub q: Cow<'a, str>,
    /// Set once the turn ended.
    pub ended_at: Option<Millis>,
    pub answer: Option<Cow<'a, str>>,
    pub cut: bool,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub failed: Option<crate::consult::FailReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub changed_while_working: Option<Vec<Cow<'a, str>>>,
    /// Files the asker named with `--file` (D8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub files: Option<Vec<ConsultFileView<'a>>>,
    /// Who stopped the turn, from its `stop` line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub stopped_by: Option<ActorView<'a>>,
    /// `sent_at` of the turn's `sent` line: `pernix expert wait` applies the turn rule (D6a 1).
    /// Only on the CLI listener, not in the web types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(skip))]
    pub sent_at: Option<Millis>,
    /// Git snapshot of the `sent` line: `wait` lists files changed since (D3). Only on the CLI
    /// listener.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(skip))]
    pub sent_git: Option<Cow<'a, crate::consult::GitSnapshot>>,
}

/// A file named in a question: name and size only.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ConsultFileView<'a> {
    pub name: Cow<'a, str>,
    pub bytes: u64,
}

/// An open turn: never stored, read from Orca (D11).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConsultLive {
    Answering,
    Waiting,
    Stopping,
}

/// Who added an expert and why, from its add event. Edits keep it (expert-settings D10).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ExpertAdded<'a> {
    pub by: ActorView<'a>,
    pub at: Millis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<Cow<'a, str>>,
}

/// One expert, of a project or for all projects on this computer. `instructions` is null, and
/// `instructionsHidden` true, for every reader but the human and the foreman (experts D7a).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ExpertView<'a> {
    /// Id of its add event.
    pub id: ProjectEventId,
    /// Id of its last add or edit event: the `rev` a turn records.
    pub rev: ProjectEventId,
    pub name: &'a str,
    /// "Ask it about".
    pub description: Cow<'a, str>,
    pub instructions: Option<Cow<'a, str>>,
    pub instructions_hidden: bool,
    pub agent: &'a str,
    pub model: Option<&'a str>,
    pub effort: Option<crate::item::Effort>,
    /// Author and time of its last add or edit.
    pub by: ActorView<'a>,
    pub at: Millis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<Cow<'a, str>>,
    /// Who added the expert, kept by its edits (expert-settings D10).
    pub added: ExpertAdded<'a>,
}

/// One expert as a name finds it (global-experts R3): flat JSON, `scope` says which kind.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "kebab-case")]
#[serde(bound(deserialize = "'de: 'a"))]
pub enum ExpertLookup<'a> {
    /// The project's own expert, with its copies in every project (expert-projects D9). The
    /// fields of `expert` stay flat beside `copies`.
    Project {
        #[serde(flatten)]
        #[cfg_attr(feature = "ts", ts(flatten))]
        expert: ExpertView<'a>,
        #[serde(default)]
        copies: Vec<CopyView<'a>>,
    },
    /// This computer's expert for all projects.
    Global(ExpertView<'a>),
    /// Known only from this item's record. Exists on `machine`.
    Elsewhere(ExpertElsewhere<'a>),
}

/// An expert known only on another computer (global-experts D6, expert-projects D8): from a
/// chat, an assigned row or a project git that is off there. `global`: the ask names the
/// global form. `last_asked` only for a chat.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ExpertElsewhere<'a> {
    pub name: Cow<'a, str>,
    pub machine: Cow<'a, str>,
    pub agent: crate::role_agent::RoleAgent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub last_asked: Option<Millis>,
    pub global: bool,
}

/// `GET /api/experts/all` (expert-projects D9, R12.12, R14.1, R14.2): every expert this computer
/// knows once, the projects that can be offered, and the projects whose experts can't be read.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ExpertsAll<'a> {
    pub experts: Vec<ExpertEverywhere<'a>>,
    pub projects: Vec<ProjectOffer>,
    pub unreadable: Vec<UnreadableProject>,
    pub default_git: bool,
    pub facts: ExpertFacts,
}

/// One expert with its newest text and every project it has here. `left` names the projects
/// where it is not live (only for an expert that is listed).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ExpertEverywhere<'a> {
    #[serde(flatten)]
    #[cfg_attr(feature = "ts", ts(flatten))]
    pub expert: ExpertView<'a>,
    pub global: bool,
    pub copies: Vec<CopyView<'a>>,
    pub left: Vec<LeftView>,
}

/// One live copy of an expert: its project, its git choice, its state and the text's author and
/// time (expert-projects D9, R7.5). `here` is false for a project Orca does not list.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct CopyView<'a> {
    pub project: ProjectKey,
    pub here: bool,
    pub git: bool,
    pub state: CopyState,
    pub reason: Option<ReasonView>,
    pub by: ActorView<'a>,
    pub at: Millis,
    pub text_in_repo: bool,
}

/// State of a copy: `in-step` has the newest text; `later` and `name-taken` wait with a reason.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CopyState {
    InStep,
    NameTaken,
    Later,
}

/// A project where a listed expert is not live: git switched off (`computer` names where its
/// copy is) or removed. `text_in_repo`: a repo here holds its text (expert-projects R3.10).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftView {
    pub project: ProjectKey,
    #[cfg_attr(feature = "ts", ts(type = "\"off\" | \"removed\""))]
    pub place: LeftPlace,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub computer: Option<Box<str>>,
    pub text_in_repo: bool,
}

/// Where an expert is not live in a project (see [`LeftView`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LeftPlace {
    Off,
    Removed,
}

/// A project the form can offer. `reason` is set when no repo can take a write (R12.13).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOffer {
    pub project: ProjectKey,
    pub reason: Option<ReasonView>,
}

/// A project whose experts this computer can't read, with the reason of one of its repos.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnreadableProject {
    pub project: ProjectKey,
    pub reason: ReasonView,
}

/// Facts the form and the list show (expert-projects R14.5, R14.6): what an item record stores
/// for a local expert, and this computer's Pernix name.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpertFacts {
    pub item_records: [ItemRecord; 5],
    pub git_off_records: [ItemRecord; 1],
    pub computer: Option<Box<str>>,
}

/// One datum an item record stores for an expert (expert-projects R2.6).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ItemRecord {
    Name,
    Agent,
    Computer,
    Questions,
    Answers,
}

/// What a prompt-box run answers: a new expert or a changed one (expert-settings D7). Saved only by the person.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpertDraft {
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub effort: Option<crate::item::Effort>,
}

/// Whether an expert's agent can run on this computer (expert-settings D9, R4).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExpertAvailability {
    Ok,
    NotInstalled,
    SignedOut,
    Unknown,
}

/// Whether a project added without a git choice gets the expert in its repo (expert-projects
/// R2.2). The only place of this value.
pub const DEFAULT_GIT: bool = false;

/// `POST /api/experts/save` body (expert-projects D5). `Save` with `expert` none makes a new one.
/// A definition field that is none keeps its newest text (R12.2).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ExpertSave {
    Save {
        expert: Option<ProjectEventId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        name: Option<Box<str>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        description: Option<Box<str>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        instructions: Option<Box<str>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        agent: Option<crate::role_agent::RoleAgent>,
        /// None: the change has no reason. The other fields keep their value.
        reason: Option<Box<str>>,
        projects: Vec<ProjectChange>,
    },
    /// `project` none = everywhere this computer knows the expert.
    Remove {
        expert: ProjectEventId,
        project: Option<ProjectKey>,
        reason: Option<Box<str>>,
    },
}

/// One project's change in an `ExpertSave::Save` (expert-projects D5).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ProjectChange {
    /// `git` none = `DEFAULT_GIT`.
    Add {
        project: ProjectKey,
        git: Option<bool>,
    },
    Remove {
        project: ProjectKey,
    },
    Git {
        project: ProjectKey,
        git: bool,
    },
}

/// Result of one project in an expert save (expert-projects D5).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Did {
    Edited,
    Added,
    Removed,
    GitOn,
    GitOff,
    Unchanged,
}

/// Outcome of one project in an expert save (expert-projects D5).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SaveCode {
    Done,
    Later,
    Failed,
}

/// Reason codes of a project, refusal, result or list (expert-projects D6).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExpertReason {
    ProjectNotHere,
    NoRepo,
    RepoOpening,
    /// A repo that is not open, mostly because opening it failed.
    RepoClosed,
    /// No GitHub login is chosen for the repo, its folder is not a git checkout, or Pernix has not
    /// scanned it yet.
    RepoNotSetUp,
    RepoReadOnly,
    DataUnreadable,
    NamesUnreadable,
    NameTaken,
    LocalStore,
    PlaceFirst,
    WriteFailed,
    RepoListIncomplete,
    ComputerNameMissing,
}

/// Code of a refused expert save (expert-projects D6). `NameTaken` is also an `ExpertReason`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExpertSaveCode {
    NameTaken,
    NotWritable,
    NoProject,
    NothingSaved,
    NoNewGlobal,
    NotInProject,
}

impl ExpertSaveCode {
    /// The kebab-case code the wire carries.
    pub const fn as_str(self) -> &'static str {
        match self {
            ExpertSaveCode::NameTaken => "name-taken",
            ExpertSaveCode::NotWritable => "not-writable",
            ExpertSaveCode::NoProject => "no-project",
            ExpertSaveCode::NothingSaved => "nothing-saved",
            ExpertSaveCode::NoNewGlobal => "no-new-global",
            ExpertSaveCode::NotInProject => "not-in-project",
        }
    }
}

/// A reason with its text and, for a repo, its name (expert-projects D5, D6).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReasonView {
    pub code: ExpertReason,
    pub repo: Option<Box<str>>,
    pub text: Box<str>,
}

/// One project of an expert save answer (expert-projects D5, R12.10).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSaved {
    pub project: ProjectKey,
    pub did: Did,
    pub code: SaveCode,
    pub reason: Option<ReasonView>,
    /// None after a removal.
    pub git: Option<bool>,
    pub text_in_repo: bool,
    pub held: u32,
    pub repos: u32,
    /// The name in the `off` line of this save, from a repo that took it. None for every other change.
    pub computer: Option<Box<str>>,
}

/// Answer of an expert save (expert-projects D5).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpertSaved {
    pub expert: ProjectEventId,
    /// Every project done and the edit not missing (R12.6).
    pub complete: bool,
    /// None = no edit in this save. false = its text is in no store.
    pub edit_saved: Option<bool>,
    pub projects: Vec<ProjectSaved>,
}

/// A refused expert save: `ErrorKind::ExpertSave` detail (expert-projects D6).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpertSaveRefusal {
    pub code: ExpertSaveCode,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub projects: Vec<ProjectRefusal>,
}

/// One project a refused expert save concerns.
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRefusal {
    pub project: ProjectKey,
    pub reason: Option<ReasonView>,
}

/// Whether the Form help's agent can run on this computer (assist-agent D8, R3.4). `not-offered`:
/// the agent is not in `AI_HELP_AGENTS`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AiHelpAvailability {
    Ok,
    NotInstalled,
    SignedOut,
    Unknown,
    NotOffered,
}

/// `GET /api/settings/form-help/state`: the Form help agent's state (assist-agent D8).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiHelpState {
    pub agent: Box<str>,
    #[cfg_attr(feature = "ts", ts(inline))]
    pub state: AiHelpAvailability,
}

/// `GET /api/settings/form-help` and `GET /api/settings/help-chats`: the setting (assist-agent D5,
/// Help chats 1 R12.2). `entry` None = default.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiHelpView {
    pub entry: Option<crate::role_agent::RoleAgent>,
    pub built_in: crate::role_agent::RoleAgent,
    /// The agents Form help can run on, `AI_HELP_AGENTS`.
    pub agents: Vec<Box<str>>,
    /// Oldest first, the current entry included.
    pub history: Vec<crate::role_agent::AiHelpSet>,
}

/// `PUT /api/settings/form-help` and `PUT /api/settings/help-chats`: the entry; `entry` null unsets
/// it. The human, or the foreman with the human's `quote` (assist-agent D6).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetAiHelp {
    pub entry: Option<crate::role_agent::RoleAgent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quote: Option<Box<str>>,
}

/// `POST /api/items/{id}/expert-start`: what `pernix expert ask` needs to start the expert
/// (experts D2). The one place its instructions leave pernixd. CLI only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpertStartView {
    /// The expert: a project expert by its add event, or this computer's global one.
    pub expert: crate::consult::ExpertRef,
    /// Id of its last add or edit event.
    pub rev: ProjectEventId,
    pub name: Box<str>,
    pub agent: crate::role_agent::RoleAgent,
    pub instructions: Box<str>,
    /// Orca's id of the worktree at the request's `folder`; none when Orca does not know it
    /// (it_03a183860d).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<Box<str>>,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct CharterView<'a> {
    pub rev: ProjectEventId,
    pub version: u32,
    pub text: &'a str,
    pub html: Cow<'a, str>,
    pub by: ActorView<'a>,
    pub at: Millis,
}

#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct RulingView<'a> {
    pub id: ProjectEventId,
    pub quote: &'a str,
    pub given: Millis,
    #[cfg_attr(
        feature = "ts",
        ts(type = r#""ui" | "thread" | "verbal" | "migrated""#)
    )]
    pub source: RulingSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub item: Option<ItemId>,
    pub by: ActorView<'a>,
    pub at: Millis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub retired_by: Option<ActorView<'a>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub retired_at: Option<Millis>,
}

/// Kind of a context entry: which of `ContextView`'s `path`, `link` and `text` it carries.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContextKind {
    Path,
    Link,
    Note,
}

/// `kind` names which of `path`, `link` and `text` is set. A note's `why` is its title.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextView<'a> {
    pub id: ProjectEventId,
    pub kind: ContextKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub path: Option<&'a str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub link: Option<&'a str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub text: Option<&'a str>,
    /// The one machine a note holds for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub machine: Option<&'a str>,
    /// The note this one changed. Two active notes with one `replaces` were changed apart:
    /// clients mark both until one is removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub replaces: Option<ProjectEventId>,
    pub why: &'a str,
    pub by: ActorView<'a>,
    pub at: Millis,
}

// A pernixd from before notes sends no `kind`: its entries are paths or links.
impl<'de: 'a, 'a> Deserialize<'de> for ContextView<'a> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        #[serde(bound(deserialize = "'de: 'a"))]
        struct Raw<'a> {
            id: ProjectEventId,
            #[serde(default)]
            kind: Option<ContextKind>,
            #[serde(default)]
            path: Option<&'a str>,
            #[serde(default)]
            link: Option<&'a str>,
            #[serde(default)]
            text: Option<&'a str>,
            #[serde(default)]
            machine: Option<&'a str>,
            #[serde(default)]
            replaces: Option<ProjectEventId>,
            why: &'a str,
            by: ActorView<'a>,
            at: Millis,
        }
        let r = Raw::deserialize(d)?;
        let kind = match (r.kind, r.path) {
            (Some(k), _) => k,
            (None, Some(_)) => ContextKind::Path,
            (None, None) => ContextKind::Link,
        };
        Ok(ContextView {
            id: r.id,
            kind,
            path: r.path,
            link: r.link,
            text: r.text,
            machine: r.machine,
            replaces: r.replaces,
            why: r.why,
            by: r.by,
            at: r.at,
        })
    }
}

/// History row kind; a non-expert event with `origin` is `migrated`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectEventKind {
    CharterSaved,
    RulingAdded,
    RulingRetired,
    ContextAdded,
    ContextRemoved,
    Migrated,
    RoleAgentSet,
    ExpertAdded,
    ExpertEdited,
    ExpertRemoved,
    ExpertGitOn,
    ExpertGitOff,
}

/// `GET /api/project/history`, newest first (R4.3).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(bound(deserialize = "'de: 'a"))]
pub struct ProjectEventView<'a> {
    pub id: ProjectEventId,
    pub kind: ProjectEventKind,
    pub by: ActorView<'a>,
    pub at: Millis,
    #[serde(default, borrow, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub charter: Option<CharterView<'a>>,
    /// The `base` version of a charter save (DV3).
    #[serde(default, borrow, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub previous: Option<CharterView<'a>>,
    #[serde(default, borrow, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub ruling: Option<RulingView<'a>>,
    #[serde(default, borrow, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub context: Option<ContextView<'a>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub role_agent: Option<crate::role_agent::RoleAgentSet>,
    /// The expert as this event left it; a removal shows its last definition (experts D7a).
    #[serde(default, borrow, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub expert: Option<ExpertView<'a>>,
}

/// `POST /api/project/commands` body.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum ProjectCommand {
    SaveCharter {
        /// Rev the edit started from; `null` when no charter exists yet.
        base: Option<ProjectEventId>,
        text: Box<str>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        resolves: Option<Box<[ProjectEventId]>>,
    },
    AddRuling {
        quote: Box<str>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        given: Option<Millis>,
        /// CLI only; the UI listener stores `ui` and refuses this field, so TS has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(skip))]
        source: Option<RulingSource>,
        /// Item id text, checked by the rules (R2.3).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        item: Option<Box<str>>,
    },
    RetireRuling {
        id: ProjectEventId,
    },
    AddContext {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        path: Option<Box<str>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        link: Option<Box<str>>,
        why: Box<str>,
    },
    RemoveContext {
        id: ProjectEventId,
    },
    /// A practical note (CLI only, the UI reads notes); `replaces` changes an active note.
    AddNote {
        title: Box<str>,
        text: Box<str>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        machine: Option<Box<str>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        replaces: Option<ProjectEventId>,
    },
    /// Project-level agent of a role; `entry` null unsets it. The human, or the foreman with
    /// the human's `quote` (it_59e90fcbf6).
    SetRoleAgent {
        role: crate::role_agent::AgentRole,
        entry: Option<crate::role_agent::RoleAgent>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        quote: Option<Box<str>>,
    },
    /// Human or foreman (experts D7). `agent` null = the built-in unit (D12). `git` none =
    /// `DEFAULT_GIT` (expert-projects D11).
    AddExpert {
        name: Box<str>,
        description: Box<str>,
        instructions: Box<str>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        agent: Option<crate::role_agent::RoleAgent>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        reason: Option<Box<str>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        git: Option<bool>,
    },
    /// Changes the fields given; the others keep their value.
    EditExpert {
        expert: ProjectEventId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        name: Option<Box<str>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        description: Option<Box<str>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        instructions: Option<Box<str>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        agent: Option<crate::role_agent::RoleAgent>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        reason: Option<Box<str>>,
    },
    RmExpert {
        expert: ProjectEventId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        reason: Option<Box<str>>,
    },
}

/// `PUT /api/settings/role-agents`: global agent of a role; `entry` null unsets it. The
/// human, or the foreman with the human's `quote` (it_59e90fcbf6).
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetRoleAgent {
    pub role: crate::role_agent::AgentRole,
    pub entry: Option<crate::role_agent::RoleAgent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quote: Option<Box<str>>,
}

/// `GET /api/settings/role-agents`: the last global change of each role set, and every one.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgents {
    pub role_agents: Vec<crate::role_agent::RoleAgentSet>,
    /// Oldest first, the current entries included.
    pub history: Vec<crate::role_agent::RoleAgentSet>,
    /// What a role without any entry uses. Absent from an older daemon.
    #[serde(default = "crate::role_agent::RoleAgent::builtin")]
    pub built_in: crate::role_agent::RoleAgent,
}

/// Reply of a project write (D5): how many of the project's repos hold the event. 0 and 0 for
/// an expert for all projects on this computer: no repo holds it.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectWriteResult {
    pub id: ProjectEventId,
    pub held: u32,
    pub repos: u32,
    pub summary: Box<str>,
    /// True when an expert save is not complete (expert-projects R12.6). Absent when complete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub partial: Option<bool>,
}

/// `POST /api/project/migrate` body (D10), CLI only, no `ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMigrateRequest {
    pub repo: RepoKey,
    pub dry_run: bool,
    pub part: ProjectMigratePart,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum ProjectMigratePart {
    Charter {
        text: Box<str>,
        origin: Box<str>,
    },
    Ruling {
        quote: Box<str>,
        given: Option<Millis>,
        origin: Box<str>,
    },
}

/// `POST /api/project/migrate` reply, CLI only, no `ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMigrateResult {
    pub id: Option<ProjectEventId>,
    pub result: MigrateStatus,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{MoveArgs, NewPost};
    use crate::text::parse_handle;

    /// R5.12: no live token in `{:?}`.
    #[test]
    fn token_bodies_redact_debug() {
        let x = SessionExchange {
            token: "tok-0pen".into(),
        };
        let t = SessionToken {
            url: "http://127.0.0.1:4417/#t=tok-0pen",
            expires_at: Millis(1),
        };
        for s in [format!("{x:?}"), format!("{t:?}")] {
            assert!(!s.contains("tok-0pen"), "{s}");
        }
    }

    #[test]
    fn cmd_tag_count() {
        assert_eq!(CmdTag::COUNT, 62);
        for (i, t) in CmdTag::ALL.into_iter().enumerate() {
            assert_eq!(t as usize, i);
        }
        let k = CommandKind::OpenThread(NewPost {
            body: "x".into(),
            needs_reply: false,
            images: Box::new([]),
            cites: Box::new([]),
            title: None,
        });
        assert_eq!(CmdTag::of(&k), CmdTag::OpenThread);
        assert_eq!(CmdTag::of(&CommandKind::Resume), CmdTag::Resume);
    }

    #[test]
    fn command_kind_is_internally_tagged() {
        let k: CommandKind = serde_json::from_str(
            r#"{"kind":"move","to":"in-progress","reason":null,"quote":null,"supersededBy":null,"pr":null}"#,
        )
        .unwrap();
        assert_eq!(
            k,
            CommandKind::Move(MoveArgs {
                to: Status::InProgress,
                reason: None,
                quote: None,
                superseded_by: None,
                pr: None,
            })
        );
        let k: CommandKind = serde_json::from_str(r#"{"kind":"resume"}"#).unwrap();
        assert_eq!(k, CommandKind::Resume);
        let k: CommandKind =
            serde_json::from_str(r#"{"kind":"set-skips","skips":["qa","pr"],"reason":"r"}"#)
                .unwrap();
        let CommandKind::SetSkips { skips, .. } = k else {
            panic!("{k:?}")
        };
        assert_eq!(serde_json::to_string(&skips).unwrap(), r#"["qa","pr"]"#);
        assert!(
            serde_json::from_str::<CommandKind>(r#"{"kind":"reopen-thread","thread":"th_xyz"}"#)
                .is_err()
        );
    }

    #[test]
    fn error_shape() {
        let e = Error {
            kind: ErrorKind::NotVerified,
            detail: ErrorDetail::NotVerified {
                reason: VerifyReason::InOrcaTerminalWithoutClaim {
                    handle: parse_handle("term_ab").ok(),
                },
                data_age_ms: None,
            },
            message: "m",
        };
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            r#"{"kind":"not-verified","detail":{"not-verified":{"reason":{"in-orca-terminal-without-claim":{"handle":"term_ab"}},"dataAgeMs":null}},"message":"m"}"#
        );
        let s = r#"{"kind":"not-verified","detail":{"not-verified":{"reason":"agent-state-unknown","dataAgeMs":3000}},"message":"m"}"#;
        let e: Error<'_> = serde_json::from_str(s).unwrap();
        assert_eq!(
            e.detail,
            ErrorDetail::NotVerified {
                reason: VerifyReason::AgentStateUnknown,
                data_age_ms: Some(3000),
            }
        );
        assert_eq!(serde_json::to_string(&e).unwrap(), s);
        let e = ErrorDetail::ChannelNotAllowed {
            kind: CmdTag::ApproveDoc,
            channel: Channel::CliTerminal,
        };
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            r#"{"channel-not-allowed":{"kind":"approve-doc","channel":"cli-terminal"}}"#
        );
    }

    #[test]
    fn boot_is_hex() {
        let h = Health {
            app: "pernix",
            version: "0.0.1",
            protocol: 1,
            pid: 7,
            boot: u64::MAX,
            ui: UiState::Ok,
        };
        assert_eq!(
            serde_json::to_string(&h).unwrap(),
            r#"{"app":"pernix","version":"0.0.1","protocol":1,"pid":7,"boot":"ffffffffffffffff","ui":"ok"}"#
        );
    }
}
