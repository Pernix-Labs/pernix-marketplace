//! The fake Orca world of the help lane (design section 5), shared by help_chats.rs and
//! help_title.rs: the terminals and agents the fake `orca` lists, the test's process chain and
//! the steps that set up and question Help. Moved as it was from `mod lane` of help_chats.rs.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::support::world::{
    REPO, RepoRow, agent, fixture, handle, human, idem, ok, one_repo, orca_world, seed_session,
    text,
};
use crate::support::{Chain, Client, Daemon, Hop, Reply, chain};
use pernix_api::peer::ExecEnv;
use serde_json::{Value, json};

/// A login shell with no Orca variables.
#[cfg(unix)]
/// `POST /api/chats` with a key, as the human (the copy of help_chats.rs's helper `World::ask` needs).
async fn new_chat(c: &Client, key: &str, body: Value) -> Reply {
    idem(c, key).post_json("/api/chats", &body).await
}

/// The id of a chat from its creation answer.
fn chat_of(v: &Value) -> String {
    v["chat"]["id"].as_str().expect("chat id").to_owned()
}

/// Unwraps a `201` chat creation.
fn ok_created(r: &Reply) -> Value {
    assert_eq!(r.status, 201, "{}", text(r));
    r.json()
}

pub fn hidden(image: &'static str) -> Hop {
    Hop {
        image,
        env: None,
        path: None,
        start: 1,
    }
}

/// What the agent of a terminal shows.
#[derive(Clone, Debug)]
pub enum A {
    Idle(&'static str),
    Works,
    Asks,
    /// A shell without an agent.
    Shell,
}

pub struct Row {
    /// Names pane and incarnation.
    pub n: String,
    pub handle: String,
    pub agent: A,
    pub since: i64,
    pub help: bool,
}

pub struct World {
    pub d: Daemon,
    pub c: Arc<Chain>,
    pub session: String,
    pub rows: Vec<Row>,
    pub n: u32,
    /// The help folder as Orca lists it.
    pub listed: PathBuf,
}

fn person() -> Vec<Hop> {
    vec![hidden("pernix"), hidden("zsh")]
}

impl World {
    pub fn new(tag: &str) -> World {
        let mut d = Daemon::new(tag);
        let c = chain(person());
        d.procs = Some(Arc::clone(&c) as _);
        one_repo(&d, "alice", &["00", "a1"]);
        let main = d.scratch.root.join("main");
        let folder = d.help_folder.clone().expect("folder");
        let row = |id, path, kind| RepoRow { id, path, kind };
        orca_world(
            &d,
            &["00", "a1"],
            &[row(REPO, &main, "git"), row("r-help", &folder, "folder")],
        );
        let mut runs = fixture("orchestration.runList.json");
        runs["runs"] = json!([runs["runs"][0]]);
        runs["runs"][0]["coordinator_handle"] = json!(handle("00"));
        write(&d, "orchestration.runList.json", &runs);
        let mut workers = fixture("orchestration.workerList.json");
        workers["workers"] = json!([]);
        workers["page"]["total"] = json!(0);
        write(&d, "orchestration.workerList.json", &workers);
        let mut projects = fixture("project.list.json");
        projects["projects"][0]["displayName"] = json!("proj");
        projects["projects"][0]["sourceRepoIds"] = json!([REPO]);
        write(&d, "project.list.json", &projects);
        let session = seed_session(&d);
        let mut w = World {
            d,
            c,
            session,
            rows: Vec::new(),
            n: 0,
            listed: folder,
        };
        for n in ["00", "a1"] {
            w.row(n, A::Idle(""), false);
        }
        // Terminal `H<i>` of the i-th create has handle `c<i>`.
        let created: Vec<String> = (1..=9)
            .map(|i| {
                let name = format!("create-{i}.json");
                let v = json!({"ok": true, "result": {"terminal": {"handle": handle(&format!("c{i}"))}}});
                std::fs::write(w.bin().join(&name), v.to_string()).expect("answer");
                name
            })
            .collect();
        std::fs::write(w.bin().join("ok.json"), r#"{"ok":true}"#).expect("ok");
        let text = format!(
            "seq-prefix terminal create\t{}\t0\nseq-prefix repo\tok.json\t0\n{SENT}",
            created.join(",")
        );
        w.cfg(&text);
        w.d.start();
        w
    }

    /// Dir of the fake `orca`.
    pub fn bin(&self) -> PathBuf {
        self.d.orca_cli.parent().expect("bin").to_path_buf()
    }

    pub fn cfg(&self, text: &str) {
        std::fs::write(self.bin().join("fake-orca.cfg"), text).expect("cfg");
    }

    /// From now on every `terminal send` ends with `code` from Orca.
    pub fn sends_fail(&self, code: &str) {
        let v = json!({"ok": false, "error": {"code": code, "message": "m"}});
        std::fs::write(self.bin().join("bad.json"), v.to_string()).expect("answer");
        let p = self.bin().join("fake-orca.cfg");
        let text = std::fs::read_to_string(&p).expect("cfg");
        self.cfg(&text.replace(SENT, "seq-prefix terminal send\tbad.json\t1\n"));
    }

    pub fn row(&mut self, n: &str, agent: A, help: bool) {
        self.rows.push(Row {
            n: n.into(),
            handle: handle(n),
            agent,
            since: 0,
            help,
        });
        self.list();
    }

    /// The agent of terminal `n` now does `a`.
    pub fn agent(&mut self, n: &str, a: A) {
        self.d.clock.advance(10);
        let now = crate::support::T0 + i64::try_from(self.mono()).expect("ms");
        let r = self.rows.iter_mut().find(|r| r.n == n).expect("row");
        (r.agent, r.since) = (a, now);
        self.list();
    }

    pub fn mono(&self) -> u64 {
        pernix_engine::Clock::mono_ms(&*self.d.clock) - 1_000
    }

    pub fn gone(&mut self, n: &str) {
        self.rows.retain(|r| r.n != n);
        self.list();
    }

    /// Writes what Orca lists.
    pub fn list(&self) {
        let p = self.d.fixtures.join("terminal.list.json");
        let mut t: Value = serde_json::from_slice(&std::fs::read(&p).expect("list")).expect("json");
        let like = t["terminals"][0].clone();
        let place = |r: &Row| {
            if r.help {
                "wt-help".to_owned()
            } else {
                format!("wt-{}", r.n)
            }
        };
        let terms = self.rows.iter().map(|r| {
            let mut x = like.clone();
            x["handle"] = json!(r.handle);
            x["tabId"] = json!(format!("tab-{}", r.n));
            x["leafId"] = json!(format!("leaf-{}", r.n));
            x["worktreeId"] = json!(place(r));
            x["ptyId"] = json!(format!("{}@@0", place(r)));
            x["incarnationId"] = json!(format!("inc-{}", r.n));
            x["agentIdentity"] = match r.agent {
                A::Shell => Value::Null,
                _ => json!("claude"),
            };
            x
        });
        t["terminals"] = terms.collect();
        std::fs::write(p, t.to_string()).expect("list");
        let folder = self.listed.clone();
        let trees = ["wt-00", "wt-a1", "wt-help"].map(|id| {
            let agents = self.rows.iter().filter(|r| place(r) == id && !matches!(r.agent, A::Shell));
            let agents = agents.map(|r| {
                let (state, last, wait) = match r.agent {
                    A::Idle("") => ("done", Value::Null, Value::Null),
                    A::Idle(t) => ("done", json!(t), Value::Null),
                    A::Works | A::Shell => ("working", Value::Null, Value::Null),
                    A::Asks => (
                        "waiting",
                        Value::Null,
                        json!({"source": "prompt-text", "reason": "agent-trust-workspace", "since": r.since}),
                    ),
                };
                json!({"paneKey": format!("tab-{0}:leaf-{0}", r.n), "parentPaneKey": null,
                    "state": state, "agentType": "claude", "stateStartedAt": r.since,
                    "lastAssistantMessage": last, "agentWait": wait})
            });
            let path = if id == "wt-help" { folder.clone() } else { format!("/w/{id}").into() };
            json!({"worktreeId": id, "repoId": "r-help", "path": path, "agents": agents.collect::<Vec<_>>()})
        });
        write(
            &self.d,
            "worktree.ps.json",
            &json!({"worktrees": trees, "truncated": false, "totalCount": 3}),
        );
    }

    /// The calls of the fake `orca` that begin with `verb`.
    pub fn calls(&self, verb: &str) -> Vec<String> {
        let log = std::fs::read_to_string(self.bin().join("fake-orca.log")).unwrap_or_default();
        log.lines()
            .filter(|l| l.starts_with(verb))
            .map(|l| l.split('\t').next().unwrap_or_default().to_owned())
            .collect()
    }

    /// The writes of Help. Reads may use the CLI too, while the socket is down.
    pub fn writes(&self) -> Vec<String> {
        let verbs = [
            "repo add",
            "repo hide",
            "repo unhide",
            "terminal create",
            "terminal send",
        ];
        verbs.iter().flat_map(|v| self.calls(v)).collect()
    }

    pub fn closed(&self) -> usize {
        let calls = self.d.fake.calls();
        calls
            .iter()
            .filter(|(m, _)| &**m == "terminal.close")
            .count()
    }

    /// One newer read of Orca that the lane looks at.
    pub async fn tick(&self) {
        self.d.clock.advance(2_100);
        self.d.running.as_ref().expect("running").help_kick();
        tokio::time::sleep(Duration::from_millis(15)).await;
    }

    /// Until `f` holds.
    pub async fn until(&self, what: &str, f: impl AsyncFn(&World) -> bool) {
        let t0 = Instant::now();
        while !f(self).await {
            assert!(
                t0.elapsed() < Duration::from_secs(10),
                "timed out: {what}\n{}\n{}",
                self.help().await,
                self.listed_file()
            );
            self.tick().await;
        }
    }

    /// Polls `f`, which gets true by itself.
    pub async fn wait(what: &str, f: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !f() {
            assert!(t0.elapsed() < Duration::from_secs(10), "timed out: {what}");
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    /// Orca is read `ms` later, then the lane has a whole turn and no job is left.
    pub async fn look(&self, ms: u64) {
        self.d.clock.advance(ms);
        let r = self.d.running.as_ref().expect("running");
        let now = pernix_engine::Clock::mono_ms(&*self.d.clock);
        World::wait("Orca read", || {
            r.help_kick();
            r.orca_read_since(now)
        })
        .await;
        if self.d.help_text.is_none() {
            return;
        }
        let v = r.help_progress().0;
        r.help_kick();
        // A turn that runs already may have missed the read: the one after it counts.
        let end = v + 2 + v % 2;
        World::wait("lane turn", || {
            let (turn, jobs) = r.help_progress();
            turn >= end && jobs == 0
        })
        .await;
    }

    /// Several newer reads, for what must not happen.
    pub async fn settle(&self) {
        for _ in 0..12 {
            self.look(2_100).await;
        }
    }

    pub async fn orca_up(&self) {
        self.until("Orca read", async |w| {
            w.d.running.as_ref().expect("running").orca_up()
        })
        .await;
    }

    /// The service starts anew with the help folder at `folder`, which Orca lists as `listed`.
    pub fn move_folder(&mut self, folder: PathBuf, listed: PathBuf) {
        self.d.stop();
        let p = self.d.fixtures.join("repo.list.json");
        let mut v: Value =
            serde_json::from_slice(&std::fs::read(&p).expect("repos")).expect("json");
        v["repos"][1]["path"] = json!(listed);
        std::fs::write(&p, v.to_string()).expect("repos");
        (self.d.help_folder, self.listed) = (Some(folder), listed);
        self.list();
        self.d.start();
    }

    /// A setup that ends without a terminal: its reason.
    pub async fn refused_setup(&mut self) -> String {
        self.orca_up().await;
        let h = self.human();
        let r = self.setup(&h, json!({})).await;
        assert_eq!(r.status, 202, "{}", text(&r));
        self.state("not-set-up").await;
        assert!(self.calls("terminal create").is_empty());
        let v = self.help().await;
        v["reason"].as_str().expect("reason").to_owned()
    }

    pub async fn stop(&mut self, id: &str, n: u64) {
        let r = self.post(id, "stop", json!({"question": n})).await;
        assert_eq!(r.status, 200, "{}", text(&r));
        assert_eq!(r.json()["state"], "stopped");
    }

    /// Until the `n`-th terminal is recorded. The clock stands from its create on: two newer
    /// reads without its row would mean that it was closed.
    pub async fn created(&self, n: usize) {
        self.until(&format!("create {n}"), async |w| {
            w.calls("terminal create").len() == n
        })
        .await;
        let (t0, h) = (Instant::now(), handle(&format!("c{n}")));
        while !self.listed_file().contains(&h) {
            assert!(t0.elapsed() < Duration::from_secs(10), "not recorded: {n}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    pub async fn sent(&self, n: usize) {
        self.until(&format!("send {n}"), async |w| {
            w.calls("terminal send").len() == n
        })
        .await;
    }

    pub fn listed_file(&self) -> String {
        std::fs::read_to_string(self.d.data.join("help/terminals.json")).unwrap_or_default()
    }

    pub fn human(&self) -> Client {
        human(&self.d, &self.session)
    }

    pub async fn help(&self) -> Value {
        ok(&self.human().get("/api/help").await)
    }

    pub async fn state(&self, want: &str) -> Value {
        self.until(want, async |w| w.help().await["state"] == want)
            .await;
        self.help().await
    }

    pub fn key(&mut self) -> String {
        self.n += 1;
        format!("lane-{}", self.n)
    }

    pub async fn setup(&mut self, c: &Client, body: Value) -> Reply {
        let key = self.key();
        idem(c, &key).post_json("/api/help/setup", &body).await
    }

    /// A ready Help: terminal `c1` came and went.
    pub async fn ready(tag: &str) -> World {
        let mut w = World::new(tag);
        w.finish_setup().await;
        w
    }

    pub async fn finish_setup(&mut self) {
        self.until("Orca read", async |w| {
            w.d.running.as_ref().expect("running").orca_up()
        })
        .await;
        let h = self.human();
        let r = self.setup(&h, json!({})).await;
        assert_eq!(r.status, 202, "{}", text(&r));
        self.created(1).await;
        self.row("c1", A::Idle(""), true);
        self.state("ready").await;
        self.until("setup closed", async |w| w.closed() == 1).await;
        self.gone("c1");
    }

    pub async fn ask(&mut self, body: Value) -> String {
        let (h, key) = (self.human(), self.key());
        chat_of(&ok_created(&new_chat(&h, &key, body).await))
    }

    pub async fn post(&mut self, id: &str, what: &str, body: Value) -> Reply {
        let (h, key) = (self.human(), self.key());
        idem(&h, &key)
            .post_json(&format!("/api/chats/{id}/{what}"), &body)
            .await
    }

    pub async fn chat(&self, id: &str) -> Value {
        ok(&self.human().get(&format!("/api/chats/{id}")).await)
    }

    pub async fn turn(&self, id: &str, n: u64) -> Value {
        let v = self.chat(id).await;
        let mut e = v["entries"].as_array().expect("entries").iter();
        e.find(|e| e["n"] == n).expect("entry").clone()
    }

    pub async fn turn_is(&self, id: &str, n: u64, want: &str) -> Value {
        self.until(&format!("turn {n} {want}"), async |w| {
            w.turn(id, n).await["state"] == want
        })
        .await;
        self.turn(id, n).await
    }

    /// The help agent of terminal `n`, with its claim.
    pub fn agent_of(&self, n: &str) -> Client {
        // Own processes: Help is also known by the processes seen in its terminal.
        let mut hops = agent_hops(n);
        let start = n.bytes().fold(7, |a, b| a * 31 + u64::from(b));
        hops.iter_mut().for_each(|h| h.start = start);
        self.c.set(hops);
        agent(&self.d, n)
    }

    pub async fn reply(&mut self, n: &str, id: &str, question: u32, note: bool, t: &str) -> Reply {
        let (c, key) = (self.agent_of(n), self.key());
        let body =
            json!({"question": question, "note": note, "text": t, "sources": [], "items": []});
        idem(&c, &key)
            .post_json(&format!("/api/chats/{id}/reply"), &body)
            .await
    }

    /// A question typed into terminal `c<t>`, the `s`-th text that is typed.
    pub async fn working(&mut self, t: usize, s: usize, question: &str) -> String {
        let id = self.ask(json!({"text": question})).await;
        self.created(t).await;
        self.row(&format!("c{t}"), A::Idle(""), true);
        self.sent(s).await;
        id
    }
}

pub const SENT: &str = "seq-prefix terminal send\tok.json\t0\n";

pub fn write(d: &Daemon, name: &str, v: &Value) {
    std::fs::write(d.fixtures.join(name), v.to_string()).expect("fixture");
}

pub fn code(r: &Reply) -> String {
    let e = r.json();
    let c = &e["detail"]["rule"]["chat"]["code"];
    c.as_str().unwrap_or_default().to_owned()
}

/// Hop of a process of this test: its image, and the handle it holds.
#[cfg(unix)]
pub fn hop(image: &'static str, handle: Option<&str>) -> Hop {
    Hop {
        image,
        env: Some(ExecEnv {
            handle: handle.map(Into::into),
            pane: None,
            launch: false,
        }),
        path: None,
        start: 1,
    }
}

/// `pernix` and `claude` holding the handle of `n`, each under a hidden login shell.
#[cfg(unix)]
pub fn agent_hops(n: &str) -> Vec<Hop> {
    vec![
        hop("pernix", Some(&handle(n))),
        hidden("zsh"),
        hop("claude", Some(&handle(n))),
        hidden("zsh"),
    ]
}
