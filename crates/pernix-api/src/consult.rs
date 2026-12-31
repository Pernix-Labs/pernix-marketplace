//! Consultation routes (experts D6a 7, D11, "Components and interfaces" API):
//! `GET /api/items/{id}/consultations` (both listeners), `POST /api/items/{id}/consultations`
//! (CLI, one line per `Idempotency-Key`) and `POST /api/items/{id}/consultations/{cs}/stop`
//! (both listeners). pernixd records and closes; the CLI starts and types.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::extract::rejection::{BytesRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use bytes::Bytes;
use pernix_engine::Core;
use pernix_engine::pernix_orca::Snapshot;
use pernix_model::{Actor, ConsultId, ConsultLine, ConsultPost, ItemId};

use crate::errors::ApiError;
use crate::listen::Listener;
use crate::routes::{
    Conn, Gate, JSON_MAX, Who, force_read, idem_key, item_id, json, json_body, only, read_newer,
    to_json, with_core,
};

/// Body cap of a posted line: a question of `QUESTION_MAX` bytes with every byte escaped
/// (`\u00XX`, 6 bytes), the capped git snapshot and the envelope.
pub const CONSULT_MAX: u64 = 8 << 20;

#[derive(serde::Deserialize)]
pub struct ListQuery {
    session: Option<String>,
}

pub async fn list(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    Path(id): Path<String>,
    q: Result<Query<ListQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    who?;
    let id = item_id(&id)?;
    let Query(q) = q.map_err(|_| ApiError::BadRequest("query"))?;
    let only = q
        .session
        .map(|s| ConsultId::parse(&s).map_err(|_| ApiError::BadRequest("session")))
        .transpose()?;
    let cli = c.info.listener == Listener::Cli;
    with_core(&c.app, move |core, _| {
        let mut out = Vec::new();
        core.consultations(id, only, cli, &mut out)?;
        Ok(json(out))
    })
    .await
}

pub async fn post(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    let who = who?;
    let key = idem_key(&headers)?;
    let id = item_id(&id)?;
    let post: ConsultPost = serde_json::from_slice(&json_body(body, CONSULT_MAX)?)
        .map_err(|e| ApiError::Body(e.to_string().into()))?;
    let sent = matches!(post, ConsultPost::Sent { .. });
    let r = with_core(&c.app, move |core, _| {
        Ok(core.consult_post(id, key, post, &who.actor)?)
    })
    .await?;
    // The turn's end is due soon: read Orca now, as other writes do (D6a 3).
    if sent {
        force_read(&c.app);
    }
    Ok(to_json(&r))
}

/// `POST /api/items/{id}/expert-start` (CLI): the expert `name` finds for the item, refused for
/// a `session` of another expert, with its instructions, for the start command `pernix expert ask` builds (experts D2). The start route
/// hands the instructions to the CLI of any verified agent so that it can start the expert, a
/// rule for the normal path, not a secret store. The one place the instructions leave pernixd,
/// never logged; a POST, so the CLI's expert-run guard refuses it (D9).
pub async fn expert_start(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    Path(id): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    let who = who?;
    let id = item_id(&id)?;
    #[derive(serde::Deserialize)]
    struct Req {
        name: String,
        /// The chat this ask goes on with (global-experts D7).
        #[serde(default)]
        session: Option<ConsultId>,
        /// The folder the CLI chose for the expert (it_03a183860d).
        #[serde(default)]
        folder: Option<String>,
    }
    let req: Req = serde_json::from_slice(&json_body(body, JSON_MAX)?)
        .map_err(|e| ApiError::Body(e.to_string().into()))?;
    let folder = req.folder.clone();
    let mut x = with_core(&c.app, move |core, _| {
        Ok(core.expert_start(id, &req.name, req.session, &who.actor)?)
    })
    .await?;
    if let Some(f) = folder {
        x.worktree = match worktree_at(&c.app.published().snap, &f) {
            Some(w) => Some(w),
            // A worktree made since the last read: read Orca once more.
            None => worktree_at(&read_newer(&c.app).await.0.snap, &f),
        };
    }
    Ok(to_json(&x))
}

/// Orca's id of the worktree at `folder`, also when one of the two paths goes through a link.
fn worktree_at(snap: &Snapshot, folder: &str) -> Option<Box<str>> {
    let real = |p: &str| std::fs::canonicalize(p).ok();
    let want = real(folder);
    snap.worktrees
        .rows
        .iter()
        .find(|w| *w.path == *folder || (want.is_some() && real(&w.path) == want))
        .map(|w| w.id.clone())
}

pub async fn stop(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    Path((id, cs)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    let who = who?;
    let id = item_id(&id)?;
    let cs = ConsultId::parse(&cs).map_err(|_| ApiError::BadRequest("consultation"))?;
    let app = Arc::clone(&c.app);
    let read = || async move {
        // D6a 7 "reads the row once": an answer that ended the turn since the last publish wins.
        let (p, fresh) = read_newer(&app).await;
        fresh.then(|| Arc::clone(&p.snap))
    };
    let r = stop_route(&c.app.core, id, cs, who.actor, read).await?;
    Ok(to_json(&r))
}

/// The stop route after its extractors: refusals under the core lock first, then `read` (the
/// forced Orca row read), then `stop_in`. A refused stop never reads Orca.
async fn stop_route<F, Fut>(
    core: &Arc<Mutex<Core>>,
    id: ItemId,
    cs: ConsultId,
    actor: Actor,
    read: F,
) -> Result<ConsultLine, ApiError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Option<Arc<Snapshot>>>,
{
    let c = Arc::clone(core);
    tokio::task::spawn_blocking(move || lock(&c).consult_may_stop(id, cs, &actor))
        .await
        .map_err(|_| ApiError::Unavailable("core"))??;
    let snap = read().await;
    let c = Arc::clone(core);
    tokio::task::spawn_blocking(move || stop_in(&mut lock(&c), id, cs, &actor, snap.as_deref()))
        .await
        .map_err(|_| ApiError::Unavailable("core"))?
}

fn lock(core: &Mutex<Core>) -> MutexGuard<'_, Core> {
    core.lock().unwrap_or_else(PoisonError::into_inner)
}

/// D6a 7 under the core lock: the rules refuse anyone but the turn's asker, the foreman and
/// the human before anything is written or Orca is called. `fresh`: the row read forced for
/// this stop, `None` when it did not come in time.
fn stop_in(
    core: &mut Core,
    id: ItemId,
    cs: ConsultId,
    actor: &Actor,
    fresh: Option<&Snapshot>,
) -> Result<ConsultLine, ApiError> {
    Ok(core.consult_stop(id, cs, actor, fresh)?)
}

#[cfg(test)]
mod tests {
    //! D6a 7 stop through the route body over a scratch store, with the fake Orca recording
    //! every `terminal.close`.

    use crate::store_testutil as store;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use pernix_engine::core::RepoState;
    use pernix_engine::roots::Root;
    use pernix_engine::{Clock, Config, Core, DataDir, Entropy};
    use pernix_model::text::{
        parse_agent_name, parse_handle, parse_idem_key, parse_project_key, parse_repo_key,
    };
    use pernix_model::wire::ProjectCommand;
    use pernix_model::{
        AgentActor, Channel, CreateItem, ExpertRef, FailReason, ItemType, Millis, RoleAgent,
        Status, TurnOutcome,
    };
    use pernix_orca::fake::FakeRuntime;

    use super::*;

    const E: &str = "term_00000000-0000-4000-8000-0000000000e1";
    const A: &str = "term_00000000-0000-4000-8000-0000000000a1";

    struct Fixed;
    impl Clock for Fixed {
        fn now(&self) -> Millis {
            Millis(1_766_660_000_000)
        }
        fn mono_ms(&self) -> u64 {
            0
        }
    }

    /// No CI here: the item never reaches a PR.
    struct NoGitHub;
    impl pernix_engine::ci::port::GitHub for NoGitHub {
        fn round(
            &self,
            _login: &str,
            _body: &[u8],
            _cancel: &std::sync::atomic::AtomicBool,
        ) -> Result<Vec<u8>, pernix_engine::ci::port::Fail> {
            Err(pernix_engine::ci::port::Fail::Offline)
        }
    }

    #[derive(Default)]
    struct Counter(AtomicU64);
    impl Entropy for Counter {
        fn fill(&self, buf: &mut [u8]) {
            for chunk in buf.chunks_mut(5) {
                let n = self.0.fetch_add(1, Ordering::Relaxed).to_le_bytes();
                chunk.copy_from_slice(&[n[0], n[1], n[2], n[3], 0x5a][..chunk.len()]);
            }
        }
    }

    fn agent(handle: &str) -> Actor {
        Actor::Agent(AgentActor {
            handle: parse_handle(handle).unwrap(),
            agent: parse_agent_name("claude").unwrap(),
            model: None,
            foreman: false,
        })
    }

    struct World {
        _s: store::Scratch,
        fake: FakeRuntime,
        core: Core,
        id: ItemId,
        cs: ConsultId,
    }

    /// A core over one scratch repo, an expert, an item and one open turn asked by `A` in
    /// expert terminal `E` of this machine.
    fn world() -> World {
        let s = store::Scratch::new();
        let main = s.repo("r");
        let fx = s.root.join("orca-fx");
        std::fs::create_dir_all(&fx).unwrap();
        let list = format!(
            r#"{{"terminals":[{{"handle":"{E}","tabId":"t","leafId":"l","worktreeId":"w","connected":true,"writable":true,"orphaned":false}}]}}"#
        );
        std::fs::write(fx.join("terminal.list.json"), list).unwrap();
        let fake = FakeRuntime::start(&fx);
        let data = s.root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let (clear, set) = s.env();
        let mut cfg = Config {
            data: DataDir(data),
            cap: 2,
            git: Default::default(),
            orca: pernix_orca::Config {
                user_data_dir: Some(fake.user_data_dir().to_owned()),
                ..pernix_orca::Config::default()
            },
            orca_install_dir: None,
            clock: Arc::new(Fixed),
            entropy: Arc::new(Counter::default()),
            github: Arc::new(NoGitHub),
        };
        cfg.git.clear = clear;
        cfg.git.set = set;
        let root = Root {
            orca_id: "pernix".into(),
            name: "".into(),
            path: main,
            folder: false,
            remote: None,
        };
        let mut core = Core::open(cfg, &[root], 7);
        if core.slots()[0].state == RepoState::NeedsLogin {
            core.bind_login("pernix", "alice", None).unwrap();
        }
        for (job, key) in core.first_jobs() {
            core.fold_first(&key, job.run(), Fixed.now());
        }
        let mut snap = pernix_orca::Snapshot::empty();
        snap.projects.rows = vec![pernix_orca::Project {
            id: "id-proj".into(),
            name: "proj".into(),
            repo_ids: vec!["pernix".into()].into(),
        }]
        .into();
        core.observe_projects(&Arc::new(snap));
        let proj = parse_project_key("proj").unwrap();
        let add = ProjectCommand::AddExpert {
            name: "PostgreSQL DBA".into(),
            description: "Schema design".into(),
            instructions: "You are a DBA.".into(),
            agent: None,
            reason: None,
            git: Some(true),
        };
        let pe = core
            .project_command(
                &proj,
                &add,
                parse_idem_key("x1").unwrap(),
                &Actor::Human,
                Channel::Ui,
            )
            .unwrap()
            .id;
        let item = CreateItem {
            priority: None,
            size: None,
            category: None,
            ty: ItemType::Task,
            needs_qa: Some(true),
            status: Status::Draft,
            title: "Item".into(),
            description: "Body".into(),
            project: proj,
            repo: parse_repo_key("pernix").unwrap(),
            agent: None,
            model: None,
            effort: None,
            auto_approve: None,
            auto_merge: None,
            relates_to: Box::new([]),
            quote: None,
            deps: None,
            skips: None,
            skips_reason: None,
        };
        let id = core
            .create(
                item,
                parse_idem_key("i1").unwrap(),
                &Actor::Human,
                Channel::Ui,
                &mut |s: &str, _| Arc::from(s),
                &mut Vec::new(),
            )
            .unwrap();
        // As the CLI posts it: the expert id only, no `by`, `machine`, `name`, `rev`, `agent`.
        let body = serde_json::json!({"line": "started", "id": "cs_3f9a12bc04", "turn": 1,
            "at": 1, "expert": ExpertRef::Project(pe), "terminal": E, "q": "Which index?",
            "files": []});
        let started: ConsultPost = serde_json::from_value(body).unwrap();
        let key = |k: &str| parse_idem_key(k).unwrap();
        let s1 = core
            .consult_post(id, key("s1"), started, &agent(A))
            .unwrap();
        let cs = s1.id();
        let sent = ConsultPost::Sent {
            id: cs,
            turn: 1,
            sent_at: Millis(2),
            git: None,
        };
        core.consult_post(id, key("s2"), sent, &agent(A)).unwrap();
        assert!(
            matches!(&s1, ConsultLine::Started { by, machine, name, rev, agent: unit, .. }
                if *by == agent(A) && Some(*machine) == core.slots()[0].machine()
                    && &**name == "PostgreSQL DBA" && *rev == Some(pe)
                    && *unit == RoleAgent::builtin()),
            "pernixd sets by, machine, name, rev and agent: {s1:?}"
        );
        World {
            _s: s,
            fake,
            core,
            id,
            cs,
        }
    }

    /// The closes the fake saw, waiting up to 5 s for the first: they run off the core lock.
    fn closes(w: &World) -> Vec<String> {
        closes_of(&w.fake)
    }

    fn closes_of(fake: &FakeRuntime) -> Vec<String> {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let got: Vec<String> = fake
                .calls()
                .into_iter()
                .filter(|(m, _)| &**m == pernix_orca::CLOSE)
                .map(|(_, p)| String::from_utf8(p.into()).unwrap())
                .collect();
            if !got.is_empty() || std::time::Instant::now() >= until {
                return got;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    fn stopped(end: &ConsultLine) -> bool {
        matches!(
            end,
            ConsultLine::Ended {
                outcome: TurnOutcome::Failed {
                    reason: FailReason::Stopped
                },
                ..
            }
        )
    }

    #[test]
    fn stop_by_asker_or_human_closes_the_recorded_terminal() {
        for who in [agent(A), Actor::Human] {
            let mut w = world();
            let end = stop_in(&mut w.core, w.id, w.cs, &who, None).unwrap();
            assert!(stopped(&end), "{end:?}");
            assert_eq!(closes(&w), [format!(r#"{{"terminal":"{E}"}}"#)], "{who:?}");
        }
    }

    /// D6a 7: the row read for the stop ended the turn after the last publish: the answer is
    /// recorded, not `failed: stopped`.
    #[test]
    fn stop_reads_the_row_once_and_keeps_an_answer() {
        let mut w = world();
        let mut snap = pernix_orca::Snapshot::empty();
        snap.agents.rows = Arc::from([pernix_orca::Agent {
            worktree_id: "w".into(),
            pane_key: "t:l".into(),
            parent_pane_key: None,
            state: "done".into(),
            agent_type: Some("claude".into()),
            blocked: None,
            blocked_source: None,
            address: Some(E.into()),
            state_started_at: Some(5),
            last_assistant_message: Some("Yes.".into()),
            program_kind: None,
            program_message: None,
            wait_source: None,
            wait_reason: None,
            wait_since: None,
        }]);
        let end = stop_in(&mut w.core, w.id, w.cs, &Actor::Human, Some(&snap)).unwrap();
        assert!(
            matches!(&end, ConsultLine::Ended { outcome: TurnOutcome::Answered { a, .. }, .. }
                if &**a == "Yes."),
            "{end:?}"
        );
    }

    /// API-2: the watch recorded the answer between the route's check and its stop: the stop
    /// returns that answer and still closes the terminal.
    #[test]
    fn stop_after_the_watch_ended_the_turn_returns_that_end_and_closes() {
        let mut w = world();
        let answer = ConsultLine::Ended {
            id: w.cs,
            turn: 1,
            at: Millis(5),
            outcome: TurnOutcome::Answered {
                a: "Yes.".into(),
                cut: false,
            },
            ms: 3,
            changed_while_working: None,
            whole_wait: false,
        };
        w.core.consult_append(w.id, answer.clone()).unwrap();
        let end = stop_in(&mut w.core, w.id, w.cs, &Actor::Human, None).unwrap();
        assert_eq!(end, answer);
        assert_eq!(closes(&w), [format!(r#"{{"terminal":"{E}"}}"#)]);
    }

    /// API-1: the same key with another body is refused; with the same body it is the first
    /// line again.
    #[test]
    fn same_key_other_body_is_a_conflict() {
        let mut w = world();
        let key = parse_idem_key("ex-1").unwrap();
        let end = |a: &str| ConsultPost::Ended {
            id: w.cs,
            turn: 1,
            at: Millis(5),
            outcome: TurnOutcome::Answered {
                a: a.into(),
                cut: false,
            },
            ms: 3,
            changed_while_working: None,
            whole_wait: false,
        };
        let first = w
            .core
            .consult_post(w.id, key, end("Yes."), &agent(A))
            .unwrap();
        let again = w
            .core
            .consult_post(w.id, key, end("Yes."), &agent(A))
            .unwrap();
        assert_eq!(first, again);
        let other = w.core.consult_post(w.id, key, end("No."), &agent(A));
        assert!(
            matches!(
                other,
                Err(pernix_engine::CoreError::Rule(
                    pernix_model::RuleError::IdempotencyConflict
                ))
            ),
            "{other:?}"
        );
    }

    #[test]
    fn stop_by_another_agent_is_refused_before_orca() {
        let mut w = world();
        let other = agent("term_00000000-0000-4000-8000-0000000000b2");
        let r = stop_in(&mut w.core, w.id, w.cs, &other, None);
        assert_eq!(r.map_err(|e| e.status().as_u16()).err(), Some(403));
        assert!(w.fake.calls().is_empty(), "{:?}", w.fake.calls());
    }

    #[test]
    fn stop_of_an_unrecorded_terminal_is_refused_without_orca() {
        let mut w = world();
        let unknown = ConsultId::from_raw([9; 5]);
        let r = stop_in(&mut w.core, w.id, unknown, &Actor::Human, None);
        assert!(r.is_err(), "{r:?}");
        assert!(w.fake.calls().is_empty(), "{:?}", w.fake.calls());
    }

    /// The route body refuses before its Orca row read; an accepted stop reads once.
    #[tokio::test]
    async fn refused_stop_makes_no_orca_read() {
        let other = agent("term_00000000-0000-4000-8000-0000000000b2");
        let unknown = ConsultId::from_raw([9; 5]);
        for (who, unrecorded, ok) in [
            (other, false, false),
            (Actor::Human, true, false),
            (Actor::Human, false, true),
        ] {
            let World {
                _s: s,
                fake,
                core,
                id,
                cs,
            } = world();
            let core = Arc::new(Mutex::new(core));
            let reads = AtomicU64::new(0);
            let cs = if unrecorded { unknown } else { cs };
            let r = stop_route(&core, id, cs, who, || async {
                reads.fetch_add(1, Ordering::Relaxed);
                None
            })
            .await;
            assert_eq!(r.is_ok(), ok, "{who:?} {r:?}");
            assert_eq!(reads.load(Ordering::Relaxed), u64::from(ok), "{who:?}");
            assert_eq!(closes_of(&fake).is_empty(), !ok, "{who:?}");
            drop(core);
            drop(s);
        }
    }
}
