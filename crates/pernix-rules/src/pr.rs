//! PR sub-states and merge facts (R11).
//!
//! Commands: RecordCi, RecordConflict, RecordMerged, RecordVerdict, GrantMerge, RevokeMerge, RecordCleanup,
//! RequestMerge, RecordMergeRefused.

use pernix_model::{
    Action, CommandKind, Item, MergeRefusal, MergeRequest, Op, PrVerdict, Pre, PreFailure, Role,
    RowId, RuleError, TextError, TextField, WorktreeFate,
    text::{check_reason, check_title},
};

use crate::board::{Board, Ctx, Stamp};
use crate::deps::ci_counts_green;
use crate::review::wrong;
use crate::roles::{By, primary};
use crate::table::{cleanup_done, linked_pr, live_pr, live_pr_mut, pass, report};

pub struct Plan;

pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    use CommandKind as C;
    let (action, needs, human_only) = match kind {
        C::RecordCi { .. } => (Action::RecordCi, Role::SYS, false),
        C::RecordConflict { .. } => (Action::RecordConflict, Role::SYS, false),
        C::RecordClosed { .. } => (Action::RecordClosed, Role::SYS, false),
        C::RecordMerged { .. } => (Action::RecordMerged, Role::SYS, false),
        C::RecordVerdict { .. } => (Action::RecordVerdict, Role::FM, false),
        C::GrantMerge => (Action::GrantMerge, Role::H, true),
        C::RevokeMerge => (Action::RevokeMerge, Role::H, true),
        C::RecordCleanup { .. } => (Action::RecordCleanup, Role::SYS, false),
        // Q7: AS or FM (H holds FM).
        C::RequestMerge => (Action::RequestMerge, Role::AS, false),
        C::RecordMergeRefused { .. } => (Action::RecordMergeRefused, Role::SYS, false),
        _ => return Err(wrong(Action::RecordCi, item)),
    };
    let cleanup = action == Action::RecordCleanup;
    let fm_too = cleanup || action == Action::RequestMerge;
    let allowed = by.roles.contains(needs) || (fm_too && by.roles.contains(Role::FM));
    if !allowed {
        return Err(if human_only {
            RuleError::HumanOnly { action }
        } else {
            RuleError::ActorNotAllowed {
                role: primary(by.roles),
                action,
            }
        });
    }
    if let C::RecordCleanup { fates } = kind {
        // Spikes reach Done without a PR, so cleanup needs no PR state (T15).
        // Same "done" as T14/T15 reads. R12.5: fates are append-only, so only records
        // without one take a fate (a re-entered PR adds records after an earlier cleanup).
        if cleanup_done(item) {
            return Err(RuleError::CleanupRecorded);
        }
        let open = item
            .assignments
            .iter()
            .filter(|r| r.worktree_fate.is_none())
            .count();
        if fates.len() != open {
            let n = |l: usize| u32::try_from(l).unwrap_or(u32::MAX);
            return Err(RuleError::FatesMismatch {
                expected: n(open),
                got: n(fates.len()),
            });
        }
        for f in fates {
            if let WorktreeFate::Kept(reason) = f {
                check_reason(reason)?;
            }
        }
        return Ok(Plan);
    }
    let pr = match kind {
        C::RecordCi { .. } | C::RecordConflict { .. } | C::RecordClosed { .. } => linked_pr(item),
        _ => live_pr(item),
    }
    .ok_or_else(|| wrong(action, item))?;
    // R11.2: CI is recorded per head, so a result for any other head than the item's is stale.
    if let C::RecordCi { head, .. } = kind
        && item.head != Some(*head)
    {
        return Err(RuleError::StaleHead { head: *head });
    }
    if (human_only || action == Action::RequestMerge) && pr.merged.is_some() {
        return Err(RuleError::AlreadyMerged { action });
    }
    // R2-12: approval and merge permission need CI recorded green for the item's current head.
    if matches!(
        kind,
        C::RecordVerdict {
            verdict: PrVerdict::Approved
        } | C::GrantMerge
    ) {
        let green = ci_counts_green(item, pr, ctx.board) && item.head == Some(pr.head);
        let check = [(Pre::CiGreen, pass(green, PreFailure::CiNotGreen))];
        report(RowId::T14, check.into_iter()).map_err(RuleError::Preconditions)?;
    }
    if let C::RecordCi {
        checks, run_url, ..
    } = kind
    {
        check_ci_extras(checks.as_deref(), run_url.as_deref())?;
    }
    if let C::RecordMergeRefused { message, .. } = kind {
        check_reason(message)?;
    }
    Ok(Plan)
}

/// Per-job checks and run URL (R3.5, design DS5, "Reused refusals").
fn check_ci_extras(
    checks: Option<&[pernix_model::Check]>,
    run_url: Option<&str>,
) -> Result<(), RuleError> {
    let checks = checks.unwrap_or_default();
    if checks.len() > MAX_CHECKS {
        return Err(TextError::TooLong {
            field: TextField::Body,
            max: MAX_CHECKS,
        }
        .into());
    }
    for c in checks {
        check_title(&c.name)?;
        if let Some(u) = &c.url {
            check_url(u)?;
        }
    }
    run_url.map_or(Ok(()), check_url)
}

pub const MAX_CHECKS: usize = 64;
const MAX_URL: usize = 2048;

/// `https://` + host `[A-Za-z0-9.-]+` + optional `:port` + path, no space or control char.
pub fn check_url(u: &str) -> Result<(), RuleError> {
    let field = TextField::Body;
    if u.len() > MAX_URL {
        return Err(TextError::TooLong {
            field,
            max: MAX_URL,
        }
        .into());
    }
    let shape = || RuleError::from(TextError::Shape { field });
    if u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(shape());
    }
    let rest = u.strip_prefix("https://").ok_or_else(shape)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = rest.get(..end).unwrap_or_default();
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    let host_ok = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    let port_ok = port.is_none_or(|p| {
        p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n > 0)
    });
    if host_ok && port_ok {
        Ok(())
    } else {
        Err(shape())
    }
}

pub fn commit(item: &mut Item, _plan: Plan, kind: CommandKind, st: &Stamp) {
    let head = item.head;
    if let CommandKind::RecordCleanup { fates } = kind {
        let open = item
            .assignments
            .iter_mut()
            .filter(|r| r.worktree_fate.is_none());
        for (rec, fate) in open.zip(fates) {
            rec.worktree_fate = Some(fate);
        }
        if let Some(pr) = live_pr_mut(item) {
            pr.cleanup_done = true;
        }
        st.push(item, Op::Cleanup);
        return;
    }
    let pr = if matches!(
        kind,
        CommandKind::RecordCi { .. }
            | CommandKind::RecordConflict { .. }
            | CommandKind::RecordClosed { .. }
    ) && linked_pr(item).is_some()
    {
        item.pr.as_mut()
    } else {
        live_pr_mut(item)
    };
    let Some(pr) = pr else {
        return;
    };
    // R8.7: every merge input clears a standing refusal.
    if !matches!(kind, CommandKind::RecordMergeRefused { .. }) {
        pr.merge_refused = None;
    }
    let op = match kind {
        CommandKind::RecordCi {
            head,
            ci,
            checks,
            run_url,
        } => {
            pr.head = head;
            pr.ci = ci;
            pr.ci_at = st.at;
            // R3.2: the recorded head's list replaces the previous one; absent clears it.
            pr.checks.clone_from(&checks);
            pr.run_url.clone_from(&run_url);
            Op::PrCi {
                head,
                ci,
                checks: checks.map(|c| Box::new(c.into_vec())),
                run_url: run_url.map(|u| Box::new(String::from(u))),
            }
        }
        CommandKind::RecordConflict { conflict } => {
            pr.conflict = conflict;
            Op::PrConflict(conflict)
        }
        CommandKind::RecordClosed { closed } => {
            pr.closed_at = closed.then_some(st.at);
            Op::PrClosed(closed)
        }
        CommandKind::RecordMerged { sha } => {
            pr.merged = Some(sha);
            Op::Merged(sha)
        }
        CommandKind::RecordVerdict { verdict } => {
            pr.verdict = verdict;
            pr.verdict_at = Some(st.at);
            pr.verdict_head = head;
            Op::PrVerdict(verdict)
        }
        CommandKind::GrantMerge => {
            pr.permission = Some(st.at);
            Op::MergeGranted
        }
        CommandKind::RevokeMerge => {
            pr.permission = None;
            Op::MergeRevoked
        }
        CommandKind::RequestMerge => {
            pr.merge_request = Some(MergeRequest {
                by: st.actor,
                at: st.at,
            });
            Op::MergeRequested
        }
        CommandKind::RecordMergeRefused { head, message } => {
            let r = Box::new(MergeRefusal {
                at: st.at,
                head,
                message,
            });
            pr.merge_refused = Some(r.clone());
            Op::MergeRefused(r)
        }
        _ => return,
    };
    st.push(item, op);
}
