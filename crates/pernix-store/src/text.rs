//! Text forms on disk: time, actor, enum names, hex, FNV-1a (D7, D12).

use core::fmt;

#[cfg(test)]
use pernix_model::Op;
use pernix_model::text::{parse_agent_name, parse_handle, parse_model_name};
use pernix_model::{
    Actor, AgentActor, Approver, AttachmentKind, CaseOutcome, Category, Ci, DocGate, DocKind,
    Effort, EndReason, FailClass, Field, ItemId, ItemType, MediaType, Millis, NudgeTo, NudgeWhy,
    OpenStep, Outcome, OverrideOf, PrVerdict, Priority, QaPhase, RedCause, Size, Skips, Stage,
    Status, TextError, TextField, Until, Verdict, Via, WaitEnd,
};

const DAY_MS: i64 = 86_400_000;
/// 0000-01-01T00:00:00.000Z.
const DATE_MIN: i64 = -719_528 * DAY_MS;
/// 10000-01-01T00:00:00.000Z, first value written as decimal ms.
const DATE_END: i64 = 2_932_897 * DAY_MS;

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant's algorithm).
const fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of `days_from_civil`: `(year, month, day)`.
const fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

const fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ` for years 0000-9999, decimal ms otherwise (D12).
pub(crate) struct TimeText(pub Millis);

impl fmt::Display for TimeText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ms = self.0.0;
        if !(DATE_MIN..DATE_END).contains(&ms) {
            return write!(f, "{ms}");
        }
        let (y, mo, d) = civil_from_days(ms.div_euclid(DAY_MS));
        let r = ms.rem_euclid(DAY_MS);
        let (h, mi, s, milli) = (r / 3_600_000, r / 60_000 % 60, r / 1000 % 60, r % 1000);
        write!(f, "{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{milli:03}Z")
    }
}

/// Decimal value of all-digit `b`, `None` if empty or not digits.
fn digits(b: &[u8]) -> Option<i64> {
    if b.is_empty() || !b.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(b.iter().fold(0, |n, c| n * 10 + i64::from(c - b'0')))
}

/// Accepts exactly what `TimeText` writes.
pub(crate) fn parse_time(s: &str) -> Option<Millis> {
    let b = s.as_bytes();
    if b.len() == 24 && b.get(23) == Some(&b'Z') {
        let sep = [
            (4, b'-'),
            (7, b'-'),
            (10, b'T'),
            (13, b':'),
            (16, b':'),
            (19, b'.'),
        ];
        if !sep.iter().all(|&(i, c)| b.get(i) == Some(&c)) {
            return None;
        }
        let field = |from: usize, to: usize| digits(b.get(from..to)?);
        let (y, mo, d) = (field(0, 4)?, field(5, 7)?, field(8, 10)?);
        let (h, mi, sec, milli) = (
            field(11, 13)?,
            field(14, 16)?,
            field(17, 19)?,
            field(20, 23)?,
        );
        if !(1..=12).contains(&mo)
            || !(1..=days_in_month(y, mo)).contains(&d)
            || h > 23
            || mi > 59
            || sec > 59
        {
            return None;
        }
        let ms = days_from_civil(y, mo, d) * DAY_MS + ((h * 60 + mi) * 60 + sec) * 1000 + milli;
        return Some(Millis(ms));
    }
    let rest = b.strip_prefix(b"-").unwrap_or(b);
    if rest.first() == Some(&b'0') || !rest.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let ms: i64 = s.parse().ok()?;
    // Canonical only: in-range values must use the date form.
    (!(DATE_MIN..DATE_END).contains(&ms)).then_some(Millis(ms))
}

/// GitHub's `YYYY-MM-DDTHH:MM:SSZ` (exactly 20 bytes), with `parse_time`'s range checks.
pub fn parse_utc_seconds(s: &str) -> Option<Millis> {
    let b = s.as_bytes();
    if b.len() != 20 || b[19] != b'Z' {
        return None;
    }
    parse_time(&format!("{}.000Z", &s[..19]))
}

/// `human` | `system` | `<handle> <agent> <model|_>[ foreman]` (D7; `_` = no model since E2).
/// `_` is outside the model grammar, so a v0.0.5 model named `foreman` keeps its meaning.
const NO_MODEL: &str = "_";

pub(crate) struct ActorText<'a>(pub &'a Actor);

impl fmt::Display for ActorText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Actor::Human => f.write_str("human"),
            Actor::System => f.write_str("system"),
            Actor::Agent(a) => {
                write!(f, "{} {} ", a.handle, a.agent)?;
                match &a.model {
                    Some(m) => write!(f, "{m}")?,
                    None => f.write_str(NO_MODEL)?,
                }
                if a.foreman {
                    f.write_str(" foreman")?;
                }
                Ok(())
            }
        }
    }
}

/// Inverse of `ActorText`; each part validated by the P2 parsers.
pub(crate) fn parse_actor(s: &str) -> Result<Actor, TextError> {
    match s {
        "human" => return Ok(Actor::Human),
        "system" => return Ok(Actor::System),
        _ => {}
    }
    let shape = TextError::Shape {
        field: TextField::Handle,
    };
    let mut it = s.split(' ');
    let (Some(h), Some(a), Some(m)) = (it.next(), it.next(), it.next()) else {
        return Err(shape);
    };
    let foreman = match (it.next(), it.next()) {
        (None, _) => false,
        (Some("foreman"), None) => true,
        _ => return Err(shape),
    };
    let m = (m != NO_MODEL).then_some(m);
    Ok(Actor::Agent(AgentActor {
        handle: parse_handle(h)?,
        agent: parse_agent_name(a)?,
        model: m.map(parse_model_name).transpose()?,
        foreman,
    }))
}

/// Name tables: `$to` writes, `$from` reads, both exhaustive over `$ty` (D12).
macro_rules! names {
    ($ty:ty, $to:ident, $from:ident, $all:ident { $([$($v:tt)*] $s:literal),* $(,)? }) => {
        pub(crate) const fn $to(v: $ty) -> &'static str {
            match v { $($($v)* => $s),* }
        }
        pub(crate) fn $from(s: &str) -> Option<$ty> {
            match s { $($s => Some($($v)*),)* _ => None }
        }
        #[cfg(test)]
        const $all: &[&str] = &[$($s),*];
    };
}

names!(Status, status_name, parse_status, STATUS {
    [Status::Draft] "draft",
    [Status::Planned] "planned",
    [Status::Specifying] "specifying",
    [Status::InProgress] "in-progress",
    [Status::CodeReview] "code-review",
    [Status::Qa] "qa",
    [Status::Pr] "pr",
    [Status::Done] "done",
    [Status::Abandoned] "abandoned",
});
names!(ItemType, item_type_name, parse_item_type_name, ITEM_TYPE {
    [ItemType::Task] "task",
    [ItemType::Spike] "spike",
    [ItemType::Spec] "spec",
});
/// Stored type token before Task and Spike (R1.9); read only, never written.
pub(crate) const LEGACY_ONE_OFF: &str = "one-off";

/// Accepts the legacy `one-off` as `Task`; loaders that see it apply `legacy_one_off`.
pub(crate) fn parse_item_type(s: &str) -> Option<ItemType> {
    if s == LEGACY_ONE_OFF {
        Some(ItemType::Task)
    } else {
        parse_item_type_name(s)
    }
}

/// Type and QA declaration of a stored `one-off` item (R1.9, R1.10).
pub fn legacy_one_off(skips: Skips, status: Status) -> (ItemType, Option<bool>) {
    if skips.is_all() {
        (ItemType::Spike, None)
    } else if matches!(status, Status::Draft | Status::Planned) {
        (ItemType::Task, None)
    } else {
        (ItemType::Task, Some(!skips.contains(Stage::Qa)))
    }
}
names!(Stage, stage_name, parse_stage, STAGE {
    [Stage::CodeReview] "code-review",
    [Stage::Qa] "qa",
    [Stage::Pr] "pr",
});
names!(NudgeTo, nudge_to_name, parse_nudge_to, NUDGE_TO {
    [NudgeTo::Coordinator] "coordinator",
    [NudgeTo::Foreman] "foreman",
});
names!(NudgeWhy, nudge_why_name, parse_nudge_why, NUDGE_WHY {
    [NudgeWhy::Quiet] "quiet",
    [NudgeWhy::AgentStopped] "agent-stopped",
    [NudgeWhy::CannotWake] "cannot-wake",
    [NudgeWhy::Late] "late",
});
names!(WaitEnd, wait_end_name, parse_wait_end, WAIT_END {
    [WaitEnd::LaterTurn] "later-turn",
    [WaitEnd::NewCoordinator] "new-coordinator",
});
names!(OpenStep, open_step_name, parse_open_step, OPEN_STEP {
    [OpenStep::DecideDoc(DocKind::Requirements)] "decide-requirements",
    [OpenStep::DecideDoc(DocKind::Design)] "decide-design",
    [OpenStep::DecideDoc(DocKind::TestCases)] "decide-test-cases",
    [OpenStep::DecideDoc(DocKind::Tasks)] "decide-tasks",
    [OpenStep::WriteDoc(DocKind::Requirements)] "write-requirements",
    [OpenStep::WriteDoc(DocKind::Design)] "write-design",
    [OpenStep::WriteDoc(DocKind::TestCases)] "write-test-cases",
    [OpenStep::WriteDoc(DocKind::Tasks)] "write-tasks",
    [OpenStep::SubmitDoc(DocKind::Requirements)] "submit-requirements",
    [OpenStep::SubmitDoc(DocKind::Design)] "submit-design",
    [OpenStep::SubmitDoc(DocKind::TestCases)] "submit-test-cases",
    [OpenStep::SubmitDoc(DocKind::Tasks)] "submit-tasks",
    [OpenStep::ReworkDoc(DocKind::Requirements)] "rework-requirements",
    [OpenStep::ReworkDoc(DocKind::Design)] "rework-design",
    [OpenStep::ReworkDoc(DocKind::TestCases)] "rework-test-cases",
    [OpenStep::ReworkDoc(DocKind::Tasks)] "rework-tasks",
    [OpenStep::ApproveDoc(DocKind::Requirements)] "approve-requirements",
    [OpenStep::ApproveDoc(DocKind::Design)] "approve-design",
    [OpenStep::ApproveDoc(DocKind::TestCases)] "approve-test-cases",
    [OpenStep::ApproveDoc(DocKind::Tasks)] "approve-tasks",
    [OpenStep::StartWork] "start-work",
    [OpenStep::Implement] "implement",
    [OpenStep::StartReview] "start-review",
    [OpenStep::FixReview] "fix-review",
    [OpenStep::StartQa] "start-qa",
    [OpenStep::FixCases] "fix-cases",
    [OpenStep::FixConflict] "fix-conflict",
    [OpenStep::FixCi] "fix-ci",
    [OpenStep::RequestMerge] "request-merge",
    [OpenStep::WriteReport] "write-report",
    [OpenStep::Verdict] "verdict",
    [OpenStep::DagCap] "dag-cap",
    [OpenStep::QaEnv] "qa-env",
    [OpenStep::AcceptReport] "accept-report",
    [OpenStep::StartAgent] "start-agent",
    [OpenStep::Answer] "answer",
    [OpenStep::Close] "close",
    [OpenStep::RoundCap(Stage::CodeReview)] "round-cap-code-review",
    [OpenStep::RoundCap(Stage::Qa)] "round-cap-qa",
    [OpenStep::RoundCap(Stage::Pr)] "round-cap-pr",
});
names!(Priority, priority_name, parse_priority, PRIORITY {
    [Priority::Low] "low",
    [Priority::Medium] "medium",
    [Priority::High] "high",
    [Priority::Urgent] "urgent",
});
names!(Size, size_name, parse_size, SIZE {
    [Size::Tiny] "tiny",
    [Size::Small] "small",
    [Size::Medium] "medium",
    [Size::Large] "large",
});
names!(Category, category_name, parse_category, CATEGORY {
    [Category::Feature] "feature",
    [Category::Bug] "bug",
    [Category::Nfr] "nfr",
    [Category::Chore] "chore",
});
/// Open value (R-3b): the bytes are the value, so `low`, `medium`, `high` keep their bytes.
pub(crate) fn effort_name(e: &Effort) -> &str {
    e.as_str()
}
pub(crate) fn parse_effort(s: &str) -> Option<Effort> {
    Effort::parse(s)
}
names!(Until, until_name, parse_until, UNTIL {
    [Until::Start] "start",
    [Until::Implement] "implement",
    [Until::Merge] "merge",
});
names!(DocKind, doc_kind_name, parse_doc_kind, DOC_KIND {
    [DocKind::Requirements] "requirements",
    [DocKind::Design] "design",
    [DocKind::TestCases] "test-cases",
    [DocKind::Tasks] "tasks",
});
names!(DocGate, doc_gate_name, parse_doc_gate, DOC_GATE {
    [DocGate::Missing] "missing",
    [DocGate::Draft] "draft",
    [DocGate::PendingReview] "pending-review",
    [DocGate::Approved] "approved",
    [DocGate::ChangesRequested] "changes-requested",
});
names!(Approver, approver_name, parse_approver, APPROVER {
    [Approver::Human] "human",
    [Approver::Foreman] "foreman",
    [Approver::System] "system",
});
names!(Via, via_name, parse_via, VIA {
    [Via::Ui] "ui",
    [Via::Cli] "cli",
    [Via::Verbal] "verbal",
    [Via::AutoApprove] "auto-approve",
    [Via::Migrated] "migrated",
});
names!(Verdict, verdict_name, parse_verdict, VERDICT {
    [Verdict::Pass] "pass",
    [Verdict::ChangesRequested] "changes-requested",
});
names!(QaPhase, qa_phase_name, parse_qa_phase, QA_PHASE {
    [QaPhase::Cases] "cases",
    [QaPhase::Execution] "execution",
    [QaPhase::Skipped] "skipped",
});
names!(CaseOutcome, case_outcome_name, parse_case_outcome, CASE_OUTCOME {
    [CaseOutcome::Pass] "pass",
    [CaseOutcome::Fail(FailClass::Code)] "fail-code",
    [CaseOutcome::Fail(FailClass::Case)] "fail-case",
    [CaseOutcome::Fail(FailClass::Env)] "fail-env",
    [CaseOutcome::Blocked] "blocked",
});
names!(Ci, ci_name, parse_ci, CI {
    [Ci::Pending] "pending",
    [Ci::Green] "green",
    [Ci::Red(RedCause::Own)] "red-own",
    [Ci::Red(RedCause::Infra)] "red-infra",
    [Ci::Red(RedCause::Flake)] "red-flake",
});
names!(PrVerdict, pr_verdict_name, parse_pr_verdict, PR_VERDICT {
    [PrVerdict::Pending] "pending",
    [PrVerdict::Changes] "changes",
    [PrVerdict::Approved] "approved",
});
names!(EndReason, end_reason_name, parse_end_reason, END_REASON {
    [EndReason::Done] "done",
    [EndReason::Dropped] "dropped",
    [EndReason::Failed] "failed",
    [EndReason::Superseded] "superseded",
});
names!(OverrideOf, override_of_name, parse_override_of, OVERRIDE_OF {
    [OverrideOf::RoundCap(Stage::CodeReview)] "round-cap-code-review",
    [OverrideOf::RoundCap(Stage::Qa)] "round-cap-qa",
    [OverrideOf::RoundCap(Stage::Pr)] "round-cap-pr",
    [OverrideOf::Capacity] "capacity",
});

names!(Field, field_name, parse_field, FIELD {
    [Field::Type] "type",
    [Field::Project] "project",
    [Field::Repo] "repo",
    [Field::Agent] "agent",
    [Field::Model] "model",
    [Field::Effort] "effort",
    [Field::Assignee] "assignee",
    [Field::Title] "title",
    [Field::Description] "description",
    [Field::Dependency] "dependency",
    [Field::Skip(Stage::CodeReview)] "skip-code-review",
    [Field::Skip(Stage::Qa)] "skip-qa",
    [Field::Skip(Stage::Pr)] "skip-pr",
    [Field::AutoApprove(DocKind::Requirements)] "auto-approve-requirements",
    [Field::AutoApprove(DocKind::Design)] "auto-approve-design",
    [Field::AutoApprove(DocKind::TestCases)] "auto-approve-test-cases",
    [Field::AutoApprove(DocKind::Tasks)] "auto-approve-tasks",
    [Field::AutoMerge] "auto-merge",
    [Field::NeedsQa] "needs-qa",
    [Field::Priority] "priority",
    [Field::Size] "size",
    [Field::Category] "category",
});

/// `merged | report | dropped | superseded <item id>`.
pub(crate) struct OutcomeText(pub Outcome);

impl fmt::Display for OutcomeText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Outcome::Merged => f.write_str("merged"),
            Outcome::Report => f.write_str("report"),
            Outcome::Dropped => f.write_str("dropped"),
            Outcome::Superseded(id) => write!(f, "superseded {id}"),
            Outcome::ClosedWithoutPr => f.write_str("closed-without-pr"),
        }
    }
}

pub(crate) fn parse_outcome(s: &str) -> Option<Outcome> {
    match s {
        "merged" => Some(Outcome::Merged),
        "report" => Some(Outcome::Report),
        "dropped" => Some(Outcome::Dropped),
        "closed-without-pr" => Some(Outcome::ClosedWithoutPr),
        _ => ItemId::parse(s.strip_prefix("superseded ")?)
            .ok()
            .map(Outcome::Superseded),
    }
}

/// Name of a known media type; `None` for `Other` (written as `{"other": ...}`).
pub(crate) const fn media_name(m: &MediaType) -> Option<&'static str> {
    match m {
        MediaType::Png => Some("png"),
        MediaType::Jpeg => Some("jpeg"),
        MediaType::Gif => Some("gif"),
        MediaType::Webp => Some("webp"),
        MediaType::Markdown => Some("markdown"),
        MediaType::Other(_) => None,
    }
}

pub(crate) fn parse_media(s: &str) -> Option<MediaType> {
    match s {
        "png" => Some(MediaType::Png),
        "jpeg" => Some(MediaType::Jpeg),
        "gif" => Some(MediaType::Gif),
        "webp" => Some(MediaType::Webp),
        "markdown" => Some(MediaType::Markdown),
        _ => None,
    }
}

/// `file | image | spec-doc-<kind> | review-report-<n> | qa-cases | qa-case-review | qa-run | spike-report`.
pub(crate) struct KindText(pub AttachmentKind);

impl fmt::Display for KindText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            AttachmentKind::File => f.write_str("file"),
            AttachmentKind::Image => f.write_str("image"),
            AttachmentKind::SpecDoc(d) => write!(f, "spec-doc-{}", doc_kind_name(d)),
            AttachmentKind::ReviewReport(n) => write!(f, "review-report-{n}"),
            AttachmentKind::QaCases => f.write_str("qa-cases"),
            AttachmentKind::QaCaseReview => f.write_str("qa-case-review"),
            AttachmentKind::QaRun => f.write_str("qa-run"),
            AttachmentKind::SpikeReport => f.write_str("spike-report"),
        }
    }
}

pub(crate) fn parse_attachment_kind(s: &str) -> Option<AttachmentKind> {
    Some(match s {
        "file" => AttachmentKind::File,
        "image" => AttachmentKind::Image,
        "qa-cases" => AttachmentKind::QaCases,
        "qa-case-review" => AttachmentKind::QaCaseReview,
        "qa-run" => AttachmentKind::QaRun,
        "spike-report" => AttachmentKind::SpikeReport,
        _ => {
            if let Some(d) = s.strip_prefix("spec-doc-") {
                AttachmentKind::SpecDoc(parse_doc_kind(d)?)
            } else {
                let n = s.strip_prefix("review-report-")?;
                // Canonical decimal only, so the name round-trips byte for byte.
                if n.starts_with('+') || (n.starts_with('0') && n.len() > 1) {
                    return None;
                }
                AttachmentKind::ReviewReport(n.parse().ok()?)
            }
        }
    })
}

/// Every `op` name, in `Op` declaration order; the serde tags in `lines` are checked against it.
#[cfg(test)]
pub(crate) const OP_NAMES: [&str; 68] = [
    "created",
    "status",
    "outcome",
    "assignee",
    "title",
    "description",
    "agent-model",
    "effort",
    "type",
    "dependency-added",
    "dependency-removed",
    "skips",
    "auto-approve",
    "auto-merge",
    "merge-granted",
    "merge-revoked",
    "attachment-added",
    "doc-uploaded",
    "doc-submitted",
    "doc-approved",
    "doc-reset",
    "changes-requested",
    "note-added",
    "note-edited",
    "note-deleted",
    "thread-opened",
    "post",
    "thread-resolved",
    "thread-reopened",
    "assignment-started",
    "assignment-ended",
    "paused",
    "resumed",
    "branch",
    "push",
    "review-opened",
    "review-report",
    "qa-cases",
    "qa-case-review",
    "qa-run",
    "waiver",
    "pr-opened",
    "pr-ci",
    "pr-conflict",
    "pr-verdict",
    "merged",
    "cleanup",
    "override",
    "ruling",
    "lww",
    "start-requested",
    "start-request-cancelled",
    "dag",
    "merge-requested",
    "merge-refused",
    "qa-declared",
    "spike-report",
    "spike-accepted",
    "role-agent",
    "priority",
    "size",
    "category",
    "pr-closed",
    "doc-outdated",
    "doc-decided",
    "nudge",
    "waits",
    "wait-ended",
];

/// Kebab name of an `Op` variant; exhaustive, so a new P2 variant fails to compile here.
#[cfg(test)]
pub(crate) const fn op_name(op: &Op) -> &'static str {
    let i = match op {
        Op::Created { .. } => 0,
        Op::Status { .. } => 1,
        Op::Outcome(_) => 2,
        Op::Assignee { .. } => 3,
        Op::Title { .. } => 4,
        Op::Description { .. } => 5,
        Op::AgentModel(_) => 6,
        Op::Effort { .. } => 7,
        Op::Type { .. } => 8,
        Op::DependencyAdded(_) => 9,
        Op::DependencyRemoved(_) => 10,
        Op::Skips { .. } => 11,
        Op::AutoApprove { .. } => 12,
        Op::AutoMerge { .. } => 13,
        Op::MergeGranted => 14,
        Op::MergeRevoked => 15,
        Op::AttachmentAdded(_) => 16,
        Op::DocUploaded { .. } => 17,
        Op::DocSubmitted(_) => 18,
        Op::DocApproved { .. } => 19,
        Op::DocReset { .. } => 20,
        Op::ChangesRequested { .. } => 21,
        Op::NoteAdded(_) => 22,
        Op::NoteEdited { .. } => 23,
        Op::NoteDeleted(_) => 24,
        Op::ThreadOpened { .. } => 25,
        Op::Post { .. } => 26,
        Op::ThreadResolved { .. } => 27,
        Op::ThreadReopened(_) => 28,
        Op::AssignmentStarted { .. } => 29,
        Op::AssignmentEnded { .. } => 30,
        Op::Paused { .. } => 31,
        Op::Resumed { .. } => 32,
        Op::Branch { .. } => 33,
        Op::Push(_) => 34,
        Op::ReviewOpened { .. } => 35,
        Op::ReviewReport { .. } => 36,
        Op::QaCases { .. } => 37,
        Op::QaCaseReview(_) => 38,
        Op::QaRun { .. } => 39,
        Op::Waiver { .. } => 40,
        Op::PrOpened { .. } => 41,
        Op::PrCi { .. } => 42,
        Op::PrConflict(_) => 43,
        Op::PrVerdict(_) => 44,
        Op::Merged(_) => 45,
        Op::Cleanup => 46,
        Op::Override { .. } => 47,
        Op::Ruling { .. } => 48,
        Op::Lww(_) => 49,
        Op::StartRequested { .. } => 50,
        Op::StartRequestCancelled { .. } => 51,
        Op::Dag(_) => 52,
        Op::MergeRequested => 53,
        Op::MergeRefused(_) => 54,
        Op::QaDeclared { .. } => 55,
        Op::SpikeReport(_) => 56,
        Op::SpikeAccepted(_) => 57,
        Op::RoleAgent(_) => 58,
        Op::Priority { .. } => 59,
        Op::Size { .. } => 60,
        Op::Category { .. } => 61,
        Op::PrClosed(_) => 62,
        Op::DocOutdated { .. } => 63,
        Op::DocDecided { .. } => 64,
        Op::Nudge(_) => 65,
        Op::Waits { .. } => 66,
        Op::WaitEnded { .. } => 67,
        // Never in `history.jsonl` (the writer refuses them): their names are not in `OP_NAMES`.
        Op::ExpertAssigned { .. } => return "expert-assigned",
        Op::ExpertChanged { .. } => return "expert-changed",
        Op::ExpertUnassigned { .. } => return "expert-unassigned",
        Op::StartBlocked(_) => return "start-blocked",
        Op::DocApprovedWithout { .. } => return "doc-approved-without",
    };
    OP_NAMES[i]
}

/// Lowercase hex of bytes.
pub(crate) struct Hex<'a>(pub &'a [u8]);

impl fmt::Display for Hex<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

/// Fills `dst` from exactly `2 * dst.len()` lowercase hex chars.
pub(crate) fn decode_hex(src: &[u8], dst: &mut [u8]) -> bool {
    const fn val(c: u8) -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        }
    }
    if src.len() != dst.len() * 2 {
        return false;
    }
    for (d, &[h, l]) in dst.iter_mut().zip(src.as_chunks::<2>().0) {
        let (Some(hi), Some(lo)) = (val(h), val(l)) else {
            return false;
        };
        *d = hi << 4 | lo;
    }
    true
}

/// 64-bit FNV-1a.
pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    fnv1a_from(0xcbf2_9ce4_8422_2325, bytes)
}

/// FNV-1a continued from state `h`: `fnv1a_from(fnv1a(a), b) == fnv1a(a ++ b)`.
pub(crate) fn fnv1a_from(h: u64, bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(h, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(ms: i64) -> String {
        TimeText(Millis(ms)).to_string()
    }

    #[test]
    fn time_round_trip_at_bounds() {
        for (ms, text) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (-1, "1969-12-31T23:59:59.999Z"),
            (1_794_904_802_113, "2026-11-17T08:40:02.113Z"),
            (951_782_400_000, "2000-02-29T00:00:00.000Z"),
            (DATE_MIN, "0000-01-01T00:00:00.000Z"),
            (DATE_END - 1, "9999-12-31T23:59:59.999Z"),
            (DATE_END, "253402300800000"),
            (DATE_MIN - 1, "-62167219200001"),
            (i64::MIN, "-9223372036854775808"),
            (i64::MAX, "9223372036854775807"),
        ] {
            assert_eq!(time(ms), text);
            assert_eq!(parse_time(text), Some(Millis(ms)), "{text}");
        }
        let mut x = 0x5052_4e58_u64;
        for _ in 0..10_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let ms = x.cast_signed() >> (x % 40);
            assert_eq!(parse_time(&time(ms)), Some(Millis(ms)), "{ms}");
        }
    }

    #[test]
    fn time_rejects_non_canonical() {
        for bad in [
            "",
            "-",
            "0",
            "-0",
            "5",
            "+253402300800000",
            "0253402300800000",
            "2026-02-29T00:00:00.000Z",
            "2026-13-01T00:00:00.000Z",
            "2026-00-01T00:00:00.000Z",
            "2026-01-01T24:00:00.000Z",
            "2026-01-01T00:60:00.000Z",
            "2026-01-01T00:00:60.000Z",
            "2026-01-01 00:00:00.000Z",
            "2026-01-01T00:00:00.000z",
            "2026-01-01T00:00:00Z",
            "+026-01-01T00:00:00.000Z",
            "99999999999999999999",
        ] {
            assert_eq!(parse_time(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn parse_utc_seconds_valid_range_length() {
        for (text, ms) in [
            ("1970-01-01T00:00:00Z", 0),
            ("2026-11-17T08:40:02Z", 1_794_904_802_000),
            ("2000-02-29T00:00:00Z", 951_782_400_000),
            ("9999-12-31T23:59:59Z", DATE_END - 1000),
        ] {
            assert_eq!(parse_utc_seconds(text), Some(Millis(ms)), "{text}");
        }
        for bad in [
            "",
            "0",
            "2026-02-29T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-01-01T24:00:00Z",
            "2026-01-01T00:60:00Z",
            "2026-01-01T00:00:60Z",
            "2026-01-01T00:00:00z",
            "2026-01-01 00:00:00Z",
            "2026-01-01T00:00:00.000Z",
            "2026-01-01T00:00:00+00:00",
            "2026-01-01T00:00:0Z",
            "12026-01-01T00:00:00Z",
            "2026-01-01T00:00:0\u{e9}",
        ] {
            assert_eq!(parse_utc_seconds(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn actor_text_both_ways() {
        let agent = |foreman| {
            Actor::Agent(AgentActor {
                handle: parse_handle("term_8ca9cfc5-1b2c").unwrap(),
                agent: parse_agent_name("claude").unwrap(),
                model: Some(parse_model_name("claude-opus-5.5").unwrap()),
                foreman,
            })
        };
        for (a, text) in [
            (Actor::Human, "human"),
            (Actor::System, "system"),
            (agent(false), "term_8ca9cfc5-1b2c claude claude-opus-5.5"),
            (
                agent(true),
                "term_8ca9cfc5-1b2c claude claude-opus-5.5 foreman",
            ),
        ] {
            assert_eq!(ActorText(&a).to_string(), text);
            assert_eq!(parse_actor(text), Ok(a));
        }
        // E2: no model is the `_` marker; a model named `foreman` keeps v0.0.5's meaning.
        let named_foreman = |foreman| {
            let Actor::Agent(mut x) = agent(foreman) else {
                unreachable!()
            };
            x.model = Some(parse_model_name("foreman").unwrap());
            Actor::Agent(x)
        };
        for (a, text) in [
            (named_foreman(false), "term_8ca9cfc5-1b2c claude foreman"),
            (
                named_foreman(true),
                "term_8ca9cfc5-1b2c claude foreman foreman",
            ),
        ] {
            assert_eq!(ActorText(&a).to_string(), text);
            assert_eq!(parse_actor(text), Ok(a));
        }
        for foreman in [false, true] {
            let Actor::Agent(mut x) = agent(foreman) else {
                unreachable!()
            };
            x.model = None;
            let a = Actor::Agent(x);
            let text = if foreman {
                "term_8ca9cfc5-1b2c claude _ foreman"
            } else {
                "term_8ca9cfc5-1b2c claude _"
            };
            assert_eq!(ActorText(&a).to_string(), text);
            assert_eq!(parse_actor(text), Ok(a));
        }
        for bad in [
            "",
            "Human",
            "term_8c",
            "term_8c claude",
            "term_8c claude m foreman x",
            "term_8c claude m boss",
            "term_8c  claude m",
            "x claude m",
            "term_8c Claude m",
        ] {
            assert!(parse_actor(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn enum_tables_both_ways() {
        macro_rules! check {
            ($($all:ident $to:ident $from:ident),* $(,)?) => {$(
                for s in $all {
                    assert_eq!($from(s).map($to), Some(*s), "{s}");
                }
                let mut v = $all.to_vec();
                v.sort_unstable();
                v.dedup();
                assert_eq!(v.len(), $all.len(), stringify!($all));
            )*};
        }
        check!(
            STATUS status_name parse_status,
            ITEM_TYPE item_type_name parse_item_type,
            STAGE stage_name parse_stage,
            UNTIL until_name parse_until,
            DOC_KIND doc_kind_name parse_doc_kind,
            DOC_GATE doc_gate_name parse_doc_gate,
            APPROVER approver_name parse_approver,
            VIA via_name parse_via,
            VERDICT verdict_name parse_verdict,
            QA_PHASE qa_phase_name parse_qa_phase,
            CASE_OUTCOME case_outcome_name parse_case_outcome,
            CI ci_name parse_ci,
            PR_VERDICT pr_verdict_name parse_pr_verdict,
            END_REASON end_reason_name parse_end_reason,
            OVERRIDE_OF override_of_name parse_override_of,
            FIELD field_name parse_field,
            PRIORITY priority_name parse_priority,
            SIZE size_name parse_size,
            CATEGORY category_name parse_category,
            NUDGE_TO nudge_to_name parse_nudge_to,
            NUDGE_WHY nudge_why_name parse_nudge_why,
            WAIT_END wait_end_name parse_wait_end,
            OPEN_STEP open_step_name parse_open_step,
        );
        assert_eq!(STATUS.len(), Status::ALL.len());
        assert_eq!(Field::ALL.map(field_name), FIELD);
        assert_eq!(parse_status("In-Progress"), None);
        // Effort is an open value (R-3b): no table, every valid value round-trips.
        for s in ["low", "medium", "high", "xhigh"] {
            assert_eq!(parse_effort(s).as_ref().map(effort_name), Some(s), "{s}");
        }
        assert_eq!(parse_effort("X-High"), None);
        assert_eq!(parse_item_type("one-off"), Some(ItemType::Task));
    }

    #[test]
    fn legacy_one_off_table() {
        let qa = Skips::NONE.with(Stage::Qa);
        for st in Status::ALL {
            assert_eq!(
                legacy_one_off(Skips::ALL, st),
                (ItemType::Spike, None),
                "{st:?}"
            );
        }
        for sk in [Skips::NONE, qa] {
            assert_eq!(legacy_one_off(sk, Status::Draft), (ItemType::Task, None));
            assert_eq!(legacy_one_off(sk, Status::Planned), (ItemType::Task, None));
        }
        assert_eq!(
            legacy_one_off(Skips::NONE, Status::InProgress),
            (ItemType::Task, Some(true))
        );
        assert_eq!(
            legacy_one_off(qa, Status::InProgress),
            (ItemType::Task, Some(false))
        );
        assert_eq!(
            legacy_one_off(Skips::NONE, Status::Qa),
            (ItemType::Task, Some(true))
        );
    }

    #[test]
    fn payload_tables_both_ways() {
        let id = ItemId::from_raw([0x3f, 0x9a, 1, 0xc2, 0xd4]);
        for o in [
            Outcome::Merged,
            Outcome::Report,
            Outcome::Dropped,
            Outcome::Superseded(id),
            Outcome::ClosedWithoutPr,
        ] {
            assert_eq!(parse_outcome(&OutcomeText(o).to_string()), Some(o));
        }
        assert_eq!(
            OutcomeText(Outcome::Superseded(id)).to_string(),
            "superseded it_3f9a01c2d4"
        );
        assert_eq!(parse_outcome("superseded it_3F9A01C2D4"), None);

        for m in [
            MediaType::Png,
            MediaType::Jpeg,
            MediaType::Gif,
            MediaType::Webp,
            MediaType::Markdown,
        ] {
            assert_eq!(media_name(&m).and_then(parse_media), Some(m));
        }
        assert_eq!(media_name(&MediaType::Other("x/y".into())), None);
        assert_eq!(parse_media("other"), None);

        let mut kinds = vec![
            AttachmentKind::File,
            AttachmentKind::Image,
            AttachmentKind::ReviewReport(0),
            AttachmentKind::ReviewReport(2),
            AttachmentKind::ReviewReport(u16::MAX),
            AttachmentKind::QaCases,
            AttachmentKind::QaCaseReview,
            AttachmentKind::QaRun,
        ];
        kinds.extend(DocKind::ALL.map(AttachmentKind::SpecDoc));
        for k in kinds {
            assert_eq!(parse_attachment_kind(&KindText(k).to_string()), Some(k));
        }
        assert_eq!(
            KindText(AttachmentKind::SpecDoc(DocKind::Design)).to_string(),
            "spec-doc-design"
        );
        for bad in [
            "review-report-02",
            "review-report-+2",
            "review-report-",
            "spec-doc-x",
        ] {
            assert_eq!(parse_attachment_kind(bad), None, "{bad}");
        }
    }

    #[test]
    fn op_names() {
        let mut v = OP_NAMES.to_vec();
        v.sort_unstable();
        v.dedup();
        assert_eq!(v.len(), OP_NAMES.len());
        assert!(
            OP_NAMES
                .iter()
                .all(|n| n.bytes().all(|c| c.is_ascii_lowercase() || c == b'-'))
        );
        assert_eq!(op_name(&Op::Cleanup), "cleanup");
        assert_eq!(op_name(&Op::MergeGranted), "merge-granted");
        assert_eq!(op_name(&Op::PrConflict(true)), "pr-conflict");
        assert_eq!(op_name(&Op::PrClosed(true)), "pr-closed");
        assert_eq!(
            op_name(&Op::Lww(Box::new(pernix_model::LwwLoss {
                won_at: Millis(2),
                lost_at: Millis(1),
                item_md: "".into(),
                state: "".into(),
                fields: None,
                lost_on: None,
                won_on: None,
            }))),
            "lww"
        );
    }

    #[test]
    fn hex_and_fnv() {
        let bytes = [0x00, 0x7f, 0xa5, 0xff];
        let text = Hex(&bytes).to_string();
        assert_eq!(text, "007fa5ff");
        let mut back = [0u8; 4];
        assert!(decode_hex(text.as_bytes(), &mut back));
        assert_eq!(back, bytes);
        assert!(!decode_hex(b"007FA5FF", &mut back));
        assert!(!decode_hex(b"007fa5f", &mut back));
        assert!(!decode_hex(b"007fa5fg", &mut back));
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }
}
