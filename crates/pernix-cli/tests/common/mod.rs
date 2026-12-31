//! CLI test harness (design "Testing Strategy", DC8): the P5 daemon `support` reused in place,
//! `fake-tool` copies as the only programs on `PATH`, and `pernix` run with a cleared env.
#![allow(dead_code)] // each test binary uses a subset

#[path = "../../../pernix-daemon/tests/support/mod.rs"]
pub mod support;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pernix_api::peer::ProcInfo;
use support::Daemon;

/// Copies the built `fake-tool` (ancestor scan of the test exe, like `fake_orca`) into `dir` once
/// per persona (`gh`, `git`, `open`, `xdg-open`, `rundll32`; `.exe` on Windows).
pub fn fakes(dir: &Path, personas: &[&str]) {
    let exe = std::env::current_exe().expect("test exe");
    let name = format!("fake-tool{}", std::env::consts::EXE_SUFFIX);
    let built = exe
        .ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect("fake-tool not built: run `cargo test --workspace`");
    std::fs::create_dir_all(dir).expect("fakes dir");
    for p in personas {
        let to = dir.join(format!("{p}{}", std::env::consts::EXE_SUFFIX));
        support::exe::link_exe(&built, &to).expect("link fake-tool");
    }
}

/// The text opencode loads for role `pernix-<role>`: its built file, after the frontmatter.
pub fn role_text(role: &str) -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../pernix/opencode/agents/pernix-{role}.md"));
    let text = std::fs::read_to_string(file).expect("built role file");
    let (_, body) = text.split_once("\n---\n").expect("frontmatter");
    body.to_owned()
}

/// The `PATH` every spawned `pernix` gets: the fakes dir only.
pub fn harness_path(fakes: &Path) -> std::ffi::OsString {
    fakes.as_os_str().to_owned()
}

/// Runs `pernix --data-dir <d.data> <args>` with `env_clear()`, scratch `HOME`/`USERPROFILE`,
/// `PATH` = `fakes` only, plus `extra_env`. Asserts the CLI token is in neither stdout nor stderr.
pub fn pernix(d: &Daemon, fakes: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    pernix_stdin(d, fakes, args, extra_env, b"")
}

/// [`pernix`] with `stdin` piped in.
pub fn pernix_stdin(
    d: &Daemon,
    fakes: &Path,
    args: &[&str],
    extra_env: &[(&str, &str)],
    stdin: &[u8],
) -> Output {
    let home: PathBuf = d.scratch.root.join("home");
    let out = run_pernix(&d.data, &home, fakes, args, extra_env, stdin);
    let token = std::fs::read_to_string(d.data.join("cli.token"));
    // Daemon-backed runs always check for a leak; only a never-started daemon has no token.
    assert!(
        d.running.is_none() || token.is_ok(),
        "no cli.token for daemon-backed pernix {args:?}"
    );
    if let Ok(token) = token {
        let token = token.trim();
        assert!(!token.is_empty(), "empty cli.token");
        for (name, bytes) in [("stdout", &out.stdout), ("stderr", &out.stderr)] {
            assert!(
                !String::from_utf8_lossy(bytes).contains(token),
                "CLI token leaked on {name} of pernix {args:?}"
            );
        }
    }
    out
}

/// `pernix --data-dir <data> <args>` for any data dir (stub listeners included), cleared env.
/// A parent-side deadline kills a hung child.
pub fn run_pernix(
    data: &Path,
    home: &Path,
    fakes: &Path,
    args: &[&str],
    extra_env: &[(&str, &str)],
    stdin: &[u8],
) -> Output {
    std::fs::create_dir_all(home).expect("scratch HOME");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pernix"));
    cmd.arg("--data-dir")
        .arg(data)
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("PATH", harness_path(fakes));
    // One spawn at a time: macOS marks a new pipe close-on-exec in a second step, so a spawn in
    // between leaks its write end into the other child, and the drain below waits for that child.
    static SPAWN: Mutex<()> = Mutex::new(());
    let spawning = SPAWN.lock();
    let mut child = cmd
        .envs(extra_env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn pernix");
    drop(spawning);
    let mut input = child.stdin.take().expect("stdin");
    let _ = input.write_all(stdin); // the child may exit without reading
    drop(input);
    let so = drain(child.stdout.take());
    let se = drain(child.stderr.take());
    let deadline = Instant::now() + DEADLINE;
    let status = loop {
        if let Some(s) = child.try_wait().expect("wait pernix") {
            break s;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("pernix {args:?} hung past {DEADLINE:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    Output {
        status,
        stdout: so.join().expect("stdout"),
        stderr: se.join().expect("stderr"),
    }
}

fn drain<R: Read + Send + 'static>(p: Option<R>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(mut p) = p {
            let _ = p.read_to_end(&mut b);
        }
        b
    })
}

/// Parent-side kill deadline of every `pernix` child (its own `--timeout` default is 30 s).
pub const DEADLINE: Duration = Duration::from_secs(90);

/// Lines of `<fakes>/calls.jsonl`, empty when nothing ran.
pub fn calls(fakes: &Path) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(fakes.join("calls.jsonl")).unwrap_or_default();
    support::complete_lines(&text)
        .lines()
        .map(|l| serde_json::from_str(l).expect("calls.jsonl line"))
        .collect()
}

/// The fake may still be writing its line while a test polls `calls.jsonl`.
#[test]
fn calls_skips_incomplete_trailing_line() {
    let s = support::Scratch::new("calls-partial");
    std::fs::write(s.root.join("calls.jsonl"), "{\"a\":1}\n{\"args\"").unwrap();
    assert_eq!(calls(&s.root), vec![serde_json::json!({"a": 1})]);
    std::fs::write(s.root.join("calls.jsonl"), "{\"a\":1}\n{\"args\"\n").unwrap();
    let bad = std::panic::catch_unwind(|| calls(&s.root));
    assert!(bad.is_err(), "a malformed complete line still fails");
}

// ---- CLI world (P6 task 7 tests) ----

/// Claim env of fake terminal `n` of `support::world::orca_world`, plus agent and model (D7).
pub fn claim_env(n: &str) -> Vec<(&'static str, String)> {
    vec![
        ("ORCA_TERMINAL_HANDLE", support::world::handle(n)),
        ("ORCA_PANE_KEY", format!("tab-{n}:leaf-{n}")),
        ("ORCA_WORKTREE_ID", format!("wt-{n}")),
        ("PERNIX_AGENT", "claude".into()),
        ("PERNIX_MODEL", "opus-5".into()),
    ]
}

pub fn env_ref<'a>(v: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    v.iter().map(|(k, x)| (*k, x.as_str())).collect()
}

/// Started daemon over one repo `r1` bound to `alice` with fake terminals `terms`; claim-less
/// CLI callers are `Human` (`outside_peer`). Returns the daemon and an empty fakes dir.
pub fn world(tag: &str, terms: &[&str]) -> (Daemon, PathBuf) {
    world_with(tag, terms, |_| {})
}

pub fn world_with(tag: &str, terms: &[&str], prep: impl FnOnce(&Daemon)) -> (Daemon, PathBuf) {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    support::world::one_repo(&d, "alice", terms);
    prep(&d);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes dir");
    wait_repo(&d, &fakes, support::world::REPO);
    (d, fakes)
}

/// A global expert, added over the web listener: the CLI adds only project experts (expert-projects
/// R10.8). Mints a UI session on the CLI listener, as the web does, then posts `add-expert` with
/// `key`; `extra` adds fields to the body (`reason`, `agent`). Returns its id.
pub fn web_add_global(
    d: &Daemon,
    key: &str,
    name: &str,
    about: &str,
    persona: &str,
    extra: &serde_json::Value,
) -> String {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let minted = rt.block_on(
        d.cli()
            .post_json("/api/session/token", &serde_json::json!({})),
    );
    assert_eq!(
        minted.status,
        200,
        "{}",
        String::from_utf8_lossy(&minted.body)
    );
    let url = minted.json()["url"].as_str().expect("url").to_owned();
    let token = url.rsplit("#t=").next().expect("token").to_owned();
    let session = rt.block_on(
        d.ui()
            .post_json("/api/session", &serde_json::json!({"token": token})),
    );
    assert_eq!(
        session.status,
        204,
        "{}",
        String::from_utf8_lossy(&session.body)
    );
    let set = session.headers["set-cookie"].to_str().expect("cookie");
    let cookie = set.split("; ").next().expect("cookie").to_owned();
    let mut body = serde_json::json!({"kind": "add-expert", "name": name, "description": about,
        "instructions": persona, "git": true});
    for (k, v) in extra.as_object().expect("extra fields") {
        body[k] = v.clone();
    }
    let r = rt.block_on(
        d.ui()
            .header("cookie", &cookie)
            .header("idempotency-key", key)
            .post_json("/api/experts/commands", &body),
    );
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    r.json()["id"].as_str().expect("id").to_owned()
}

/// Waits until `--json system` lists repo `id`. Start falls back to `<data>/repos` when Orca's
/// first repos read misses `REPOS_WAIT`, so the repo can arrive after `start` returns.
pub fn wait_repo(d: &Daemon, fakes: &Path, id: &str) {
    let t0 = Instant::now();
    loop {
        let out = expect(d, fakes, &[], &["--json", "system"], 0);
        let v: serde_json::Value = serde_json::from_str(&out).expect("system json");
        if v["repos"]
            .as_array()
            .is_some_and(|rs| rs.iter().any(|r| r["repo"] == id))
        {
            return;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(20),
            "repo {id} not listed: {v}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Runs `pernix`, asserts exit `code`, returns stdout as text.
pub fn expect(d: &Daemon, fakes: &Path, env: &[(&str, &str)], args: &[&str], code: i32) -> String {
    let o = pernix(d, fakes, args, env);
    assert_eq!(
        o.status.code(),
        Some(code),
        "pernix {args:?}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).expect("utf-8 stdout")
}

/// `pernix --json <args>` until it succeeds, retrying only while the repo's first fetch is
/// pending (fetch-off-core-lock R3.2: such writes fail at once with that reason) or a
/// `repo sync` still opens it (it_432d0be173).
pub fn expect_fetched(d: &Daemon, fakes: &Path, args: &[&str]) {
    let args = [&["--json"][..], args].concat();
    let t0 = Instant::now();
    loop {
        let o = pernix(d, fakes, &args, &[]);
        if o.status.success() {
            return;
        }
        let err = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(
            ["first fetch pending", "cannot be read"]
                .iter()
                .any(|w| err.contains(w))
                && t0.elapsed() < Duration::from_secs(20),
            "pernix {args:?}: {err}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `--json` output decoded into `T` and re-encoded: equal bytes (R14.2).
#[macro_export]
macro_rules! roundtrip {
    ($ty:ty, $out:expr) => {{
        let text: &str = &$out;
        let body = text.strip_suffix('\n').expect("--json ends with LF");
        let v: serde_json::Value = serde_json::from_str(body).expect("json body");
        let typed = <$ty as serde::Deserialize>::deserialize(&v).expect(stringify!($ty));
        assert_eq!(
            serde_json::to_string(&typed).expect("encode"),
            body,
            "{} round trip",
            stringify!($ty)
        );
        v
    }};
}

pub fn agents_until(d: &Daemon, fakes: &Path, mode: &str) -> serde_json::Value {
    let t0 = Instant::now();
    loop {
        let out = expect(d, fakes, &[], &["--json", "agents"], 0);
        let v: serde_json::Value = serde_json::from_str(&out).expect("json");
        if v["source"] == mode || t0.elapsed() > Duration::from_secs(10) {
            return v;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn refuse_catalog(d: &Daemon) {
    d.fake.script(
        pernix_orca::Method::ModelCatalog,
        pernix_orca::fake::Script::Error {
            code: "fake_capability_denied".into(),
            message: "savedOnly is not supported by this host".into(),
        },
    );
}

pub fn refused_reason(agent: &str) -> String {
    format!(
        "catalog refused by Orca for {agent}: fake_capability_denied savedOnly is not supported by this host"
    )
}

// ---- watch (P7 task 5) ----

/// A running `pernix watch` child: stdout lines arrive on a channel, stderr is kept.
pub struct Watcher {
    pub child: std::process::Child,
    lines: std::sync::mpsc::Receiver<String>,
    err: Option<std::thread::JoinHandle<Vec<u8>>>,
    /// stderr once joined: every [`Watcher::stderr`] call returns it.
    err_text: String,
}

impl Watcher {
    /// `pernix --data-dir <d.data> watch <args>`, cleared env as [`run_pernix`].
    pub fn spawn(d: &Daemon, fakes: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Watcher {
        Watcher::spawn_at(
            &d.data,
            &d.scratch.root.join("home"),
            fakes,
            args,
            extra_env,
        )
    }

    pub fn spawn_at(
        data: &Path,
        home: &Path,
        fakes: &Path,
        args: &[&str],
        extra_env: &[(&str, &str)],
    ) -> Watcher {
        std::fs::create_dir_all(home).expect("scratch HOME");
        let mut child = Command::new(env!("CARGO_BIN_EXE_pernix"))
            .arg("--data-dir")
            .arg(data)
            .arg("watch")
            .args(args)
            .env_clear()
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("PATH", harness_path(fakes))
            .envs(extra_env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn pernix watch");
        let (tx, lines) = std::sync::mpsc::channel();
        let out = child.stdout.take().expect("stdout");
        std::thread::spawn(move || {
            use std::io::BufRead;
            for l in std::io::BufReader::new(out).lines() {
                let Ok(l) = l else { return };
                if tx.send(l).is_err() {
                    return;
                }
            }
        });
        let err = Some(drain(child.stderr.take()));
        Watcher {
            child,
            lines,
            err,
            err_text: String::new(),
        }
    }

    /// Next stdout line within `wait`.
    pub fn line(&self, wait: Duration) -> Option<String> {
        self.lines.recv_timeout(wait).ok()
    }

    /// Next line or a panic naming `what`.
    pub fn expect(&self, what: &str) -> String {
        self.line(Duration::from_secs(20))
            .unwrap_or_else(|| panic!("no watch line: {what}"))
    }

    /// Lines until `quiet` passes without one.
    pub fn quiet(&self, quiet: Duration) -> Vec<String> {
        let mut v = Vec::new();
        while let Some(l) = self.line(quiet) {
            v.push(l);
        }
        v
    }

    /// Sends `sig` (unix) and waits for the exit; Windows: kill.
    pub fn signal(&mut self, sig: i32) -> std::process::ExitStatus {
        #[cfg(unix)]
        {
            let pid = i32::try_from(self.child.id()).expect("pid");
            // SAFETY: plain kill(2) on our own child's pid.
            #[allow(unsafe_code)]
            unsafe {
                libc::kill(pid, sig);
            }
        }
        #[cfg(not(unix))]
        {
            let _ = sig;
            let _ = self.child.kill();
        }
        self.wait()
    }

    /// Waits for the exit (parent-side deadline).
    pub fn wait(&mut self) -> std::process::ExitStatus {
        let deadline = Instant::now() + DEADLINE;
        loop {
            if let Some(s) = self.child.try_wait().expect("wait watch") {
                return s;
            }
            assert!(Instant::now() < deadline, "pernix watch hung");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// stderr after the exit; the same text on every call.
    pub fn stderr(&mut self) -> String {
        if let Some(t) = self.err.take() {
            self.err_text = String::from_utf8_lossy(&t.join().expect("stderr")).into_owned();
        }
        self.err_text.clone()
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ---- start flow (assignee-start task 9) ----

/// Foreman terminal of [`start_world`] (root coordinator of a run).
pub const FM: &str = "00";
/// Worker terminal of [`start_world`]: the receipt's `terminal`, in worktree `/wt/one`.
pub const WORKER: &str = "01";
pub const WORKTREE: &str = "/wt/one";

/// Started [`world`]-like daemon for the start flow: foreman `00`, worker terminal `01` in Orca
/// worktree `r1::/wt/one`. Returns the daemon, the fakes dir (no `orca` on `PATH`), the
/// fake `orca` (own dir and log, apart from the daemon's reader fake) and the repo path.
pub fn start_world(tag: &str) -> (Daemon, PathBuf, PathBuf, PathBuf) {
    start_world_with(tag, |_, _| {})
}

/// [`start_world`] with `prep(daemon, repo)` run on the Orca fixtures before the daemon starts.
pub fn start_world_with(
    tag: &str,
    prep: impl FnOnce(&Daemon, &Path),
) -> (Daemon, PathBuf, PathBuf, PathBuf) {
    start_world_procs(tag, support::outside_peer(), prep)
}

/// [`start_world_with`] with the process table `procs` of the CLI callers.
pub fn start_world_procs(
    tag: &str,
    procs: Arc<dyn ProcInfo + Send + Sync>,
    prep: impl FnOnce(&Daemon, &Path),
) -> (Daemon, PathBuf, PathBuf, PathBuf) {
    use serde_json::json;
    let mut d = Daemon::new(tag);
    d.procs = Some(procs);
    let main = support::world::one_repo(&d, "alice", &[FM, WORKER]);
    let path = d.fixtures.join("terminal.list.json");
    let mut t: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).expect("terminals")).expect("json");
    for row in t["terminals"].as_array_mut().expect("rows") {
        if row["handle"] == support::world::handle(WORKER).as_str() {
            row["worktreeId"] = json!(format!("r1::{WORKTREE}"));
        }
    }
    std::fs::write(&path, t.to_string()).expect("terminals");
    let mut runs = support::world::fixture("orchestration.runList.json");
    runs["runs"][0]["coordinator_handle"] = json!(support::world::handle(FM));
    std::fs::write(
        d.fixtures.join("orchestration.runList.json"),
        runs.to_string(),
    )
    .expect("runs");
    prep(&d, &main);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes dir");
    std::fs::create_dir_all(d.scratch.root.join("tmp")).expect("tmp dir");
    wait_repo(&d, &fakes, support::world::REPO);
    let orca = support::fake_orca(&d.scratch.root.join("worker"));
    (d, fakes, orca, main)
}

/// Foreman claim env, `TMPDIR` in scratch, and `PERNIX_TEST_ORCA` when `orca` is given.
pub fn fm_env(d: &Daemon, orca: Option<&Path>) -> Vec<(&'static str, String)> {
    let mut e = claim_env(FM);
    let tmp = d.scratch.root.join("tmp");
    e.push(("TMPDIR", tmp.to_str().expect("utf-8").to_owned()));
    e.push(("TMP", tmp.to_str().expect("utf-8").to_owned())); // Windows `temp_dir()`
    if let Some(o) = orca {
        e.push(("PERNIX_TEST_ORCA", o.to_str().expect("utf-8").to_owned()));
    }
    e
}

/// Committed synthetic `worker-start` receipt (`tests/fixtures/orca/worker-start`).
pub fn receipt_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/orca/worker-start")
        .join(name)
}

/// The `worker-start` argv (D2) the CLI sends for a planned Spike `id` titled `title`
/// (claude, opus-5.5, effort high, caller `00` outside the item's repo: `new-top-level`).
pub fn worker_argv(id: &str, title: &str, repo: &Path, n: u32) -> String {
    worker_argv_with(id, title, repo, n, Some("opus-5.5"), Some("high"))
}

pub fn worker_argv_with(
    id: &str,
    title: &str,
    repo: &Path,
    n: u32,
    model: Option<&str>,
    effort: Option<&str>,
) -> String {
    let model = model.map(|m| format!(" --model {m}")).unwrap_or_default();
    let effort = effort.map(|e| format!(" --effort {e}")).unwrap_or_default();
    format!(
        "orchestration worker-start --spec-file @SPEC --agent claude{model}{effort} \
         --worktree new-top-level --repo path:{} --name {id}-{n} \
         --task-title {id} {title} --from {} --timeout-ms 120000 --json",
        repo.display(),
        support::world::handle(FM)
    )
}

/// Replaces the fake `orca` rules: `argv` answers `fixture` with `code`, plus `extra` lines.
pub fn orca_rule(orca: &Path, argv: &str, fixture: &Path, code: u8, extra: &str) {
    let dir = orca.parent().expect("orca dir");
    let cfg = format!("{extra}{argv}\t{}\t{code}\n", fixture.display());
    std::fs::write(dir.join("fake-orca.cfg"), cfg).expect("fake-orca.cfg");
}

/// `worker-start` lines of the fake `orca` log: `(argv, env names, rest)`.
pub fn orca_starts(orca: &Path) -> Vec<(String, String, String)> {
    let log = orca.parent().expect("orca dir").join("fake-orca.log");
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("orchestration worker-start"))
        .map(|l| {
            let mut p = l.splitn(3, '\t');
            let mut f = || p.next().unwrap_or_default().to_owned();
            (f(), f(), f())
        })
        .collect()
}

/// Human creates a Planned Spike (claude, opus-5.5, effort high); returns its id. A Spike starts
/// without a role: one `worker-start`.
pub fn planned(d: &Daemon, fakes: &Path, title: &str) -> String {
    planned_with(d, fakes, title, "opus-5.5", "high")
}

pub fn planned_with(d: &Daemon, fakes: &Path, title: &str, model: &str, effort: &str) -> String {
    planned_as(d, fakes, "spike", title, "claude", model, effort)
}

/// Human creates a Planned item of type `ty`; returns its id.
pub fn planned_as(
    d: &Daemon,
    fakes: &Path,
    ty: &str,
    title: &str,
    agent: &str,
    model: &str,
    effort: &str,
) -> String {
    planned_in(d, fakes, ty, title, agent, model, effort, "proj")
}

/// `planned_as` in project `project`.
#[allow(clippy::too_many_arguments, dead_code)]
pub fn planned_in(
    d: &Daemon,
    fakes: &Path,
    ty: &str,
    title: &str,
    agent: &str,
    model: &str,
    effort: &str,
    project: &str,
) -> String {
    let desc = d.scratch.root.join("desc.md");
    std::fs::write(&desc, "Do the work.\n").expect("description");
    let mut args = vec![
        "--json",
        "item",
        "create",
        "--type",
        ty,
        "--title",
        title,
        "--project",
        project,
        "--repo",
        "r1",
        "--status",
        "planned",
        "--agent",
        agent,
        "--model",
        model,
        "--effort",
        effort,
        "--description-file",
        desc.to_str().expect("utf-8"),
    ];
    if ty == "task" {
        args.extend(["--qa", "yes"]);
    }
    let out = expect(d, fakes, &[], &args, 0);
    let v: serde_json::Value = serde_json::from_str(&out).expect("json");
    v["item"].as_str().expect("item id").to_owned()
}

/// `GET /api/items/{id}` through `pernix item show --json`.
pub fn show(d: &Daemon, fakes: &Path, id: &str) -> serde_json::Value {
    serde_json::from_str(&expect(d, fakes, &[], &["--json", "item", "show", id], 0)).expect("json")
}

/// `pernix-start-*` prompt files left in the scratch `TMPDIR`.
pub fn prompt_files(d: &Daemon) -> Vec<String> {
    std::fs::read_dir(d.scratch.root.join("tmp"))
        .expect("tmp dir")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("pernix-start-"))
        .collect()
}

// ---- spec engine (spec-engine task 6) ----

/// Doc order 2, 1, 3; topo order 1, 2, 3. Coord 3 has `Verify: none`, coord 2 isolates.
pub const SPEC_TASKS: &str = "# Tasks\n\n\
- [ ] 2 Second\n  - Deps: 1\n  - Files: b.rs\n  - Isolation: worktree\n  Do b.\n\
- [ ] 1 First\n  - Files: a.rs\n  Do a.\n\
- [ ] 3 Third\n  - Deps: 1\n  - Verify: none\n  - Files: c.rs\n  Do c.\n";

/// A test-cases doc of the R7.1 grammar: cases `TC1` and `TC2`.
pub const TEST_CASES: &str =
    "# Test cases\n\n### TC1 First flow\nCovers: R1.1\n\n### TC2 Second flow\nCovers: R1.2\n";

/// Uploads `text` as `doc` of `id`, submits and approves it (human).
pub fn spec_doc(d: &Daemon, fakes: &Path, id: &str, doc: &str, text: &str) {
    let f = d.scratch.root.join(format!("{doc}.md"));
    std::fs::write(&f, text).expect("doc file");
    let f = f.to_str().expect("utf-8");
    expect(d, fakes, &[], &["doc", "upload", id, doc, f], 0);
    expect(d, fakes, &[], &["doc", "submit", id, doc], 0);
    expect(d, fakes, &[], &["doc", "approve", id, doc], 0);
}

/// A Spec item of [`start_world`] In Progress, assigned to worker `01`, every doc approved,
/// Tasks = `tasks`; the foreman ([`fm_env`]) runs `pernix spec` on it. Returns its id.
pub fn spec_item(d: &Daemon, fakes: &Path, tasks: &str) -> String {
    let desc = d.scratch.root.join("desc.md");
    std::fs::write(&desc, "Spec body.\n").expect("description");
    let out = expect(
        d,
        fakes,
        &[],
        &[
            "--json",
            "item",
            "create",
            "--type",
            "spec",
            "--title",
            "Spec item",
            "--project",
            "proj",
            "--repo",
            "r1",
            "--status",
            "planned",
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
            "--effort",
            "high",
            "--description-file",
            desc.to_str().expect("utf-8"),
        ],
        0,
    );
    let v: serde_json::Value = serde_json::from_str(&out).expect("json");
    let id = v["item"].as_str().expect("item id").to_owned();
    let w = support::world::handle(WORKER);
    let fm = fm_env(d, None);
    expect(
        d,
        fakes,
        &env_ref(&fm),
        &[
            "item",
            "start",
            &id,
            "--dispatch",
            "ctx_000000000001",
            "--task",
            "task_000000000001",
            "--worktree",
            WORKTREE,
            "--handle",
            &w,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
        0,
    );
    spec_doc(d, fakes, &id, "requirements", "# R\n");
    spec_doc(d, fakes, &id, "design", "# D\n");
    spec_doc(d, fakes, &id, "test-cases", TEST_CASES);
    spec_doc(d, fakes, &id, "tasks", tasks);
    expect(
        d,
        fakes,
        &[],
        &["item", "move", &id, "--to", "in-progress"],
        0,
    );
    id
}

/// Committed synthetic DAG fixture (`pernix-orca/tests/fixtures/dag`).
pub fn dag_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pernix-orca/tests/fixtures/dag")
        .join(name)
}

/// `task-create` rule key with `deps` task ids.
pub fn create_key(deps: &[&str]) -> String {
    if deps.is_empty() {
        return "orchestration task-create --spec-file @SPEC --json".into();
    }
    let ids: Vec<String> = deps.iter().map(|d| format!("\"{d}\"")).collect();
    format!(
        "orchestration task-create --spec-file @SPEC --deps [{}] --json",
        ids.join(",")
    )
}

/// `task-update --status blocked` rule key.
pub fn block_key(task: &str) -> String {
    format!("orchestration task-update --id {task} --status blocked --json")
}

pub const LIST_KEY: &str = "orchestration task-list --json";

/// Writes `fake-orca.cfg` beside the fake `orca` and clears its call counters.
pub fn orca_cfg(orca: &Path, cfg: &str) {
    let dir = orca.parent().expect("orca dir");
    let _ = std::fs::remove_file(dir.join("fake-orca.seq"));
    std::fs::write(dir.join("fake-orca.cfg"), cfg).expect("fake-orca.cfg");
}

/// Holds the first fake `orca` call from now on, until dropped (a panic drops it too).
struct Hold(PathBuf);

impl Hold {
    fn new(orca: &Path) -> Hold {
        let file = orca.with_file_name("fake-orca.hold");
        std::fs::write(&file, "").expect("fake-orca.hold");
        Hold(file)
    }

    /// A call is waiting.
    fn taken(&self) -> bool {
        self.0.with_extension("held").exists()
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_file(self.0.with_extension("held"));
    }
}

/// Polls `f`; panics with `what` after 60 s.
pub fn until(what: &str, mut f: impl FnMut() -> bool) {
    let t0 = Instant::now();
    while !f() {
        assert!(t0.elapsed() < Duration::from_secs(60), "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Runs `second` while `first` waits in its first fake `orca` call; returns both results.
pub fn while_orca_call_held<A: Send, B>(
    orca: &Path,
    first: impl FnOnce() -> A + Send,
    second: impl FnOnce() -> B,
) -> (A, B) {
    let hold = Hold::new(orca);
    std::thread::scope(|s| {
        let h = s.spawn(first);
        until("the first command's orca call", || {
            assert!(
                !h.is_finished(),
                "the first command ended without an orca call"
            );
            hold.taken()
        });
        let b = second();
        drop(hold);
        (h.join().unwrap(), b)
    })
}

/// Runs both at once; the first to call the fake `orca` waits there until the other has ended.
pub fn race<A: Send>(
    orca: &Path,
    one: impl FnOnce() -> A + Send,
    two: impl FnOnce() -> A + Send,
) -> (A, A) {
    let hold = Hold::new(orca);
    std::thread::scope(|s| {
        let (one, two) = (s.spawn(one), s.spawn(two));
        until("one of two commands ended", || {
            one.is_finished() || two.is_finished()
        });
        drop(hold);
        (one.join().unwrap(), two.join().unwrap())
    })
}

/// `<key>\t<fixture>\t<code>` cfg line.
pub fn rule(key: &str, fixture: &Path, code: u8) -> String {
    format!("{key}\t{}\t{code}\n", fixture.display())
}

/// `seq <key>\t<f1>,<f2>…\t0` cfg line.
pub fn seq(key: &str, fixtures: &[PathBuf]) -> String {
    let list: Vec<String> = fixtures.iter().map(|f| f.display().to_string()).collect();
    format!("seq {key}\t{}\t0\n", list.join(","))
}

/// A `task-list` fixture in the scratch dir: `(task, status)` rows.
pub fn task_list(d: &Daemon, name: &str, rows: &[(&str, &str)]) -> PathBuf {
    let tasks: Vec<serde_json::Value> = rows
        .iter()
        .map(|(id, st)| serde_json::json!({"id": id, "status": st}))
        .collect();
    let p = d.scratch.root.join(name);
    std::fs::write(
        &p,
        serde_json::json!({"ok": true, "result": {"tasks": tasks}}).to_string(),
    )
    .expect("task-list fixture");
    p
}

/// argv (spec file path replaced by `@SPEC`) of every fake `orca` call so far.
pub fn orca_calls(orca: &Path) -> Vec<String> {
    let log = orca.parent().expect("orca dir").join("fake-orca.log");
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|l| {
            let argv = l.split('\t').next().unwrap_or_default();
            let words: Vec<&str> = argv.split(' ').collect();
            let at = words
                .iter()
                .position(|w| *w == "--spec-file")
                .map(|i| i + 1);
            words
                .iter()
                .enumerate()
                .map(|(i, w)| if Some(i) == at { "@SPEC" } else { w })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

/// The `n`-th spec file (1-based) the fake `orca` received.
pub fn orca_spec(orca: &Path, n: usize) -> String {
    std::fs::read_to_string(
        orca.parent()
            .expect("orca dir")
            .join(format!("fake-orca.spec.{n}")),
    )
    .expect("spec copy")
}

/// `pernix-spec-*` files left in the scratch `TMPDIR`.
pub fn spec_files(d: &Daemon) -> Vec<String> {
    std::fs::read_dir(d.scratch.root.join("tmp"))
        .expect("tmp dir")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("pernix-spec-"))
        .collect()
}

/// `pernix <args>` as the foreman with the fake `orca`: `(code, stdout, stderr)`.
pub fn fm_run(d: &Daemon, fakes: &Path, orca: &Path, args: &[&str]) -> (i32, String, String) {
    let env = fm_env(d, Some(orca));
    let o = pernix(d, fakes, args, &env_ref(&env));
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// The standard rules for a first materialize of [`SPEC_TASKS`]: 1 -> 101, 2 -> 102, 3 -> 103.
pub fn first_creates() -> String {
    let t1 = "task_000000000101";
    seq(&create_key(&[]), &[dag_fixture("task-create-1.json")])
        + &seq(
            &create_key(&[t1]),
            &[
                dag_fixture("task-create-2.json"),
                dag_fixture("task-create-3.json"),
            ],
        )
}

/// Ruling (a): appends to item `id` an LWW loss whose losing `state.json` names task `lost`
/// where the current one names `task`, with the daemon stopped, then restarts it.
pub fn lww_lose(d: &mut Daemon, fakes: &Path, main: &Path, id: &str, task: &str, lost: &str) {
    struct Push;
    impl pernix_store::PushPolicy for Push {
        fn allows(&self, _r: &pernix_store::RemoteInfo<'_>) -> bool {
            false
        }
    }
    let v: serde_json::Value =
        serde_json::from_str(&expect(d, fakes, &[], &["--json", "item", "path", id], 0))
            .expect("json");
    let dir = PathBuf::from(v["path"].as_str().expect("path"));
    let state = std::fs::read_to_string(dir.join("state.json")).expect("state.json");
    let loser = state.replace(task, lost);
    assert_ne!(loser, state, "{task} not in state.json");
    d.stop();
    {
        let o = pernix_store::RepoOpts {
            path: main,
            login: Some("alice"),
            own_logins: &[],
            policy: &Push,
            git: d.scratch.git_env(),
            crash_at: None,
        };
        let now = pernix_model::Millis(2_000_000_000_000);
        let (mut r, _) = pernix_store::Repo::open(&o, now).expect("open repo");
        let item = pernix_model::ItemId::parse(id).expect("item id");
        let mut it = r.load(item).expect("load");
        let loss = pernix_model::LwwLoss {
            won_at: pernix_model::Millis(2),
            lost_at: pernix_model::Millis(1),
            item_md: "".into(),
            state: loser.into(),
            fields: None,
            won_on: None,
            lost_on: None,
        };
        it.history.append(
            now,
            pernix_model::ActorRef::System,
            pernix_model::Channel::System,
            pernix_model::text::parse_idem_key("lww1").expect("key"),
            0,
            pernix_model::Op::Lww(Box::new(loss)),
        );
        r.save(&it, now).expect("save");
    }
    d.start();
    wait_repo(d, fakes, support::world::REPO);
}

/// Claim env of the assignee, worker terminal `01` in worktree `r1::/wt/one`, with the fake `orca`.
pub fn as_env(d: &Daemon, orca: &Path) -> Vec<(&'static str, String)> {
    let mut e = claim_env(WORKER);
    for (k, v) in &mut e {
        if *k == "ORCA_WORKTREE_ID" {
            *v = format!("r1::{WORKTREE}");
        }
    }
    let tmp = d.scratch.root.join("tmp");
    e.push(("TMPDIR", tmp.to_str().expect("utf-8").to_owned()));
    e.push(("TMP", tmp.to_str().expect("utf-8").to_owned())); // Windows `temp_dir()`
    e.push(("PERNIX_TEST_ORCA", orca.to_str().expect("utf-8").to_owned()));
    e
}

/// A [`spec_item`] of [`SPEC_TASKS`] materialized as the foreman (1 -> 101, 2 -> 102,
/// 3 -> 103), the fake `orca` log cleared: `(daemon, fakes, orca, repo, id)`.
pub fn materialized(tag: &str) -> (Daemon, PathBuf, PathBuf, PathBuf, String) {
    let (d, fakes, orca, main) = start_world(tag);
    let id = spec_item(&d, &fakes, SPEC_TASKS);
    orca_cfg(&orca, &first_creates());
    let (code, out, err) = fm_run(&d, &fakes, &orca, &["spec", "materialize", &id]);
    assert_eq!(code, 0, "{out}{err}");
    let _ = std::fs::remove_file(orca.parent().expect("orca dir").join("fake-orca.log"));
    (d, fakes, orca, main, id)
}

/// A synthetic `task-create` receipt for `task` in the scratch dir.
pub fn receipt(d: &Daemon, task: &str) -> PathBuf {
    let p = d.scratch.root.join(format!("{task}.json"));
    std::fs::write(
        &p,
        format!(r#"{{"ok":true,"result":{{"taskId":"{task}"}}}}"#),
    )
    .expect("receipt");
    p
}

// ---- migrate (migrate task 5) ----

/// Orca repo ids of the migrate world's clones.
pub const ALPHA: &str = "ra";
pub const BETA: &str = "rb";

/// Started daemon over clones `alpha` and `beta` bound to `alice`, each holding a scratch copy of
/// its `tests/fixtures/migrate/<name>/docs`; `foreman` is a scratch copy outside both clones.
pub struct Mig {
    pub d: Daemon,
    pub fakes: PathBuf,
    pub alpha: PathBuf,
    pub beta: PathBuf,
    pub foreman: PathBuf,
}

pub fn migrate_fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/migrate")
}

/// Recursive copy of `from` into `to`; `to` must lie under `scratch` (R2.3, R12.4).
pub fn copy_tree(from: &Path, to: &Path, scratch: &Path) {
    assert_scratch(to, scratch);
    std::fs::create_dir_all(to).expect("copy dir");
    for e in std::fs::read_dir(from).expect("read fixture dir") {
        let e = e.expect("entry");
        let dst = to.join(e.file_name());
        if e.file_type().expect("type").is_dir() {
            copy_tree(&e.path(), &dst, scratch);
        } else {
            std::fs::copy(e.path(), dst).expect("copy fixture");
        }
    }
}

/// R12.4: `p` resolves under the scratch root.
pub fn assert_scratch(p: &Path, scratch: &Path) {
    let root = scratch.canonicalize().expect("scratch root");
    let mut probe = p.to_path_buf();
    while !probe.exists() {
        probe = probe.parent().expect("ancestor").to_path_buf();
    }
    let c = probe.canonicalize().expect("canonical");
    assert!(
        c.starts_with(&root),
        "{p:?} resolves outside the scratch dir"
    );
}

pub fn migrate_world(tag: &str) -> Mig {
    migrate_world_with(tag, |_| {})
}

/// [`migrate_world`] with `prep` run on the stopped daemon after the Orca fixtures are written.
pub fn migrate_world_with(tag: &str, prep: impl FnOnce(&Daemon)) -> Mig {
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    let root = d.scratch.root.clone();
    let mut clones = Vec::new();
    for name in ["alpha", "beta"] {
        let bare = d.scratch.bare(&format!("{name}.git"));
        let dir = d.scratch.clone(&bare, name);
        d.scratch
            .ok(&dir, &["config", "--local", "pernix.user", "alice"]);
        copy_tree(
            &migrate_fixtures().join(name).join("docs"),
            &dir.join("docs"),
            &root,
        );
        clones.push(dir);
    }
    // Git keeps no empty dirs: the fixture's empty spec dir is made here.
    std::fs::create_dir_all(clones[0].join("docs/specs/2026-01-10-empty")).expect("empty dir");
    let foreman = root.join("foreman");
    copy_tree(&migrate_fixtures().join("foreman"), &foreman, &root);
    support::world::orca_world(
        &d,
        &[],
        &[
            support::world::RepoRow {
                id: ALPHA,
                path: &clones[0],
                kind: "git",
            },
            support::world::RepoRow {
                id: BETA,
                path: &clones[1],
                kind: "git",
            },
        ],
    );
    let path = d.fixtures.join("repo.list.json");
    let mut rl: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).expect("repo.list")).expect("json");
    for (i, name) in ["alpha", "beta"].iter().enumerate() {
        let r = &mut rl["repos"][i];
        r["displayName"] = (*name).into();
        r["gitRemoteIdentity"]["canonicalKey"] = format!("example.test/o/{name}").into();
    }
    std::fs::write(&path, rl.to_string()).expect("repo.list");
    prep(&d);
    d.start();
    let fakes = root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes dir");
    let [alpha, beta]: [PathBuf; 2] = clones.try_into().expect("two clones");
    let m = Mig {
        d,
        fakes,
        alpha,
        beta,
        foreman,
    };
    m.wait_open(&[ALPHA, BETA]);
    m
}

impl Mig {
    /// Waits until each repo id in `ids` has a bound login and its first fetch folded
    /// (`sync.reposScanned` counts open repos only, not pending ones).
    pub fn wait_open(&self, ids: &[&str]) {
        let t0 = Instant::now();
        loop {
            let out = expect(&self.d, &self.fakes, &[], &["--json", "system"], 0);
            let v: serde_json::Value = serde_json::from_str(&out).expect("system json");
            let open = ids.iter().all(|id| {
                v["repos"].as_array().is_some_and(|rs| {
                    rs.iter()
                        .any(|r| r["repo"] == *id && r["login"].is_string())
                })
            });
            if open && v["sync"]["reposScanned"].as_u64() >= Some(ids.len() as u64) {
                return;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(20),
                "repos not open: {v}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// `pernix migrate <args>` with `extra_env`.
    pub fn run(&self, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
        let mut a = vec!["migrate"];
        a.extend_from_slice(args);
        pernix(&self.d, &self.fakes, &a, extra_env)
    }
}

/// Every file and dir under `root`: relative path, bytes (files), mtime (R2.1).
pub fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd {
            let p = e.expect("entry").path();
            let md = std::fs::symlink_metadata(&p).expect("metadata");
            let rel = p.strip_prefix(root).expect("under root").to_path_buf();
            let mtime = md.modified().expect("mtime");
            if md.is_dir() {
                out.push((rel, Vec::new(), mtime));
                walk(root, &p, out);
            } else {
                out.push((rel, std::fs::read(&p).expect("read"), mtime));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

// ---- two projects (expert-projects task 15 follow-up) ----

/// Orca repo and project key of the second project of [`start_world_two`]; the first is `REPO`
/// and the expert tests' `KEY`.
pub const SECOND_REPO: &str = "r2";
pub const SECOND_PROJECT: &str = "beta";

/// [`start_world_with`] over two repos: `REPO` is project `KEY`, `SECOND_REPO` is project
/// `SECOND_PROJECT`, a clone of the same seed. `prep` writes the project list before the start.
pub fn start_world_two(
    tag: &str,
    prep: impl FnOnce(&Daemon, &Path),
) -> (Daemon, PathBuf, PathBuf, PathBuf) {
    use serde_json::json;
    let mut d = Daemon::new(tag);
    d.procs = Some(support::outside_peer());
    let bare = d.scratch.bare("remote.git");
    let main = d.scratch.clone(&bare, "main");
    d.scratch
        .ok(&main, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&main);
    let bare2 = d.scratch.bare("remote2.git");
    let second = d.scratch.clone(&bare2, "second");
    d.scratch
        .ok(&second, &["config", "--local", "pernix.user", "alice"]);
    d.scratch.seed(&second);
    support::world::orca_world(
        &d,
        &[FM, WORKER],
        &[
            support::world::RepoRow {
                id: support::world::REPO,
                path: &main,
                kind: "git",
            },
            support::world::RepoRow {
                id: SECOND_REPO,
                path: &second,
                kind: "git",
            },
        ],
    );
    let path = d.fixtures.join("terminal.list.json");
    let mut t: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).expect("terminals")).expect("json");
    for row in t["terminals"].as_array_mut().expect("rows") {
        if row["handle"] == support::world::handle(WORKER).as_str() {
            row["worktreeId"] = json!(format!("r1::{WORKTREE}"));
        }
    }
    std::fs::write(&path, t.to_string()).expect("terminals");
    let mut runs = support::world::fixture("orchestration.runList.json");
    runs["runs"][0]["coordinator_handle"] = json!(support::world::handle(FM));
    std::fs::write(
        d.fixtures.join("orchestration.runList.json"),
        runs.to_string(),
    )
    .expect("runs");
    prep(&d, &main);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    std::fs::create_dir_all(&fakes).expect("fakes dir");
    std::fs::create_dir_all(d.scratch.root.join("tmp")).expect("tmp dir");
    wait_repo(&d, &fakes, support::world::REPO);
    let orca = support::fake_orca(&d.scratch.root.join("worker"));
    (d, fakes, orca, main)
}
