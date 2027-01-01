//! Project routes (project-store D8): view, history, commands on both listeners, migrate on the
//! CLI listener only. Every route takes the stored key as `?project=` (D1 "Key on the wire").

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::rejection::{BytesRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::response::Response;
use bytes::Bytes;
use pernix_engine::project::ExpertScope;
use pernix_model::text::parse_project_key;
use pernix_model::wire::{
    ExpertSave, HISTORY_PAGE, HISTORY_PAGE_MAX, MigrateStatus, ProjectCommand,
    ProjectMigrateRequest, ProjectQuery,
};
use pernix_model::{Action, Actor, ItemId, ProjectEventId};

use crate::errors::ApiError;
use crate::listen::Listener;
use crate::markdown::Cache;
use crate::routes::{
    Conn, Gate, Idem, JSON_MAX, Who, item_id, json, only, parse, renderer, to_json, with_core,
};

/// A charter belongs to no item: image routes of this id never resolve.
const NO_ITEM: ItemId = ItemId::from_raw([0; 5]);

type RawQuery = Result<Query<HashMap<String, String>>, QueryRejection>;

/// `bad-request` naming the field: `project` when absent or unparseable (D1), else `retired`,
/// `before` or `limit` (1-200) when that value is bad.
fn query(q: RawQuery) -> Result<ProjectQuery, ApiError> {
    let Query(m) = q.map_err(|_| ApiError::BadRequest("query"))?;
    let field = |name: &'static str| m.get(name).map(String::as_str);
    let bad = |name| move || ApiError::BadRequest(name);
    let project = field("project")
        .and_then(|v| parse_project_key(v).ok())
        .ok_or_else(bad("project"))?;
    let retired = field("retired")
        .map(|v| match v {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        })
        .map(|v| v.ok_or_else(bad("retired")))
        .transpose()?;
    let before = field("before")
        .map(|v| ProjectEventId::parse(v).map_err(|_| bad("before")()))
        .transpose()?;
    let limit = field("limit")
        .map(|v| {
            v.parse()
                .ok()
                .filter(|n| (1..=HISTORY_PAGE_MAX).contains(n))
                .ok_or_else(bad("limit"))
        })
        .transpose()?;
    Ok(ProjectQuery {
        project,
        retired,
        before,
        limit,
    })
}

/// Experts D7a, the one filter: the human and the foreman read expert instructions, every other
/// reader gets `instructions: null, instructionsHidden: true`.
pub(crate) fn reveal_instructions(who: &Who) -> bool {
    match who.actor {
        Actor::Human => true,
        Actor::Agent(a) => a.foreman,
        Actor::System => false,
    }
}

/// Charter markdown through the item renderer and its sanitizer (R1.7).
fn charter_html(cache: &Cache) -> impl FnMut(&str) -> Arc<str> + '_ {
    let mut r = renderer(cache);
    move |src| r(src, NO_ITEM)
}

/// `GET /api/project?project=<key>[&retired=true]`.
pub async fn view(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    q: RawQuery,
) -> Result<Response, ApiError> {
    let q = query(q)?;
    let reveal = reveal_instructions(&who);
    with_core(&c.app, move |core, cache| {
        let mut out = Vec::new();
        let retired = q.retired.unwrap_or(false);
        core.project_view(
            &q.project,
            retired,
            reveal,
            &mut charter_html(cache),
            &mut out,
        )?;
        Ok(json(out))
    })
    .await
}

/// `GET /api/project/history?project=<key>[&before=<event id>][&limit=<n>]`: newest first.
pub async fn history(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    q: RawQuery,
) -> Result<Response, ApiError> {
    let q = query(q)?;
    let reveal = reveal_instructions(&who);
    with_core(&c.app, move |core, cache| {
        let mut out = Vec::new();
        let limit = q.limit.unwrap_or(HISTORY_PAGE) as usize;
        core.project_history(
            &q.project,
            q.before,
            limit,
            reveal,
            &mut charter_html(cache),
            &mut out,
        )?;
        Ok(json(out))
    })
    .await
}

/// `POST /api/project/commands?project=<key>` with `Idempotency-Key`.
pub async fn commands(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(k): Idem,
    q: RawQuery,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let q = query(q)?;
    let cmd: ProjectCommand = parse(body, JSON_MAX)?;
    let r = with_core(&c.app, move |core, _| {
        let r = core.project_command(&q.project, &cmd, k, &who.actor, who.channel)?;
        Ok(to_json(&r))
    })
    .await;
    // Appends ride the commit debounce.
    c.app.wake.notify_one();
    r
}

/// `GET /api/experts`: exactly one of `item=<id>`, `project=<key>`, `scope=global` (global
/// experts R3). Instructions only per [`reveal_instructions`].
pub async fn lookup(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    q: RawQuery,
) -> Result<Response, ApiError> {
    let Query(m) = q.map_err(|_| ApiError::BadRequest("query"))?;
    let scope = match (m.get("item"), m.get("project"), m.get("scope")) {
        (Some(i), None, None) => ExpertScope::Item(item_id(i)?),
        (None, Some(p), None) => {
            ExpertScope::Project(parse_project_key(p).map_err(|_| ApiError::BadRequest("project"))?)
        }
        (None, None, Some(s)) if s == "global" => ExpertScope::Global,
        _ => return Err(ApiError::BadRequest("query")),
    };
    let reveal = reveal_instructions(&who);
    with_core(&c.app, move |core, _| {
        let mut out = Vec::new();
        core.experts_lookup(&scope, reveal, &mut out)?;
        Ok(json(out))
    })
    .await
}

/// `POST /api/experts/save` with `Idempotency-Key`: one save of an expert over its projects
/// (expert-projects D5). Human or foreman; the answer is `ExpertSaved`, or the refusal of D6.
pub async fn expert_save(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(k): Idem,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let save: ExpertSave = parse(body, JSON_MAX)?;
    let r = with_core(&c.app, move |core, _| {
        let r = core.expert_save(&save, k, &who.actor)?;
        Ok(to_json(&r))
    })
    .await;
    // Lines of the save ride the commit debounce, as project writes do.
    c.app.wake.notify_one();
    r
}

/// `GET /api/experts/all`: every expert of this computer with its copies (expert-projects D9).
/// Instructions only per [`reveal_instructions`].
pub async fn experts_all(_g: Gate, State(c): State<Conn>, who: Who) -> Result<Response, ApiError> {
    let reveal = reveal_instructions(&who);
    with_core(&c.app, move |core, _| {
        let mut out = Vec::new();
        core.experts_all(reveal, &mut out);
        Ok(json(out))
    })
    .await
}

/// `POST /api/experts/commands` with `Idempotency-Key`: add, edit or remove a global expert
/// (global experts D4). Add works on the web UI's channel only, else `no-new-global` (expert-projects
/// D7). Other kinds are `bad-request`; a non-foreman is refused (experts D7).
pub async fn expert_commands(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    Idem(k): Idem,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let cmd: ProjectCommand = parse(body, JSON_MAX)?;
    with_core(&c.app, move |core, _| {
        let r = core.global_expert_command(&cmd, k, &who.actor, who.channel)?;
        Ok(to_json(&r))
    })
    .await
}

/// `POST /api/project/migrate?project=<key>`: CLI listener, human only (D7, as `/api/repos/migrate`).
pub async fn migrate(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    q: RawQuery,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    who?.human_only(Action::Create)?;
    let q = query(q)?;
    let req: ProjectMigrateRequest = parse(body, JSON_MAX)?;
    let dry = req.dry_run;
    let r = with_core(&c.app, move |core, _| {
        Ok(core.project_migrate(&q.project, &req)?)
    })
    .await?;
    if r.result == MigrateStatus::Created && !dry {
        c.app.wake.notify_one();
    }
    Ok(to_json(&r))
}

#[cfg(test)]
mod tests {
    use pernix_model::text::{parse_agent_name, parse_handle, parse_idem_key, parse_project_key};
    use pernix_model::{
        AgentActor, Channel, ExpertDef, ExpertName, Millis, ProjectEvent, ProjectOp, RoleAgent,
    };

    use super::*;

    /// experts D7a (foreman ruling msg_768a0e09ba89): the view and history builder, filtered by
    /// the one function, gives instructions to the human and the foreman only.
    #[test]
    fn instructions_only_for_human_and_foreman() {
        let agent = |foreman| {
            Actor::Agent(AgentActor {
                handle: parse_handle("term_a1").unwrap(),
                agent: parse_agent_name("claude").unwrap(),
                model: None,
                foreman,
            })
        };
        let ev = ProjectEvent {
            id: ProjectEventId::from_raw([1; 5]),
            k: parse_idem_key("k1").unwrap(),
            at: Millis(1),
            by: Actor::Human,
            project: parse_project_key("p").unwrap(),
            op: ProjectOp::Expert {
                expert: None,
                def: Some(ExpertDef {
                    name: ExpertName::parse("PostgreSQL DBA").unwrap(),
                    description: "Indexes".into(),
                    persona: "You are a DBA.".into(),
                    agent: RoleAgent::builtin(),
                    reason: None,
                }),
                reason: None,
            },
            origin: None,
        };
        for (actor, shown) in [
            (Actor::Human, true),
            (agent(true), true),
            (agent(false), false),
            (Actor::System, false),
        ] {
            let who = Who {
                actor,
                channel: Channel::CliTerminal,
                help: None,
            };
            let v = pernix_engine::project::expert_view(&ev, &ev, reveal_instructions(&who));
            let v = serde_json::to_value(v.unwrap()).unwrap();
            let want = if shown {
                serde_json::json!("You are a DBA.")
            } else {
                serde_json::Value::Null
            };
            assert_eq!(
                (&v["instructions"], &v["instructionsHidden"]),
                (&want, &(!shown).into()),
                "{actor:?}"
            );
            assert_eq!(v["name"], "PostgreSQL DBA");
        }
    }
}
