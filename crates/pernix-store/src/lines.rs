//! JSONL line DTOs per line kind, `Op` <-> JSON mapping, fold rules (R3, R4.5, D5, D7, D13).
//!
//! One DTO per line kind of design.md "JSONL lines"; field order = key order on disk.
//! Strings are [`S`]: borrowed from the model on write, from the read buffer on read
//! (owned only when the JSON holds escapes). Every value read goes through a P2 parser.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;
use std::io;
use std::marker::PhantomData;
use std::path::Path;

use pernix_model::dag::parse_coord;
use pernix_model::id::Kind;
use pernix_model::models;
use pernix_model::text::{
    check_body, check_branch, check_file_name, check_quote_stored, check_reason, check_title,
    check_worktree_path, parse_agent_name, parse_dispatch_id, parse_idem_key, parse_machine_name,
    parse_model_name, parse_task_id,
};
use pernix_model::{
    Actor, ActorRef, AgentActor, AgentModelChange, Approval, Assignee, AssignmentEnd,
    AssignmentRecord, Attachment, CaseResult, Channel, CheckState, ContentHash, Dag, DagChange,
    DagCoord, DagVerdict, Dependency, DocKind, DocSet, DocState, Event, Field, GitSha, History, Id,
    Item, ItemType, LineRange, LwwLoss, MachineName, MediaType, MergeRefusal, Millis, Note, NoteId,
    Nudge, Op, Origin, Pause, Pick, Post, PrState, ReviewRound, RoleAgentChange, Round, RunReport,
    Skips, SpikeAccept, SpikeState, Stage, StartRequest, Submission, TextError, TextField,
    ThreadState, VerifyMode, Waiver, WorktreeFate,
};
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};

use crate::error::{Corruption, StoreError};
use crate::text::{
    ActorText, Hex, KindText, OutcomeText, TimeText, approver_name, case_outcome_name,
    category_name, ci_name, decode_hex, doc_gate_name, doc_kind_name, effort_name, end_reason_name,
    field_name, item_type_name, media_name, nudge_to_name, nudge_why_name, open_step_name,
    override_of_name, parse_actor, parse_approver, parse_attachment_kind, parse_case_outcome,
    parse_category, parse_ci, parse_doc_gate, parse_doc_kind, parse_effort, parse_end_reason,
    parse_field, parse_item_type, parse_media, parse_nudge_to, parse_nudge_why, parse_open_step,
    parse_outcome, parse_override_of, parse_pr_verdict, parse_priority, parse_qa_phase, parse_size,
    parse_stage, parse_status, parse_time, parse_until, parse_verdict, parse_via, parse_wait_end,
    pr_verdict_name, priority_name, qa_phase_name, size_name, stage_name, status_name, until_name,
    verdict_name, via_name, wait_end_name,
};

type R<T> = Result<T, Corruption>;
type Check = fn(&str) -> Result<&str, TextError>;

// ---------------------------------------------------------------- strings

/// A JSON string value (D13).
#[derive(Debug)]
struct S<'a>(Cow<'a, str>);

impl Serialize for S<'_> {
    fn serialize<Z: Serializer>(&self, s: Z) -> Result<Z::Ok, Z::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for S<'a> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V<'a>(PhantomData<&'a ()>);
        impl<'de: 'a, 'a> Visitor<'de> for V<'a> {
            type Value = S<'a>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a string")
            }
            fn visit_borrowed_str<E: de::Error>(self, v: &'de str) -> Result<S<'a>, E> {
                Ok(S(Cow::Borrowed(v)))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<S<'a>, E> {
                Ok(S(Cow::Owned(v.to_owned())))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<S<'a>, E> {
                Ok(S(Cow::Owned(v)))
            }
        }
        d.deserialize_str(V(PhantomData))
    }
}

type O<'a> = Option<S<'a>>;

const fn b(s: &str) -> S<'_> {
    S(Cow::Borrowed(s))
}

fn o(v: &dyn fmt::Display) -> S<'static> {
    S(Cow::Owned(v.to_string()))
}

fn t(m: Millis) -> S<'static> {
    o(&TimeText(m))
}

fn hash_text(h: &ContentHash) -> S<'static> {
    S(Cow::Owned(format!("sha256:{}", Hex(&h.0))))
}

fn ob(s: Option<&str>) -> O<'_> {
    s.map(b)
}

impl S<'_> {
    fn time(&self) -> R<Millis> {
        parse_time(&self.0).ok_or(Corruption::Time)
    }

    fn id<K: Kind>(&self) -> R<Id<K>> {
        Id::parse(&self.0).map_err(Corruption::Id)
    }

    fn name<T>(&self, f: fn(&str) -> Option<T>) -> R<T> {
        f(&self.0).ok_or(Corruption::Name)
    }

    fn val<T>(&self, f: fn(&str) -> Result<T, TextError>) -> R<T> {
        f(&self.0).map_err(Corruption::Value)
    }

    fn sha(&self) -> R<GitSha> {
        self.val(GitSha::parse)
    }

    fn hash(&self) -> R<ContentHash> {
        let mut h = [0u8; 32];
        let ok = self
            .0
            .strip_prefix("sha256:")
            .is_some_and(|x| decode_hex(x.as_bytes(), &mut h));
        ok.then_some(ContentHash(h)).ok_or(Corruption::Name)
    }

    /// Validated by `check`, kept verbatim.
    fn text(self, check: Check) -> R<Box<str>> {
        check(&self.0).map_err(Corruption::Value)?;
        Ok(self.0.into())
    }
}

fn opt<A, T>(v: Option<A>, f: impl FnOnce(A) -> R<T>) -> R<Option<T>> {
    v.map(f).transpose()
}

fn otext(v: O<'_>, check: Check) -> R<Option<Box<str>>> {
    opt(v, |s| s.text(check))
}

// ---------------------------------------------------------------- actors (D7)

/// Item actor table: identity <-> `ActorRef::Agent(u16)`; unknown identities are appended (D7).
#[derive(Debug, Default)]
pub(crate) struct ActorTable(Vec<AgentActor>);

impl ActorTable {
    pub(crate) fn actors(&self) -> &[AgentActor] {
        &self.0
    }

    pub(crate) fn into_actors(self) -> Vec<AgentActor> {
        self.0
    }

    /// Actor text -> ref, appending an unknown agent identity.
    pub(crate) fn resolve(&mut self, s: &str) -> R<ActorRef> {
        Ok(match parse_actor(s).map_err(Corruption::Value)? {
            Actor::Human => ActorRef::Human,
            Actor::System => ActorRef::System,
            Actor::Agent(a) => ActorRef::Agent(self.intern(a)?),
        })
    }

    fn intern(&mut self, a: AgentActor) -> R<u16> {
        let i = self.0.iter().position(|x| *x == a).unwrap_or(self.0.len());
        let i = u16::try_from(i).map_err(|_| Corruption::Name)?;
        if usize::from(i) == self.0.len() {
            self.0.push(a);
        }
        Ok(i)
    }

    fn agent(&mut self, s: &S<'_>) -> R<u16> {
        match self.resolve(&s.0)? {
            ActorRef::Agent(i) => Ok(i),
            ActorRef::Human | ActorRef::System => Err(Corruption::Name),
        }
    }

    fn opt(&mut self, s: Option<&S<'_>>) -> R<Option<ActorRef>> {
        opt(s, |s| self.resolve(&s.0))
    }
}

fn actor_text(actors: &[AgentActor], r: ActorRef) -> R<S<'static>> {
    match r {
        ActorRef::Human => Ok(b("human")),
        ActorRef::System => Ok(b("system")),
        ActorRef::Agent(i) => actors
            .get(usize::from(i))
            .map(|a| o(&ActorText(&Actor::Agent(*a))))
            .ok_or(Corruption::Name),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "'de: 'a"))]
struct ActorLine<'a> {
    a: S<'a>,
}

pub(crate) fn write_actor(a: &AgentActor, out: &mut Vec<u8>) -> R<()> {
    line(
        &ActorLine {
            a: o(&ActorText(&Actor::Agent(*a))),
        },
        out,
    )
}

/// `actors.jsonl` line: interns the identity (dedupe by text).
pub(crate) fn read_actor(l: &[u8], actors: &mut ActorTable) -> R<()> {
    let x: ActorLine<'_> = parse(l)?;
    actors.agent(&x.a).map(drop)
}

// ---------------------------------------------------------------- shared objects

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct ApprovalDto<'a> {
    by: S<'a>,
    via: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quote: O<'a>,
    at: S<'a>,
    hash: S<'a>,
}

fn approval_dto(a: &Approval) -> ApprovalDto<'_> {
    ApprovalDto {
        by: b(approver_name(a.by)),
        via: b(via_name(a.via)),
        quote: ob(a.quote.as_deref()),
        at: t(a.at),
        hash: hash_text(&a.hash),
    }
}

fn approval_model(a: ApprovalDto<'_>) -> R<Approval> {
    Ok(Approval {
        by: a.by.name(parse_approver)?,
        via: a.via.name(parse_via)?,
        quote: otext(a.quote, check_quote_stored)?,
        at: a.at.time()?,
        hash: a.hash.hash()?,
    })
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct OutdatedDto<'a> {
    by: S<'a>,
    at: S<'a>,
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct DocDto<'a> {
    kind: S<'a>,
    gate: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    current: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    submitted_at: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    approval: Option<ApprovalDto<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    changes_on: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cases: Option<Vec<S<'a>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outdated: Option<OutdatedDto<'a>>,
}

/// The slots `ty` holds, in `DocKind` order: Spec all four, Task test cases only (R3.1).
/// A Spec's default test-cases slot is left out, so legacy three-entry files re-save byte for
/// byte; it loads back as the same default (R3.7).
fn docs_dto(docs: &[DocState; 4], ty: ItemType) -> Vec<DocDto<'_>> {
    DocKind::ALL
        .into_iter()
        .zip(docs)
        .filter(|(k, d)| match ty {
            ItemType::Task => *k == DocKind::TestCases,
            _ => *k != DocKind::TestCases || **d != DocState::default(),
        })
        .map(|(k, d)| DocDto {
            kind: b(doc_kind_name(k)),
            gate: b(doc_gate_name(d.gate)),
            current: d.current.map(|x| o(&x)),
            submitted_at: d.submitted_at.map(t),
            approval: d.approval.as_ref().map(approval_dto),
            changes_on: d.changes_on.map(|x| o(&x)),
            cases: d.cases.as_deref().map(|c| c.iter().map(|x| b(x)).collect()),
            outdated: d.outdated.map(|x| OutdatedDto {
                by: b(doc_kind_name(x.by)),
                at: t(x.at),
            }),
        })
        .collect()
}

/// Spec: four docs, or the legacy three with test cases `missing` (R3.7). Task: test cases
/// only. Any other shape is corrupt.
fn docs_model(v: Vec<DocDto<'_>>, ty: ItemType) -> R<[DocState; 4]> {
    use DocKind as K;
    let kinds: &[DocKind] = match (ty, v.len()) {
        (ItemType::Spec, 4) => &DocKind::ALL,
        (ItemType::Spec, 3) => &[K::Requirements, K::Design, K::Tasks],
        (ItemType::Task, 1) => &[K::TestCases],
        _ => return Err(Corruption::Name),
    };
    let mut out: [DocState; 4] = Default::default();
    for (d, &k) in v.into_iter().zip(kinds) {
        if d.kind.name(parse_doc_kind)? != k {
            return Err(Corruption::Name);
        }
        out[k as usize] = DocState {
            gate: d.gate.name(parse_doc_gate)?,
            current: opt(d.current, |s| s.id())?,
            submitted_at: opt(d.submitted_at, |s| s.time())?,
            approval: opt(d.approval, approval_model)?,
            changes_on: opt(d.changes_on, |s| s.id())?,
            cases: opt(d.cases, |c| {
                c.into_iter()
                    .map(|x| x.name(case_id))
                    .collect::<R<Box<[_]>>>()
            })?,
            outdated: opt(d.outdated, |x| {
                Ok(pernix_model::docs::Outdated {
                    by: x.by.name(parse_doc_kind)?,
                    at: x.at.time()?,
                })
            })?,
        };
    }
    Ok(out)
}

/// `TC<n>`, `n` 1-999 without a leading zero (R7.1).
fn case_id(s: &str) -> Option<Box<str>> {
    let n = s.strip_prefix("TC")?;
    let ok =
        (1..=3).contains(&n.len()) && !n.starts_with('0') && n.bytes().all(|c| c.is_ascii_digit());
    ok.then(|| s.into())
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct DepDto<'a> {
    target: S<'a>,
    until: S<'a>,
    added_at: S<'a>,
}

fn dep_dto(d: &Dependency) -> DepDto<'static> {
    DepDto {
        target: o(&d.target),
        until: b(until_name(d.until)),
        added_at: t(d.added_at),
    }
}

fn dep_model(d: &DepDto<'_>) -> R<Dependency> {
    Ok(Dependency {
        target: d.target.id()?,
        until: d.until.name(parse_until)?,
        added_at: d.added_at.time()?,
    })
}

fn skips_dto(s: Skips) -> Vec<S<'static>> {
    Stage::ALL
        .into_iter()
        .filter(|x| s.contains(*x))
        .map(|x| b(stage_name(x)))
        .collect()
}

fn skips_model(v: &[S<'_>]) -> R<Skips> {
    v.iter()
        .try_fold(Skips::NONE, |acc, s| Ok(acc.with(s.name(parse_stage)?)))
}

fn docset_dto(s: DocSet) -> Vec<S<'static>> {
    DocKind::ALL
        .into_iter()
        .filter(|x| s.contains(*x))
        .map(|x| b(doc_kind_name(x)))
        .collect()
}

fn docset_model(v: &[S<'_>]) -> R<DocSet> {
    v.iter()
        .try_fold(DocSet::NONE, |acc, s| Ok(acc.with(s.name(parse_doc_kind)?)))
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct WaiverDto<'a> {
    reason: S<'a>,
    follow_up: S<'a>,
}

fn waiver_dto(w: &Waiver) -> WaiverDto<'_> {
    WaiverDto {
        reason: b(&w.reason),
        follow_up: o(&w.follow_up),
    }
}

fn waiver_model(w: WaiverDto<'_>) -> R<Waiver> {
    Ok(Waiver {
        follow_up: w.follow_up.id()?,
        reason: w.reason.text(check_reason)?,
    })
}

/// A note; `w` is set on `notes.jsonl` lines, absent inside a `note-deleted` op.
#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct NoteDto<'a> {
    id: S<'a>,
    /// Absent: a note on the item description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: O<'a>,
    n: u16,
    from: u32,
    to: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quote: O<'a>,
    body: S<'a>,
    by: S<'a>,
    at: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sent: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    w: O<'a>,
}

fn note_dto<'n>(n: &'n Note, actors: &[AgentActor], w: Option<Millis>) -> R<NoteDto<'n>> {
    Ok(NoteDto {
        id: o(&n.id),
        target: n.target.map(|x| o(&x)),
        n: n.number,
        from: n.lines.start,
        to: n.lines.end,
        quote: ob(n.quote.as_deref()),
        body: b(&n.body),
        by: actor_text(actors, n.author)?,
        at: t(n.at),
        sent: n.sent.map(|x| o(&x)),
        w: w.map(t),
    })
}

fn note_model(n: NoteDto<'_>, actors: &mut ActorTable) -> R<(Note, Option<Millis>)> {
    let note = Note {
        id: n.id.id()?,
        target: opt(n.target, |s| s.id())?,
        number: n.n,
        lines: LineRange {
            start: n.from,
            end: n.to,
        },
        quote: otext(n.quote, check_body)?,
        author: actors.resolve(&n.by.0)?,
        at: n.at.time()?,
        sent: opt(n.sent, |s| s.id())?,
        body: n.body.text(check_body)?,
    };
    Ok((note, opt(n.w, |s| s.time())?))
}

// ---------------------------------------------------------------- history (R3, D5, D7, D17)

#[derive(Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'a"))]
struct HistLine<'a> {
    k: S<'a>,
    fp: S<'a>,
    at: S<'a>,
    a: S<'a>,
    /// Absent on pre-P5 lines (loads as `Unknown`); `Unknown` is never written (R4.12).
    #[serde(default = "unknown", skip_serializing_if = "is_unknown")]
    ch: Channel,
    #[serde(flatten)]
    op: OpDto<'a>,
}

fn unknown() -> Channel {
    Channel::Unknown
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes `&T`
fn is_unknown(c: &Channel) -> bool {
    *c == Channel::Unknown
}

/// `op` payloads: kebab variant names (= `text::OP_NAMES`), camelCase fields,
/// per-item indices as stable keys (`d` dispatch id, `run` run attachment id).
#[derive(Serialize, Deserialize)]
#[serde(
    tag = "op",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    bound(deserialize = "'de: 'a")
)]
enum OpDto<'a> {
    Created {
        status: S<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        quote: O<'a>,
    },
    Status {
        from: S<'a>,
        to: S<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: O<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        quote: O<'a>,
    },
    Outcome {
        outcome: S<'a>,
    },
    /// Absent side = `Assignee::None`.
    Assignee {
        #[serde(skip_serializing_if = "Option::is_none")]
        from: O<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to: O<'a>,
    },
    Title {
        from: S<'a>,
        to: S<'a>,
    },
    Description {
        from: S<'a>,
        to: S<'a>,
    },
    AgentModel {
        #[serde(skip_serializing_if = "Option::is_none")]
        from_agent: O<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        from_model: O<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to_agent: O<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to_model: O<'a>,
    },
    Effort {
        #[serde(skip_serializing_if = "Option::is_none")]
        from: O<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to: O<'a>,
    },
    Type {
        from: S<'a>,
        to: S<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        docs: Option<Vec<DocDto<'a>>>,
    },
    DependencyAdded(DepDto<'a>),
    DependencyRemoved(DepDto<'a>),
    Skips {
        from: Vec<S<'a>>,
        to: Vec<S<'a>>,
        reason: S<'a>,
    },
    /// `null` = Use default (auto-approve-default D2).
    AutoApprove {
        from: Option<Vec<S<'a>>>,
        to: Option<Vec<S<'a>>>,
    },
    /// `null` = Use default (auto-merge-default D2).
    AutoMerge {
        from: Option<bool>,
        to: Option<bool>,
    },
    MergeGranted,
    MergeRevoked,
    AttachmentAdded {
        attachment: S<'a>,
    },
    DocUploaded {
        doc: S<'a>,
        attachment: S<'a>,
    },
    DocSubmitted {
        doc: S<'a>,
    },
    DocApproved {
        doc: S<'a>,
        approval: ApprovalDto<'a>,
    },
    DocReset {
        doc: S<'a>,
        previous: ApprovalDto<'a>,
    },
    ChangesRequested {
        submission: S<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        doc: O<'a>,
    },
    NoteAdded {
        note: S<'a>,
    },
    NoteEdited {
        note: S<'a>,
        from: S<'a>,
        to: S<'a>,
    },
    NoteDeleted {
        note: NoteDto<'a>,
    },
    ThreadOpened {
        thread: S<'a>,
        post: S<'a>,
    },
    Post {
        thread: S<'a>,
        post: S<'a>,
    },
    ThreadResolved {
        thread: S<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: O<'a>,
    },
    ThreadReopened {
        thread: S<'a>,
    },
    AssignmentStarted {
        d: S<'a>,
    },
    AssignmentEnded {
        d: S<'a>,
        reason: S<'a>,
    },
    Paused {
        d: S<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        sha: O<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: O<'a>,
    },
    Resumed {
        d: S<'a>,
    },
    Branch {
        #[serde(skip_serializing_if = "Option::is_none")]
        from: O<'a>,
        to: S<'a>,
    },
    Push {
        sha: S<'a>,
    },
    ReviewOpened {
        round: u16,
    },
    ReviewReport {
        round: u16,
        verdict: S<'a>,
    },
    QaCases {
        attachment: S<'a>,
        paths: Vec<S<'a>>,
    },
    QaCaseReview {
        verdict: S<'a>,
    },
    QaRun {
        run: S<'a>,
    },
    Waiver {
        run: S<'a>,
        case: u16,
        #[serde(skip_serializing_if = "Option::is_none")]
        previous: Option<WaiverDto<'a>>,
    },
    PrOpened {
        number: u32,
        head: S<'a>,
    },
    PrCi {
        head: S<'a>,
        ci: S<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        checks: Option<Vec<CheckDto<'a>>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        run_url: O<'a>,
    },
    PrConflict {
        conflict: bool,
    },
    PrClosed {
        closed: bool,
    },
    DocOutdated {
        doc: S<'a>,
        by: S<'a>,
        asked: bool,
    },
    DocDecided {
        doc: S<'a>,
        fits: bool,
        reason: S<'a>,
    },
    Nudge {
        to: S<'a>,
        why: S<'a>,
        step: S<'a>,
    },
    Waits {
        what: S<'a>,
        until: S<'a>,
        again: bool,
    },
    WaitEnded {
        why: S<'a>,
    },
    PrVerdict {
        verdict: S<'a>,
    },
    Merged {
        sha: S<'a>,
    },
    Cleanup,
    Override {
        of: S<'a>,
        reason: S<'a>,
    },
    Ruling {
        quote: S<'a>,
    },
    StartRequested {
        agent: S<'a>,
        model: S<'a>,
        // Written only when set: lines before Q7 b1 stay byte-identical.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        restart: bool,
    },
    StartRequestCancelled {
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: O<'a>,
    },
    Lww {
        won_at: S<'a>,
        lost_at: S<'a>,
        item_md: S<'a>,
        state: S<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        fields: Option<Vec<S<'a>>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        won_on: O<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        lost_on: O<'a>,
    },
    /// The model's `DagChange` wire form (spec-engine C6).
    Dag {
        change: Box<DagChange>,
    },
    MergeRequested,
    MergeRefused {
        /// Not `at`: the history line already has that key.
        refused_at: S<'a>,
        head: S<'a>,
        message: S<'a>,
    },
    /// Absent `from` = undeclared.
    QaDeclared {
        #[serde(skip_serializing_if = "Option::is_none")]
        from: Option<bool>,
        to: bool,
    },
    SpikeReport {
        attachment: S<'a>,
    },
    /// `acceptedAt`: the line's own `at` key is the event time.
    SpikeAccepted {
        by: S<'a>,
        accepted_at: S<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        no_follow_up: O<'a>,
    },
    /// The model's `RoleAgentChange` wire form (it_59e90fcbf6).
    RoleAgent {
        change: Box<RoleAgentChange>,
    },
    Priority {
        #[serde(skip_serializing_if = "Option::is_none")]
        from: O<'a>,
        to: S<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        quote: O<'a>,
    },
    Size {
        #[serde(skip_serializing_if = "Option::is_none")]
        from: O<'a>,
        to: S<'a>,
    },
    Category {
        #[serde(skip_serializing_if = "Option::is_none")]
        from: O<'a>,
        to: S<'a>,
    },
}

/// History line of `e`; `seq` is never written (D17).
pub(crate) fn write_event(
    e: &Event,
    actors: &[AgentActor],
    assignments: &[AssignmentRecord],
    runs: &[RunReport],
    out: &mut Vec<u8>,
) -> R<()> {
    let h = HistLine {
        k: b(e.key.as_str()),
        fp: S(Cow::Owned(format!("{:016x}", e.fingerprint))),
        at: t(e.at),
        a: actor_text(actors, e.actor)?,
        ch: e.channel,
        op: op_dto(&e.op, actors, assignments, runs)?,
    };
    line(&h, out)
}

fn assignee_dto(a: Assignee, actors: &[AgentActor]) -> R<O<'static>> {
    match a {
        Assignee::None => Ok(None),
        Assignee::Human => Ok(Some(b("human"))),
        Assignee::Agent(i) => actor_text(actors, ActorRef::Agent(i)).map(Some),
    }
}

#[allow(clippy::too_many_lines)] // one arm per `Op` variant
fn op_dto<'e>(
    op: &'e Op,
    actors: &[AgentActor],
    assignments: &[AssignmentRecord],
    runs: &[RunReport],
) -> R<OpDto<'e>> {
    use OpDto as D;
    let d = |i: &u16| {
        assignments
            .get(usize::from(*i))
            .map(|r| o(&r.dispatch))
            .ok_or(Corruption::Name)
    };
    let run = |i: &u16| {
        runs.get(usize::from(*i))
            .map(|r| o(&r.attachment))
            .ok_or(Corruption::Name)
    };
    Ok(match op {
        Op::Created { status, quote } => D::Created {
            status: b(status_name(*status)),
            quote: ob(quote.as_deref()),
        },
        Op::Status {
            from,
            to,
            reason,
            quote,
        } => D::Status {
            from: b(status_name(*from)),
            to: b(status_name(*to)),
            reason: ob(reason.as_deref()),
            quote: ob(quote.as_deref()),
        },
        Op::Outcome(x) => D::Outcome {
            outcome: o(&OutcomeText(*x)),
        },
        Op::Assignee { from, to } => D::Assignee {
            from: assignee_dto(*from, actors)?,
            to: assignee_dto(*to, actors)?,
        },
        Op::Title { from, to } => D::Title {
            from: b(from),
            to: b(to),
        },
        Op::Description { from, to } => D::Description {
            from: b(from),
            to: b(to),
        },
        Op::AgentModel(c) => D::AgentModel {
            from_agent: c.from.0.as_ref().map(|x| b(x.as_str())),
            from_model: c.from.1.as_ref().map(|x| b(x.as_str())),
            to_agent: c.to.0.as_ref().map(|x| b(x.as_str())),
            to_model: c.to.1.as_ref().map(|x| b(x.as_str())),
        },
        Op::Effort { from, to } => D::Effort {
            from: from.as_ref().map(|x| b(effort_name(x))),
            to: to.as_ref().map(|x| b(effort_name(x))),
        },
        Op::Type { from, to, docs } => D::Type {
            from: b(item_type_name(*from)),
            to: b(item_type_name(*to)),
            docs: docs.as_deref().map(|d| docs_dto(d, *from)),
        },
        Op::DependencyAdded(x) => D::DependencyAdded(dep_dto(x)),
        Op::DependencyRemoved(x) => D::DependencyRemoved(dep_dto(x)),
        Op::Skips { from, to, reason } => D::Skips {
            from: skips_dto(*from),
            to: skips_dto(*to),
            reason: b(reason),
        },
        Op::AutoApprove { from, to } => D::AutoApprove {
            from: from.map(docset_dto),
            to: to.map(docset_dto),
        },
        Op::AutoMerge { from, to } => D::AutoMerge {
            from: *from,
            to: *to,
        },
        Op::MergeGranted => D::MergeGranted,
        Op::MergeRevoked => D::MergeRevoked,
        Op::AttachmentAdded(x) => D::AttachmentAdded { attachment: o(x) },
        Op::DocUploaded { doc, attachment } => D::DocUploaded {
            doc: b(doc_kind_name(*doc)),
            attachment: o(attachment),
        },
        Op::DocSubmitted(x) => D::DocSubmitted {
            doc: b(doc_kind_name(*x)),
        },
        Op::DocApproved { doc, approval } => D::DocApproved {
            doc: b(doc_kind_name(*doc)),
            approval: approval_dto(approval),
        },
        Op::DocReset { doc, previous } => D::DocReset {
            doc: b(doc_kind_name(*doc)),
            previous: approval_dto(previous),
        },
        Op::ChangesRequested { submission, doc } => D::ChangesRequested {
            submission: o(submission),
            doc: doc.map(|x| b(doc_kind_name(x))),
        },
        Op::NoteAdded(x) => D::NoteAdded { note: o(x) },
        Op::NoteEdited { note, from, to } => D::NoteEdited {
            note: o(note),
            from: b(from),
            to: b(to),
        },
        Op::NoteDeleted(x) => D::NoteDeleted {
            note: note_dto(x, actors, None)?,
        },
        Op::ThreadOpened { thread, post } => D::ThreadOpened {
            thread: o(thread),
            post: o(post),
        },
        Op::Post { thread, post } => D::Post {
            thread: o(thread),
            post: o(post),
        },
        Op::ThreadResolved { thread, note } => D::ThreadResolved {
            thread: o(thread),
            note: ob(note.as_deref()),
        },
        Op::ThreadReopened(x) => D::ThreadReopened { thread: o(x) },
        Op::AssignmentStarted { index } => D::AssignmentStarted { d: d(index)? },
        Op::AssignmentEnded { index, reason } => D::AssignmentEnded {
            d: d(index)?,
            reason: b(end_reason_name(*reason)),
        },
        Op::Paused { index, sha, note } => D::Paused {
            d: d(index)?,
            sha: sha.as_ref().map(|x| o(x)),
            note: ob(note.as_deref()),
        },
        Op::Resumed { index } => D::Resumed { d: d(index)? },
        Op::Branch { from, to } => D::Branch {
            from: ob(from.as_deref()),
            to: b(to),
        },
        Op::Push(x) => D::Push { sha: o(x) },
        Op::ReviewOpened { round } => D::ReviewOpened { round: *round },
        Op::ReviewReport { round, verdict } => D::ReviewReport {
            round: *round,
            verdict: b(verdict_name(*verdict)),
        },
        Op::QaCases { attachment, paths } => D::QaCases {
            attachment: o(attachment),
            paths: paths.iter().map(|p| b(p)).collect(),
        },
        Op::QaCaseReview(v) => D::QaCaseReview {
            verdict: b(verdict_name(*v)),
        },
        Op::QaRun { index } => D::QaRun { run: run(index)? },
        Op::Waiver {
            run: r,
            case,
            previous,
        } => D::Waiver {
            run: run(r)?,
            case: *case,
            previous: previous.as_deref().map(waiver_dto),
        },
        Op::PrOpened { number, head } => D::PrOpened {
            number: *number,
            head: o(head),
        },
        Op::PrCi {
            head,
            ci,
            checks,
            run_url,
        } => D::PrCi {
            head: o(head),
            ci: b(ci_name(*ci)),
            checks: checks.as_deref().map(|c| checks_dto(c)),
            run_url: run_url.as_deref().map(|u| b(u)),
        },
        Op::PrConflict(x) => D::PrConflict { conflict: *x },
        Op::PrClosed(x) => D::PrClosed { closed: *x },
        Op::DocOutdated { doc, by, asked } => D::DocOutdated {
            doc: b(doc_kind_name(*doc)),
            by: b(doc_kind_name(*by)),
            asked: *asked,
        },
        Op::DocDecided { doc, fits, reason } => D::DocDecided {
            doc: b(doc_kind_name(*doc)),
            fits: *fits,
            reason: b(reason),
        },
        Op::Nudge(n) => D::Nudge {
            to: b(nudge_to_name(n.to)),
            why: b(nudge_why_name(n.why)),
            step: b(open_step_name(n.step)),
        },
        Op::Waits { what, until, again } => D::Waits {
            what: b(what),
            until: t(*until),
            again: *again,
        },
        Op::WaitEnded { why } => D::WaitEnded {
            why: b(wait_end_name(*why)),
        },
        // The item view builds these from `experts.jsonl`; `history.jsonl` never carries them (D7).
        Op::ExpertAssigned { .. }
        | Op::ExpertChanged { .. }
        | Op::ExpertUnassigned { .. }
        | Op::StartBlocked(_)
        | Op::DocApprovedWithout { .. } => {
            return Err(Corruption::Name);
        }
        Op::PrVerdict(x) => D::PrVerdict {
            verdict: b(pr_verdict_name(*x)),
        },
        Op::Merged(x) => D::Merged { sha: o(x) },
        Op::Cleanup => D::Cleanup,
        Op::Override { of, reason } => D::Override {
            of: b(override_of_name(*of)),
            reason: b(reason),
        },
        Op::Ruling { quote } => D::Ruling { quote: b(quote) },
        Op::StartRequested {
            agent,
            model,
            restart,
        } => D::StartRequested {
            agent: b(agent.as_str()),
            model: b(model.as_str()),
            restart: *restart,
        },
        Op::StartRequestCancelled { reason } => D::StartRequestCancelled {
            reason: ob(reason.as_deref()),
        },
        Op::Lww(x) => D::Lww {
            won_at: t(x.won_at),
            lost_at: t(x.lost_at),
            item_md: b(&x.item_md),
            state: b(&x.state),
            fields: x
                .fields
                .as_deref()
                .map(|f| f.iter().map(|&f| b(field_name(f))).collect()),
            won_on: x.won_on.as_ref().map(|m| b(m.as_str())),
            lost_on: x.lost_on.as_ref().map(|m| b(m.as_str())),
        },
        Op::Dag(x) => D::Dag { change: x.clone() },
        Op::MergeRequested => D::MergeRequested,
        Op::MergeRefused(x) => D::MergeRefused {
            refused_at: t(x.at),
            head: o(&x.head),
            message: b(&x.message),
        },
        Op::QaDeclared { from, to } => D::QaDeclared {
            from: *from,
            to: *to,
        },
        Op::SpikeReport(x) => D::SpikeReport { attachment: o(x) },
        Op::SpikeAccepted(x) => D::SpikeAccepted {
            by: actor_text(actors, x.by)?,
            accepted_at: t(x.at),
            no_follow_up: ob(x.no_follow_up.as_deref()),
        },
        Op::RoleAgent(x) => D::RoleAgent { change: x.clone() },
        Op::Priority { from, to, quote } => D::Priority {
            from: from.map(|x| b(priority_name(x))),
            to: b(priority_name(*to)),
            quote: ob(quote.as_deref()),
        },
        Op::Size { from, to } => D::Size {
            from: from.map(|x| b(size_name(x))),
            to: b(size_name(*to)),
        },
        Op::Category { from, to } => D::Category {
            from: from.map(|x| b(category_name(x))),
            to: b(category_name(*to)),
        },
    })
}

/// History line -> `Event` with `seq` 0 (set by [`history`]). Dispatch and run keys resolve
/// against the item's folded assignments and QA runs.
pub(crate) fn read_event(
    l: &[u8],
    actors: &mut ActorTable,
    assignments: &[AssignmentRecord],
    runs: &[RunReport],
) -> R<Event> {
    let h: HistLine<'_> = parse(l)?;
    // `flatten` swallows unknown keys, so the line must equal its canonical re-render (R3.6).
    let mut same = Same(l);
    // Stored form: the line was written so, and a token must re-render as itself (custom-models D5).
    let rendered = models::stored(|| serde_json::to_writer(&mut same, &h));
    if rendered.is_err() || !same.0.is_empty() {
        return Err(Corruption::Json);
    }
    let mut fp = [0u8; 8];
    if !decode_hex(h.fp.0.as_bytes(), &mut fp) {
        return Err(Corruption::Name);
    }
    Ok(Event {
        seq: 0,
        at: h.at.time()?,
        actor: actors.resolve(&h.a.0)?,
        channel: h.ch,
        key: h.k.val(parse_idem_key)?,
        fingerprint: u64::from_be_bytes(fp),
        op: op_model(h.op, actors, assignments, runs)?,
    })
}

/// Writer that matches its input against the remaining bytes, failing on the first difference.
struct Same<'b>(&'b [u8]);

impl io::Write for Same<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let rest = self.0.strip_prefix(buf).ok_or(io::ErrorKind::InvalidData)?;
        self.0 = rest;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn assignee_model(v: Option<&S<'_>>, actors: &mut ActorTable) -> R<Assignee> {
    match actors.opt(v)? {
        None => Ok(Assignee::None),
        Some(ActorRef::Human) => Ok(Assignee::Human),
        Some(ActorRef::Agent(i)) => Ok(Assignee::Agent(i)),
        Some(ActorRef::System) => Err(Corruption::Name),
    }
}

#[allow(clippy::too_many_lines)] // one arm per `Op` variant
fn op_model(
    dto: OpDto<'_>,
    actors: &mut ActorTable,
    assignments: &[AssignmentRecord],
    runs: &[RunReport],
) -> R<Op> {
    use OpDto as D;
    let d = |s: &S<'_>| -> R<u16> {
        let id = s.val(parse_dispatch_id)?;
        let i = assignments.iter().position(|r| r.dispatch == id);
        i.and_then(|i| u16::try_from(i).ok())
            .ok_or(Corruption::Name)
    };
    let run = |s: &S<'_>| -> R<u16> {
        let id = s.id()?;
        let i = runs.iter().position(|r| r.attachment == id);
        i.and_then(|i| u16::try_from(i).ok())
            .ok_or(Corruption::Name)
    };
    let doc = |s: &S<'_>| s.name(parse_doc_kind);
    Ok(match dto {
        D::Created { status, quote } => Op::Created {
            status: status.name(parse_status)?,
            quote: otext(quote, check_quote_stored)?,
        },
        D::Status {
            from,
            to,
            reason,
            quote,
        } => Op::Status {
            from: from.name(parse_status)?,
            to: to.name(parse_status)?,
            reason: otext(reason, check_reason)?,
            quote: otext(quote, check_quote_stored)?,
        },
        D::Outcome { outcome } => Op::Outcome(outcome.name(parse_outcome)?),
        D::Assignee { from, to } => Op::Assignee {
            from: assignee_model(from.as_ref(), actors)?,
            to: assignee_model(to.as_ref(), actors)?,
        },
        D::Title { from, to } => Op::Title {
            from: from.text(check_title)?,
            to: to.text(check_title)?,
        },
        D::Description { from, to } => Op::Description {
            from: from.text(check_body)?,
            to: to.text(check_body)?,
        },
        D::AgentModel {
            from_agent,
            from_model,
            to_agent,
            to_model,
        } => Op::AgentModel(Box::new(AgentModelChange {
            from: (
                opt(from_agent, |s| s.val(parse_agent_name))?,
                opt(from_model, |s| s.val(parse_model_name))?,
            ),
            to: (
                opt(to_agent, |s| s.val(parse_agent_name))?,
                opt(to_model, |s| s.val(parse_model_name))?,
            ),
        })),
        D::Effort { from, to } => Op::Effort {
            from: opt(from, |s| s.name(parse_effort))?,
            to: opt(to, |s| s.name(parse_effort))?,
        },
        D::Type { from, to, docs } => {
            let from = from.name(parse_item_type)?;
            Op::Type {
                from,
                to: to.name(parse_item_type)?,
                docs: opt(docs, |d| docs_model(d, from))?.map(Box::new),
            }
        }
        D::DependencyAdded(x) => Op::DependencyAdded(dep_model(&x)?),
        D::DependencyRemoved(x) => Op::DependencyRemoved(dep_model(&x)?),
        D::Skips { from, to, reason } => Op::Skips {
            from: skips_model(&from)?,
            to: skips_model(&to)?,
            reason: reason.text(check_reason)?,
        },
        D::AutoApprove { from, to } => Op::AutoApprove {
            from: from.as_deref().map(docset_model).transpose()?,
            to: to.as_deref().map(docset_model).transpose()?,
        },
        D::AutoMerge { from, to } => Op::AutoMerge { from, to },
        D::MergeGranted => Op::MergeGranted,
        D::MergeRevoked => Op::MergeRevoked,
        D::AttachmentAdded { attachment } => Op::AttachmentAdded(attachment.id()?),
        D::DocUploaded { doc: k, attachment } => Op::DocUploaded {
            doc: doc(&k)?,
            attachment: attachment.id()?,
        },
        D::DocSubmitted { doc: k } => Op::DocSubmitted(doc(&k)?),
        D::DocApproved { doc: k, approval } => Op::DocApproved {
            doc: doc(&k)?,
            approval: Box::new(approval_model(approval)?),
        },
        D::DocReset { doc: k, previous } => Op::DocReset {
            doc: doc(&k)?,
            previous: Box::new(approval_model(previous)?),
        },
        D::ChangesRequested { submission, doc: k } => Op::ChangesRequested {
            submission: submission.id()?,
            doc: opt(k.as_ref(), doc)?,
        },
        D::NoteAdded { note } => Op::NoteAdded(note.id()?),
        D::NoteEdited { note, from, to } => Op::NoteEdited {
            note: note.id()?,
            from: from.text(check_body)?,
            to: to.text(check_body)?,
        },
        D::NoteDeleted { note } => {
            let (n, w) = note_model(note, actors)?;
            if w.is_some() {
                return Err(Corruption::Name);
            }
            Op::NoteDeleted(Box::new(n))
        }
        D::ThreadOpened { thread, post } => Op::ThreadOpened {
            thread: thread.id()?,
            post: post.id()?,
        },
        D::Post { thread, post } => Op::Post {
            thread: thread.id()?,
            post: post.id()?,
        },
        D::ThreadResolved { thread, note } => Op::ThreadResolved {
            thread: thread.id()?,
            note: otext(note, check_body)?,
        },
        D::ThreadReopened { thread } => Op::ThreadReopened(thread.id()?),
        D::AssignmentStarted { d: k } => Op::AssignmentStarted { index: d(&k)? },
        D::AssignmentEnded { d: k, reason } => Op::AssignmentEnded {
            index: d(&k)?,
            reason: reason.name(parse_end_reason)?,
        },
        D::Paused { d: k, sha, note } => Op::Paused {
            index: d(&k)?,
            sha: opt(sha, |s| s.sha())?,
            note: otext(note, check_body)?,
        },
        D::Resumed { d: k } => Op::Resumed { index: d(&k)? },
        D::Branch { from, to } => Op::Branch {
            from: otext(from, check_branch)?,
            to: to.text(check_branch)?,
        },
        D::Push { sha } => Op::Push(sha.sha()?),
        D::ReviewOpened { round } => Op::ReviewOpened { round },
        D::ReviewReport { round, verdict } => Op::ReviewReport {
            round,
            verdict: verdict.name(parse_verdict)?,
        },
        D::QaCases { attachment, paths } => Op::QaCases {
            attachment: attachment.id()?,
            paths: paths.into_iter().map(|p| p.0.into()).collect(),
        },
        D::QaCaseReview { verdict } => Op::QaCaseReview(verdict.name(parse_verdict)?),
        D::QaRun { run: k } => Op::QaRun { index: run(&k)? },
        D::Waiver {
            run: k,
            case,
            previous,
        } => Op::Waiver {
            run: run(&k)?,
            case,
            previous: opt(previous, waiver_model)?.map(Box::new),
        },
        D::PrOpened { number, head } => Op::PrOpened {
            number,
            head: head.sha()?,
        },
        D::PrCi {
            head,
            ci,
            checks,
            run_url,
        } => Op::PrCi {
            head: head.sha()?,
            ci: ci.name(parse_ci)?,
            checks: opt(checks, checks_model)?.map(|c| Box::new(c.into_vec())),
            run_url: otext(run_url, check_url)?.map(|u| Box::new(u.into())),
        },
        D::PrConflict { conflict } => Op::PrConflict(conflict),
        D::PrClosed { closed } => Op::PrClosed(closed),
        D::DocOutdated { doc: d, by, asked } => Op::DocOutdated {
            doc: doc(&d)?,
            by: doc(&by)?,
            asked,
        },
        D::DocDecided {
            doc: d,
            fits,
            reason,
        } => Op::DocDecided {
            doc: doc(&d)?,
            fits,
            reason: reason.text(check_reason)?,
        },
        D::Nudge { to, why, step } => Op::Nudge(Nudge {
            to: to.name(parse_nudge_to)?,
            why: why.name(parse_nudge_why)?,
            step: step.name(parse_open_step)?,
        }),
        D::Waits { what, until, again } => Op::Waits {
            what: what.text(check_reason)?,
            until: until.time()?,
            again,
        },
        D::WaitEnded { why } => Op::WaitEnded {
            why: why.name(parse_wait_end)?,
        },
        D::PrVerdict { verdict } => Op::PrVerdict(verdict.name(parse_pr_verdict)?),
        D::Merged { sha } => Op::Merged(sha.sha()?),
        D::Cleanup => Op::Cleanup,
        D::Override { of, reason } => Op::Override {
            of: of.name(parse_override_of)?,
            reason: reason.text(check_reason)?,
        },
        D::Ruling { quote } => Op::Ruling {
            quote: quote.text(check_quote_stored)?,
        },
        D::StartRequested {
            agent,
            model,
            restart,
        } => Op::StartRequested {
            agent: agent.val(parse_agent_name)?,
            model: model.val(parse_model_name)?,
            restart,
        },
        D::StartRequestCancelled { reason } => Op::StartRequestCancelled {
            reason: otext(reason, check_reason)?,
        },
        D::Lww {
            won_at,
            lost_at,
            item_md,
            state,
            fields,
            won_on,
            lost_on,
        } => Op::Lww(Box::new(LwwLoss {
            won_at: won_at.time()?,
            lost_at: lost_at.time()?,
            item_md: item_md.0.into(),
            state: state.0.into(),
            fields: opt(fields, |f| f.iter().map(|f| f.name(parse_field)).collect())?,
            won_on: opt(won_on, |m| m.val(parse_machine_name))?,
            lost_on: opt(lost_on, |m| m.val(parse_machine_name))?,
        })),
        D::Dag { change } => Op::Dag(change),
        D::MergeRequested => Op::MergeRequested,
        D::MergeRefused {
            refused_at,
            head,
            message,
        } => Op::MergeRefused(Box::new(MergeRefusal {
            at: refused_at.time()?,
            head: head.sha()?,
            message: message.text(check_reason)?,
        })),
        D::QaDeclared { from, to } => Op::QaDeclared { from, to },
        D::SpikeReport { attachment } => Op::SpikeReport(attachment.id()?),
        D::SpikeAccepted {
            by,
            accepted_at,
            no_follow_up,
        } => Op::SpikeAccepted(Box::new(SpikeAccept {
            by: actors.resolve(&by.0)?,
            at: accepted_at.time()?,
            no_follow_up: otext(no_follow_up, check_reason)?,
        })),
        D::RoleAgent { change } => {
            if let Some(q) = &change.quote {
                check_quote_stored(q).map_err(Corruption::Value)?;
            }
            Op::RoleAgent(change)
        }
        D::Priority { from, to, quote } => Op::Priority {
            from: opt(from, |s| s.name(parse_priority))?,
            to: to.name(parse_priority)?,
            quote: otext(quote, check_quote_stored)?,
        },
        D::Size { from, to } => Op::Size {
            from: opt(from, |s| s.name(parse_size))?,
            to: to.name(parse_size)?,
        },
        D::Category { from, to } => Op::Category {
            from: opt(from, |s| s.name(parse_category))?,
            to: to.name(parse_category)?,
        },
    })
}

/// The `lww` event of D8: actor `system`, key `lww-<16 hex of sha256(loser unit)>`, fp 0,
/// `at = max(wrote)`. Same loser bytes give the same line on every clone, so union dedupes it.
/// `fields` (empty = omitted) and the machines come from the two units (DS12); the key does not.
pub(crate) fn lww_event(
    won_at: Millis,
    lost_at: Millis,
    item_md: &str,
    state: &str,
    fields: Vec<Field>,
    won_on: Option<MachineName>,
    lost_on: Option<MachineName>,
) -> Event {
    let h = Sha256::new()
        .chain_update(item_md)
        .chain_update(state)
        .finalize();
    let key = format!("lww-{}", Hex(h.get(..8).unwrap_or_default()));
    Event {
        seq: 0,
        at: won_at.max(lost_at),
        actor: ActorRef::System,
        channel: Channel::System,
        key: parse_idem_key(&key).expect("lww key is 20 key-safe chars"),
        fingerprint: 0,
        op: Op::Lww(Box::new(LwwLoss {
            won_at,
            lost_at,
            item_md: item_md.into(),
            state: state.into(),
            fields: (!fields.is_empty()).then(|| fields.into()),
            won_on,
            lost_on,
        })),
    }
}

/// `seq` 1..n in file order (after dedupe), then continuity check (D5, D17).
pub(crate) fn history(mut events: Vec<Event>) -> R<History> {
    for (seq, e) in (1..).zip(&mut events) {
        e.seq = seq;
    }
    History::from_persisted(events).map_err(Corruption::Seq)
}

// ---------------------------------------------------------------- assignments.jsonl

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct EndDto<'a> {
    at: S<'a>,
    reason: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cause: O<'a>,
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct PauseDto<'a> {
    at: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: O<'a>,
}

/// `"removed"` | `{"kept":"<reason>"}`.
#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "lowercase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
enum FateDto<'a> {
    Removed,
    Kept(S<'a>),
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct AssignLine<'a> {
    d: S<'a>,
    t: S<'a>,
    wt: S<'a>,
    a: S<'a>,
    started: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end: Option<EndDto<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pushed: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pause: Option<PauseDto<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fate: Option<FateDto<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    m: O<'a>,
    w: S<'a>,
}

/// Snapshot line keyed by dispatch id.
pub(crate) fn write_assignment(
    r: &AssignmentRecord,
    actors: &[AgentActor],
    w: Millis,
    out: &mut Vec<u8>,
) -> R<()> {
    let x = AssignLine {
        d: o(&r.dispatch),
        t: o(&r.task),
        wt: b(&r.worktree),
        a: actor_text(actors, ActorRef::Agent(r.actor))?,
        started: t(r.started),
        end: r.end.as_ref().map(|e| EndDto {
            at: t(e.at),
            reason: b(end_reason_name(e.reason)),
            cause: ob(e.cause.as_deref()),
        }),
        pushed: r.last_pushed.as_ref().map(|x| o(x)),
        pause: r.pause.as_ref().map(|p| PauseDto {
            at: t(p.at),
            sha: p.sha.as_ref().map(|x| o(x)),
            note: ob(p.note.as_deref()),
        }),
        fate: r.worktree_fate.as_ref().map(|f| match f {
            WorktreeFate::Removed => FateDto::Removed,
            WorktreeFate::Kept(why) => FateDto::Kept(b(why)),
        }),
        m: r.machine.as_ref().map(|m| b(m.as_str())),
        w: t(w),
    };
    line(&x, out)
}

/// Record and its `w`; fold by `dispatch` with [`fold`].
pub(crate) fn read_assignment(l: &[u8], actors: &mut ActorTable) -> R<(AssignmentRecord, Millis)> {
    let x: AssignLine<'_> = parse(l)?;
    let r = AssignmentRecord {
        dispatch: x.d.val(parse_dispatch_id)?,
        task: x.t.val(parse_task_id)?,
        actor: actors.agent(&x.a)?,
        started: x.started.time()?,
        end: opt(x.end, |e| {
            Ok(AssignmentEnd {
                at: e.at.time()?,
                reason: e.reason.name(parse_end_reason)?,
                cause: otext(e.cause, check_reason)?,
            })
        })?,
        last_pushed: opt(x.pushed, |s| s.sha())?,
        pause: opt(x.pause, |p| {
            Ok(Pause {
                at: p.at.time()?,
                sha: opt(p.sha, |s| s.sha())?,
                note: otext(p.note, check_body)?,
            })
        })?,
        worktree_fate: opt(x.fate, |f| match f {
            FateDto::Removed => Ok(WorktreeFate::Removed),
            FateDto::Kept(why) => why.text(check_reason).map(WorktreeFate::Kept),
        })?,
        machine: opt(x.m, |m| m.val(parse_machine_name))?,
        worktree: x.wt.text(check_worktree_path)?,
    };
    Ok((r, x.w.time()?))
}

// ---------------------------------------------------------------- attachments.jsonl (R4)

/// Known media name, or `{"other": "<type>"}`.
#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields, bound(deserialize = "'de: 'a"))]
enum MediaDto<'a> {
    Name(S<'a>),
    Other { other: S<'a> },
}

/// `"item"` | `{"thread": "th_…", "post": "po_…"}`.
#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields, bound(deserialize = "'de: 'a"))]
enum OriginDto<'a> {
    Item(S<'a>),
    Post { thread: S<'a>, post: S<'a> },
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct AttLine<'a> {
    id: S<'a>,
    name: S<'a>,
    media: MediaDto<'a>,
    size: u64,
    hash: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lines: Option<u32>,
    kind: S<'a>,
    origin: OriginDto<'a>,
    by: S<'a>,
    at: S<'a>,
}

pub(crate) fn write_attachment(a: &Attachment, actors: &[AgentActor], out: &mut Vec<u8>) -> R<()> {
    let x = AttLine {
        id: o(&a.id),
        name: b(&a.name),
        media: match (&a.media, media_name(&a.media)) {
            (_, Some(n)) => MediaDto::Name(b(n)),
            (MediaType::Other(m), None) => MediaDto::Other { other: b(m) },
            _ => return Err(Corruption::Name),
        },
        size: a.size,
        hash: hash_text(&a.hash),
        lines: a.lines,
        kind: o(&KindText(a.kind)),
        origin: match a.origin {
            Origin::Item => OriginDto::Item(b("item")),
            Origin::Post { thread, post } => OriginDto::Post {
                thread: o(&thread),
                post: o(&post),
            },
        },
        by: actor_text(actors, a.by)?,
        at: t(a.at),
    };
    line(&x, out)
}

pub(crate) fn read_attachment(l: &[u8], actors: &mut ActorTable) -> R<Attachment> {
    let x: AttLine<'_> = parse(l)?;
    Ok(Attachment {
        id: x.id.id()?,
        media: match x.media {
            MediaDto::Name(n) => n.name(parse_media)?,
            MediaDto::Other { other } => MediaType::Other(other.0.into()),
        },
        size: x.size,
        hash: x.hash.hash()?,
        lines: x.lines,
        kind: x.kind.name(parse_attachment_kind)?,
        origin: match x.origin {
            OriginDto::Item(s) if s.0 == "item" => Origin::Item,
            OriginDto::Item(_) => return Err(Corruption::Name),
            OriginDto::Post { thread, post } => Origin::Post {
                thread: thread.id()?,
                post: post.id()?,
            },
        },
        by: actors.resolve(&x.by.0)?,
        at: x.at.time()?,
        name: x.name.text(check_file_name)?,
    })
}

// ---------------------------------------------------------------- threads/<th>.jsonl

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct PostDto<'a> {
    id: S<'a>,
    by: S<'a>,
    at: S<'a>,
    body: S<'a>,
    needs_reply: bool,
    images: Vec<S<'a>>,
    cites: Vec<S<'a>>,
}

#[derive(Serialize, Deserialize)]
#[serde(
    tag = "t",
    rename_all = "lowercase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
enum ThreadLine<'a> {
    Open {
        by: S<'a>,
        at: S<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        title: O<'a>,
    },
    Post(PostDto<'a>),
    /// `open: true`, or `by` + `at` (+ `note`) for resolved.
    State {
        #[serde(skip_serializing_if = "Option::is_none")]
        open: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        by: O<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        at: O<'a>,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: O<'a>,
        w: S<'a>,
    },
}

/// One `threads/<th>.jsonl` line, read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ThreadRec {
    Open {
        by: ActorRef,
        at: Millis,
        title: Option<Box<str>>,
    },
    Post(Post),
    /// Snapshot; fold with max `w`.
    State(ThreadState, Millis),
}

pub(crate) fn write_thread_open(
    by: ActorRef,
    at: Millis,
    title: Option<&str>,
    actors: &[AgentActor],
    out: &mut Vec<u8>,
) -> R<()> {
    let x = ThreadLine::Open {
        by: actor_text(actors, by)?,
        at: t(at),
        title: ob(title),
    };
    line(&x, out)
}

pub(crate) fn write_post(p: &Post, actors: &[AgentActor], out: &mut Vec<u8>) -> R<()> {
    let x = ThreadLine::Post(PostDto {
        id: o(&p.id),
        by: actor_text(actors, p.author)?,
        at: t(p.at),
        body: b(&p.body),
        needs_reply: p.needs_reply,
        images: p.images.iter().map(|x| o(x)).collect(),
        cites: p.cites.iter().map(|x| o(x)).collect(),
    });
    line(&x, out)
}

pub(crate) fn write_thread_state(
    s: &ThreadState,
    actors: &[AgentActor],
    w: Millis,
    out: &mut Vec<u8>,
) -> R<()> {
    let x = match s {
        ThreadState::Open => ThreadLine::State {
            open: Some(true),
            by: None,
            at: None,
            note: None,
            w: t(w),
        },
        ThreadState::Resolved { by, at, note } => ThreadLine::State {
            open: None,
            by: Some(actor_text(actors, *by)?),
            at: Some(t(*at)),
            note: ob(note.as_deref()),
            w: t(w),
        },
    };
    line(&x, out)
}

pub(crate) fn read_thread_line(l: &[u8], actors: &mut ActorTable) -> R<ThreadRec> {
    Ok(match parse(l)? {
        ThreadLine::Open { by, at, title } => ThreadRec::Open {
            by: actors.resolve(&by.0)?,
            at: at.time()?,
            title: otext(title, thread_title)?,
        },
        ThreadLine::Post(p) => ThreadRec::Post(Post {
            id: p.id.id()?,
            author: actors.resolve(&p.by.0)?,
            at: p.at.time()?,
            needs_reply: p.needs_reply,
            images: p.images.iter().map(S::id).collect::<R<_>>()?,
            cites: p.cites.iter().map(S::id).collect::<R<_>>()?,
            body: p.body.text(check_body)?,
        }),
        ThreadLine::State {
            open,
            by,
            at,
            note,
            w,
        } => {
            let s = match (open, by, at) {
                (Some(true), None, None) if note.is_none() => ThreadState::Open,
                (None, Some(by), Some(at)) => ThreadState::Resolved {
                    by: actors.resolve(&by.0)?,
                    at: at.time()?,
                    note: otext(note, check_body)?,
                },
                _ => return Err(Corruption::Name),
            };
            ThreadRec::State(s, w.time()?)
        }
    })
}

/// F4: `check_title` plus no control chars (api-gaps-2 DD2).
fn thread_title(s: &str) -> Result<&str, TextError> {
    let t = check_title(s)?;
    if t.chars().any(char::is_control) {
        return Err(TextError::Shape {
            field: TextField::Title,
        });
    }
    Ok(t)
}

// ---------------------------------------------------------------- notes.jsonl (R4.5)

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct SubDto<'a> {
    id: S<'a>,
    by: S<'a>,
    at: S<'a>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: O<'a>,
    notes: Vec<S<'a>>,
}

#[derive(Serialize, Deserialize)]
#[serde(
    tag = "t",
    rename_all = "lowercase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
enum NotesLine<'a> {
    Note(NoteDto<'a>),
    Del { id: S<'a>, w: S<'a> },
    Sub(SubDto<'a>),
}

/// One `notes.jsonl` line, read. Notes fold by id with max `w` (a `Del` winning drops it).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotesRec {
    Note(Note, Millis),
    Del(NoteId, Millis),
    Sub(Submission),
}

pub(crate) fn write_note(n: &Note, actors: &[AgentActor], w: Millis, out: &mut Vec<u8>) -> R<()> {
    line(&NotesLine::Note(note_dto(n, actors, Some(w))?), out)
}

pub(crate) fn write_note_del(id: NoteId, w: Millis, out: &mut Vec<u8>) -> R<()> {
    line(
        &NotesLine::Del {
            id: o(&id),
            w: t(w),
        },
        out,
    )
}

pub(crate) fn write_submission(s: &Submission, actors: &[AgentActor], out: &mut Vec<u8>) -> R<()> {
    let x = NotesLine::Sub(SubDto {
        id: o(&s.id),
        by: actor_text(actors, s.by)?,
        at: t(s.at),
        target: s.target.map(|x| o(&x)),
        notes: s.notes.iter().map(|x| o(x)).collect(),
    });
    line(&x, out)
}

pub(crate) fn read_notes_line(l: &[u8], actors: &mut ActorTable) -> R<NotesRec> {
    Ok(match parse(l)? {
        NotesLine::Note(n) => match note_model(n, actors)? {
            (n, Some(w)) => NotesRec::Note(n, w),
            (_, None) => return Err(Corruption::Name),
        },
        NotesLine::Del { id, w } => NotesRec::Del(id.id()?, w.time()?),
        NotesLine::Sub(s) => NotesRec::Sub(Submission {
            id: s.id.id()?,
            by: actors.resolve(&s.by.0)?,
            at: s.at.time()?,
            target: opt(s.target, |x| x.id())?,
            notes: s.notes.iter().map(S::id).collect::<R<_>>()?,
        }),
    })
}

// ---------------------------------------------------------------- reviews.jsonl

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct ReviewLine<'a> {
    n: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: O<'a>,
    to: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    by: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    verdict: O<'a>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    findings: Option<u16>,
    w: S<'a>,
}

/// Snapshot line keyed by round `n`.
pub(crate) fn write_review(
    r: &ReviewRound,
    actors: &[AgentActor],
    w: Millis,
    out: &mut Vec<u8>,
) -> R<()> {
    let x = ReviewLine {
        n: r.n,
        from: r.from.as_ref().map(|x| o(x)),
        to: o(&r.to),
        report: r.report.map(|x| o(&x)),
        by: opt(r.reviewer, |a| actor_text(actors, a))?,
        verdict: r.verdict.map(|v| b(verdict_name(v))),
        findings: r.findings,
        w: t(w),
    };
    line(&x, out)
}

pub(crate) fn read_review(l: &[u8], actors: &mut ActorTable) -> R<(ReviewRound, Millis)> {
    let x: ReviewLine<'_> = parse(l)?;
    let r = ReviewRound {
        n: x.n,
        from: opt(x.from, |s| s.sha())?,
        to: x.to.sha()?,
        report: opt(x.report, |s| s.id())?,
        reviewer: actors.opt(x.by.as_ref())?,
        verdict: opt(x.verdict, |s| s.name(parse_verdict))?,
        findings: x.findings,
    };
    Ok((r, x.w.time()?))
}

// ---------------------------------------------------------------- qa.jsonl

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct CaseDto<'a> {
    case: S<'a>,
    outcome: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    waiver: Option<WaiverDto<'a>>,
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct QaLine<'a> {
    run: S<'a>,
    by: S<'a>,
    head: S<'a>,
    at: S<'a>,
    cases: Vec<CaseDto<'a>>,
    w: S<'a>,
}

/// Snapshot line keyed by the run attachment id.
pub(crate) fn write_qa_run(
    r: &RunReport,
    actors: &[AgentActor],
    w: Millis,
    out: &mut Vec<u8>,
) -> R<()> {
    let x = QaLine {
        run: o(&r.attachment),
        by: actor_text(actors, r.by)?,
        head: o(&r.head),
        at: t(r.at),
        cases: r
            .cases
            .iter()
            .map(|c| CaseDto {
                case: b(&c.case),
                outcome: b(case_outcome_name(c.outcome)),
                waiver: c.waiver.as_ref().map(waiver_dto),
            })
            .collect(),
        w: t(w),
    };
    line(&x, out)
}

pub(crate) fn read_qa_run(l: &[u8], actors: &mut ActorTable) -> R<(RunReport, Millis)> {
    let x: QaLine<'_> = parse(l)?;
    let r = RunReport {
        attachment: x.run.id()?,
        by: actors.resolve(&x.by.0)?,
        head: x.head.sha()?,
        at: x.at.time()?,
        cases: x
            .cases
            .into_iter()
            .map(|c| {
                Ok(CaseResult {
                    outcome: c.outcome.name(parse_case_outcome)?,
                    waiver: opt(c.waiver, waiver_model)?,
                    // A Spec case path or a free name (`qa run --case TC1=pass`), like `Op::Waiver` (R5.1).
                    case: c.case.0.into(),
                })
            })
            .collect::<R<_>>()?,
    };
    Ok((r, x.w.time()?))
}

// ---------------------------------------------------------------- state.json (D8)

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct ReviewDto<'a> {
    rejections: u8,
    overrides: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    held_since: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_reviewed: O<'a>,
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct QaDto<'a> {
    phase: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    case_author: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cases: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    case_review: Option<(S<'a>, S<'a>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    case_reviews: Vec<CaseReviewDto<'a>>,
    rejections: u8,
    overrides: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    held_since: O<'a>,
}

/// One per-case verdict of the phase 1 case review (F6).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "'de: 'a"))]
struct CaseReviewDto<'a> {
    case: S<'a>,
    verdict: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: O<'a>,
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct PrDto<'a> {
    number: u32,
    head: S<'a>,
    ci: S<'a>,
    ci_at: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    checks: Option<Vec<CheckDto<'a>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    run_url: O<'a>,
    conflict: bool,
    verdict: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    verdict_at: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permission: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    merged: O<'a>,
    /// Absent until the PR closed unmerged (it_a420aa4cb8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    closed_at: O<'a>,
    cleanup_done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    verdict_head: O<'a>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    merge_request: Option<MergeRequestDto<'a>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    merge_refused: Option<MergeRefusedDto<'a>>,
}

/// `PrState.merge_request` in `state.json` (R8.2).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "'de: 'a"))]
struct MergeRequestDto<'a> {
    by: S<'a>,
    at: S<'a>,
}

/// `PrState.merge_refused` in `state.json` (R8.7).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "'de: 'a"))]
struct MergeRefusedDto<'a> {
    at: S<'a>,
    head: S<'a>,
    message: S<'a>,
}

/// One recorded CI check (F1a, F1c).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "'de: 'a"))]
struct CheckDto<'a> {
    name: S<'a>,
    state: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: O<'a>,
    at: S<'a>,
}

const fn check_state_name(s: CheckState) -> &'static str {
    match s {
        CheckState::Pass => "pass",
        CheckState::Fail => "fail",
        CheckState::Running => "running",
    }
}

fn parse_check_state(s: &str) -> Option<CheckState> {
    [CheckState::Pass, CheckState::Fail, CheckState::Running]
        .into_iter()
        .find(|x| check_state_name(*x) == s)
}

/// Read-side shape check for recorded URLs (design DS5): `https://`, <= 2048 B, no space or control.
fn check_url(s: &str) -> Result<&str, TextError> {
    let field = pernix_model::TextField::Body;
    let ok = s.len() <= 2048
        && s.strip_prefix("https://").is_some_and(|r| !r.is_empty())
        && !s.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then_some(s).ok_or(TextError::Shape { field })
}

fn checks_dto(c: &[pernix_model::Check]) -> Vec<CheckDto<'_>> {
    c.iter()
        .map(|c| CheckDto {
            name: b(&c.name),
            state: b(check_state_name(c.state)),
            url: c.url.as_deref().map(b),
            at: t(c.at),
        })
        .collect()
}

fn checks_model(c: Vec<CheckDto<'_>>) -> R<Box<[pernix_model::Check]>> {
    c.into_iter()
        .map(|c| {
            Ok(pernix_model::Check {
                name: c.name.text(check_title)?,
                state: c.state.name(parse_check_state)?,
                url: otext(c.url, check_url)?,
                at: c.at.time()?,
            })
        })
        .collect()
}

/// `state.json` key `dag` (spec-engine design "state.json key"); optional keys skipped when
/// none, false, zero or empty.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "'de: 'a"))]
struct DagDto<'a> {
    from: S<'a>,
    hash: S<'a>,
    at: S<'a>,
    coords: Vec<DagCoordDto<'a>>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes `&T`
const fn zero(n: &u8) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct DagCoordDto<'a> {
    coord: S<'a>,
    title: S<'a>,
    task: S<'a>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    replaced: Vec<S<'a>>,
    agent: S<'a>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: O<'a>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    effort: O<'a>,
    verify: S<'a>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    isolation: bool,
    spec_hash: S<'a>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    removed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rounds: Vec<RoundDto<'a>>,
    #[serde(default, skip_serializing_if = "zero")]
    rework: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rework_task: O<'a>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    approved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    escalated: O<'a>,
    #[serde(default, skip_serializing_if = "zero")]
    grants: u8,
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct RoundDto<'a> {
    sha: S<'a>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    verify_task: O<'a>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    verdict: O<'a>,
    at: S<'a>,
}

const fn dag_verdict_name(v: DagVerdict) -> &'static str {
    match v {
        DagVerdict::Approve => "approve",
        DagVerdict::Reject => "reject",
    }
}

fn parse_dag_verdict(s: &str) -> Option<DagVerdict> {
    [DagVerdict::Approve, DagVerdict::Reject]
        .into_iter()
        .find(|x| dag_verdict_name(*x) == s)
}

fn dag_dto(d: &Dag) -> DagDto<'_> {
    DagDto {
        from: o(&d.from),
        hash: hash_text(&d.hash),
        at: t(d.at),
        coords: d
            .coords
            .iter()
            .map(|c| DagCoordDto {
                coord: b(c.coord.as_str()),
                title: b(&c.title),
                task: b(c.task.as_str()),
                replaced: c.replaced.iter().map(|x| b(x.as_str())).collect(),
                agent: b(c.pick.agent.as_str()),
                model: c.pick.model.as_ref().map(|x| b(x.as_str())),
                effort: c.pick.effort.as_ref().map(|x| b(effort_name(x))),
                verify: b(match &c.verify {
                    VerifyMode::Standard => "standard",
                    VerifyMode::None => "none",
                    VerifyMode::Custom(x) => x,
                }),
                isolation: c.isolation,
                spec_hash: o(&format_args!("{:016x}", c.spec_hash)),
                removed: c.removed,
                rounds: c
                    .rounds
                    .iter()
                    .map(|r| RoundDto {
                        sha: o(&r.sha),
                        verify_task: r.verify_task.as_ref().map(|x| b(x.as_str())),
                        verdict: r.verdict.map(|v| b(dag_verdict_name(v))),
                        at: t(r.at),
                    })
                    .collect(),
                rework: c.rework,
                rework_task: c.rework_task.as_ref().map(|x| b(x.as_str())),
                approved: c.approved,
                escalated: c.escalated.map(t),
                grants: c.grants,
            })
            .collect(),
    }
}

fn dag_model(d: DagDto<'_>) -> R<Dag> {
    let task = |s: S<'_>| s.val(parse_task_id);
    let coords = d
        .coords
        .into_iter()
        .map(|c| {
            let spec_hash = (c.spec_hash.0.len() == 16)
                .then(|| u64::from_str_radix(&c.spec_hash.0, 16).ok())
                .flatten()
                .ok_or(Corruption::Name)?;
            Ok(DagCoord {
                coord: c.coord.val(parse_coord)?,
                title: c.title.text(check_title)?,
                task: task(c.task)?,
                replaced: c.replaced.into_iter().map(task).collect::<R<_>>()?,
                pick: Pick {
                    agent: c.agent.val(parse_agent_name)?,
                    model: opt(c.model, |s| s.val(parse_model_name))?,
                    effort: opt(c.effort, |s| s.name(parse_effort))?,
                },
                verify: match &*c.verify.0 {
                    "standard" => VerifyMode::Standard,
                    "none" => VerifyMode::None,
                    _ => VerifyMode::Custom(c.verify.text(check_body)?),
                },
                isolation: c.isolation,
                spec_hash,
                removed: c.removed,
                rounds: c
                    .rounds
                    .into_iter()
                    .map(|r| {
                        Ok(Round {
                            sha: r.sha.sha()?,
                            verify_task: opt(r.verify_task, task)?,
                            verdict: opt(r.verdict, |s| s.name(parse_dag_verdict))?,
                            at: r.at.time()?,
                        })
                    })
                    .collect::<R<_>>()?,
                rework: c.rework,
                rework_task: opt(c.rework_task, task)?,
                approved: c.approved,
                escalated: opt(c.escalated, |s| s.time())?,
                grants: c.grants,
            })
        })
        .collect::<R<_>>()?;
    Ok(Dag {
        from: d.from.id()?,
        hash: d.hash.hash()?,
        at: d.at.time()?,
        coords,
    })
}

/// Keys omitted when default; `docs` absent iff `Item.docs == None`, or a Task's slot is
/// default (a migrated One-Off stored none, so its bytes stay stable).
#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct StateDto<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    docs: Option<Vec<DocDto<'a>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    review: Option<ReviewDto<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    qa: Option<QaDto<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pr: Option<PrDto<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_request: Option<StartRequestDto<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dag: Option<DagDto<'a>>,
    /// Spike only.
    #[serde(skip_serializing_if = "Option::is_none")]
    spike: Option<SpikeDto<'a>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "'de: 'a"))]
struct SpikeDto<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    report: O<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    accepted: Option<SpikeAcceptDto<'a>>,
}

#[derive(Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    deny_unknown_fields,
    bound(deserialize = "'de: 'a")
)]
struct SpikeAcceptDto<'a> {
    by: S<'a>,
    at: S<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    no_follow_up: O<'a>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "'de: 'a"))]
struct StartRequestDto<'a> {
    by: S<'a>,
    at: S<'a>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    restart: bool,
}

/// Renders `state.json`: pretty, 2-space indent, trailing LF.
pub(crate) fn write_state(item: &Item, out: &mut Vec<u8>) -> R<()> {
    let (r, q) = (&item.review, &item.qa);
    let review = (r.rejections != 0
        || r.overrides != 0
        || r.held_since.is_some()
        || r.last_reviewed.is_some())
    .then(|| ReviewDto {
        rejections: r.rejections,
        overrides: r.overrides,
        held_since: r.held_since.map(t),
        last_reviewed: r.last_reviewed.as_ref().map(|x| o(x)),
    });
    let qa = if q.phase == pernix_model::QaPhase::Cases
        && q.case_author.is_none()
        && q.cases.is_none()
        && q.case_review.is_none()
        && q.case_reviews.is_empty()
        && q.rejections == 0
        && q.overrides == 0
        && q.held_since.is_none()
    {
        None
    } else {
        Some(QaDto {
            phase: b(qa_phase_name(q.phase)),
            case_author: opt(q.case_author, |a| actor_text(&item.actors, a))?,
            cases: q.cases.map(|x| o(&x)),
            case_review: opt(q.case_review, |(a, v)| {
                Ok((actor_text(&item.actors, a)?, b(verdict_name(v))))
            })?,
            case_reviews: q
                .case_reviews
                .iter()
                .map(|c| CaseReviewDto {
                    case: b(&c.case),
                    verdict: b(verdict_name(c.verdict)),
                    note: c.note.as_deref().map(b),
                })
                .collect(),
            rejections: q.rejections,
            overrides: q.overrides,
            held_since: q.held_since.map(t),
        })
    };
    let pr = opt(item.pr.as_ref(), |p: &PrState| {
        Ok(PrDto {
            number: p.number,
            head: o(&p.head),
            ci: b(ci_name(p.ci)),
            ci_at: t(p.ci_at),
            checks: p.checks.as_deref().map(checks_dto),
            run_url: p.run_url.as_deref().map(b),
            conflict: p.conflict,
            verdict: b(pr_verdict_name(p.verdict)),
            verdict_at: p.verdict_at.map(t),
            permission: p.permission.map(t),
            merged: p.merged.as_ref().map(|x| o(x)),
            closed_at: p.closed_at.map(t),
            cleanup_done: p.cleanup_done,
            verdict_head: p.verdict_head.as_ref().map(|x| o(x)),
            merge_request: opt(p.merge_request, |r| {
                Ok(MergeRequestDto {
                    by: actor_text(&item.actors, r.by)?,
                    at: t(r.at),
                })
            })?,
            merge_refused: p.merge_refused.as_deref().map(|m| MergeRefusedDto {
                at: t(m.at),
                head: o(&m.head),
                message: b(&m.message),
            }),
        })
    })?;
    let start_request = opt(item.start_request, |r| {
        Ok(StartRequestDto {
            by: actor_text(&item.actors, r.by)?,
            at: t(r.at),
            restart: r.restart,
        })
    })?;
    let spike = opt(item.spike.as_deref(), |s| {
        Ok(SpikeDto {
            report: s.report.as_ref().map(|x| o(x)),
            accepted: opt(s.accepted.as_ref(), |a| {
                Ok(SpikeAcceptDto {
                    by: actor_text(&item.actors, a.by)?,
                    at: t(a.at),
                    no_follow_up: ob(a.no_follow_up.as_deref()),
                })
            })?,
        })
    })?;
    let x = StateDto {
        docs: item
            .docs
            .as_deref()
            .filter(|d| item.ty != ItemType::Task || **d != <[DocState; 4]>::default())
            .map(|d| docs_dto(d, item.ty)),
        review,
        qa,
        pr,
        start_request,
        dag: item.dag.as_deref().map(dag_dto),
        spike,
    };
    serde_json::to_writer_pretty(&mut *out, &x).map_err(|_| Corruption::Json)?;
    out.push(b'\n');
    Ok(())
}

/// Reads `state.json` into `item` (docs, review and QA scalars, PR); records stay untouched.
pub(crate) fn read_state(bytes: &[u8], item: &mut Item, actors: &mut ActorTable) -> R<()> {
    let x: StateDto<'_> = parse(bytes)?;
    item.docs = opt(x.docs, |d| docs_model(d, item.ty))?.map(Box::new);
    // R3.1: every Task holds its test-cases slot, a migrated One-Off too.
    if item.ty == ItemType::Task {
        item.docs.get_or_insert_default();
    }
    let r = &mut item.review;
    (r.rejections, r.overrides, r.held_since, r.last_reviewed) = match x.review {
        None => (0, 0, None, None),
        Some(v) => (
            v.rejections,
            v.overrides,
            opt(v.held_since, |s| s.time())?,
            opt(v.last_reviewed, |s| s.sha())?,
        ),
    };
    let q = &mut item.qa;
    match x.qa {
        None => {
            q.phase = pernix_model::QaPhase::Cases;
            (q.case_author, q.cases, q.case_review) = (None, None, None);
            q.case_reviews = Vec::new();
            (q.rejections, q.overrides, q.held_since) = (0, 0, None);
        }
        Some(v) => {
            q.phase = v.phase.name(parse_qa_phase)?;
            q.case_author = actors.opt(v.case_author.as_ref())?;
            q.cases = opt(v.cases, |s| s.id())?;
            q.case_review = opt(v.case_review, |(a, verdict)| {
                Ok((actors.resolve(&a.0)?, verdict.name(parse_verdict)?))
            })?;
            q.case_reviews = v
                .case_reviews
                .into_iter()
                .map(|c| {
                    Ok(pernix_model::CaseReview {
                        verdict: c.verdict.name(parse_verdict)?,
                        note: otext(c.note, check_reason)?,
                        case: c.case.0.into(),
                    })
                })
                .collect::<R<_>>()?;
            (q.rejections, q.overrides) = (v.rejections, v.overrides);
            q.held_since = opt(v.held_since, |s| s.time())?;
        }
    }
    item.pr = opt(x.pr, |p| {
        Ok(PrState {
            number: p.number,
            head: p.head.sha()?,
            ci: p.ci.name(parse_ci)?,
            ci_at: p.ci_at.time()?,
            conflict: p.conflict,
            verdict: p.verdict.name(parse_pr_verdict)?,
            verdict_at: opt(p.verdict_at, |s| s.time())?,
            permission: opt(p.permission, |s| s.time())?,
            merged: opt(p.merged, |s| s.sha())?,
            closed_at: opt(p.closed_at, |s| s.time())?,
            cleanup_done: p.cleanup_done,
            checks: opt(p.checks, checks_model)?,
            run_url: otext(p.run_url, check_url)?,
            verdict_head: opt(p.verdict_head, |s| s.sha())?,
            merge_request: opt(p.merge_request, |r| {
                Ok(pernix_model::MergeRequest {
                    by: actors.resolve(&r.by.0)?,
                    at: r.at.time()?,
                })
            })?,
            merge_refused: opt(p.merge_refused, |m| {
                Ok(Box::new(MergeRefusal {
                    at: m.at.time()?,
                    head: m.head.sha()?,
                    message: m.message.text(check_reason)?,
                }))
            })?,
        })
    })?;
    item.start_request = opt(x.start_request, |r| {
        Ok(StartRequest {
            by: actors.resolve(&r.by.0)?,
            at: r.at.time()?,
            restart: r.restart,
        })
    })?;
    item.dag = opt(x.dag, dag_model)?.map(Box::new);
    item.spike = opt(x.spike, |s| {
        Ok(Box::new(SpikeState {
            report: opt(s.report, |r| r.id())?,
            accepted: opt(s.accepted, |a| {
                Ok(SpikeAccept {
                    by: actors.resolve(&a.by.0)?,
                    at: a.at.time()?,
                    no_follow_up: otext(a.no_follow_up, check_reason)?,
                })
            })?,
        }))
    })?;
    Ok(())
}

/// The `dag` key of a `state.json` text (a `LwwLoss.state` loser), other keys parsed and dropped.
pub(crate) fn read_state_dag(bytes: &[u8]) -> R<Option<Dag>> {
    let x: StateDto<'_> = parse(bytes)?;
    opt(x.dag, dag_model)
}

// ---------------------------------------------------------------- framing and folds (R3.4-R3.6)

fn line<T: Serialize>(v: &T, out: &mut Vec<u8>) -> R<()> {
    serde_json::to_writer(&mut *out, v).map_err(|_| Corruption::Json)?;
    out.push(b'\n');
    Ok(())
}

fn parse<'b, T: Deserialize<'b>>(l: &'b [u8]) -> R<T> {
    serde_json::from_slice(l).map_err(|_| Corruption::Json)
}

/// Calls `f` on each LF-terminated line of `bytes` in file order, skipping lines byte-identical
/// to an earlier one (R3.4). A missing final LF or a failing `f` -> `Corrupt` with the 1-based line.
pub(crate) fn each_line<'b>(
    path: &Path,
    bytes: &'b [u8],
    mut f: impl FnMut(&'b [u8]) -> R<()>,
) -> Result<(), StoreError> {
    let mut seen = HashSet::new();
    for (n, chunk) in (1u32..).zip(bytes.split_inclusive(|&c| c == b'\n')) {
        let res = match chunk.strip_suffix(b"\n") {
            None => Err(Corruption::Json),
            Some(l) if seen.insert(l) => f(l),
            Some(_) => Ok(()),
        };
        res.map_err(|reason| StoreError::Corrupt {
            path: path.to_path_buf(),
            line: n,
            reason,
        })?;
    }
    Ok(())
}

/// Snapshot fold: per key the line with max `w` wins, the later line on ties; result in order
/// of first appearance of each key (design "JSONL lines").
// shortcut: linear key lookup, fine for per-item record counts; index by key if items grow to thousands of records.
pub(crate) fn fold<K: PartialEq, T>(rows: impl IntoIterator<Item = (K, Millis, T)>) -> Vec<T> {
    let mut out: Vec<(K, Millis, T)> = Vec::new();
    for (k, w, v) in rows {
        match out.iter_mut().find(|r| r.0 == k) {
            Some(r) if w >= r.1 => (r.1, r.2) = (w, v),
            Some(_) => {}
            None => out.push((k, w, v)),
        }
    }
    out.into_iter().map(|r| r.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{OP_NAMES, op_name};
    use pernix_model::{AttachmentId, ItemId};

    const FIXTURE: &str = include_str!("../tests/fixtures/lines.jsonl");

    /// Fixture state threaded through the lines, as item load would.
    #[derive(Default)]
    struct Ctx {
        actors: ActorTable,
        assignments: Vec<AssignmentRecord>,
        runs: Vec<RunReport>,
    }

    /// Parses `l` by its leading key, writes the model value back, returns the bytes and op name.
    fn round(l: &[u8], c: &mut Ctx) -> R<(Vec<u8>, Option<&'static str>)> {
        let s = std::str::from_utf8(l).unwrap();
        let mut out = Vec::new();
        let mut op = None;
        if s.starts_with(r#"{"a":"#) {
            read_actor(l, &mut c.actors)?;
            let i = c.actors.actors().len() - 1;
            write_actor(&c.actors.actors()[i], &mut out)?;
        } else if s.starts_with(r#"{"k":"#) {
            let e = read_event(l, &mut c.actors, &c.assignments, &c.runs)?;
            op = Some(op_name(&e.op));
            write_event(&e, c.actors.actors(), &c.assignments, &c.runs, &mut out)?;
        } else if s.starts_with(r#"{"d":"#) {
            let (r, rw) = read_assignment(l, &mut c.actors)?;
            write_assignment(&r, c.actors.actors(), rw, &mut out)?;
            c.assignments.push(r);
        } else if s.starts_with(r#"{"id":"#) {
            let a = read_attachment(l, &mut c.actors)?;
            write_attachment(&a, c.actors.actors(), &mut out)?;
        } else if s.starts_with(r#"{"t":"open""#)
            || s.starts_with(r#"{"t":"post""#)
            || s.starts_with(r#"{"t":"state""#)
        {
            match read_thread_line(l, &mut c.actors)? {
                ThreadRec::Open { by, at, title } => {
                    write_thread_open(by, at, title.as_deref(), c.actors.actors(), &mut out)?;
                }
                ThreadRec::Post(p) => write_post(&p, c.actors.actors(), &mut out)?,
                ThreadRec::State(st, sw) => {
                    write_thread_state(&st, c.actors.actors(), sw, &mut out)?;
                }
            }
        } else if s.starts_with(r#"{"t":"#) {
            match read_notes_line(l, &mut c.actors)? {
                NotesRec::Note(n, nw) => write_note(&n, c.actors.actors(), nw, &mut out)?,
                NotesRec::Del(id, dw) => write_note_del(id, dw, &mut out)?,
                NotesRec::Sub(x) => write_submission(&x, c.actors.actors(), &mut out)?,
            }
        } else if s.starts_with(r#"{"n":"#) {
            let (r, rw) = read_review(l, &mut c.actors)?;
            write_review(&r, c.actors.actors(), rw, &mut out)?;
        } else if s.starts_with(r#"{"run":"#) {
            let (r, rw) = read_qa_run(l, &mut c.actors)?;
            write_qa_run(&r, c.actors.actors(), rw, &mut out)?;
            c.runs.push(r);
        } else {
            panic!("unknown line kind: {s}");
        }
        if let Some(name) = op {
            let tag = format!(r#""op":"{name}""#);
            assert!(s.contains(&tag), "serde tag differs from op_name: {s}");
        }
        Ok((out, op))
    }

    #[test]
    fn fixture_round_trips_byte_for_byte() {
        let mut c = Ctx::default();
        let mut ops = HashSet::new();
        let mut n = 0;
        each_line(Path::new("lines.jsonl"), FIXTURE.as_bytes(), |l| {
            n += 1;
            let (out, op) = round(l, &mut c).unwrap();
            assert_eq!(
                std::str::from_utf8(&out).unwrap(),
                format!("{}\n", std::str::from_utf8(l).unwrap()),
                "line {n}"
            );
            ops.extend(op);
            Ok(())
        })
        .unwrap();
        let missing: Vec<_> = OP_NAMES.iter().filter(|x| !ops.contains(*x)).collect();
        assert!(missing.is_empty(), "ops without a golden line: {missing:?}");
        println!("fixture lines = {n}");
    }

    /// Every fixture line (each record kind and each `Op`) with one extra key -> `Corrupt` (R3.6).
    #[test]
    fn extra_key_is_corrupt_for_every_line() {
        let mut c = Ctx::default();
        for (n, l) in FIXTURE.lines().enumerate() {
            let bad = format!("{},\"zz\":0}}\n", &l[..l.len() - 1]);
            let e = each_line(Path::new("x"), bad.as_bytes(), |b| {
                round(b, &mut c).map(drop)
            });
            assert!(
                matches!(e, Err(StoreError::Corrupt { line: 1, .. })),
                "line {}: {l}",
                n + 1
            );
            round(l.as_bytes(), &mut c).unwrap();
        }
        let mut item = sample_item();
        let e = read_state(b"{\"zz\":0}\n", &mut item, &mut ActorTable::default());
        assert_eq!(e, Err(Corruption::Json));
    }

    /// `ch` after `a`; missing loads as `Unknown`, which is never written (R4.12).
    #[test]
    fn channel_codec() {
        let base = r#"{"k":"k1","fp":"00000000000000ff","at":"2026-11-17T08:40:02.113Z","a":"human","op":"cleanup"}"#;
        let read = |l: &str| read_event(l.as_bytes(), &mut ActorTable::default(), &[], &[]);
        let e = read(base).unwrap();
        assert_eq!(e.channel, Channel::Unknown);
        let mut out = Vec::new();
        write_event(&e, &[], &[], &[], &mut out).unwrap();
        assert_eq!(out, format!("{base}\n").into_bytes());
        for (name, ch) in [
            ("ui", Channel::Ui),
            ("cli-human", Channel::CliHuman),
            ("cli-terminal", Channel::CliTerminal),
            ("system", Channel::System),
        ] {
            let l = base.replacen(r#""op""#, &format!(r#""ch":"{name}","op""#), 1);
            let e = read(&l).unwrap();
            assert_eq!(e.channel, ch, "{l}");
            out.clear();
            write_event(&e, &[], &[], &[], &mut out).unwrap();
            assert_eq!(out, format!("{l}\n").into_bytes());
        }
        for bad in [r#""ch":"unknown","#, r#""ch":"tty","#] {
            let l = base.replacen(r#""op""#, &format!(r#"{bad}"op""#), 1);
            assert!(read(&l).is_err(), "{l}");
        }
        assert_eq!(
            lww_event(Millis(2), Millis(1), "a", "b", vec![], None, None).channel,
            Channel::System
        );
    }

    /// R3.6, R5.1: a run case is a path or a free name; v0.0.4 wrote names such as `TC1`.
    #[test]
    fn qa_run_case_name_loads() {
        let l = FIXTURE
            .lines()
            .find(|l| l.starts_with(r#"{"run":"#))
            .unwrap();
        let named = l.replacen("docs/test-cases/product/a.md", "TC1", 1);
        let (r, _) = read_qa_run(named.as_bytes(), &mut ActorTable::default()).unwrap();
        assert_eq!(&*r.cases[0].case, "TC1");
    }

    #[test]
    fn every_record_line_kind_in_fixture() {
        for p in [
            r#"{"a":"#,
            r#"{"d":"#,
            r#"{"id":"#,
            r#"{"t":"open""#,
            r#"{"t":"post""#,
            r#"{"t":"state","open""#,
            r#"{"t":"state","by""#,
            r#"{"t":"note""#,
            r#"{"t":"del""#,
            r#"{"t":"sub""#,
            r#"{"n":"#,
            r#"{"run":"#,
        ] {
            assert!(FIXTURE.lines().any(|l| l.starts_with(p)), "no {p} line");
        }
    }

    fn sample_item() -> Item {
        let fixture_actor = parse_actor("term_8ca9cfc5-1b2c claude claude-opus-5-5").unwrap();
        let Actor::Agent(a) = fixture_actor else {
            unreachable!()
        };
        let sha = GitSha::parse("9f2c0d4e1a7b5c3d2e1f0a9b8c7d6e5f4a3b2c1d").unwrap();
        let mut docs: [DocState; 4] = Default::default();
        docs[2].cases = Some(Box::new(["TC1".into(), "TC12".into()]));
        docs[1].gate = pernix_model::DocGate::Approved;
        docs[1].current = Some(AttachmentId::from_raw([1; 5]));
        docs[1].approval = Some(Approval {
            by: pernix_model::Approver::Human,
            via: pernix_model::Via::Ui,
            quote: Some("ok \"ship\"\n".into()),
            at: Millis(5),
            hash: ContentHash([7; 32]),
        });
        Item {
            priority: None,
            size: None,
            category: None,
            id: ItemId::from_raw([0; 5]),
            ty: pernix_model::ItemType::Spec,
            status: pernix_model::Status::Pr,
            status_since: Millis(0),
            title: "t".into(),
            description: "".into(),
            project: pernix_model::text::parse_project_key("p").unwrap(),
            repo: pernix_model::text::parse_repo_key("r").unwrap(),
            agent: None,
            model: None,
            effort: None,
            assignee: Assignee::None,
            deps: vec![],
            skips: Skips::NONE,
            auto_approve: Some(DocSet::NONE),
            auto_merge: None,
            needs_qa: None,
            spike: None,
            docs: Some(Box::new(docs)),
            branch: None,
            head: None,
            review: pernix_model::ReviewState {
                rejections: 2,
                last_reviewed: Some(sha),
                ..Default::default()
            },
            qa: pernix_model::QaState {
                phase: pernix_model::QaPhase::Execution,
                case_author: Some(ActorRef::Agent(0)),
                case_review: Some((ActorRef::Human, pernix_model::Verdict::Pass)),
                held_since: Some(Millis(-1)),
                ..Default::default()
            },
            pr: Some(PrState {
                number: 12,
                head: sha,
                ci: pernix_model::Ci::Red(pernix_model::RedCause::Flake),
                ci_at: Millis(9),
                conflict: false,
                verdict: pernix_model::PrVerdict::Pending,
                verdict_at: None,
                permission: Some(Millis(i64::MAX)),
                merged: None,
                closed_at: None,
                cleanup_done: false,
                checks: None,
                run_url: None,
                verdict_head: None,
                merge_request: None,
                merge_refused: None,
            }),
            assignments: vec![],
            attachments: vec![],
            threads: vec![],
            notes: vec![],
            submissions: vec![],
            actors: vec![a],
            created_by: ActorRef::Human,
            human_go: false,
            relates_to: Box::new([]),
            outcome: None,
            history: History::new(),
            start_request: None,
            dag: None,
        }
    }

    #[test]
    fn state_json_round_trip_and_pretty() {
        let item = sample_item();
        let mut out = Vec::new();
        write_state(&item, &mut out).unwrap();
        let s = std::str::from_utf8(&out).unwrap();
        assert!(s.starts_with("{\n  \"docs\": [\n    {\n      \"kind\": \"requirements\""));
        assert!(s.ends_with("}\n"));
        let mut back = sample_item();
        back.docs = None;
        back.review = Default::default();
        back.qa = Default::default();
        back.pr = None;
        let mut actors = ActorTable(back.actors.clone());
        read_state(&out, &mut back, &mut actors).unwrap();
        assert_eq!(back, item);
        let mut again = Vec::new();
        write_state(&back, &mut again).unwrap();
        assert_eq!(again, out);
    }

    /// R3.1, R3.7: Spec writes four doc entries and loads the legacy three with test cases
    /// `missing`; Task writes and loads test cases only; any other shape is corrupt.
    #[test]
    fn state_json_doc_slots() {
        let entries = |out: &[u8]| -> Vec<String> {
            let v: serde_json::Value = serde_json::from_slice(out).unwrap();
            v["docs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| d["kind"].as_str().unwrap().to_owned())
                .collect()
        };
        let mut item = sample_item();
        let mut out = Vec::new();
        write_state(&item, &mut out).unwrap();
        assert_eq!(
            entries(&out),
            ["requirements", "design", "test-cases", "tasks"]
        );
        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["docs"][2]["cases"], serde_json::json!(["TC1", "TC12"]));
        // Legacy three-entry Spec: test cases load `missing`.
        let mut v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        v["docs"].as_array_mut().unwrap().remove(2);
        let legacy = serde_json::to_vec(&v).unwrap();
        let mut back = sample_item();
        read_state(&legacy, &mut back, &mut ActorTable::default()).unwrap();
        let docs = back.docs.as_deref().unwrap();
        assert_eq!(docs[DocKind::TestCases as usize], DocState::default());
        assert_eq!(
            docs[DocKind::Tasks as usize],
            item.docs.as_deref().unwrap()[DocKind::Tasks as usize]
        );
        // A default test-cases slot writes the legacy three entries back, byte for byte.
        let mut again = Vec::new();
        write_state(&back, &mut again).unwrap();
        assert_eq!(entries(&again), ["requirements", "design", "tasks"]);
        let mut reread = sample_item();
        read_state(&again, &mut reread, &mut ActorTable::default()).unwrap();
        let mut resaved = Vec::new();
        write_state(&reread, &mut resaved).unwrap();
        assert_eq!(again, resaved);
        // Task: the test-cases slot only.
        item.ty = ItemType::Task;
        out.clear();
        write_state(&item, &mut out).unwrap();
        assert_eq!(entries(&out), ["test-cases"]);
        let mut back = sample_item();
        back.ty = ItemType::Task;
        read_state(&out, &mut back, &mut ActorTable::default()).unwrap();
        let mut want = item.clone();
        let only = want.docs.as_deref().unwrap()[DocKind::TestCases as usize].clone();
        let mut d: [DocState; 4] = Default::default();
        d[DocKind::TestCases as usize] = only;
        want.docs = Some(Box::new(d));
        assert_eq!(back, want);
        // Wrong shapes: a Task with four entries, a Spec with one, a Spike with any.
        let mut spec_out = Vec::new();
        write_state(&sample_item(), &mut spec_out).unwrap();
        for (ty, bytes) in [
            (ItemType::Task, &spec_out),
            (ItemType::Spec, &out),
            (ItemType::Spike, &out),
        ] {
            let mut back = sample_item();
            back.ty = ty;
            let e = read_state(bytes, &mut back, &mut ActorTable::default());
            assert_eq!(e, Err(Corruption::Name), "{ty:?}");
        }
        // A bad case id is corrupt.
        let bad = String::from_utf8(spec_out)
            .unwrap()
            .replace("\"TC12\"", "\"TC012\"");
        let mut back = sample_item();
        let e = read_state(bad.as_bytes(), &mut back, &mut ActorTable::default());
        assert_eq!(e, Err(Corruption::Name));
    }

    /// Spike state: key absent on non-Spike, `{report, accepted: {by, at, noFollowUp}}` (P1 Store).
    #[test]
    fn state_json_spike_round_trip() {
        let mut item = sample_item();
        let mut out = Vec::new();
        write_state(&item, &mut out).unwrap();
        assert!(!std::str::from_utf8(&out).unwrap().contains("spike"));
        for accepted in [
            None,
            Some(SpikeAccept {
                by: ActorRef::Agent(0),
                at: Millis(7),
                no_follow_up: Some("none needed".into()),
            }),
        ] {
            item.spike = Some(Box::new(SpikeState {
                report: Some(AttachmentId::from_raw([2; 5])),
                accepted,
            }));
            out.clear();
            write_state(&item, &mut out).unwrap();
            let mut back = sample_item();
            let mut actors = ActorTable(back.actors.clone());
            read_state(&out, &mut back, &mut actors).unwrap();
            assert_eq!(back, item);
        }
        assert!(
            std::str::from_utf8(&out)
                .unwrap()
                .contains("\"noFollowUp\"")
        );
    }

    /// R1.9: a history `type` op naming `one-off` loads as `task`.
    #[test]
    fn legacy_one_off_type_op_loads_as_task() {
        let l = r#"{"k":"k1","fp":"00000000000000ff","at":"2026-11-17T08:40:02.113Z","a":"human","op":"type","from":"one-off","to":"spec"}"#;
        let e = read_event(l.as_bytes(), &mut ActorTable::default(), &[], &[]).unwrap();
        assert!(matches!(
            e.op,
            Op::Type {
                from: pernix_model::ItemType::Task,
                to: pernix_model::ItemType::Spec,
                ..
            }
        ));
    }

    #[test]
    fn state_json_empty_defaults() {
        let mut item = sample_item();
        (item.docs, item.pr) = (None, None);
        (item.review, item.qa) = (Default::default(), Default::default());
        let mut out = Vec::new();
        write_state(&item, &mut out).unwrap();
        assert_eq!(out, b"{}\n");
        let mut back = sample_item();
        read_state(&out, &mut back, &mut ActorTable::default()).unwrap();
        assert_eq!(back, item);
    }

    #[test]
    fn dag_line_round_trips() {
        let l = FIXTURE
            .lines()
            .find(|l| l.contains(r#""op":"dag""#))
            .unwrap();
        let e = read_event(l.as_bytes(), &mut ActorTable::default(), &[], &[]).unwrap();
        let Op::Dag(c) = &e.op else {
            panic!("{:?}", e.op)
        };
        assert!(
            matches!(&**c, DagChange::Round { coord, round: 1, verify_task: Some(_), .. } if coord.as_str() == "2.1")
        );
        let mut out = Vec::new();
        write_event(&e, &[], &[], &[], &mut out).unwrap();
        assert_eq!(out, format!("{l}\n").into_bytes());
    }

    #[test]
    fn lww_line_is_deterministic() {
        let line_of = |e: &Event| {
            let mut out = Vec::new();
            write_event(e, &[], &[], &[], &mut out).unwrap();
            out
        };
        let md = "---\nid: it_0000000000\n---\nbody \"q\"\n";
        let st = "{}\n";
        let m = |s| Some(parse_machine_name(s).unwrap());
        let ev = |st| {
            let f = vec![Field::Title, Field::Skip(Stage::Qa)];
            lww_event(
                Millis(20),
                Millis(10),
                md,
                st,
                f,
                m("mac-7f3a"),
                m("linux-09bc"),
            )
        };
        let a = ev(st);
        let b2 = ev(st);
        assert_eq!(line_of(&a), line_of(&b2));
        assert!(String::from_utf8(line_of(&a)).unwrap().ends_with(
            r#""fields":["title","skip-qa"],"wonOn":"mac-7f3a","lostOn":"linux-09bc"}
"#
        ));
        assert_eq!(a.at, Millis(20));
        assert_eq!(a.actor, ActorRef::System);
        assert_eq!(a.fingerprint, 0);
        assert!(a.key.as_str().starts_with("lww-") && a.key.as_str().len() == 20);
        let other = ev("{ }\n");
        assert_ne!(a.key, other.key);
        // Key hashes the loser unit only; empty fields and no machines are omitted.
        let bare = lww_event(Millis(20), Millis(10), md, st, vec![], None, None);
        assert_eq!(bare.key, a.key);
        assert!(
            !String::from_utf8(line_of(&bare))
                .unwrap()
                .contains("fields")
        );
        let back = read_event(
            line_of(&a).strip_suffix(b"\n").unwrap(),
            &mut ActorTable::default(),
            &[],
            &[],
        )
        .unwrap();
        assert_eq!(back, a);
    }

    #[test]
    fn dedupe_seq_and_corrupt_lines() {
        let fixture_events: Vec<&str> = FIXTURE
            .lines()
            .filter(|l| l.contains(r#""op":"cleanup""#) || l.contains(r#""op":"merge-granted""#))
            .collect();
        let doubled = format!(
            "{}\n{}\n{}\n",
            fixture_events[0], fixture_events[1], fixture_events[0]
        );
        let mut evs = Vec::new();
        let mut actors = ActorTable::default();
        each_line(Path::new("h"), doubled.as_bytes(), |l| {
            evs.push(read_event(l, &mut actors, &[], &[])?);
            Ok(())
        })
        .unwrap();
        let h = history(evs).unwrap();
        let seqs: Vec<_> = h.as_slice().iter().map(|e| e.seq).collect();
        assert_eq!(seqs, [1, 2]);

        let bad = format!("{}\n{{\"k\":\n", fixture_events[0]);
        let e = each_line(Path::new("h"), bad.as_bytes(), |l| {
            read_event(l, &mut actors, &[], &[]).map(drop)
        })
        .unwrap_err();
        assert_eq!(
            e,
            StoreError::Corrupt {
                path: "h".into(),
                line: 2,
                reason: Corruption::Json
            }
        );
        let truncated = fixture_events[0].as_bytes();
        let e = each_line(Path::new("h"), truncated, |_| Ok(())).unwrap_err();
        assert!(matches!(e, StoreError::Corrupt { line: 1, .. }));
        let bad_time = fixture_events[0].replacen(".113Z", ".113X", 1);
        let e = read_event(bad_time.as_bytes(), &mut actors, &[], &[]).unwrap_err();
        assert_eq!(e, Corruption::Time);
    }

    #[test]
    fn fold_keeps_max_w_later_on_tie_first_seen_order() {
        let rows = [
            ("a", Millis(1), 1),
            ("b", Millis(5), 2),
            ("a", Millis(3), 3),
            ("b", Millis(4), 4),
            ("a", Millis(3), 5),
        ];
        assert_eq!(fold(rows), [5, 2]);
    }

    #[test]
    fn unknown_dispatch_or_run_key_is_corrupt() {
        let l = FIXTURE
            .lines()
            .find(|l| l.contains(r#""op":"assignment-started""#))
            .unwrap();
        let e = read_event(l.as_bytes(), &mut ActorTable::default(), &[], &[]).unwrap_err();
        assert_eq!(e, Corruption::Name);
    }

    #[test]
    fn escaped_strings_read_owned() {
        let l = br#"{"a":"term_8ca9cfc5-1b2c claude claude-opus-5-5"}"#;
        let x: ActorLine<'_> = parse(l).unwrap();
        assert!(matches!(x.a.0, Cow::Borrowed(_)));
        let l = br#"{"a":"term_8ca9cfc5-1b2c claude claude-opus-5\u002d5"}"#;
        let x: ActorLine<'_> = parse(l).unwrap();
        assert!(matches!(x.a.0, Cow::Owned(_)));
    }
}
