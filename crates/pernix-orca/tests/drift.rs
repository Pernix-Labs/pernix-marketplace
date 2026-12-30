//! `Reader` on the recorded Orca 1.4.259 fixtures and the drift set (design "Integration Testing"
//! `reader.rs` rows, "Error scenarios", "Protocol contract" detection table). Socket only: the CLI
//! path is a missing file here (`cli_routing.rs` covers the CLI).

mod support;

use std::fs;
use std::path::{Path as FsPath, PathBuf};
use std::time::Duration;

use pernix_orca::fake::{FakeRuntime, Script};
use pernix_orca::{
    Agent, BlockedSource, CliEnv, Config, ErrorKind, JsonType, Message, Method, OrcaState, Partial,
    Path, ProtocolReason, Reader, Reason, Repo, RowDrop, Run, Sections, Terminal, Timeouts, Worker,
    Worktree,
};
use serde_json::Value;

const S: u64 = 1_000;

fn recorded(name: &str) -> PathBuf {
    support::fixtures_dir().join("1.4.259").join(name)
}

fn drift(name: &str) -> PathBuf {
    support::fixtures_dir().join("drift").join(name)
}

fn json(path: &FsPath) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// Fake runtime serving a scratch copy of the 1.4.259 socket fixtures; no CLI.
struct Env {
    scratch: support::Scratch,
    fake: FakeRuntime,
}

impl Env {
    fn new(tag: &str) -> Env {
        let scratch = support::Scratch::new(tag);
        let dir = scratch.path().join("f");
        fs::create_dir_all(&dir).unwrap();
        for e in fs::read_dir(recorded("")).unwrap() {
            let p = e.unwrap().path();
            if p.is_file() {
                fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
            }
        }
        let fake = FakeRuntime::start(&dir);
        Env { scratch, fake }
    }

    /// Replaces the default fixture of socket method `name`.
    fn set(&self, name: &str, body: &[u8]) {
        fs::write(
            self.scratch.path().join("f").join(format!("{name}.json")),
            body,
        )
        .unwrap();
    }

    fn reader(&self) -> Reader {
        self.reader_within(Duration::from_secs(1))
    }

    fn reader_within(&self, socket: Duration) -> Reader {
        Reader::new(Config {
            user_data_dir: Some(self.fake.user_data_dir().to_owned()),
            orca_cli: Some(self.scratch.path().join("no-orca")),
            cli_env: CliEnv::default(),
            timeouts: Timeouts {
                socket,
                worker_list: Duration::from_secs(1),
                cli: Duration::from_secs(5),
            },
        })
    }

    fn calls(&self, name: &str) -> usize {
        self.fake
            .calls()
            .iter()
            .filter(|(m, _)| &**m == name)
            .count()
    }
}

// ---- oracle: typed rows straight from the fixture JSON (design "Data Models") ----

fn st(v: &Value, k: &str) -> Option<Box<str>> {
    v.get(k).and_then(Value::as_str).map(Into::into)
}

fn s(v: &Value, k: &str) -> Box<str> {
    st(v, k).unwrap()
}

fn rows<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().unwrap()
}

fn terminal(t: &Value) -> Terminal {
    Terminal {
        handle: s(t, "handle"),
        pane_key: format!("{}:{}", s(t, "tabId"), s(t, "leafId")).into(),
        tab_id: s(t, "tabId"),
        leaf_id: s(t, "leafId"),
        pty_id: st(t, "ptyId"),
        recorded_pane_key: st(t, "recordedPaneKey"),
        worktree_id: s(t, "worktreeId"),
        agent_identity: st(t, "agentIdentity"),
        connected: t["connected"].as_bool().unwrap(),
        writable: t["writable"].as_bool().unwrap(),
        orphaned: t["orphaned"].as_bool().unwrap(),
        last_output_at: t["lastOutputAt"].as_i64(),
        incarnation: st(t, "incarnationId"),
    }
}

fn agent(worktree_id: &str, a: &Value) -> Agent {
    let permission = a["programStatus"]["kind"].as_str() == Some("permission");
    let (blocked, blocked_source) = match a.get("agentWait") {
        Some(Value::Null) if !permission => (Some(false), Some(BlockedSource::AgentWait)),
        Some(w) if !w.is_null() => (Some(true), Some(BlockedSource::AgentWait)),
        _ if permission => (Some(true), Some(BlockedSource::Permission)),
        _ => (None, None),
    };
    Agent {
        worktree_id: worktree_id.into(),
        pane_key: s(a, "paneKey"),
        parent_pane_key: st(a, "parentPaneKey"),
        state: s(a, "state"),
        agent_type: st(a, "agentType"),
        blocked,
        blocked_source,
        address: st(a, "address"),
        state_started_at: a["stateStartedAt"].as_i64(),
        last_assistant_message: st(a, "lastAssistantMessage"),
        program_kind: st(&a["programStatus"], "kind"),
        program_message: st(&a["programStatus"], "message"),
        wait_source: st(&a["agentWait"], "source"),
        wait_reason: st(&a["agentWait"], "reason"),
        wait_since: a["agentWait"]["since"].as_i64(),
    }
}

fn worker(w: &Value) -> Worker {
    let p = &w["projection"];
    Worker {
        dispatch_id: s(w, "dispatchId"),
        task_id: st(w, "taskId"),
        run_id: st(w, "runId"),
        terminal_handle: st(w, "agentTerminalHandle"),
        terminal_state: st(w, "terminalState"),
        dispatch_status: st(w, "dispatchStatus"),
        worktree_id: st(&w["resource"], "worktreeId"),
        liveness: st(&p["liveness"], "verdict"),
        liveness_source: st(&p["liveness"], "source"),
        observed_at: p["liveness"]["observedAt"].as_i64(),
        outcome: st(p, "outcome"),
        requires_action: p["attention"]["requiresAction"].as_bool(),
        incarnation: w["resource"]["endpointIncarnation"]
            .as_str()
            .and_then(|e| Some(e.rsplit_once(':')?.1.into())),
    }
}

fn partial(v: &Value, k: &str) -> Option<Partial> {
    let omitted = v["hostScope"]["omittedHostIds"]
        .as_array()
        .map_or(0, Vec::len) as u32;
    let truncated = v["truncated"] == Value::Bool(true);
    (truncated || omitted > 0).then(|| Partial {
        shown: rows(v, k).len() as u32,
        total: v["totalCount"].as_u64().map(|n| n as u32),
        truncated,
        omitted_hosts: omitted,
    })
}

fn sorted<T: Clone + Ord>(v: &[T]) -> Vec<T> {
    let mut v = v.to_vec();
    v.sort();
    v
}

fn by_key<T: Clone, K: Ord>(v: &[T], key: impl Fn(&T) -> K) -> Vec<T> {
    let mut v = v.to_vec();
    v.sort_by_key(key);
    v
}

#[test]
fn recorded_methods_build_expected_snapshot() {
    let env = Env::new("dr-rec");
    let mut r = env.reader();
    let t = r.tick(0);
    assert_eq!(t.changed, Sections::ALL);
    assert_eq!(r.stats().dropped, [0; Method::COUNT], "no drift in 1.4.259");
    let snap = r.snapshot();
    for (sec, path, age) in r.ages(0) {
        assert_eq!((path, age), (Path::Socket, Some(0)), "{sec:?}");
    }

    let v = json(&recorded("status.get.json"));
    let status = &snap.status.rows;
    assert_eq!(&*status.app_version, v["appVersion"].as_str().unwrap());
    assert_eq!(
        status.protocol.map(u64::from),
        v["runtimeProtocolVersion"].as_u64()
    );
    assert!(!status.runtime_id.is_empty());

    let v = json(&recorded("terminal.list.json"));
    let want: Vec<_> = rows(&v, "terminals").iter().map(terminal).collect();
    let key = |t: &Terminal| t.handle.clone();
    assert_eq!(by_key(&snap.terminals.rows, key), by_key(&want, key));
    assert_eq!(snap.terminals.partial, partial(&v, "terminals"));

    let v = json(&recorded("orchestration.inbox.json"));
    let want: Vec<_> = rows(&v, "messages")
        .iter()
        .map(|m| Message {
            id: s(m, "id"),
            sequence: m["sequence"].as_i64().unwrap(),
            kind: s(m, "type"),
            from: st(m, "from_handle"),
            to: st(m, "to_handle"),
            run_id: st(m, "run_id"),
            subject: st(m, "subject"),
            read: m["read"].as_i64().map(|n| n != 0),
        })
        .collect();
    let inbox = &snap.inbox.rows;
    assert_eq!(inbox.newest, want.iter().map(|m| m.sequence).max());
    let key = |m: &Message| (m.sequence, m.id.clone());
    assert_eq!(by_key(&inbox.rows, key), by_key(&want, key));

    // 1.4.259 `ps` rows carry no `agentWait`: gated `terminal.show` decides `blocked` (R6.5).
    let shows = json(&recorded("terminal.show.json"));
    let show = |a: &mut Agent| {
        let t = snap
            .terminals
            .rows
            .iter()
            .find(|t| t.pane_key == a.pane_key);
        if a.blocked_source.is_none()
            && let Some(t) = t
        {
            // A handle without a recorded show answers `terminal_handle_stale`: unknown.
            let w = shows
                .get(&*t.handle)
                .map(|r| !r["terminal"]["agentWait"].is_null());
            (a.blocked, a.blocked_source) = (w, w.map(|_| BlockedSource::Show));
        }
    };
    let v = json(&recorded("worktree.ps.json"));
    let (mut wts, mut ags) = (Vec::new(), Vec::new());
    for w in rows(&v, "worktrees") {
        let id = s(w, "worktreeId");
        ags.extend(rows(w, "agents").iter().map(|a| {
            let mut a = agent(&id, a);
            show(&mut a);
            a
        }));
        wts.push(Worktree {
            repo_id: s(w, "repoId"),
            path: s(w, "path"),
            branch: st(w, "branch"),
            parent: st(w, "parentWorktreeId"),
            main: w["isMainWorktree"].as_bool(),
            id,
        });
    }
    let key = |w: &Worktree| w.id.clone();
    assert_eq!(by_key(&snap.worktrees.rows, key), by_key(&wts, key));
    let key = |a: &Agent| (a.worktree_id.clone(), a.pane_key.clone());
    assert_eq!(by_key(&snap.agents.rows, key), by_key(&ags, key));
    assert!(!ags.is_empty());
    assert_eq!(snap.worktrees.partial, partial(&v, "worktrees"));

    let v = json(&recorded("orchestration.workerList.json"));
    let want: Vec<_> = rows(&v, "workers").iter().map(worker).collect();
    let key = |w: &Worker| w.dispatch_id.clone();
    assert_eq!(by_key(&snap.workers.rows, key), by_key(&want, key));

    let v = json(&recorded("orchestration.runList.json"));
    let want: Vec<_> = rows(&v, "runs")
        .iter()
        .map(|x| Run {
            id: s(x, "id"),
            coordinator_handle: st(x, "coordinator_handle"),
        })
        .collect();
    let key = |x: &Run| x.id.clone();
    assert_eq!(by_key(&snap.runs.rows, key), by_key(&want, key));

    let v = json(&recorded("repo.list.json"));
    let want: Vec<_> = rows(&v, "repos")
        .iter()
        .map(|x| Repo {
            id: s(x, "id"),
            name: s(x, "displayName"),
            path: s(x, "path"),
            kind: st(x, "kind"),
            remote: st(&x["gitRemoteIdentity"], "canonicalKey"),
        })
        .collect();
    let key = |x: &Repo| x.id.clone();
    assert_eq!(by_key(&snap.repos.rows, key), by_key(&want, key));

    let v = json(&recorded("project.list.json"));
    let mut got: Vec<_> = snap
        .projects
        .rows
        .iter()
        .map(|p| (p.id.clone(), p.name.clone(), sorted(&p.repo_ids)))
        .collect();
    let mut want: Vec<_> = rows(&v, "projects")
        .iter()
        .map(|x| {
            let ids: Vec<Box<str>> = rows(x, "sourceRepoIds")
                .iter()
                .filter_map(|i| i.as_str().map(Into::into))
                .collect();
            (s(x, "id"), s(x, "displayName"), sorted(&ids))
        })
        .collect();
    got.sort();
    want.sort();
    assert_eq!(got, want);

    // Recorded with one omitted SSH host and nothing truncated: the section says partial, the
    // state stays Connected and counts the host whose terminals were not read (ruling 2026-12-04 O2).
    assert!(snap.terminals.partial.is_some());
    assert!(
        matches!(
            r.state(),
            OrcaState::Connected {
                unread_hosts: 1,
                ..
            }
        ),
        "{:?}",
        r.state()
    );
    assert!(env.calls("terminal.show") > 0);
    assert!(
        ags.iter()
            .any(|a| a.blocked_source == Some(BlockedSource::Show))
    );
    // A second read of the same fixtures is Unchanged (R7.5).
    r.read_now(2 * S);
    assert_eq!(r.tick(2 * S).changed, Sections::EMPTY);
}

#[test]
fn ps_without_agent_wait_gates_terminal_show() {
    let env = Env::new("dr-noaw");
    env.set(
        "worktree.ps",
        &fs::read(drift("ps-no-agentwait.json")).unwrap(),
    );
    let mut r = env.reader();
    r.tick(0);
    let snap = r.snapshot();
    let agent_terms = snap
        .terminals
        .rows
        .iter()
        .filter(|t| snap.agents.rows.iter().any(|a| a.pane_key == t.pane_key))
        .count();
    assert!(agent_terms > 0);
    assert_eq!(
        env.calls("terminal.show"),
        agent_terms,
        "one show per agent terminal"
    );
    assert!(
        snap.agents
            .rows
            .iter()
            .all(|a| a.blocked_source != Some(BlockedSource::AgentWait)),
    );
    // The recorded show results carry `agentWait: null`: not blocked, from `terminal.show`.
    assert!(
        snap.agents
            .rows
            .iter()
            .any(|a| a.blocked == Some(false) && a.blocked_source == Some(BlockedSource::Show))
    );
    // Handles without a recorded show answer `terminal_handle_stale`: a miss, not drift (R4.6).
    assert!(!matches!(r.state(), OrcaState::Degraded { off, .. } if !off.is_empty()));
    // Nothing moved: the next T1 reads `ps` but no show (R6.5).
    r.read_now(10 * S);
    r.tick(10 * S);
    assert_eq!(env.calls("worktree.ps"), 2);
    assert_eq!(env.calls("terminal.show"), agent_terms);
    // 60 s since the last show: due again.
    r.read_now(61 * S);
    r.tick(61 * S);
    assert_eq!(env.calls("terminal.show"), 2 * agent_terms);
}

#[test]
fn worker_null_dispatch_drops_the_row() {
    let env = Env::new("dr-wnull");
    let path = drift("worker-null-dispatch.json");
    env.set("orchestration.workerList", &fs::read(&path).unwrap());
    let mut r = env.reader();
    r.tick(0);
    let n = rows(&json(&path), "workers").len();
    assert_eq!(r.snapshot().workers.rows.len(), n - 1);
    // The recent page and the active page both hold it: counted once (R6.3).
    assert_eq!(r.stats().dropped[Method::WorkerList.index()], 1);
    assert_eq!(
        r.stats().first_drop[Method::WorkerList.index()],
        Some(RowDrop {
            key: "dispatchId",
            expected: JsonType::Str,
            got: JsonType::Null,
        })
    );
    assert!(r.last_error(Method::WorkerList).is_none(), "row drift only");
}

#[test]
fn worker_after_restart_keeps_the_row_with_absent_fields() {
    let env = Env::new("dr-wrestart");
    let path = drift("worker-after-restart.json");
    env.set("orchestration.workerList", &fs::read(&path).unwrap());
    let mut r = env.reader();
    r.tick(0);
    let v = json(&path);
    let first = &rows(&v, "workers")[0];
    let w = r
        .snapshot()
        .workers
        .rows
        .iter()
        .find(|w| *w.dispatch_id == *first["dispatchId"].as_str().unwrap())
        .cloned()
        .unwrap();
    assert_eq!(w, worker(first));
    assert_eq!(
        (w.terminal_state, w.terminal_handle, w.worktree_id),
        (None, None, None)
    );
    assert_eq!(r.snapshot().workers.rows.len(), rows(&v, "workers").len());
    assert_eq!(r.stats().dropped[Method::WorkerList.index()], 0);
}

#[test]
fn placeholder_terminals_are_kept() {
    let env = Env::new("dr-ph");
    let path = drift("terminal-placeholder.json");
    env.set("terminal.list", &fs::read(&path).unwrap());
    let mut r = env.reader();
    r.tick(0);
    let rows_got = &r.snapshot().terminals.rows;
    let want: Vec<_> = rows(&json(&path), "terminals")
        .iter()
        .map(terminal)
        .collect();
    let key = |t: &Terminal| t.handle.clone();
    assert_eq!(by_key(rows_got, key), by_key(&want, key));
    for t in rows_got.iter() {
        assert!(t.tab_id.starts_with("pty:") && t.orphaned, "{t:?}");
        assert!(t.recorded_pane_key.is_some());
        assert_eq!(*t.pane_key, *format!("{}:{}", t.tab_id, t.leaf_id));
    }
}

#[test]
fn truncated_terminal_list_is_partial() {
    let env = Env::new("dr-trunc");
    let path = drift("truncated.json");
    env.set("terminal.list", &fs::read(&path).unwrap());
    let mut r = env.reader();
    r.tick(0);
    let want = partial(&json(&path), "terminals").unwrap();
    assert!(want.total > Some(want.shown));
    assert_eq!(r.snapshot().terminals.partial, Some(want));
    let OrcaState::Degraded { partial, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    assert!(partial.contains(&(Method::TerminalList, want)));
}

/// Omitted hosts without `totalCount` are not a cut list: Connected, counting the hosts whose
/// terminals were not read; `worktree.ps` omissions (hosts without rows) are not counted.
#[test]
fn omitted_hosts_alone_stay_connected() {
    let env = Env::new("dr-omit");
    let mut v = json(&recorded("terminal.list.json"));
    v.as_object_mut().unwrap().remove("totalCount");
    v["hostScope"]["omittedHostIds"] = serde_json::json!(["ssh:a", "ssh:b"]);
    env.set("terminal.list", v.to_string().as_bytes());
    let mut r = env.reader();
    r.tick(0);
    assert_eq!(r.snapshot().terminals.partial.unwrap().omitted_hosts, 2);
    assert!(r.snapshot().worktrees.partial.unwrap().omitted_hosts > 0);
    assert!(
        matches!(
            r.state(),
            OrcaState::Connected {
                unread_hosts: 2,
                ..
            }
        ),
        "{:?}",
        r.state()
    );
}

#[test]
fn wrong_type_drops_a_row_or_fails_shape_keeping_the_last_good_section() {
    let env = Env::new("dr-wrong");
    let v = json(&drift("wrong-type.json"));
    let mut r = env.reader();
    r.tick(0);
    let good_repos = r.snapshot().repos.clone();
    assert!(good_repos.read_at == Some(0) && !good_repos.rows.is_empty());

    // terminals[0].connected as a string: that row drops (R4.2).
    env.set("terminal.list", v["terminal.list"].to_string().as_bytes());
    // repos as an object: whole-read `Shape` (R4.1).
    env.set("repo.list", v["repo.list"].to_string().as_bytes());
    r.read_now(2 * S);
    r.tick(2 * S);
    let n = rows(&v["terminal.list"], "terminals").len();
    assert_eq!(r.snapshot().terminals.rows.len(), n - 1);
    assert_eq!(r.stats().dropped[Method::TerminalList.index()], 1);
    let e = r.last_error(Method::RepoList).unwrap();
    assert!(
        matches!(&e.kind, ErrorKind::Shape { path, .. } if &**path == "repos"),
        "{e:?}"
    );
    let repos = &r.snapshot().repos;
    assert!(std::sync::Arc::ptr_eq(&repos.rows, &good_repos.rows));
    assert_eq!(repos.read_at, Some(0), "last good section kept (R7.7)");
    let OrcaState::Degraded { cli, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    assert!(
        cli.contains(&(Method::RepoList, Reason::Shape, 1800)),
        "{cli:?}"
    );
}

/// `(code, message)` of a drift error envelope.
fn error(name: &str) -> Script {
    let v = json(&drift(name));
    Script::Error {
        code: v["error"]["code"].as_str().unwrap().into(),
        message: v["error"]["message"].as_str().unwrap().into(),
    }
}

#[test]
fn remote_error_three_times_routes_to_cli() {
    let env = Env::new("dr-remote");
    let mut r = env.reader();
    r.tick(0);
    for i in 1..=3 {
        env.fake
            .script(Method::RepoList, error("error-method_not_found.json"));
        r.read_now(i * 2 * S);
        r.tick(i * 2 * S);
        let e = r.last_error(Method::RepoList).unwrap();
        assert!(
            matches!(&e.kind, ErrorKind::Remote { code, .. } if &**code == "method_not_found"),
            "{e:?}"
        );
    }
    let OrcaState::Degraded { cli, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    assert!(
        cli.contains(&(Method::RepoList, Reason::Remote, 1800)),
        "{cli:?}"
    );
    assert_eq!(r.snapshot().repos.read_at, Some(0));
}

#[test]
fn unauthorized_and_rejected_token_rediscover_and_retry_once() {
    let env = Env::new("dr-auth");
    let mut r = env.reader();
    r.tick(0);
    let state = r.state().clone();
    let base = env.calls("repo.list");
    // Scripted `unauthorized` once: retried after rediscovery, no failure.
    env.fake
        .script(Method::RepoList, error("error-unauthorized.json"));
    r.read_now(2 * S);
    r.tick(2 * S);
    assert_eq!(env.calls("repo.list"), base + 2);
    assert!(r.last_error(Method::RepoList).is_none());
    // Orca rotated its token: the tick's first call is rejected and retried with the new one.
    env.fake.rewrite_discovery();
    let n = env.fake.calls().len();
    r.read_now(4 * S);
    let t = r.tick(4 * S);
    let calls = env.fake.calls();
    assert_eq!(
        calls[n].0,
        calls[n + 1].0,
        "rejected, rediscovered, retried"
    );
    for m in Method::ALL {
        assert!(r.last_error(m).is_none(), "{m}");
    }
    assert!(!t.state_changed && *r.state() == state, "no flap");
}

#[test]
fn stale_handle_on_show_is_a_miss() {
    let env = Env::new("dr-stale");
    env.set(
        "worktree.ps",
        &fs::read(drift("ps-no-agentwait.json")).unwrap(),
    );
    for _ in 0..64 {
        env.fake.script(
            Method::TerminalShow,
            error("error-terminal_handle_stale.json"),
        );
    }
    let mut r = env.reader();
    r.tick(0);
    assert!(env.calls("terminal.show") > 0);
    assert!(r.last_error(Method::TerminalShow).is_none());
    // No method CLI-routed or switched off.
    assert!(
        matches!(r.state(), OrcaState::Connected { .. }),
        "{:?}",
        r.state()
    );
}

#[test]
fn keepalives_are_skipped() {
    let env = Env::new("dr-keep");
    // The drift file: keepalive frames, then one result line.
    let lines = fs::read_to_string(drift("keepalive.ndjson")).unwrap();
    let keepalives = lines.lines().filter(|l| l.contains("_keepalive")).count();
    assert!(keepalives >= 2);
    env.fake
        .script(Method::StatusGet, Script::Keepalives(keepalives as u32));
    let mut r = env.reader();
    r.tick(0);
    assert!(r.last_error(Method::StatusGet).is_none());
    assert_eq!(&*r.snapshot().status.rows.app_version, "1.4.259");
}

#[test]
fn close_mid_wrong_id_not_json_are_protocol_and_route_after_three() {
    let env = Env::new("dr-proto");
    let mut r = env.reader();
    r.tick(0);
    let want = [
        (Script::CloseMid, ProtocolReason::Eof),
        (Script::WrongId, ProtocolReason::IdMismatch),
        (Script::NotJson, ProtocolReason::NotJson),
    ];
    for (i, (script, reason)) in (1..).zip(want) {
        env.fake.script(Method::RepoList, script);
        r.read_now(i * 2 * S);
        r.tick(i * 2 * S);
        let e = r.last_error(Method::RepoList).unwrap();
        assert_eq!(e.kind, ErrorKind::Protocol(reason));
    }
    let OrcaState::Degraded { cli, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    assert!(
        cli.contains(&(Method::RepoList, Reason::Protocol, 1800)),
        "{cli:?}"
    );
    assert_eq!(r.snapshot().repos.read_at, Some(0), "last good kept");
}

#[test]
fn timeout_is_typed() {
    let env = Env::new("dr-timeout");
    let mut r = env.reader();
    r.tick(0);
    env.fake.script(Method::RepoList, Script::Delay(1_500));
    r.read_now(2 * S);
    r.tick(2 * S);
    let e = r.last_error(Method::RepoList).unwrap();
    assert_eq!(e.kind, ErrorKind::Timeout);
}

#[test]
fn too_large_line_fails_typed_and_the_next_read_works() {
    let env = Env::new("dr-large");
    // Not a timeout test: a loaded host needs over 1 s to pass 17 MiB through the socket.
    let mut r = env.reader_within(Duration::from_secs(60));
    r.tick(0);
    let mut line = br#"{"id":"x","ok":true,"result":{"repos":[],"pad":""#.to_vec();
    line.resize(line.len() + (17 << 20), b'a');
    line.extend_from_slice(b"\"}}");
    env.fake.script(Method::RepoList, Script::Bytes(line));
    r.read_now(2 * S);
    r.tick(2 * S);
    let e = r.last_error(Method::RepoList).unwrap();
    assert!(matches!(e.kind, ErrorKind::TooLarge { .. }), "{e:?}");
    // Buffer shrunk (unit-tested in transport), still usable: the recorded read succeeds.
    r.read_now(4 * S);
    r.tick(4 * S);
    let repos = r.ages(4 * S)[7];
    assert_eq!(
        (repos.0, repos.2),
        (Sections::REPOS, Some(0)),
        "read at 4 s"
    );
}

/// `worktree.ps` shape-routed, then `trigger` changes the runtime: every route is cleared and
/// every method is read once on the socket (R6.7).
fn reprobe_after(tag: &str, trigger: impl Fn(&FakeRuntime)) {
    let env = Env::new(tag);
    let good = fs::read(recorded("worktree.ps.json")).unwrap();
    env.set("worktree.ps", br#"{"worktrees":{}}"#);
    let mut r = env.reader();
    r.tick(0);
    let OrcaState::Degraded { cli, .. } = r.state() else {
        panic!("{:?}", r.state());
    };
    assert_eq!(&cli[..], [(Method::WorktreePs, Reason::Shape, 300)]);
    let before = |m: &str| env.calls(m);
    let (repos, workers) = (before("repo.list"), before("orchestration.workerList"));
    env.set("worktree.ps", &good);
    trigger(&env.fake);
    // `status.get` runs every 5th T0 (T0 every 5 s watched by default here).
    let mut now = 0;
    while env.calls("status.get") < 2 {
        now = r.next_due(now).max(now + 1);
        r.tick(now);
        assert!(now < 120 * S);
    }
    // Re-probe: everything due at once and read on the socket.
    while r.next_due(now) <= now {
        r.tick(now);
        now += 1;
    }
    assert!(env.calls("repo.list") > repos);
    assert!(env.calls("orchestration.workerList") > workers);
    assert_eq!(r.snapshot().worktrees.path, Path::Socket);
    assert!(
        !matches!(r.state(), OrcaState::Degraded { cli, .. } if !cli.is_empty()),
        "{:?}",
        r.state()
    );
}

#[test]
fn app_version_change_reprobes() {
    reprobe_after("dr-appv", |f| f.set_app_version("1.4.300"));
}

#[test]
fn runtime_id_change_reprobes() {
    reprobe_after("dr-rtid", |f| {
        f.set_runtime_id("rt-restarted");
        f.rewrite_discovery();
    });
}
