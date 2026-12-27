//! Shared integration-test world: Orca fixtures with scripted terminals and repos, seeded UI
//! sessions (Human without depending on where the suite runs), agent clients, command, upload
//! and SSE helpers.

use std::path::Path;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt, Empty};
use hyper_util::rt::TokioIo;
use pernix_api::auth::Sessions;
use pernix_engine::{Clock, DataDir};
use serde_json::{Value, json};

use super::{Client, Daemon, Reply};

pub const REPO: &str = "r1";
pub const FIXTURES: &str = "../../tests/fixtures/orca/1.4.259";

/// Fake terminal handle for a two-hex-digit suffix.
pub fn handle(n: &str) -> String {
    format!("term_00000000-0000-4000-8000-0000000000{n}")
}

pub fn fixture(name: &str) -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURES)
        .join(name);
    serde_json::from_slice(&std::fs::read(p).expect("fixture")).expect("fixture json")
}

/// One Orca repo row: id, path, kind (`git` or `folder`).
pub struct RepoRow<'a> {
    pub id: &'a str,
    pub path: &'a Path,
    pub kind: &'a str,
}

/// Recorded fixtures with one terminal per suffix in `terms` and the given repos.
/// Terminal `n`: pane key `tab-n:leaf-n`, worktree `wt-n`, agent identity `claude`.
pub fn orca_world(d: &Daemon, terms: &[&str], repos: &[RepoRow<'_>]) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURES);
    for e in std::fs::read_dir(&src).expect("fixtures") {
        let p = e.expect("entry").path();
        if p.extension().is_some_and(|x| x == "json") {
            std::fs::copy(&p, d.fixtures.join(p.file_name().expect("name"))).expect("copy");
        }
    }
    let mut list = fixture("terminal.list.json");
    let template = list["terminals"][0].clone();
    let rows: Vec<Value> = terms
        .iter()
        .map(|n| {
            let mut t = template.clone();
            t["handle"] = json!(handle(n));
            t["tabId"] = json!(format!("tab-{n}"));
            t["leafId"] = json!(format!("leaf-{n}"));
            t["worktreeId"] = json!(format!("wt-{n}"));
            t["ptyId"] = json!(format!("wt-{n}@@0"));
            t["incarnationId"] = json!(format!("inc-{n}"));
            t
        })
        .collect();
    list["terminals"] = json!(rows);
    // The recorded `totalCount` counts the recorded rows: left in, the list reads as cut short.
    // `omittedHostIds` stays as Orca wrote it: the ssh host is left out, so the list is partial.
    list.as_object_mut().expect("object").remove("totalCount");
    std::fs::write(d.fixtures.join("terminal.list.json"), list.to_string()).expect("terms");
    let mut rl = fixture("repo.list.json");
    let template = rl["repos"][0].clone();
    let rows: Vec<Value> = repos
        .iter()
        .map(|r| {
            let mut x = template.clone();
            x["id"] = json!(r.id);
            x["path"] = json!(r.path.to_str().expect("utf-8 path"));
            x["kind"] = json!(r.kind);
            x
        })
        .collect();
    rl["repos"] = json!(rows);
    std::fs::write(d.fixtures.join("repo.list.json"), rl.to_string()).expect("repos");
}

/// Bare remote plus a main clone bound to `login`, registered as the only git repo `REPO`.
pub fn one_repo(d: &Daemon, login: &str, terms: &[&str]) -> std::path::PathBuf {
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", login]);
    d.scratch.seed(&main);
    orca_world(
        d,
        terms,
        &[RepoRow {
            id: REPO,
            path: &main,
            kind: "git",
        }],
    );
    main
}

/// A UI session written through the daemon's own `Sessions` before `start` (cookie value).
pub fn seed_session(d: &Daemon) -> String {
    pernix_api::listen::owner_only_dir(&d.data).expect("data dir");
    let data = DataDir(d.data.clone());
    let mut s = Sessions::load(&data, &*d.entropy, d.clock.now()).expect("sessions");
    s.create(
        d.clock.now(),
        &*d.entropy,
        pernix_api::auth::SessionKind::Loopback,
    )
    .expect("session")
    .into()
}

/// UI client carrying a session cookie (`Human`, channel `ui`).
pub fn human(d: &Daemon, session: &str) -> Client {
    d.ui().header(
        "cookie",
        &format!(
            "pernix_session_{}={session}",
            d.running.as_ref().expect("running").ui_addr.port()
        ),
    )
}

/// CLI client with a complete claim for terminal `n` (`cli-terminal`).
pub fn agent(d: &Daemon, n: &str) -> Client {
    d.cli()
        .header(
            "x-pernix-terminal",
            &format!("{} tab-{n}:leaf-{n} wt-{n}", handle(n)),
        )
        .header("x-pernix-agent", "claude opus-5")
}

/// The `AgentActor` the daemon builds for `agent(d, n)`.
pub fn actor(n: &str) -> Value {
    json!({"handle": handle(n), "agent": "claude", "model": "opus-5", "foreman": false})
}

pub fn idem(c: &Client, k: &str) -> Client {
    c.clone().header("idempotency-key", k)
}

pub fn text(r: &Reply) -> String {
    String::from_utf8_lossy(&r.body).into_owned()
}

/// Asserts 200 and returns the JSON body.
pub fn ok(r: &Reply) -> Value {
    assert_eq!(r.status, 200, "{}", text(r));
    r.json()
}

pub fn new_item(ty: &str, title: &str) -> Value {
    json!({
        "type": ty, "status": "draft", "title": title, "description": "d",
        "project": "proj", "repo": REPO, "agent": null, "model": null, "effort": null,
        "autoApprove": null, "autoMerge": null, "relatesTo": [], "quote": null,
        // A Task declares QA so it can start: `true` keeps the old One-Off QA stage.
        "needsQa": (ty == "task").then_some(true)
    })
}

/// Polls `GET /api/system` until `repo` leaves `local-commits-only`: the first fetch of a fresh
/// clone with no local commits has folded (fetch-off-core-lock). 40 polls, 50 ms apart.
pub async fn until_opened(c: &Client, repo: &str) {
    for _ in 0..40 {
        let s = ok(&c.get("/api/system").await);
        let rows = s["repos"].as_array().expect("repos");
        let row = rows.iter().find(|r| r["repo"] == repo).expect("repo row");
        if row["state"] != "local-commits-only" {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out: {repo} first fetch");
}

/// `POST /api/items`; returns the new id.
pub async fn create(c: &Client, key: &str, ty: &str, title: &str) -> String {
    let r = idem(c, key)
        .post_json("/api/items", &new_item(ty, title))
        .await;
    ok(&r)["item"].as_str().expect("item id").to_owned()
}

pub async fn cmd(c: &Client, id: &str, key: &str, body: &Value) -> Reply {
    idem(c, key)
        .post_json(&format!("/api/items/{id}/commands"), body)
        .await
}

/// Moves draft `id` to Code Review: agent and model set, planned, started by agent `n`, branch, one push.
pub async fn to_code_review(d: &Daemon, h: &Client, id: &str, n: &str) {
    let a = agent(d, n);
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000a", "task": "task_00000000000a", "worktree": "/wt/a1",
        "actor": actor(n)}}});
    let push = json!({"kind": "record-push", "sha": "01".repeat(20)});
    let steps = [
        (
            h,
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        (h, mv("planned")),
        (h, start),
        (&a, json!({"kind": "record-branch", "branch": "feat/cr"})),
        (&a, push),
    ];
    for (i, (c, body)) in steps.iter().enumerate() {
        ok(&cmd(c, id, &format!("cr{i}"), body).await);
    }
    let v = item(h, id).await;
    if v["type"] == "task" && v["needsQa"] == true {
        approve_cases(h, id, "cr-tc", CASES).await;
    }
    ok(&cmd(&a, id, "cr-move", &mv("code-review")).await);
}

pub const CASES: &str =
    "# Test cases\n\n### TC1 Login\nCovers: R1.1\n\n### TC2 Logout\nCovers: R1.2\n";

pub async fn approve_cases(h: &Client, id: &str, k: &str, text: &str) -> Value {
    let file = md(h, id, "test-cases.md", text).await;
    let hash = file["hash"].clone();
    let up = json!({"kind": "upload-doc", "doc": "test-cases", "file": file});
    ok(&cmd(h, id, &format!("{k}-u"), &up).await);
    let submit = json!({"kind": "submit-doc", "doc": "test-cases"});
    ok(&cmd(h, id, &format!("{k}-s"), &submit).await);
    let approve = json!({"kind": "approve-doc", "doc": "test-cases", "hash": hash, "via": "ui", "quote": null});
    ok(&cmd(h, id, &format!("{k}-a"), &approve).await)
}

/// Takes Planned Spike `id` to Done: started by `h` for agent `n`, report by `n`, accepted with
/// no follow-up, ended, cleaned up. Keys are `{k}-sp0`..`{k}-sp6`.
pub async fn spike_to_done(d: &Daemon, h: &Client, id: &str, n: &str, k: &str) {
    let a = agent(d, n);
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000b", "task": "task_00000000000b", "worktree": format!("/wt/{n}"),
        "actor": actor(n)}}});
    ok(&cmd(h, id, &format!("{k}-sp0"), &start).await);
    let report = md(&a, id, "spike.md", "findings\n").await;
    let rec = json!({"kind": "record-spike-report", "report": report});
    ok(&cmd(&a, id, &format!("{k}-sp1"), &rec).await);
    let accept = json!({"kind": "accept-spike", "noFollowUp": "test"});
    let end = json!({"kind": "end-assignment", "reason": "done", "cause": null});
    let clean = json!({"kind": "record-cleanup", "fates": ["removed"]});
    for (i, body) in [accept, end, clean, mv("done")].iter().enumerate() {
        ok(&cmd(h, id, &format!("{k}-sp{}", i + 2), body).await);
    }
}

pub async fn to_qa(d: &Daemon, h: &Client, id: &str, n: [&str; 2]) {
    to_code_review(d, h, id, n[0]).await;
    let b = agent(d, n[1]);
    let rep = md(&b, id, "review.md", "report\n").await;
    let review =
        json!({"kind": "record-review", "report": rep, "verdict": "pass", "head": "01".repeat(20)});
    ok(&cmd(&b, id, "qa0", &review).await);
    // R4-9: the assignee moves Code Review on after a pass.
    ok(&cmd(&agent(d, n[0]), id, "qa1", &mv("qa")).await);
}

pub async fn item(c: &Client, id: &str) -> Value {
    ok(&c.get(&format!("/api/items/{id}")).await)
}

pub async fn upload(c: &Client, id: &str, ct: &str, bytes: &[u8]) -> Value {
    let r = c
        .clone()
        .header("content-type", ct)
        .send(
            "POST",
            &format!("/api/items/{id}/uploads"),
            Bytes::copy_from_slice(bytes),
        )
        .await;
    ok(&r)
}

/// `NewAttachment` JSON from a staged upload.
pub fn attachment(name: &str, staged: &Value) -> Value {
    json!({
        "name": name, "media": staged["media"], "size": staged["size"],
        "hash": staged["hash"], "lines": staged["lines"]
    })
}

/// Uploads markdown and returns its `NewAttachment` JSON.
pub async fn md(c: &Client, id: &str, name: &str, body: &str) -> Value {
    let s = upload(c, id, "text/markdown", body.as_bytes()).await;
    attachment(name, &s)
}

/// Id of the attachment named `name` (last version) in an `Applied` or item view.
pub fn attachment_id(v: &Value, name: &str) -> String {
    let view = if v["itemView"].is_object() {
        &v["itemView"]
    } else {
        v
    };
    view["attachments"]
        .as_array()
        .expect("attachments")
        .iter()
        .rev()
        .find(|a| a["name"] == name)
        .and_then(|a| a["id"].as_str())
        .expect("attachment id")
        .to_owned()
}

pub fn kinds(applied: &Value) -> Vec<String> {
    applied["events"]
        .as_array()
        .expect("events")
        .iter()
        .map(|e| e["kind"].as_str().expect("kind").to_owned())
        .collect()
}

pub fn mv(to: &str) -> Value {
    json!({"kind": "move", "to": to, "reason": null, "quote": null, "supersededBy": null, "pr": null})
}

pub fn mv_reason(to: &str, reason: &str) -> Value {
    json!({"kind": "move", "to": to, "reason": reason, "quote": null, "supersededBy": null, "pr": null})
}

/// Error body kind and detail.
pub fn err(r: &Reply, status: u16) -> Value {
    assert_eq!(r.status, status, "{}", text(r));
    r.json()
}

/// One SSE stream on the UI listener, read frame by frame.
pub struct Sse {
    body: hyper::body::Incoming,
    buf: String,
    _send: hyper::client::conn::http1::SendRequest<Empty<Bytes>>,
}

impl Sse {
    /// `GET /api/events` with an optional `Last-Event-ID`.
    pub async fn open(d: &Daemon, session: &str, last: Option<&str>) -> Sse {
        let addr = d.running.as_ref().expect("running").ui_addr;
        let s = tokio::net::TcpStream::connect(addr)
            .await
            .expect("connect ui");
        let (mut send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(s))
            .await
            .expect("handshake");
        tokio::spawn(conn);
        let mut req = hyper::Request::get("/api/events")
            .header("host", addr.to_string())
            .header(
                "cookie",
                format!("pernix_session_{}={session}", addr.port()),
            );
        if let Some(l) = last {
            req = req.header("last-event-id", l);
        }
        let resp = send
            .send_request(req.body(Empty::new()).expect("request"))
            .await
            .expect("send");
        assert_eq!(resp.status(), 200);
        assert_eq!(resp.headers()["content-type"], "text/event-stream");
        Sse {
            body: resp.into_body(),
            buf: String::new(),
            _send: send,
        }
    }

    /// Next frame (without the blank line), `None` on timeout or end of stream.
    pub async fn next(&mut self, wait: Duration) -> Option<String> {
        loop {
            if let Some(i) = self.buf.find("\n\n") {
                let f = self.buf[..i].to_owned();
                self.buf.drain(..i + 2);
                return Some(f);
            }
            let f = tokio::time::timeout(wait, self.body.frame()).await.ok()??;
            let data = f.expect("sse frame").into_data().unwrap_or_default();
            self.buf
                .push_str(std::str::from_utf8(&data).expect("utf-8 frame"));
        }
    }

    /// Next `event: ev` frame's JSON, skipping keepalives and `event: message` frames: pernixd
    /// sends the latter soon after a start, when no test can say (a test wanting it uses `next`).
    pub async fn event(&mut self, wait: Duration) -> Option<(String, Value)> {
        loop {
            let f = self.next(wait).await?;
            if f.starts_with(':') || f.lines().any(|l| l == "event: message") {
                continue;
            }
            return Some(parse_frame(&f));
        }
    }

    /// Every event frame until `wait` passes without one.
    pub async fn drain(&mut self, wait: Duration) -> Vec<(String, Value)> {
        let mut out = Vec::new();
        while let Some(e) = self.event(wait).await {
            out.push(e);
        }
        out
    }
}

/// `(id or event name, data JSON)` of one frame.
pub fn parse_frame(f: &str) -> (String, Value) {
    let mut id = String::new();
    let mut data = Value::Null;
    for line in f.lines() {
        if let Some(v) = line.strip_prefix("id: ") {
            v.clone_into(&mut id);
        } else if let Some(v) = line.strip_prefix("event: ")
            && id.is_empty()
            && v != "ev"
        {
            v.clone_into(&mut id);
        } else if let Some(v) = line.strip_prefix("data: ") {
            data = serde_json::from_str(v).expect("frame json");
        }
    }
    (id, data)
}

pub const SHORT: Duration = Duration::from_millis(400);
/// Failure bound only: a check that passes never waits this long.
pub const LONG: Duration = Duration::from_secs(10);

/// `<root>/**/items/<id>` (the item dir in the data worktree).
pub fn find_dir(root: &std::path::Path, id: &str) -> Option<std::path::PathBuf> {
    for e in std::fs::read_dir(root).ok()? {
        let p = e.ok()?.path();
        if !p.is_dir() || p.file_name().is_some_and(|n| n == ".git") {
            continue;
        }
        if p.file_name().is_some_and(|n| n == id)
            && p.parent()
                .and_then(|x| x.file_name())
                .is_some_and(|n| n == "items")
        {
            return Some(p);
        }
        if let Some(f) = find_dir(&p, id) {
            return Some(f);
        }
    }
    None
}

impl Client {
    pub async fn put_json(&self, path: &str, body: &Value) -> Reply {
        self.clone()
            .header("content-type", "application/json")
            .send("PUT", path, Bytes::from(body.to_string()))
            .await
    }
}

/// In-process `Core` over a scratch clone bound to `alice` with `items` Task items created by
/// `Human`, the first with `edits` more events (P5 alloc/perf world; watch tests). `pre` runs
/// on the open `Core` before the first item.
pub fn store_core(
    s: &super::Scratch,
    items: usize,
    edits: usize,
    pre: impl FnOnce(&mut pernix_engine::Core),
) -> (
    pernix_engine::Core,
    std::sync::Arc<super::TestClock>,
    Vec<pernix_engine::model::ItemId>,
) {
    use std::sync::Arc;

    use pernix_engine::core::RepoState;
    use pernix_engine::model::text::{parse_idem_key, parse_project_key, parse_repo_key};
    use pernix_engine::model::{
        Actor, Channel, Command, CommandKind, CreateItem, ItemType, Status,
    };
    use pernix_engine::pernix_orca::{CliEnv, Timeouts};
    use pernix_engine::roots::Root;
    use pernix_engine::{Clock, Config, Core, Entropy};

    let bare = s.bare("remote.git");
    let main = s.clone(&bare, "main");
    s.ok(&main, &["config", "--local", "pernix.user", "alice"]);
    let clock = Arc::new(super::TestClock::new());
    let data = s.root.join("data");
    std::fs::create_dir_all(&data).expect("data dir");
    let cfg = Config {
        data: DataDir(data),
        cap: 2,
        git: s.git_env(),
        orca: pernix_orca::Config {
            user_data_dir: Some(s.root.join("no-orca")),
            orca_cli: None,
            cli_env: CliEnv(Box::new([])),
            timeouts: Timeouts::default(),
        },
        orca_install_dir: None,
        clock: Arc::clone(&clock) as Arc<dyn Clock>,
        entropy: Arc::new(super::SeqEntropy::new(0x5eed)) as Arc<dyn Entropy>,
        github: Arc::new(pernix_engine::ci::testing::Scripted::default()),
    };
    let root = Root {
        orca_id: REPO.into(),
        name: "".into(),
        path: main,
        folder: false,
        remote: None,
    };
    let mut core = Core::open(cfg, &[root], 7);
    if core.slots()[0].state == RepoState::NeedsLogin {
        core.bind_login(REPO, "alice", None).expect("bind login");
    }
    // First fetch inline, as `pernix-net` would (fetch-off-core-lock).
    let now = core.cfg().clock.now();
    for (job, key) in core.first_jobs() {
        core.fold_first(&key, job.run(), now);
    }
    pre(&mut core);
    let html: Arc<str> = Arc::from("<p>x</p>");
    let mut render = move |_: &str, _| Arc::clone(&html);
    let mut out = Vec::new();
    let mut ids = Vec::with_capacity(items);
    for i in 0..items {
        let c = CreateItem {
            priority: None,
            size: None,
            category: None,
            ty: ItemType::Task,
            status: Status::Draft,
            title: format!("Item {i}: board fixture").into(),
            description: "lorem ipsum dolor sit amet ".repeat(5 + i % 40).into(),
            project: parse_project_key("proj").expect("project"),
            repo: parse_repo_key(REPO).expect("repo"),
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
            needs_qa: None,
        };
        let key = parse_idem_key(&format!("c{i}")).expect("key");
        ids.push(
            core.create(c, key, &Actor::Human, Channel::Ui, &mut render, &mut out)
                .expect("create"),
        );
        clock.advance(1);
    }
    for k in 0..edits {
        let cmd = Command {
            key: parse_idem_key(&format!("t{k}")).expect("key"),
            kind: CommandKind::EditTitle {
                title: format!("Title {k:04}").into(),
            },
        };
        core.command(
            ids[0],
            cmd,
            &Actor::Human,
            Channel::Ui,
            &mut render,
            &mut out,
        )
        .expect("edit title");
        clock.advance(1);
    }
    (core, clock, ids)
}
