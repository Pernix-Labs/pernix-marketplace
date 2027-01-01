//! Idempotency (R19.2, design D9). The fingerprint depends only on the command's own
//! field values: explicit field-by-field writes into FNV-1a 64, a fixed `u8` tag per enum
//! variant, little-endian integers, `u32` length + bytes for text and slices, a tag
//! byte for `Option`. Never `derive(Hash)` or `mem::discriminant`.

use pernix_model::{
    AgentActor, AgentRole, AssignmentStart, CaseOutcome, CaseResult, Category, Check, CheckState,
    Ci, CommandKind, ContentHash, CreateItem, Dag, DagCommand, DagCoord, DagVerdict, DocKind,
    DocSet, Effort, EffortEdit, EndReason, FailClass, GitSha, History, Id, IdemKey, InlineStr,
    ItemType, LineRange, MaterializeResult, MediaType, Millis, ModelName, MoveArgs, NewAttachment,
    NewDependency, NewPost, NudgeTo, NudgeWhy, OpenStep, Pick, PrVerdict, Priority, RedCause,
    RoleAgent, Round, RuleError, Size, Skips, Stage, StartArgs, StartAssignee, Status, Until,
    Verdict, VerifyMode, Via, WaitEnd, Waiver, WorktreeFate,
};

use crate::Applied;

/// FNV-1a 64-bit hasher.
#[derive(Clone, Copy, Debug)]
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self::new()
    }
}

impl Fnv {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    pub const fn new() -> Self {
        Self(Self::OFFSET)
    }

    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        for x in b {
            self.0 ^= u64::from(*x);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
        self
    }

    pub fn tag(&mut self, t: u8) -> &mut Self {
        self.bytes(&[t])
    }

    /// Length prefix for text and slices.
    pub fn count(&mut self, n: usize) -> &mut Self {
        self.bytes(&u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes())
    }

    pub fn put<T: Fingerprint + ?Sized>(&mut self, v: &T) -> &mut Self {
        v.write(self);
        self
    }

    pub const fn finish(self) -> u64 {
        self.0
    }
}

/// Writes a value's fields into `h` in a fixed, layout-independent encoding.
pub trait Fingerprint {
    fn write(&self, h: &mut Fnv);
}

/// Fingerprint of a command or creation payload.
pub fn fingerprint<T: Fingerprint + ?Sized>(v: &T) -> u64 {
    Fnv::new().put(v).finish()
}

/// Backward scan for `key`. Same fingerprint: the original events, replayed. Other: conflict.
pub fn replay(history: &History, key: &IdemKey, fp: u64) -> Result<Option<Applied>, RuleError> {
    let events = history.as_slice();
    let Some(last) = events.iter().rposition(|e| e.key == *key) else {
        return Ok(None);
    };
    let block = events.get(..=last).unwrap_or_default();
    let first = block
        .iter()
        .rposition(|e| e.key != *key)
        .map_or(0, |i| i + 1);
    let run = block.get(first..).unwrap_or_default();
    if run.iter().any(|e| e.fingerprint != fp) {
        return Err(RuleError::IdempotencyConflict);
    }
    Ok(run.first().map(|e| Applied {
        first_seq: e.seq,
        count: u16::try_from(run.len()).unwrap_or(u16::MAX),
        replayed: true,
    }))
}

impl Fingerprint for bool {
    fn write(&self, h: &mut Fnv) {
        h.tag(u8::from(*self));
    }
}
impl Fingerprint for u8 {
    fn write(&self, h: &mut Fnv) {
        h.tag(*self);
    }
}
impl Fingerprint for u16 {
    fn write(&self, h: &mut Fnv) {
        h.bytes(&self.to_le_bytes());
    }
}
impl Fingerprint for u32 {
    fn write(&self, h: &mut Fnv) {
        h.bytes(&self.to_le_bytes());
    }
}
impl Fingerprint for u64 {
    fn write(&self, h: &mut Fnv) {
        h.bytes(&self.to_le_bytes());
    }
}
impl Fingerprint for str {
    fn write(&self, h: &mut Fnv) {
        h.count(self.len()).bytes(self.as_bytes());
    }
}
impl<T: Fingerprint + ?Sized> Fingerprint for Box<T> {
    fn write(&self, h: &mut Fnv) {
        (**self).write(h);
    }
}
impl<T: Fingerprint + ?Sized> Fingerprint for &T {
    fn write(&self, h: &mut Fnv) {
        (**self).write(h);
    }
}
impl<T: Fingerprint> Fingerprint for [T] {
    fn write(&self, h: &mut Fnv) {
        h.count(self.len());
        self.iter().for_each(|x| x.write(h));
    }
}
impl<T: Fingerprint> Fingerprint for Option<T> {
    fn write(&self, h: &mut Fnv) {
        match self {
            None => h.tag(0),
            Some(v) => h.tag(1).put(v),
        };
    }
}
impl<K> Fingerprint for Id<K> {
    fn write(&self, h: &mut Fnv) {
        h.bytes(&self.raw());
    }
}
impl<const N: usize> Fingerprint for InlineStr<N> {
    fn write(&self, h: &mut Fnv) {
        self.as_str().write(h);
    }
}
impl Fingerprint for ModelName {
    fn write(&self, h: &mut Fnv) {
        // The token in every scope: the same command gets the same fingerprint.
        pernix_model::models::stored(|| self.as_str()).write(h);
    }
}
impl Fingerprint for GitSha {
    fn write(&self, h: &mut Fnv) {
        h.count(self.as_bytes().len()).bytes(self.as_bytes());
    }
}
impl Fingerprint for ContentHash {
    fn write(&self, h: &mut Fnv) {
        h.bytes(&self.0);
    }
}

/// Fixed tags for field-less enums.
macro_rules! tags {
    ($($ty:ty { $($v:path = $t:literal),* $(,)? })*) => {$(
        impl Fingerprint for $ty {
            fn write(&self, h: &mut Fnv) {
                h.tag(match self { $($v => $t),* });
            }
        }
    )*};
}

tags! {
    // Task keeps One-Off's tag 0 (stored `fp`).
    ItemType { ItemType::Task = 0, ItemType::Spec = 1, ItemType::Spike = 2 }
    Status {
        Status::Draft = 0, Status::Planned = 1, Status::Specifying = 2, Status::InProgress = 3,
        Status::CodeReview = 4, Status::Qa = 5, Status::Pr = 6, Status::Done = 7, Status::Abandoned = 8,
    }
    Until { Until::Start = 0, Until::Implement = 1, Until::Merge = 2 }
    DocKind { DocKind::Requirements = 0, DocKind::Design = 1, DocKind::Tasks = 2, DocKind::TestCases = 3 }
    Via { Via::Ui = 0, Via::Cli = 1, Via::Verbal = 2, Via::AutoApprove = 3, Via::Migrated = 4 }
    Verdict { Verdict::Pass = 0, Verdict::ChangesRequested = 1 }
    PrVerdict { PrVerdict::Pending = 0, PrVerdict::Changes = 1, PrVerdict::Approved = 2 }
    RedCause { RedCause::Own = 0, RedCause::Infra = 1, RedCause::Flake = 2 }
    EndReason { EndReason::Done = 0, EndReason::Dropped = 1, EndReason::Failed = 2, EndReason::Superseded = 3 }
    FailClass { FailClass::Code = 0, FailClass::Case = 1, FailClass::Env = 2 }
    CheckState { CheckState::Pass = 0, CheckState::Fail = 1, CheckState::Running = 2 }
    DagVerdict { DagVerdict::Approve = 0, DagVerdict::Reject = 1 }
    AgentRole {
        AgentRole::Coordinator = 0, AgentRole::Product = 1, AgentRole::Architect = 2,
        AgentRole::Teamlead = 3, AgentRole::Qa = 4,
    }
    NudgeTo { NudgeTo::Coordinator = 0, NudgeTo::Foreman = 1 }
    NudgeWhy {
        NudgeWhy::Quiet = 0, NudgeWhy::AgentStopped = 1, NudgeWhy::CannotWake = 2, NudgeWhy::Late = 3,
        NudgeWhy::WaitEnded = 4,
    }
    WaitEnd { WaitEnd::LaterTurn = 0, WaitEnd::NewCoordinator = 1 }
    Priority { Priority::Low = 0, Priority::Medium = 1, Priority::High = 2, Priority::Urgent = 3 }
    Size { Size::Tiny = 0, Size::Small = 1, Size::Medium = 2, Size::Large = 3 }
    Category { Category::Feature = 0, Category::Bug = 1, Category::Nfr = 2, Category::Chore = 3 }
}

impl Fingerprint for OpenStep {
    fn write(&self, h: &mut Fnv) {
        use OpenStep as S;
        match self {
            S::DecideDoc(d) => h.tag(0).put(d),
            S::WriteDoc(d) => h.tag(1).put(d),
            S::SubmitDoc(d) => h.tag(2).put(d),
            S::ReworkDoc(d) => h.tag(3).put(d),
            S::ApproveDoc(d) => h.tag(4).put(d),
            S::RoundCap(s) => h.tag(5).tag(*s as u8),
            S::StartWork => h.tag(6),
            S::Implement => h.tag(7),
            S::StartReview => h.tag(8),
            S::FixReview => h.tag(9),
            S::StartQa => h.tag(10),
            S::FixCases => h.tag(11),
            S::FixConflict => h.tag(12),
            S::FixCi => h.tag(13),
            S::RequestMerge => h.tag(14),
            S::WriteReport => h.tag(15),
            S::Verdict => h.tag(16),
            S::DagCap => h.tag(17),
            S::QaEnv => h.tag(18),
            S::AcceptReport => h.tag(19),
            S::StartAgent => h.tag(20),
            S::Answer => h.tag(21),
            S::Close => h.tag(22),
            S::AbandonedDependency => h.tag(23),
        };
    }
}

/// Old values keep their tags 0-2 (stored `fp`, R-3b); `Other` is tag 3 + length + bytes.
impl Fingerprint for Effort {
    fn write(&self, h: &mut Fnv) {
        match self {
            Effort::Low => h.tag(0),
            Effort::Medium => h.tag(1),
            Effort::High => h.tag(2),
            Effort::Other(_) => h.tag(3).put(self.as_str()),
        };
    }
}

/// Written only when an edit sets or clears the effort, so older edits keep their fingerprint.
impl Fingerprint for EffortEdit {
    fn write(&self, h: &mut Fnv) {
        match self {
            EffortEdit::Set(e) => h.tag(0).put(e),
            EffortEdit::Clear => h.tag(1),
        };
    }
}

impl Fingerprint for Millis {
    fn write(&self, h: &mut Fnv) {
        h.bytes(&self.0.to_le_bytes());
    }
}
impl Fingerprint for Check {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.name)
            .put(&self.state)
            .put(&self.url)
            .put(&self.at);
    }
}
impl Fingerprint for NewDependency {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.target).put(&self.until);
    }
}

/// Auto Merge tri-state tag: false / true keep the old bool bytes 0 / 1, None = 2, so stored
/// fingerprints of explicit values keep matching (pinned vectors).
fn tri(v: Option<bool>) -> u8 {
    v.map_or(2, u8::from)
}

/// Appends optional fields added after a command shipped. All absent writes nothing, so
/// fingerprints stored before the fields existed keep matching (pinned vectors).
fn put_added(h: &mut Fnv, present: bool, write: impl FnOnce(&mut Fnv)) {
    if present {
        write(h.tag(1));
    }
}

impl Fingerprint for Skips {
    fn write(&self, h: &mut Fnv) {
        let bits = Stage::ALL
            .into_iter()
            .enumerate()
            .fold(0u8, |b, (i, s)| b | u8::from(self.contains(s)) << i);
        h.tag(bits);
    }
}
impl Fingerprint for DocSet {
    fn write(&self, h: &mut Fnv) {
        // Bits by the stable `DocKind` tag, not `ALL` order: stored fingerprints keep matching.
        let bit = |d| match d {
            DocKind::Requirements => 0,
            DocKind::Design => 1,
            DocKind::Tasks => 2,
            DocKind::TestCases => 3,
        };
        let bits = DocKind::ALL
            .into_iter()
            .fold(0u8, |b, d| b | u8::from(self.contains(d)) << bit(d));
        h.tag(bits);
    }
}
impl Fingerprint for Ci {
    fn write(&self, h: &mut Fnv) {
        match self {
            Self::Pending => h.tag(0),
            Self::Green => h.tag(1),
            Self::Red(c) => h.tag(2).put(c),
        };
    }
}
impl Fingerprint for MediaType {
    fn write(&self, h: &mut Fnv) {
        match self {
            Self::Png => h.tag(0),
            Self::Jpeg => h.tag(1),
            Self::Gif => h.tag(2),
            Self::Webp => h.tag(3),
            Self::Markdown => h.tag(4),
            Self::Other(s) => h.tag(5).put(s),
        };
    }
}
impl Fingerprint for WorktreeFate {
    fn write(&self, h: &mut Fnv) {
        match self {
            Self::Removed => h.tag(0),
            Self::Kept(r) => h.tag(1).put(r),
        };
    }
}
impl Fingerprint for CaseOutcome {
    fn write(&self, h: &mut Fnv) {
        match self {
            Self::Pass => h.tag(0),
            Self::Fail(c) => h.tag(1).put(c),
            Self::Blocked => h.tag(2),
        };
    }
}
impl Fingerprint for Waiver {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.reason).put(&self.follow_up);
    }
}
impl Fingerprint for CaseResult {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.case).put(&self.outcome).put(&self.waiver);
    }
}
impl Fingerprint for LineRange {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.start).put(&self.end);
    }
}
impl Fingerprint for AgentActor {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.handle)
            .put(&self.agent)
            .put(&self.model)
            .put(&self.foreman);
    }
}
impl Fingerprint for AssignmentStart {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.dispatch)
            .put(&self.task)
            .put(&self.worktree)
            .put(&self.actor);
        put_added(h, self.once.is_some(), |h| {
            if let Some(o) = &self.once {
                h.put(&o.entry).put(&o.quote);
            }
        });
    }
}
impl Fingerprint for RoleAgent {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.agent).put(&self.model).put(&self.effort);
    }
}
impl Fingerprint for StartAssignee {
    fn write(&self, h: &mut Fnv) {
        match self {
            Self::Agent(a) => h.tag(0).put(a),
            Self::Human => h.tag(1),
        };
    }
}
impl Fingerprint for StartArgs {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.assignee).put(&self.capacity_override);
        put_added(h, self.quote.is_some(), |h| {
            h.put(&self.quote);
        });
    }
}
impl Fingerprint for MoveArgs {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.to)
            .put(&self.reason)
            .put(&self.quote)
            .put(&self.superseded_by)
            .put(&self.pr);
    }
}
impl Fingerprint for NewAttachment {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.name)
            .put(&self.media)
            .put(&self.size)
            .put(&self.hash)
            .put(&self.lines);
    }
}
impl Fingerprint for NewPost {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.body)
            .put(&self.needs_reply)
            .put(&self.images)
            .put(&self.cites);
        put_added(h, self.title.is_some(), |h| {
            h.put(&self.title);
        });
    }
}
impl Fingerprint for CreateItem {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.ty)
            .put(&self.status)
            .put(&self.title)
            .put(&self.description)
            .put(&self.project)
            .put(&self.repo)
            .put(&self.agent)
            .put(&self.model)
            .put(&self.effort)
            .put(&self.auto_approve)
            .tag(tri(self.auto_merge))
            .put(&self.relates_to)
            .put(&self.quote);
        // `deps: []` and no skips mean absent, so a retry may send or omit them (R13.3).
        let deps = self.deps.as_ref().filter(|d| !d.is_empty());
        let skips = self.skips.filter(|s| *s != Skips::NONE);
        let present = deps.is_some() || skips.is_some() || self.skips_reason.is_some();
        put_added(h, present, |h| {
            h.put(&deps).put(&skips).put(&self.skips_reason);
        });
        put_added(h, self.needs_qa.is_some(), |h| {
            h.tag(tri(self.needs_qa));
        });
        let given = self.priority.is_some() || self.size.is_some() || self.category.is_some();
        put_added(h, given, |h| {
            h.put(&self.priority).put(&self.size).put(&self.category);
        });
    }
}

impl Fingerprint for Pick {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.agent).put(&self.model).put(&self.effort);
    }
}
impl Fingerprint for VerifyMode {
    fn write(&self, h: &mut Fnv) {
        match self {
            VerifyMode::Standard => h.tag(0),
            VerifyMode::None => h.tag(1),
            VerifyMode::Custom(t) => h.tag(2).put(t),
        };
    }
}
impl Fingerprint for Round {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.sha)
            .put(&self.verify_task)
            .put(&self.verdict)
            .put(&self.at);
    }
}
impl Fingerprint for DagCoord {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.coord)
            .put(&self.title)
            .put(&self.task)
            .put(&self.replaced)
            .put(&self.pick)
            .put(&self.verify)
            .put(&self.isolation)
            .put(&self.spec_hash)
            .put(&self.removed)
            .put(&self.rounds[..])
            .put(&self.rework)
            .put(&self.rework_task)
            .put(&self.approved)
            .put(&self.escalated)
            .put(&self.grants);
    }
}
impl Fingerprint for Dag {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.from)
            .put(&self.hash)
            .put(&self.at)
            .put(&self.coords[..]);
    }
}
impl Fingerprint for MaterializeResult {
    fn write(&self, h: &mut Fnv) {
        h.put(&self.dag)
            .put(&self.created)
            .put(&self.replaced)
            .put(&self.orphaned)
            .put(&self.unchanged)
            .put(&self.warned);
    }
}
impl Fingerprint for DagCommand {
    fn write(&self, h: &mut Fnv) {
        match self {
            DagCommand::Materialize(r) => h.tag(0).put(r),
            DagCommand::Round {
                coord,
                sha,
                verify_task,
            } => h.tag(1).put(coord).put(sha).put(verify_task),
            DagCommand::Verdict {
                coord,
                verdict,
                requests,
                rework_task,
            } => h
                .tag(2)
                .put(coord)
                .put(verdict)
                .put(requests)
                .put(rework_task),
            DagCommand::Override { coord, reason } => h.tag(3).put(coord).put(reason),
        };
    }
}

impl Fingerprint for CommandKind {
    fn write(&self, h: &mut Fnv) {
        use CommandKind as C;
        match self {
            C::Move(a) => h.tag(0).put(a),
            C::Start(a) => h.tag(1).put(a),
            C::Override { reason } => h.tag(2).put(reason),
            C::EditTitle { title } => h.tag(3).put(title),
            C::EditDescription { description } => h.tag(4).put(description),
            C::EditAgentModel {
                agent,
                model,
                effort,
            } => {
                h.tag(5).put(agent).put(model);
                if let Some(edit) = effort {
                    h.put(edit);
                }
                h
            }
            C::EditEffort { effort } => h.tag(6).put(effort),
            C::EditType { ty, size } => {
                h.tag(7).put(ty);
                put_added(h, size.is_some(), |h| {
                    h.put(size);
                });
                h
            }
            C::AddDependency { target, until } => h.tag(8).put(target).put(until),
            C::RemoveDependency { target } => h.tag(9).put(target),
            C::SetSkips { skips, reason } => h.tag(10).put(skips).put(reason),
            // `None` (Use default) takes a tag no `DocSet` encodes; `Some` keeps the old bytes.
            C::SetAutoApprove { set: Some(s) } => h.tag(11).put(s),
            C::SetAutoApprove { set: None } => h.tag(11).tag(u8::MAX),
            C::SetAutoMerge { on } => h.tag(12).tag(tri(*on)),
            C::GrantMerge => h.tag(13),
            C::RevokeMerge => h.tag(14),
            C::AddAttachment(a) => h.tag(15).put(a),
            // `cases` is a function of `file.hash`.
            C::UploadDoc { doc, file, .. } => h.tag(16).put(doc).put(file),
            C::SubmitDoc { doc } => h.tag(17).put(doc),
            C::ApproveDoc {
                doc,
                hash,
                via,
                quote,
            } => h.tag(18).put(doc).put(hash).put(via).put(quote),
            // A target is always set on fingerprints stored before description notes.
            C::AddNote {
                target,
                lines,
                body,
                quote,
            } => {
                h.tag(19);
                if let Some(t) = target {
                    h.put(t);
                }
                h.put(lines).put(body);
                put_added(h, target.is_none() || quote.is_some(), |h| {
                    h.put(&target.is_none()).put(quote);
                });
                h
            }
            C::EditNote { note, body } => h.tag(20).put(note).put(body),
            C::DeleteNote { note } => h.tag(21).put(note),
            C::RequestChanges { target, note } => {
                h.tag(22);
                if let Some(t) = target {
                    h.put(t);
                }
                put_added(h, target.is_none() || note.is_some(), |h| {
                    h.put(&target.is_none()).put(note);
                });
                h
            }
            C::OpenThread(p) => h.tag(23).put(p),
            C::Reply { thread, post } => h.tag(24).put(thread).put(post),
            C::ResolveThread { thread, note } => h.tag(25).put(thread).put(note),
            C::ReopenThread { thread } => h.tag(26).put(thread),
            C::RecordBranch { branch } => h.tag(27).put(branch),
            C::RecordPush { sha } => h.tag(28).put(sha),
            C::RecordReview {
                report,
                verdict,
                head,
                findings,
            } => {
                h.tag(29).put(report).put(verdict);
                put_added(h, findings.is_some(), |h| {
                    h.put(findings);
                });
                put_added(h, head.is_some(), |h| {
                    h.put(head);
                });
                h
            }
            C::RecordRun {
                report,
                head,
                cases,
            } => h.tag(32).put(report).put(head).put(cases),
            C::WaiveCase { run, case, waiver } => h.tag(33).put(run).put(case).put(waiver),
            C::RecordCi {
                head,
                ci,
                checks,
                run_url,
            } => {
                h.tag(34).put(head).put(ci);
                put_added(h, checks.is_some() || run_url.is_some(), |h| {
                    h.put(checks).put(run_url);
                });
                h
            }
            C::RecordConflict { conflict } => h.tag(35).put(conflict),
            C::RecordClosed { closed } => h.tag(58).put(closed),
            C::DecideDoc { doc, fits, reason } => h.tag(59).put(doc).put(fits).put(reason),
            C::Wait { what, until } => h.tag(60).put(what).put(until),
            C::RecordNudge(n) => h.tag(61).put(&n.to).put(&n.why).put(&n.step),
            C::RecordWaitEnd { why } => h.tag(62).put(why),
            C::RecordMerged { sha } => h.tag(36).put(sha),
            C::RecordVerdict { verdict } => h.tag(37).put(verdict),
            C::RecordCleanup { fates } => h.tag(38).put(fates),
            C::EndAssignment { reason, cause } => h.tag(39).put(reason).put(cause),
            C::Pause { sha, note } => h.tag(40).put(sha).put(note),
            C::Resume => h.tag(41),
            C::RecordRuling { quote } => h.tag(42).put(quote),
            C::RequestStart => h.tag(43),
            C::CancelStartRequest { reason } => h.tag(44).put(reason),
            C::Restart(a) => h.tag(45).put(&a.cause).put(&a.start),
            C::Dag(d) => h.tag(46).put(d),
            C::RecordDispatch(s) => h.tag(47).put(s),
            C::RecordPr { number } => h.tag(48).put(number),
            C::RequestMerge => h.tag(52),
            C::RecordMergeRefused { head, message } => h.tag(53).put(head).put(message),
            C::DeclareQa { needs } => h.tag(49).put(needs),
            C::RecordSpikeReport { report } => h.tag(50).put(report),
            C::AcceptSpike { no_follow_up } => h.tag(51).put(no_follow_up),
            C::SetRoleAgent {
                role,
                entry,
                quote,
                once,
            } => {
                h.tag(54).put(role).put(entry).put(quote);
                put_added(h, *once, |_| {});
                h
            }
            C::EditPriority { priority, quote } => h.tag(55).put(priority).put(quote),
            C::EditSize { size } => h.tag(56).put(size),
            C::EditCategory { category } => h.tag(57).put(category),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_model::ItemId;

    #[test]
    fn fnv1a64_known_vectors() {
        assert_eq!(Fnv::new().finish(), 0xcbf2_9ce4_8422_2325);
        assert_eq!(Fnv::new().bytes(b"a").finish(), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(Fnv::new().bytes(b"foobar").finish(), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn option_and_text_are_prefixed() {
        let a = fingerprint(&(Some(Box::<str>::from("ab")), None::<Box<str>>));
        let b = fingerprint(&(Some(Box::<str>::from("a")), Some(Box::<str>::from("b"))));
        assert_ne!(a, b);
    }

    impl<A: Fingerprint, B: Fingerprint> Fingerprint for (A, B) {
        fn write(&self, h: &mut Fnv) {
            h.put(&self.0).put(&self.1);
        }
    }

    #[test]
    fn item_id_uses_raw_bytes() {
        let id = ItemId::from_raw([1, 2, 3, 4, 5]);
        assert_eq!(
            fingerprint(&id),
            Fnv::new().bytes(&[1, 2, 3, 4, 5]).finish()
        );
    }
}
