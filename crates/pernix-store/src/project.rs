//! `<login>/project/events.jsonl` and `experts.jsonl` lines (project-store D2, experts D4): one
//! event per line, fixed field order, unknown keys refused. Merge is the generic `*.jsonl` line union, so a re-serialised
//! event must give the same bytes.

use std::path::Path;

use pernix_model::expert::{check_description, check_persona};
use pernix_model::id::Kind;
use pernix_model::text::check_reason;
use pernix_model::text::{
    TextError, check_body, check_context_link, check_context_path, check_context_why,
    check_note_machine, check_note_text, check_note_title, check_quote_stored, parse_agent_name,
    parse_idem_key, parse_model_name, parse_project_key,
};
use pernix_model::{
    AgentRole, ContextTarget, Effort, ExpertDef, ExpertName, Id, ProjectEvent, ProjectOp,
    RoleAgent, RulingSource,
};
use serde::{Deserialize, Deserializer, Serialize};

use crate::error::{Corruption, StoreError};
use crate::lines::each_line;
use crate::text::{ActorText, TimeText, parse_actor, parse_time};

type R<T> = Result<T, Corruption>;

/// Stored line; field order is the D2 byte order. Keys an op does not use stay `None`.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    id: Box<str>,
    k: Box<str>,
    at: Box<str>,
    by: Box<str>,
    project: Box<str>,
    op: Box<str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    v: Option<u32>,
    /// Charter only, written as `null` when there is no base.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    base: Option<Option<Box<str>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resolves: Option<Vec<Box<str>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quote: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    given: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    item: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ruling: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    machine: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    replaces: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<Box<str>>,
    /// Role agent; absent on a `role-agent` line = unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    effort: Option<Box<str>>,
    /// Expert keys, `experts.jsonl` only (experts D4, D10).
    #[serde(skip_serializing_if = "Option::is_none")]
    expert: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    persona: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<Box<str>>,
}

/// A present key, `null` included, is `Some`.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

const fn source_name(s: RulingSource) -> &'static str {
    match s {
        RulingSource::Ui => "ui",
        RulingSource::Thread => "thread",
        RulingSource::Verbal => "verbal",
        RulingSource::Migrated => "migrated",
    }
}

fn s(v: &dyn std::fmt::Display) -> Box<str> {
    v.to_string().into()
}

/// Appends `ev` as one LF-terminated line to `out`.
pub(crate) fn write_event(ev: &ProjectEvent, out: &mut Vec<u8>) -> R<()> {
    let mut x = Line {
        id: s(&ev.id),
        k: ev.k.as_str().into(),
        at: s(&TimeText(ev.at)),
        by: s(&ActorText(&ev.by)),
        project: ev.project.as_str().into(),
        origin: ev.origin.clone(),
        ..Line::default()
    };
    x.op = match &ev.op {
        ProjectOp::Charter {
            v,
            base,
            resolves,
            text,
        } => {
            x.v = Some(*v);
            x.base = Some(base.map(|b| s(&b)));
            x.resolves = (!resolves.is_empty()).then(|| resolves.iter().map(|r| s(r)).collect());
            x.text = Some(text.clone());
            "charter"
        }
        ProjectOp::Ruling {
            quote,
            given,
            source,
            item,
        } => {
            x.quote = Some(quote.clone());
            x.given = Some(s(&TimeText(*given)));
            x.source = Some(source_name(*source).into());
            x.item = item.map(|i| s(&i));
            "ruling"
        }
        ProjectOp::Retire { ruling } => {
            x.ruling = Some(s(ruling));
            "retire"
        }
        ProjectOp::Context { target, why } => {
            match target {
                ContextTarget::Path(p) => x.path = Some(p.clone()),
                ContextTarget::Link(l) => x.link = Some(l.clone()),
                ContextTarget::Note {
                    text,
                    machine,
                    replaces,
                } => {
                    x.text = Some(text.clone());
                    x.machine.clone_from(machine);
                    x.replaces = replaces.map(|r| s(&r));
                }
            }
            x.why = Some(why.clone());
            "context"
        }
        ProjectOp::Remove { context } => {
            x.context = Some(s(context));
            "remove"
        }
        ProjectOp::RoleAgent { role, entry, quote } => {
            x.role = Some(role.as_str().into());
            if let Some(e) = entry {
                x.agent = Some(e.agent.as_str().into());
                x.model = e.model.map(|m| m.as_str().into());
                x.effort = e.effort.map(|f| f.as_str().into());
            }
            x.quote.clone_from(quote);
            "role-agent"
        }
        ProjectOp::Expert {
            expert,
            def,
            reason,
        } => {
            x.expert = expert.map(|e| s(&e));
            x.reason.clone_from(reason);
            if let Some(d) = def {
                x.name = Some(d.name.as_str().into());
                x.description = Some(d.description.clone());
                x.persona = Some(d.persona.clone());
                x.agent = Some(d.agent.agent.as_str().into());
                x.model = d.agent.model.map(|m| m.as_str().into());
                x.effort = d.agent.effort.map(|f| f.as_str().into());
                x.reason.clone_from(&d.reason);
            }
            "expert"
        }
    }
    .into();
    serde_json::to_writer(&mut *out, &x).map_err(|_| Corruption::Json)?;
    out.push(b'\n');
    Ok(())
}

fn need<T>(v: Option<T>) -> R<T> {
    v.ok_or(Corruption::Name)
}

fn id<K: Kind>(s: &str) -> R<Id<K>> {
    Id::parse(s).map_err(Corruption::Id)
}

fn time(s: &str) -> R<pernix_model::Millis> {
    parse_time(s).ok_or(Corruption::Time)
}

fn checked(s: Box<str>, check: fn(&str) -> Result<&str, TextError>) -> R<Box<str>> {
    check(&s).map_err(Corruption::Value)?;
    Ok(s)
}

/// One stored line (no LF).
pub(crate) fn read_event(l: &[u8]) -> R<ProjectEvent> {
    let mut x: Line = serde_json::from_slice(l).map_err(|_| Corruption::Json)?;
    let op = match &*x.op {
        "charter" => ProjectOp::Charter {
            v: need(x.v.take())?,
            base: need(x.base.take())?.as_deref().map(id).transpose()?,
            resolves: match x.resolves.take() {
                // Written only when non-empty, so `[]` is not a line this store wrote.
                Some(r) if r.is_empty() => return Err(Corruption::Name),
                r => r
                    .unwrap_or_default()
                    .iter()
                    .map(|r| id(r))
                    .collect::<R<_>>()?,
            },
            text: checked(need(x.text.take())?, check_body)?,
        },
        "ruling" => ProjectOp::Ruling {
            quote: checked(need(x.quote.take())?, check_quote_stored)?,
            given: time(&need(x.given.take())?)?,
            source: match &*need(x.source.take())? {
                "ui" => RulingSource::Ui,
                "thread" => RulingSource::Thread,
                "verbal" => RulingSource::Verbal,
                "migrated" => RulingSource::Migrated,
                _ => return Err(Corruption::Name),
            },
            item: x.item.take().as_deref().map(id).transpose()?,
        },
        "retire" => ProjectOp::Retire {
            ruling: id(&need(x.ruling.take())?)?,
        },
        "context" => {
            let target = match (x.path.take(), x.link.take(), x.text.take()) {
                (Some(p), None, None) => ContextTarget::Path(checked(p, check_context_path)?),
                (None, Some(l), None) => ContextTarget::Link(checked(l, check_context_link)?),
                (None, None, Some(t)) => ContextTarget::Note {
                    text: checked(t, check_note_text)?,
                    machine: x
                        .machine
                        .take()
                        .map(|m| checked(m, check_note_machine))
                        .transpose()?,
                    replaces: x.replaces.take().as_deref().map(id).transpose()?,
                },
                _ => return Err(Corruption::Name),
            };
            // A note's `why` is its title: one line, as the rules check it on write.
            let why = match target {
                ContextTarget::Note { .. } => check_note_title,
                _ => check_context_why,
            };
            ProjectOp::Context {
                why: checked(need(x.why.take())?, why)?,
                target,
            }
        }
        "remove" => ProjectOp::Remove {
            context: id(&need(x.context.take())?)?,
        },
        "role-agent" => {
            let role = AgentRole::parse(&need(x.role.take())?).ok_or(Corruption::Name)?;
            let (model, effort) = (x.model.take(), x.effort.take());
            let entry = match x.agent.take() {
                Some(a) => Some(RoleAgent {
                    agent: parse_agent_name(&a).map_err(Corruption::Value)?,
                    model: model
                        .as_deref()
                        .map(parse_model_name)
                        .transpose()
                        .map_err(Corruption::Value)?,
                    effort: effort
                        .as_deref()
                        .map(|e| Effort::parse(e).ok_or(Corruption::Name))
                        .transpose()?,
                }),
                None if model.is_some() || effort.is_some() => return Err(Corruption::Name),
                None => None,
            };
            ProjectOp::RoleAgent {
                role,
                entry,
                quote: x
                    .quote
                    .take()
                    .map(|q| checked(q, check_quote_stored))
                    .transpose()?,
            }
        }
        "expert" => {
            let expert = x.expert.take().as_deref().map(id).transpose()?;
            let def = match x.name.take() {
                Some(n) => Some(ExpertDef {
                    name: ExpertName::parse(&n).map_err(Corruption::Value)?,
                    description: checked(need(x.description.take())?, check_description)?,
                    persona: checked(need(x.persona.take())?, check_persona)?,
                    agent: RoleAgent {
                        agent: parse_agent_name(&need(x.agent.take())?)
                            .map_err(Corruption::Value)?,
                        model: x
                            .model
                            .take()
                            .as_deref()
                            .map(parse_model_name)
                            .transpose()
                            .map_err(Corruption::Value)?,
                        effort: x
                            .effort
                            .take()
                            .as_deref()
                            .map(|e| Effort::parse(e).ok_or(Corruption::Name))
                            .transpose()?,
                    },
                    reason: x
                        .reason
                        .take()
                        .map(|r| checked(r, check_reason))
                        .transpose()?,
                }),
                None => None,
            };
            // An add carries a definition; a removal names its expert.
            if expert.is_none() && def.is_none() {
                return Err(Corruption::Name);
            }
            // An add or edit took its reason into `def`; a removal keeps its own.
            let reason = x
                .reason
                .take()
                .map(|r| checked(r, check_reason))
                .transpose()?;
            ProjectOp::Expert {
                expert,
                def,
                reason,
            }
        }
        _ => return Err(Corruption::Name),
    };
    // A key that belongs to another op.
    let Line {
        v: None,
        base: None,
        resolves: None,
        text: None,
        quote: None,
        given: None,
        source: None,
        item: None,
        ruling: None,
        path: None,
        link: None,
        why: None,
        context: None,
        machine: None,
        replaces: None,
        role: None,
        agent: None,
        model: None,
        effort: None,
        expert: None,
        name: None,
        description: None,
        persona: None,
        reason: None,
        ..
    } = x
    else {
        return Err(Corruption::Name);
    };
    Ok(ProjectEvent {
        id: id(&x.id)?,
        k: parse_idem_key(&x.k).map_err(Corruption::Value)?,
        at: time(&x.at)?,
        by: parse_actor(&x.by).map_err(Corruption::Value)?,
        project: parse_project_key(&x.project).map_err(Corruption::Value)?,
        op,
        origin: x.origin.map(|o| checked(o, check_body)).transpose()?,
    })
}

/// Every event of one file in file order; byte-identical lines once. Any bad line fails the file.
pub(crate) fn read_file(path: &Path, bytes: &[u8]) -> Result<Vec<ProjectEvent>, StoreError> {
    let mut out = Vec::new();
    each_line(path, bytes, |l| {
        out.push(read_event(l)?);
        Ok(())
    })?;
    Ok(out)
}

/// One expert event as a JSON object, an entry of `experts` (global experts D1) or `localExperts`
/// (expert-projects D3) in `settings.json`. Same fields as its `experts.jsonl` line; any other op is refused.
pub fn expert_to_json(ev: &ProjectEvent) -> Result<serde_json::Value, Corruption> {
    if !matches!(ev.op, ProjectOp::Expert { .. }) {
        return Err(Corruption::Name);
    }
    let mut out = Vec::new();
    write_event(ev, &mut out)?;
    serde_json::from_slice(&out).map_err(|_| Corruption::Json)
}

/// The reverse of [`expert_to_json`], with the checks of an `experts.jsonl` line.
pub fn expert_from_json(v: &serde_json::Value) -> Result<ProjectEvent, Corruption> {
    let ev = read_event(&serde_json::to_vec(v).map_err(|_| Corruption::Json)?)?;
    match ev.op {
        ProjectOp::Expert { .. } => Ok(ev),
        _ => Err(Corruption::Name),
    }
}
