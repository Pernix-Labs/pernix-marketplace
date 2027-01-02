//! Rights of Help (Help chats 1, design section 2): cases H1 to H21, H23 and H24 over a scripted
//! process table and the fake Orca. H22 is an accepted limit, H25 and H26 are CLI tests.
#![cfg(unix)]

mod support;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use pernix_api::peer::ExecEnv;
use pernix_api::routes::{On, ROUTES};
use pernix_engine::model::chat::ChatId;
use pernix_engine::model::text::parse_idem_key;
use pernix_engine::model::{Actor, TurnState};
use pernix_engine::pernix_orca::Method;
use pernix_orca::fake::Script;
use serde_json::{Value, json};
use support::world::*;
use support::{Chain, Client, Daemon, Hop, Reply, chain, unreadable_peer};

/// Terminals: `00` foreman, `a1` agent, `01` and `02` help chats, `03` setup, `04` worker of Help,
/// `05` worker of that worker, `06` spare, `09` a plain shell.
const TERMS: [&str; 9] = ["00", "a1", "01", "02", "03", "04", "05", "06", "09"];
const RUNS: [(&str, &str); 3] = [("run_f", "00"), ("run_9", "01"), ("run_10", "04")];
const WORKERS: [(&str, &str); 2] = [("04", "run_9"), ("05", "run_10")];

fn hop(image: &'static str, n: Option<&str>, start: u64) -> Hop {
    Hop {
        image,
        env: Some(ExecEnv {
            handle: n.map(handle).map(Into::into),
            pane: None,
            launch: false,
        }),
        path: None,
        start,
    }
}

fn hidden(image: &'static str) -> Hop {
    Hop {
        image,
        env: None,
        path: None,
        start: 1,
    }
}

/// `pernix` under agent process `start` of terminal `n`. The scripted pids are the same in every
/// chain, so the start time also tells the terminals apart.
fn hops(n: &str, start: u64) -> Vec<Hop> {
    let start = u64::from_str_radix(n, 16).expect("hex") * 100 + start;
    vec![
        hop("pernix", Some(n), start),
        hidden("zsh"),
        hop("claude", Some(n), start),
        hidden("zsh"),
    ]
}

/// A person in a terminal outside Orca.
fn outside() -> Vec<Hop> {
    vec![hidden("pernix"), hidden("zsh")]
}

struct World {
    d: Daemon,
    c: Arc<Chain>,
    session: String,
    item: String,
    /// Chats of terminals `01` and `02`, each with a working turn 1.
    chats: [String; 2],
    n: u32,
}

fn write(d: &Daemon, name: &str, v: &Value) {
    std::fs::write(d.fixtures.join(name), v.to_string()).expect("fixture");
}

fn set_runs(d: &Daemon, runs: &[(&str, &str)]) {
    let rows: Vec<Value> = runs
        .iter()
        .map(|(id, h)| {
            let mut r = fixture("orchestration.runList.json")["runs"][0].clone();
            r["id"] = json!(id);
            r["coordinator_handle"] = json!(handle(h));
            r
        })
        .collect();
    write(
        d,
        "orchestration.runList.json",
        &json!({"runs": rows, "nextCursor": null}),
    );
}

fn set_workers(d: &Daemon, workers: &[(&str, &str)]) {
    let mut v = fixture("orchestration.workerList.json");
    let rows: Vec<Value> = workers
        .iter()
        .map(|(h, run)| {
            let text = v["workers"][0]
                .to_string()
                .replace("term_00000000-0000-4000-8000-00000000005c", &handle(h))
                .replace("run_ac2ace5e938d", run)
                .replace("ctx_0ad72c61d21d", &format!("ctx_0000000000{h}"));
            let mut w: Value = serde_json::from_str(&text).expect("worker");
            w["resource"]["endpointIncarnation"] = json!(format!("wt-{h}@@0:inc-{h}"));
            w
        })
        .collect();
    v["page"]["total"] = json!(rows.len());
    v["workers"] = json!(rows);
    write(d, "orchestration.workerList.json", &v);
}

/// The worker row of handle `h` is the terminal of `incarnation`.
fn set_incarnation(d: &Daemon, h: &str, incarnation: &str) {
    let p = d.fixtures.join("orchestration.workerList.json");
    let v = std::fs::read_to_string(&p).expect("workers");
    std::fs::write(p, v.replace(&format!("inc-{h}"), incarnation)).expect("workers");
}

/// Changes one field of the row of pane `pane` in Orca's terminal list.
fn set_row(d: &Daemon, pane: &str, key: &str, v: &str) {
    let p = d.fixtures.join("terminal.list.json");
    let mut t: Value = serde_json::from_slice(&std::fs::read(&p).expect("list")).expect("json");
    for row in t["terminals"].as_array_mut().expect("rows") {
        if row["tabId"] == json!(format!("tab-{pane}")) {
            row[key] = json!(v);
        }
    }
    std::fs::write(p, t.to_string()).expect("list");
}

/// `terminals.json` with the two chats and the terminal of setup.
fn entries(chats: &[String; 2]) -> Value {
    let owners = [(&*chats[0], "01"), (&*chats[1], "02"), ("setup", "03")];
    let rows: Vec<Value> = owners
        .iter()
        .map(|(owner, n)| {
            json!({"for": owner, "handle": handle(n), "later": [], "incarnation": format!("inc-{n}"),
                "pane": format!("tab-{n}:leaf-{n}"), "procs": [], "folders": [], "boot": "B", "at": 1})
        })
        .collect();
    json!({"v": 1, "terminals": rows, "starting": [], "runs": []})
}

impl World {
    /// Seeds item and chats with one start, writes `list` and starts again with Help's terminals.
    async fn new(tag: &str, list: impl Fn(&[String; 2]) -> String) -> World {
        World::with(tag, &RUNS, &WORKERS, list).await
    }

    async fn with(
        tag: &str,
        runs: &[(&str, &str)],
        workers: &[(&str, &str)],
        list: impl Fn(&[String; 2]) -> String,
    ) -> World {
        let mut d = Daemon::new(tag);
        let c = chain(outside());
        d.procs = Some(Arc::clone(&c) as _);
        // No help lane: it would rightly close or drop the entries these tests write by hand.
        d.help_text = None;
        one_repo(&d, "alice", &TERMS);
        write(
            &d,
            "worktree.ps.json",
            &json!({"worktrees": [{"worktreeId": "wt-09", "repoId": REPO, "path": "/w/wt-09",
                "agents": []}], "truncated": false, "totalCount": 1}),
        );
        set_runs(&d, runs);
        set_workers(&d, workers);
        let session = seed_session(&d);
        d.start();
        let item = create(&human(&d, &session), "seed", "task", "Rights").await;
        let core = d.running.as_ref().expect("running").core().expect("core");
        let chats = ["k-one", "k-two"].map(|k| {
            let mut core = core.lock().expect("core");
            let key = parse_idem_key(k).expect("key");
            let id: ChatId = core
                .chat_new(&Actor::Human, None, Some("Where?"), key)
                .expect("chat")
                .id;
            core.chat_turn_state(id, 1, TurnState::Working, None)
                .expect("working");
            id.to_string()
        });
        drop(core);
        d.stop();
        std::fs::create_dir_all(d.data.join("help")).expect("help dir");
        std::fs::write(d.data.join("help/terminals.json"), list(&chats)).expect("list");
        d.start();
        let w = World {
            d,
            c,
            session,
            item,
            chats,
            n: 0,
        };
        w.read_rows().await;
        w
    }

    /// Waits for the first good read of the sections that decide a caller.
    async fn read_rows(&self) {
        let t0 = Instant::now();
        loop {
            let v = ok(&human(&self.d, &self.session).get("/api/system").await);
            let sections = v["orca"]["sections"].as_array().expect("sections").clone();
            let read = |n: &str| {
                sections
                    .iter()
                    .any(|x| x["section"] == n && x["ageMs"].is_number())
            };
            if ["agents", "terminals", "runs", "workers"]
                .into_iter()
                .all(read)
            {
                return;
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "no Orca read: {v}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// One read past the rate limit of forced reads, so changed fixtures are current on return.
    async fn read_again(&self) {
        self.c.set(hops("a1", 1));
        self.d.clock.advance(3_000);
        let missing = self.d.cli().header(
            "x-pernix-terminal",
            &format!("{} tab-99:leaf-99 wt-99", handle("99")),
        );
        missing.get("/api/board").await;
    }

    fn key(&mut self) -> String {
        self.n += 1;
        format!("key-{}", self.n)
    }

    /// What `c` counts as when it writes to the item: `human`, `agent`, `foreman`, or the refusal.
    async fn acts(&mut self, c: &Client) -> String {
        let post = json!({"kind": "open-thread", "body": "b", "needsReply": false, "images": [],
            "cites": []});
        let key = self.key();
        let r = cmd(c, &self.item, &key, &post).await;
        if r.status != 200 {
            return refusal(&r);
        }
        let v = r.json();
        match &v["events"][0]["actor"] {
            Value::String(s) => s.clone(),
            a if a["agent"]["foreman"] == true => "foreman".into(),
            _ => "agent".into(),
        }
    }

    /// A note in the running turn of chat `i`: `ok`, or the refusal.
    async fn notes(&mut self, c: &Client, i: usize) -> String {
        let key = self.key();
        let body = json!({"question": 1, "note": true, "text": "n", "sources": [], "items": []});
        let path = format!("/api/chats/{}/reply", self.chats[i]);
        let r = idem(c, &key).post_json(&path, &body).await;
        if r.status == 201 {
            "ok".into()
        } else {
            refusal(&r)
        }
    }

    /// Help of chat 1: reads, replies in its chat, changes nothing else.
    async fn is_help(&mut self, c: &Client, case: &str) {
        let me = ok(&c.get("/api/help/me").await);
        assert_eq!(me, json!({"help": true, "worker": false}), "{case}");
        for path in ["/api/board", "/api/chats", "/api/help"] {
            assert_eq!(c.get(path).await.status, 200, "{case} {path}");
        }
        assert_eq!(self.acts(c).await, "read-only", "{case}");
        assert_eq!(self.notes(c, 0).await, "ok", "{case}");
        assert_eq!(self.notes(c, 1).await, "read-only", "{case}");
    }

    async fn is_worker(&mut self, c: &Client, case: &str) {
        let me = ok(&c.get("/api/help/me").await);
        assert_eq!(me, json!({"help": false, "worker": true}), "{case}");
        assert_eq!(c.get("/api/board").await.status, 200, "{case}");
        assert_eq!(refusal(&c.get("/api/chats").await), "read-only", "{case}");
        assert_eq!(self.acts(c).await, "read-only", "{case}");
        assert_eq!(self.notes(c, 0).await, "read-only", "{case}");
    }

    /// H9 to H12: the help agent of `01`, whatever it drops or claims.
    async fn help_cases(&mut self, tag: &str) {
        let bare = self.d.cli();
        let no_vars = vec![
            hop("pernix", None, 1),
            hidden("zsh"),
            hop("claude", Some("01"), 1),
            hidden("zsh"),
        ];
        let cases = [
            ("H9 own claim", hops("01", 1), agent(&self.d, "01")),
            ("H10 no claim", hops("01", 1), bare.clone()),
            ("H11 no variables", no_vars.clone(), agent(&self.d, "01")),
            ("H11 neither", no_vars, bare),
            ("H12 claim of an agent", hops("01", 1), agent(&self.d, "a1")),
            (
                "H12 claim of the foreman",
                hops("01", 1),
                agent(&self.d, "00"),
            ),
        ];
        for (case, chain, client) in cases {
            self.c.set(chain);
            self.is_help(&client, &format!("{tag} {case}")).await;
        }
    }
}

/// The reason of a refused request, as one word.
fn refusal(r: &Reply) -> String {
    let e = r.json();
    let code = &e["detail"]["rule"]["chat"]["code"];
    if let Some(c) = code.as_str() {
        return c.into();
    }
    let n = &e["detail"]["not-verified"]["reason"];
    if let Some(s) = n.as_str() {
        return s.into();
    }
    let first = |v: &Value| v.as_object().and_then(|o| o.keys().next().cloned());
    first(n)
        .or_else(|| first(&e["detail"]["rule"]))
        .unwrap_or_else(|| format!("{} {e}", r.status))
}

/// H1, H2, H4, H8 to H14, H19 (every request here is raw HTTP), H21.
#[tokio::test(flavor = "current_thread")]
async fn rights_table() {
    let mut w = World::new("help-rights", |c| entries(c).to_string()).await;
    let others = [
        ("H1", outside(), w.d.cli(), "human"),
        (
            "H2",
            vec![hop("pernix", Some("09"), 1), hidden("zsh")],
            w.d.cli(),
            "human",
        ),
        ("H4", hops("a1", 1), agent(&w.d, "a1"), "agent"),
        ("H8", hops("00", 1), agent(&w.d, "00"), "foreman"),
    ];
    for (case, chain, client, want) in others {
        w.c.set(chain);
        assert_eq!(w.acts(&client).await, want, "{case}");
        let me = ok(&client.get("/api/help/me").await);
        assert_eq!(me, json!({"help": false, "worker": false}), "{case}");
        // H21: only the help agent of the chat replies in it.
        assert_eq!(w.notes(&client, 0).await, "actor-not-allowed", "H21 {case}");
    }
    // H13: `01` coordinates `run_9` all along.
    w.help_cases("first").await;
    w.c.set(hops("03", 1));
    assert_eq!(
        w.notes(&agent(&w.d, "03"), 0).await,
        "read-only",
        "H21 setup"
    );
    for n in ["04", "05"] {
        w.c.set(hops(n, 1));
        w.is_worker(&agent(&w.d, n), &format!("H14 {n}")).await;
        w.is_worker(&w.d.cli(), &format!("H14 {n} no claim")).await;
    }
    w.d.stop();
}

/// H3, H5: Orca is gone. H16: the service restarts meanwhile.
#[tokio::test(flavor = "current_thread")]
async fn orca_down() {
    let mut w = World::new("help-down", |c| entries(c).to_string()).await;
    w.c.set(hops("a1", 1));
    assert_eq!(w.acts(&agent(&w.d, "a1")).await, "agent");
    w.d.fake.stop();
    w.read_again().await;
    assert_eq!(w.acts(&agent(&w.d, "a1")).await, "agent", "H5 known");
    w.c.set(hops("a1", 2));
    let got = w.acts(&agent(&w.d, "a1")).await;
    assert!(
        ["agent-state-unknown", "orca-unavailable"].contains(&&*got),
        "H5 unknown: {got}"
    );
    w.c.set(vec![hop("pernix", Some("09"), 1), hidden("zsh")]);
    assert_eq!(w.acts(&w.d.cli()).await, "agent-state-unknown", "H3");
    w.d.stop();
    w.d.start();
    w.help_cases("H16").await;
    w.d.stop();
}

/// H6, H7: nothing of the process chain can be read.
#[tokio::test(flavor = "current_thread")]
async fn unreadable_chain() {
    let mut w = World::new("help-unread", |c| entries(c).to_string()).await;
    w.d.stop();
    w.d.procs = Some(unreadable_peer());
    w.d.start();
    w.read_rows().await;
    assert_eq!(w.acts(&agent(&w.d, "a1")).await, "agent", "H6");
    assert_eq!(w.acts(&w.d.cli()).await, "peer-unknown", "H7");
    w.is_help(&agent(&w.d, "01"), "claim of a help terminal")
        .await;
    w.d.stop();
}

/// H15: Orca restarted, terminal `01` has a new handle. H18: its first handle then names `06`.
#[tokio::test(flavor = "current_thread")]
async fn new_handle() {
    let mut w = World::new("help-handle", |c| entries(c).to_string()).await;
    w.c.set(hops("06", 3));
    assert_eq!(w.acts(&agent(&w.d, "06")).await, "agent");
    set_row(&w.d, "01", "handle", &handle("f1"));
    w.read_again().await;
    w.help_cases("H15").await;
    w.c.set(hops("f1", 1));
    w.is_help(&w.d.cli(), "H15 new handle in the environment")
        .await;

    set_row(&w.d, "06", "handle", &handle("01"));
    w.read_again().await;
    w.c.set(hops("01", 1));
    w.is_help(&agent(&w.d, "01"), "H18 process of Help").await;
    w.c.set(hops("01", 7));
    let c = w.d.cli();
    assert_eq!(c.get("/api/board").await.status, 200, "H18 unknown reads");
    assert_eq!(w.acts(&c).await, "peer-unknown", "H18 unknown process");
    // The agent of `06` from before: its process is known, whichever of its handles it claims.
    let now = w.d.cli().header(
        "x-pernix-terminal",
        &format!("{} tab-06:leaf-06 wt-06", handle("01")),
    );
    w.c.set(hops("06", 3));
    assert_eq!(w.acts(&now).await, "agent", "H18 known process, new handle");
    w.c.set(hops("06", 3));
    assert_eq!(
        w.acts(&agent(&w.d, "06")).await,
        "agent",
        "H18 known process"
    );
    w.d.stop();
}

/// A worker of Help that wrote in the gap stays its worker once its run is listed, also after an
/// Orca restart, whether Orca's worker rows carry the new handle or the old one. So does the
/// worker of a run it makes then. A reused terminal and one with another open dispatch don't.
#[tokio::test(flavor = "current_thread")]
async fn worker_with_a_new_handle() {
    for (tag, row) in [("new", "f4"), ("old", "04")] {
        let mut w = World::with(
            &format!("help-worker-{tag}"),
            &[("run_f", "00")],
            &[],
            |c| entries(c).to_string(),
        )
        .await;
        let first = agent(&w.d, "04");
        w.c.set(hops("04", 1));
        assert_eq!(w.acts(&first).await, "agent", "{tag} gap");
        set_runs(&w.d, &RUNS[..2]);
        set_workers(&w.d, &WORKERS[..1]);
        w.read_again().await;
        w.c.set(hops("04", 1));
        w.is_worker(&first, &format!("{tag} listed")).await;

        // Orca restarts; `04` then makes a run with worker `05`.
        set_row(&w.d, "04", "handle", &handle("f4"));
        set_runs(&w.d, &[RUNS[0], RUNS[1], ("run_10", row)]);
        set_workers(&w.d, &[(row, "run_9"), WORKERS[1]]);
        set_incarnation(&w.d, row, "inc-04");
        w.read_again().await;
        let claims = |w: &World| {
            let new = w.d.cli().header(
                "x-pernix-terminal",
                &format!("{} tab-04:leaf-04 wt-04", handle("f4")),
            );
            [agent(&w.d, "04"), new, agent(&w.d, "a1"), w.d.cli()]
        };
        for start in [1, 2] {
            for (i, c) in claims(&w).iter().enumerate() {
                w.c.set(hops("04", start));
                let case = format!("{tag} new handle, process {start}, claim {i}");
                w.is_worker(c, &case).await;
            }
        }
        // An open dispatch of another run takes the terminal out, until it is over. Checked before
        // any other process writes: the scripted pids are shared, so that would drop its record.
        set_workers(&w.d, &[(row, "run_f"), WORKERS[1]]);
        set_incarnation(&w.d, row, "inc-04");
        w.read_again().await;
        w.c.set(hops("04", 1));
        assert_eq!(w.acts(&first).await, "agent", "{tag} other dispatch");
        set_workers(&w.d, &[(row, "run_9"), WORKERS[1]]);
        set_incarnation(&w.d, row, "inc-04");
        w.read_again().await;
        w.c.set(hops("05", 1));
        w.is_worker(&agent(&w.d, "05"), &format!("{tag} its worker"))
            .await;
        w.c.set(hops("a1", 1));
        assert_eq!(w.acts(&agent(&w.d, "a1")).await, "agent", "{tag} other");

        // Its old handle names `06` now: the process of `04` stays, the agent of `06` is normal.
        set_row(&w.d, "06", "handle", &handle("04"));
        w.read_again().await;
        let reused = w.d.cli().header(
            "x-pernix-terminal",
            &format!("{} tab-06:leaf-06 wt-06", handle("04")),
        );
        w.c.set(hops("04", 1));
        w.is_worker(&reused, &format!("{tag} old handle reused"))
            .await;
        w.c.set(hops("04", 7));
        assert_eq!(w.acts(&reused).await, "agent", "{tag} reused handle");

        // The worker rows are gone, the run is still listed; then the service restarts.
        set_workers(&w.d, &[]);
        w.read_again().await;
        w.d.stop();
        w.d.start();
        w.read_rows().await;
        w.c.set(hops("04", 1));
        w.is_worker(&first, &format!("{tag} row gone, restart"))
            .await;

        // The terminal itself is another one now.
        set_workers(&w.d, &[(row, "run_9")]);
        set_incarnation(&w.d, row, "inc-04");
        set_row(&w.d, "04", "incarnationId", "inc-other");
        w.read_again().await;
        let other = claims(&w)[1].clone();
        w.c.set(hops("f4", 1));
        assert_eq!(w.acts(&other).await, "agent", "{tag} reused terminal");
        w.d.stop();
    }
}

/// H17: the help terminals are gone, a normal agent has the handle and pane of one.
#[tokio::test(flavor = "current_thread")]
async fn reused_terminal() {
    let mut w = World::with("help-reused", &[("run_f", "00")], &[], |c| {
        entries(c).to_string()
    })
    .await;
    w.c.set(hops("01", 1));
    assert_eq!(w.acts(&agent(&w.d, "01")).await, "read-only");
    set_row(&w.d, "01", "incarnationId", "inc-other");
    w.read_again().await;
    w.c.set(hops("01", 5));
    assert_eq!(w.acts(&agent(&w.d, "01")).await, "agent", "H17");
    w.d.stop();
}

/// H23 and rule L2: until Orca lists the run, a worker of Help is at most a normal agent.
#[tokio::test(flavor = "current_thread")]
async fn the_gap() {
    let mut w = World::with("help-gap", &[("run_f", "00")], &[], |c| {
        entries(c).to_string()
    })
    .await;
    w.c.set(hops("04", 1));
    let claimed = agent(&w.d, "04");
    assert_eq!(w.acts(&claimed).await, "agent", "H23 a");
    let bare = w.d.cli();
    assert_eq!(
        w.acts(&bare).await,
        "in-orca-terminal-without-claim",
        "H23 b"
    );
    // Its own run is listed, but the worker list can't be read.
    set_runs(&w.d, &RUNS);
    set_workers(&w.d, &WORKERS);
    for _ in 0..3 {
        w.d.fake.script(
            Method::WorkerList,
            Script::Error {
                code: "busy".into(),
                message: "busy".into(),
            },
        );
    }
    w.read_again().await;
    w.c.set(hops("04", 1));
    let first = w.acts(&claimed).await;
    assert!(["agent", "read-only"].contains(&&*first), "H23 c: {first}");
    let mut last = first;
    for _ in 0..8 {
        if last == "read-only" {
            break;
        }
        assert_eq!(last, "agent", "H23 c, never foreman");
        w.read_again().await;
        w.c.set(hops("04", 1));
        last = w.acts(&claimed).await;
    }
    w.is_worker(&claimed, "H23 c, both read").await;
    w.d.stop();
}

/// H24: a new foreman while help terminals are open.
#[tokio::test(flavor = "current_thread")]
async fn new_foreman() {
    let mut w = World::new("help-fm", |c| entries(c).to_string()).await;
    w.c.set(hops("a1", 1));
    let a = agent(&w.d, "a1");
    assert_eq!(w.acts(&a).await, "agent");
    let mut runs = RUNS.to_vec();
    runs.push(("run_n", "a1"));
    set_runs(&w.d, &runs);
    w.d.clock.advance(3_000);
    // A refused read of chats is what makes the service look again (`late_foreman`).
    assert_eq!(a.get("/api/chats").await.status, 200, "H24");
    assert_eq!(w.acts(&a).await, "foreman", "H24");
    w.d.stop();
}

/// A damaged list: start works, the copy has the same bytes, every caller is as without Help.
#[tokio::test(flavor = "current_thread")]
async fn damaged_list() {
    let mut w = World::new("help-damaged", |_| "{\"v\":1,".into()).await;
    let copy = std::fs::read_dir(w.d.data.join("help"))
        .expect("help")
        .map(|e| e.expect("entry").path())
        .find(|p| p.to_string_lossy().contains("terminals.json.bad-"))
        .expect("copy");
    assert_eq!(std::fs::read(copy).expect("copy"), b"{\"v\":1,");
    for (n, want) in [
        ("a1", "agent"),
        ("00", "foreman"),
        ("02", "agent"),
        ("01", "foreman"),
    ] {
        w.c.set(hops(n, 1));
        assert_eq!(w.acts(&agent(&w.d, n)).await, want, "{n}");
    }
    w.d.stop();
}

/// Every file under `dir`, for a comparison byte by byte.
fn files(dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    let Ok(rows) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rows {
        let p = e.expect("entry").path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.insert(p.display().to_string(), std::fs::read(&p).expect("file"));
        }
    }
}

/// H20: every route and method, as Help and as its worker.
#[tokio::test(flavor = "current_thread")]
async fn help_is_read_only() {
    let mut w = World::new("help-routes", |c| entries(c).to_string()).await;
    // Known from here on: `terminals.json` and its runs are settled.
    w.c.set(hops("01", 1));
    assert_eq!(w.acts(&agent(&w.d, "01")).await, "read-only");
    let h = human(&w.d, &w.session);
    let state = async |w: &World| {
        let mut m = BTreeMap::new();
        files(&w.d.data.join("chats"), &mut m);
        let settings = std::fs::read(w.d.data.join("settings.json")).unwrap_or_default();
        m.insert("settings".into(), settings);
        for path in ["/api/board".to_owned(), format!("/api/items/{}", w.item)] {
            m.insert(path.clone(), h.get(&path).await.body.to_vec());
        }
        m
    };
    let before = state(&w).await;
    for (n, worker) in [("01", false), ("04", true)] {
        w.c.set(hops(n, 1));
        let c = agent(&w.d, n);
        for r in ROUTES {
            let id = if r.path.starts_with("/api/chats") {
                &w.chats[1]
            } else {
                &w.item
            };
            let path = r.path.replace("{id}", id);
            let keyed = idem(&c, "walk").header("content-type", "application/json");
            let case = format!("{n} {} {path}", r.method);
            let got = keyed.send(r.method, &path, Bytes::from_static(b"{}")).await;
            let chat = path.starts_with("/api/chats") || path.starts_with("/api/help");
            let reads = r.method == "GET" && path != "/api/events" && !(worker && chat);
            if path == "/api/help/me" || reads && r.on != On::Ui {
                assert!(![401, 403].contains(&got.status), "{case}: {}", text(&got));
            } else if r.path == "/api/render" && !worker {
                assert_ne!(got.status, 403, "{case}");
            } else if r.on == On::Ui {
                assert!(got.status >= 400, "{case}: {}", got.status);
            } else {
                assert_eq!(got.status, 403, "{case}: {}", text(&got));
                assert_eq!(refusal(&got), "read-only", "{case}");
            }
        }
    }
    let after = state(&w).await;
    for (k, v) in &before {
        assert_eq!(
            String::from_utf8_lossy(v),
            String::from_utf8_lossy(&after[k]),
            "{k}"
        );
    }
    assert_eq!(before.len(), after.len());
    w.d.stop();
}

/// Sources of a reply (R9.2): refused when malformed, and the label stays when the repo goes.
#[tokio::test(flavor = "current_thread")]
async fn sources_of_a_reply() {
    let mut w = World::new("help-sources", |c| entries(c).to_string()).await;
    w.c.set(hops("01", 1));
    let c = agent(&w.d, "01");
    let path = format!("/api/chats/{}/reply", w.chats[0]);
    let body = |sources: Value, items: Value| json!({"question": 1, "note": false, "text": "Here.", "sources": sources, "items": items});
    let bad = [
        body(json!([{"kind": "link", "path": "/x"}]), json!([])),
        body(json!([{"kind": "page", "path": "settings"}]), json!([])),
        body(
            json!([{"kind": "file", "path": "docs/a.md", "line": 1}]),
            json!([]),
        ),
        body(
            json!([{"kind": "file", "path": "/a.md", "line": 0}]),
            json!([]),
        ),
        body(json!([{"kind": "item", "id": "it_0000000000"}]), json!([])),
        body(json!([]), json!(["it_zz"])),
    ];
    for (i, b) in bad.iter().enumerate() {
        let r = idem(&c, &format!("bad-{i}")).post_json(&path, b).await;
        assert_eq!((r.status, &*refusal(&r)), (422, "bad-source"), "{b}");
    }
    let file = w.d.scratch.root.join("main").join("docs").join("a.md");
    let sources = json!([{"kind": "file", "path": file, "line": 3}]);
    let r = idem(&c, "good")
        .post_json(&path, &body(sources, json!([w.item])))
        .await;
    assert_eq!(r.status, 201, "{}", text(&r));
    let source = |v: &Value| v["answer"]["sources"][0].clone();
    let sent = source(&r.json());
    let label = sent["label"].as_str().expect("label").to_owned();
    assert!(
        label.ends_with("/docs/a.md") && !label.starts_with('/'),
        "{sent}"
    );
    assert_eq!(sent["path"], json!(file));
    // The turn is over.
    let r = idem(&c, "late")
        .post_json(&path, &body(json!([]), json!([])))
        .await;
    assert_eq!(refusal(&r), "late");

    w.d.stop();
    write(&w.d, "repo.list.json", &json!({"repos": []}));
    w.d.start();
    let v = ok(&human(&w.d, &w.session)
        .get(&format!("/api/chats/{}", w.chats[0]))
        .await);
    assert_eq!(
        source(&v["entries"][0]),
        sent,
        "label after the repo is gone"
    );
    w.d.stop();
}
