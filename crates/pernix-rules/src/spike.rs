//! Spike report and acceptance (R2).
//!
//! Commands: RecordSpikeReport, AcceptSpike.

use pernix_model::{
    Action, AttachmentId, AttachmentKind, CommandKind, Item, ItemType, Op, Role, RoleSet,
    RuleError, SpikeAccept, Status, text::check_reason,
};

use crate::attachments::check_new;
use crate::board::{Board, Ctx, Stamp, mint_scoped};
use crate::review::{attach, wrong};
use crate::roles::{By, primary};

pub enum Plan {
    Report(AttachmentId),
    Accept,
}

pub fn check<B: Board>(
    item: &Item,
    kind: &CommandKind,
    by: &By<'_>,
    ctx: &Ctx<'_, B>,
) -> Result<Plan, RuleError> {
    use CommandKind as C;
    let (action, roles) = match kind {
        C::RecordSpikeReport { .. } => (
            Action::RecordSpikeReport,
            RoleSet::of(Role::AS).with(Role::FM),
        ),
        _ => (Action::AcceptSpike, RoleSet::of(Role::FM).with(Role::H)),
    };
    if !by.roles.intersects(roles) {
        return Err(RuleError::ActorNotAllowed {
            role: primary(by.roles),
            action,
        });
    }
    let Some(spike) = item
        .spike
        .as_deref()
        .filter(|_| item.ty == ItemType::Spike && item.status == Status::InProgress)
    else {
        return Err(wrong(action, item));
    };
    match kind {
        C::RecordSpikeReport { report } => {
            check_new(report, false)?;
            Ok(Plan::Report(mint_scoped(item, ctx, 0)?))
        }
        C::AcceptSpike { no_follow_up } => {
            if spike.report.is_none() {
                return Err(wrong(action, item));
            }
            if let Some(r) = no_follow_up {
                check_reason(r)?;
            }
            Ok(Plan::Accept)
        }
        _ => Err(wrong(action, item)),
    }
}

pub fn commit(item: &mut Item, plan: Plan, kind: CommandKind, st: &Stamp) {
    match (plan, kind) {
        (Plan::Report(id), CommandKind::RecordSpikeReport { report }) => {
            attach(item, id, report, AttachmentKind::SpikeReport, st);
            let spike = item.spike.get_or_insert_default();
            spike.report = Some(id);
            // A new report voids an earlier acceptance (R2.1).
            spike.accepted = None;
            st.push(item, Op::SpikeReport(id));
        }
        (Plan::Accept, CommandKind::AcceptSpike { no_follow_up }) => {
            let accept = SpikeAccept {
                by: st.actor,
                at: st.at,
                no_follow_up,
            };
            item.spike.get_or_insert_default().accepted = Some(accept.clone());
            st.push(item, Op::SpikeAccepted(Box::new(accept)));
        }
        // `check` pairs each plan with its own command kind.
        _ => {}
    }
}
