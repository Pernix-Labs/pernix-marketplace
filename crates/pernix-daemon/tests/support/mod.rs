//! Integration-test support (design "Testing Strategy"): one in-process daemon on scratch
//! state. Scratch HOME and git config, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`,
//! fake Orca runtime and fake `orca` CLI, UI on `127.0.0.1:0`, CLI socket/pipe under the
//! scratch dir, local bare remotes, injected clock and entropy, hyper client over TCP,
//! unix socket or named pipe. Never the real orca, gh, claude, agy or opencode.
#![allow(dead_code)] // each test binary uses a subset

pub mod exe;
pub mod held;
pub mod usage;
pub mod web;
pub mod world;

use std::ffi::{OsStr, OsString};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::http::HeaderMap;
use hyper_util::rt::TokioIo;
use pernix_api::peer::{ExecEnv, Image, ProcInfo};
use pernix_api::{Opts, Running};
use pernix_engine::ci::GitHub;
use pernix_engine::ci::gh::GhCli;
use pernix_engine::model::Millis;
use pernix_engine::{Clock, Config, DataDir, Entropy};
use pernix_orca::fake::FakeRuntime;
use pernix_store::GitEnv;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// Temp dir `pnx-<pid>-<n>` with a scratch HOME and scratch git config files; removed on drop.
/// The tag stays out of the path: `<root>/data/run/pernixd.sock` must fit macOS `sun_path`
/// (103 B) under a default `TMPDIR`; it is written to `<root>/tag` instead.
pub struct Scratch {
    pub root: PathBuf,
}

impl Scratch {
    pub fn new(tag: &str) -> Scratch {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("pnx-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // The guard owns `root` before the steps below, which can panic.
        let s = Scratch { root };
        std::fs::create_dir_all(s.root.join("home")).expect("scratch home");
        std::fs::write(s.root.join("tag"), tag).expect("scratch tag");
        // A push starts `git maintenance` in the receiving repo, which drops loose objects under a
        // running clone. Git clears `-c` and repo env for the receiver, global config reaches it.
        std::fs::write(
            s.root.join("gitconfig-global"),
            "[maintenance]\n\tauto = false\n",
        )
        .expect("scratch global config");
        std::fs::write(s.root.join("gitconfig-system"), "").expect("scratch system config");
        s
    }

    /// The only vars a child sees: PATH (plus Windows basics), scratch HOME, scratch git config.
    pub fn vars(&self) -> Vec<(OsString, OsString)> {
        let mut vars: Vec<(OsString, OsString)> = Vec::new();
        let mut inherit = |k: &str| {
            if let Some(v) = std::env::var_os(k) {
                vars.push((k.into(), v));
            }
        };
        inherit("PATH");
        if cfg!(windows) {
            for k in ["SYSTEMROOT", "SystemRoot", "TEMP", "TMP"] {
                inherit(k);
            }
        }
        let home = self.root.join("home");
        vars.push(("HOME".into(), home.clone().into()));
        vars.push(("USERPROFILE".into(), home.into()));
        vars.push((
            "GIT_CONFIG_GLOBAL".into(),
            self.root.join("gitconfig-global").into(),
        ));
        vars.push((
            "GIT_CONFIG_SYSTEM".into(),
            self.root.join("gitconfig-system").into(),
        ));
        vars.push(("GIT_CONFIG_NOSYSTEM".into(), "1".into()));
        vars
    }

    /// Git env of the daemon's repos: cleared env plus `vars`, credential filter on.
    pub fn git_env(&self) -> GitEnv {
        GitEnv {
            clear: true,
            set: self.vars(),
            remove: Vec::new(),
            credential_filter: true,
        }
    }

    /// Runs `git <args>` in `dir` with `vars()` only.
    pub fn git(&self, dir: &Path, args: &[&str]) -> Output {
        Command::new("git")
            .args(args)
            .current_dir(dir)
            .env_clear()
            .envs(self.vars())
            .output()
            .expect("spawn git")
    }

    /// Like `git` but panics on a non-zero exit; returns stdout.
    pub fn ok(&self, dir: &Path, args: &[&str]) -> String {
        let out = self.git(dir, args);
        assert!(
            out.status.success(),
            "git {args:?} in {}: {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("utf-8 git output")
    }

    fn identity(&self, dir: &Path) {
        self.ok(dir, &["config", "--local", "user.name", "Scratch"]);
        self.ok(
            dir,
            &["config", "--local", "user.email", "scratch@example.invalid"],
        );
    }

    /// Bare repo `<root>/<name>` (a local remote).
    pub fn bare(&self, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        std::fs::create_dir_all(&dir).expect("bare dir");
        self.ok(&dir, &["init", "-q", "--bare", "-b", "main"]);
        dir
    }

    /// Clone of `bare` at `<root>/<name>` with a local identity and one commit on `main`.
    pub fn clone(&self, bare: &Path, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        let (src, dst) = (bare.to_string_lossy(), dir.to_string_lossy());
        self.ok(&self.root, &["clone", "-q", &src, &dst]);
        self.identity(&dir);
        std::fs::write(dir.join("README.md"), "scratch\n").expect("readme");
        self.ok(&dir, &["add", "README.md"]);
        self.ok(&dir, &["commit", "-q", "-m", "init"]);
        self.ok(&dir, &["push", "-q", "origin", "main"]);
        dir
    }

    /// Opens the bound clone `dir` once through the store, so it has a local `pernix` and the
    /// daemon opens it at start, not after a first fetch (fetch-off-core-lock).
    pub fn seed(&self, dir: &Path) {
        let o = pernix_store::RepoOpts {
            path: dir,
            login: None,
            own_logins: &[],
            policy: &pernix_store::DefaultPolicy,
            git: self.git_env(),
            crash_at: None,
        };
        pernix_store::Repo::open(&o, Millis(0)).expect("seed open");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// `PATH` of a pernixd or pernix child the tests start: the system dirs on Unix, so no agent CLI
/// of the person (claude, codex, agy, opencode) is found. Windows keeps the inherited `PATH`.
pub fn child_path() -> OsString {
    if cfg!(unix) {
        OsString::from("/usr/bin:/bin:/usr/sbin:/sbin")
    } else {
        std::env::var_os("PATH").unwrap_or_default()
    }
}

/// [`Scratch::vars`] with [`child_path`] as `PATH`.
pub fn child_vars(scratch: &Scratch) -> Vec<(OsString, OsString)> {
    let mut vars = scratch.vars();
    vars.retain(|(k, _)| k != "PATH");
    vars.push(("PATH".into(), child_path()));
    vars
}

/// Injected clock: wall ms and monotonic ms move only when a test says so.
#[derive(Debug)]
pub struct TestClock {
    wall: AtomicI64,
    mono: AtomicU64,
}

/// 2026-01-01T00:00:00Z.
pub const T0: i64 = 1_767_225_600_000;

impl TestClock {
    pub fn new() -> TestClock {
        TestClock {
            wall: AtomicI64::new(T0),
            mono: AtomicU64::new(1_000),
        }
    }

    pub fn advance(&self, ms: u64) {
        self.wall
            .fetch_add(i64::try_from(ms).expect("ms fits i64"), Ordering::SeqCst);
        self.mono.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for TestClock {
    fn now(&self) -> Millis {
        Millis(self.wall.load(Ordering::SeqCst))
    }
    fn mono_ms(&self) -> u64 {
        self.mono.load(Ordering::SeqCst)
    }
}

/// Seeded splitmix64 stream: deterministic ids, tokens and boot ids.
#[derive(Debug)]
pub struct SeqEntropy(AtomicU64);

impl SeqEntropy {
    pub fn new(seed: u64) -> SeqEntropy {
        SeqEntropy(AtomicU64::new(seed))
    }
}

impl Entropy for SeqEntropy {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let mut z = self
                .0
                .fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::SeqCst)
                .wrapping_add(0x9e37_79b9_7f4a_7c15);
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^= z >> 31;
            chunk.copy_from_slice(&z.to_le_bytes()[..chunk.len()]);
        }
    }
}

/// `fake-orca` built by `cargo test --workspace` (pernix-orca dev-dep feature `fake`), found in an
/// ancestor of the test exe (`target/<profile>`; the build-dir layout nests test exes deeper), copied
/// to `<dir>/bin/orca[.exe]` with an empty `fake-orca.cfg` (unknown argv exits 2).
pub fn fake_orca(dir: &Path) -> PathBuf {
    let exe = std::env::current_exe().expect("test exe");
    let name = format!("fake-orca{}", std::env::consts::EXE_SUFFIX);
    let built = exe
        .ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect("fake-orca not built: run `cargo test --workspace --all-features`");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).expect("bin dir");
    let cli = bin.join(format!("orca{}", std::env::consts::EXE_SUFFIX));
    exe::link_exe(&built, &cli).expect("link fake-orca");
    std::fs::write(bin.join("fake-orca.cfg"), "").expect("fake-orca.cfg");
    cli
}

/// `path` without the dirs that hold an `orca`: an Orca child of the harness (reader fallback,
/// doorbell) can only ever find the fake (watch-doorbell R10.2).
pub fn no_orca_path(path: &OsStr) -> OsString {
    let dirs = std::env::split_paths(path)
        .filter(|d| !["orca", "orca.exe"].iter().any(|e| d.join(e).exists()));
    std::env::join_paths(dirs).unwrap_or_default()
}

/// The daemon harness's Orca child env puts no `orca` on its `PATH` or under its `HOME`, and
/// its Opts name the scratch fake (R10.2). A resolve with no configured path would still find
/// `/Applications/Orca.app` on a dev Mac, so the configured path is what keeps it unrun.
pub fn assert_harness_resolves_no_orca(d: &Daemon) {
    let opts = d.opts();
    let env = &opts.engine.orca.cli_env.0;
    let var = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let (path, home) = (var("PATH"), var("HOME"));
    let app = Path::new("Applications/Orca.app/Contents/Resources/bin");
    let dirs = path.iter().flat_map(std::env::split_paths);
    for dir in dirs.chain(home.iter().map(|h| Path::new(h).join(app))) {
        for exe in ["orca", "orca.exe"] {
            assert!(
                !dir.join(exe).exists(),
                "harness Orca env finds {exe} in {dir:?}"
            );
        }
    }
    assert_scratch_orca(&opts, &d.scratch.root);
}

/// Every daemon test's Opts configure an `orca` CLI under the scratch root, so `resolve` never
/// falls back to the machine's (R10.2, R2-F2).
fn assert_scratch_orca(opts: &Opts, root: &Path) {
    let cli = opts.engine.orca.orca_cli.as_deref();
    assert!(
        cli.is_some_and(|p| p.starts_with(root)
            && !p.components().any(|c| c == std::path::Component::ParentDir)),
        "daemon test orca_cli {cli:?} is not under {root:?}"
    );
}

/// PR head of [`ci_item`]; the `tests/fixtures/gh` responses report it.
pub const CI_HEAD: &str = "0909090909090909090909090909090909090909";
/// First recorder poll after an item becomes eligible (15 s) plus slack.
pub const CI_FIRST: u64 = 16_000;

/// Committed synthetic `gh` response (`pernix-daemon/tests/fixtures/gh`), from either crate.
pub fn gh_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pernix-daemon/tests/fixtures/gh")
        .join(name)
}

/// `fake-gh` rules: token `fake-token-1`, then fixture `body` for the query after `sleep_ms`.
pub fn gh_ok(body: &str, sleep_ms: u64) -> String {
    format!(
        "auth token\t0\t{}\t\t0\napi graphql\t0\t{}\t\t{sleep_ms}\n",
        gh_fixture("token").display(),
        gh_fixture(body).display()
    )
}

/// `fake-gh` rule: the token read fails as for a login `gh` does not know.
pub const GH_NO_LOGIN: &str = "auth token\t1\t-\tno oauth token found\t0\n";

/// Human `h` and agent `a1` take a Task with no QA to PR #7 on [`CI_HEAD`]; returns its id.
pub async fn ci_item(h: &Client, a: &Client) -> String {
    use serde_json::json;
    let mut body = world::new_item("task", "CI");
    body["needsQa"] = json!(false);
    let r = world::idem(h, "ci-new")
        .post_json("/api/items", &body)
        .await;
    let id = world::ok(&r)["item"].as_str().expect("item id").to_owned();
    let mut pr = world::mv("pr");
    pr["pr"] = json!(7);
    let start = json!({"kind": "start", "capacityOverride": null, "assignee": {"agent": {
        "dispatch": "ctx_00000000000a", "task": "task_00000000000a", "worktree": "/wt/a1",
        "actor": world::actor("a1")}}});
    let steps = [
        (
            h,
            json!({"kind": "edit-agent-model", "agent": "claude", "model": "opus-5.5"}),
        ),
        (
            h,
            json!({"kind": "set-skips", "skips": ["code-review", "qa"], "reason": "test"}),
        ),
        (h, world::mv("planned")),
        (h, start),
        (a, json!({"kind": "record-branch", "branch": "feat/ci"})),
        (a, json!({"kind": "record-push", "sha": CI_HEAD})),
        (a, pr),
    ];
    for (n, (c, body)) in steps.iter().enumerate() {
        world::ok(&world::cmd(c, &id, &format!("ci{n}"), body).await);
    }
    id
}

/// `fake-gh` cfg for fail mode: any call writes `GH_MARKER` and exits 1 (R11.2 default).
pub const GH_FAIL: &str = "fail gh-called\n";
pub const GH_MARKER: &str = "gh-called";

/// The cargo-built `fake-gh` (ancestor scan of the test exe), run in place, never copied (R10.3).
pub fn fake_gh_exe() -> PathBuf {
    let exe = std::env::current_exe().expect("test exe");
    let name = format!("fake-gh{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect("fake-gh not built: cargo build -p pernix-store --features fake --bin fake-gh")
}

/// The cargo-built `fake-claude` (ancestor scan of the test exe), run in place, never copied.
pub fn fake_claude_exe() -> PathBuf {
    let exe = std::env::current_exe().expect("test exe");
    let name = format!("fake-claude{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect("fake-claude not built: cargo build -p pernix-store --features fake --bins")
}

/// Writes `cfg` to `<dir>/fake-gh.cfg` and returns its path (`FAKE_GH_CFG`).
pub fn fake_gh_cfg(dir: &Path, cfg: &str) -> PathBuf {
    std::fs::create_dir_all(dir).expect("gh dir");
    let path = dir.join("fake-gh.cfg");
    std::fs::write(&path, cfg).expect("fake-gh.cfg");
    path
}

/// [`fake_gh_exe`] as the recorder port. `cfg` goes to `<dir>/fake-gh.cfg`, passed by
/// `FAKE_GH_CFG`; log and markers land in `dir`.
pub fn fake_gh(dir: &Path, cfg: &str, git: &GitEnv) -> Arc<dyn GitHub> {
    let mut env = git.clone();
    env.set
        .push(("FAKE_GH_CFG".into(), fake_gh_cfg(dir, cfg).into()));
    Arc::new(GhCli::new(Some(fake_gh_exe()), &env))
}

pub fn catalog_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/orca/catalog")
        .join(name)
}

pub fn serve_catalog(fixtures: &Path, agents: &[&str], models: &[(&str, &[&str])]) {
    use serde_json::json;
    let installed = json!({"agents": agents,
        "settings": {"disabledTuiAgents": [], "defaultTuiAgent": agents.first()}});
    let rows: Vec<_> = models
        .iter()
        .enumerate()
        .map(|(i, (id, efforts))| {
            let e: Vec<_> = efforts.iter().map(|v| json!({"value": v})).collect();
            json!({"id": id, "label": id, "isDefault": i == 0, "efforts": e})
        })
        .collect();
    let catalog = json!({"origin": "saved", "complete": true, "models": rows});
    std::fs::write(
        fixtures.join("preflight.installedAgents.json"),
        installed.to_string(),
    )
    .expect("installed agents");
    std::fs::write(
        fixtures.join("agentSession.modelCatalog.json"),
        catalog.to_string(),
    )
    .expect("model catalog");
}

fn seed_matrix(data: &Path, fixtures: &Path) {
    std::fs::create_dir_all(data).expect("data dir");
    std::fs::copy(catalog_fixture("last-good.json"), data.join("agents.json")).expect("seed");
    let lmh: &[&str] = &["low", "medium", "high"];
    serve_catalog(
        fixtures,
        &["claude"],
        &[("opus-5.5", lmh), ("sonnet-5.5", lmh)],
    );
}

/// One daemon over scratch state. `new` prepares, `start` runs, drop stops it.
pub struct Daemon {
    pub clock: Arc<TestClock>,
    pub entropy: Arc<SeqEntropy>,
    /// Fake runtime fixtures: `<method>.json` files (P4 `FakeRuntime`).
    pub fixtures: PathBuf,
    pub fake: FakeRuntime,
    pub orca_cli: PathBuf,
    pub data: PathBuf,
    pub running: Option<Running>,
    /// `Opts::procs`: `None` classifies CLI peers on the real OS; `outside_peer()` makes them `Human`.
    pub procs: Option<Arc<dyn ProcInfo + Send + Sync>>,
    /// `Opts::ack_hook` (gate C3 ack-loss seam).
    pub ack_hook: Option<pernix_api::watch::AckHook>,
    /// `Opts::meter_source` and `Opts::meter_gap_ms` (footprint seams).
    pub meter_source: Option<pernix_api::MeterSource>,
    pub meter_gap_ms: Option<u64>,
    /// `Opts::stall`: `None` is `sse::STALL`.
    pub stall: Option<std::time::Duration>,
    /// `Opts::counts_allocs`: only a test binary with `CountAlloc` as global allocator sets it.
    pub counts_allocs: bool,
    /// `Opts::web`: `web::FIXTURE` unless a test opts in, so no test depends on `web/dist` (R6.7).
    pub web: &'static pernix_api::web::Site,
    /// Recorder port: `fake-gh` in fail mode unless a test replaces it.
    pub github: Arc<dyn GitHub>,
    /// `fake-gh` dir; its `GH_MARKER` must be absent on drop unless `allow_gh` was called.
    pub gh_dir: PathBuf,
    gh_allowed: bool,
    /// `Opts::host`: `None` unless a test sets a machine name.
    pub host: Option<Box<str>>,
    /// `Opts::net`: `None` reads the OS; listen tests set a `FakeNet` (listen-addresses D6).
    pub net: Option<Arc<dyn pernix_api::netif::Net>>,
    /// `Opts::listen_limits`: `None` is the production cap and timeout.
    pub listen_limits: Option<pernix_api::listen::Limits>,
    /// `Opts::help_text`: the test instructions unless a test sets `None`.
    pub help_text: Option<&'static str>,
    /// `Opts::help_folder`: a folder in the scratch dir.
    pub help_folder: Option<PathBuf>,
    /// `Opts::help_windows`: `false` unless a test plays Windows (R4.6).
    pub help_windows: bool,
    /// `Opts.engine.orca_install_dir`: an empty scratch dir, so Windows classifies the root-reached test peer `Outside`.
    pub orca_install_dir: Option<PathBuf>,
    /// Last field: removed after the fake runtime and daemon are gone.
    pub scratch: Scratch,
}

impl Daemon {
    pub fn new(tag: &str) -> Daemon {
        let scratch = Scratch::new(tag);
        let fixtures = scratch.root.join("orca-fixtures");
        std::fs::create_dir_all(&fixtures).expect("fixtures dir");
        let fake = FakeRuntime::start(&fixtures);
        let orca_cli = fake_orca(&scratch.root);
        assert!(
            orca_cli.is_file() && orca_cli.starts_with(&scratch.root),
            "fake orca {orca_cli:?}"
        );
        let data = scratch.root.join("data");
        seed_matrix(&data, &fixtures);
        let gh_dir = scratch.root.join("gh");
        let github = fake_gh(&gh_dir, GH_FAIL, &scratch.git_env());
        let orca_install_dir = scratch.root.join("orca-install");
        std::fs::create_dir_all(&orca_install_dir).expect("orca install dir");
        Daemon {
            clock: Arc::new(TestClock::new()),
            entropy: Arc::new(SeqEntropy::new(0x5eed)),
            fixtures,
            fake,
            orca_cli,
            data,
            running: None,
            procs: None,
            ack_hook: None,
            meter_source: None,
            meter_gap_ms: None,
            stall: None,
            counts_allocs: false,
            web: &web::FIXTURE,
            github,
            gh_dir,
            gh_allowed: false,
            host: None,
            net: None,
            listen_limits: None,
            help_text: Some("TEST INSTRUCTIONS"),
            help_folder: Some(scratch.root.join("help")),
            help_windows: false,
            orca_install_dir: Some(orca_install_dir),
            scratch,
        }
    }

    /// Opts this test into recorder `gh` calls: the drop check is skipped.
    pub fn allow_gh(&mut self) {
        self.gh_allowed = true;
    }

    /// Replaces the `fake-gh` rules (read on every call) and opts into `gh` calls.
    pub fn gh(&mut self, cfg: &str) {
        fake_gh_cfg(&self.gh_dir, cfg);
        self.allow_gh();
    }

    /// argv of every `fake-gh` call so far, oldest first.
    pub fn gh_calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.gh_dir.join("fake-gh.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split('\t').next().unwrap_or_default().to_owned())
            .collect()
    }

    /// Repo `r1` bound to `alice`, fake terminal `a1`, Orca remote `github.com/o/r`; returns a
    /// UI session. Call before `start`.
    pub fn ci_world(&self) -> String {
        world::one_repo(self, "alice", &["a1"]);
        let path = self.fixtures.join("repo.list.json");
        let mut rl: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).expect("repo.list")).expect("json");
        rl["repos"][0]["gitRemoteIdentity"]["canonicalKey"] = "github.com/o/r".into();
        std::fs::write(&path, rl.to_string()).expect("repo.list");
        world::seed_session(self)
    }

    /// Advances the clock by `ms`, then wakes the scheduler (repo sync) so due CI rounds start.
    pub async fn ci_advance(&self, c: &Client, ms: u64) {
        self.clock.advance(ms);
        let r = c
            .post_json("/api/repos/sync", &serde_json::json!({"repo": world::REPO}))
            .await;
        assert_eq!(r.status, 202, "{}", world::text(&r));
    }

    pub fn opts(&self) -> Opts {
        let cli_env: Vec<(OsString, OsString)> = self
            .scratch
            .vars()
            .into_iter()
            .filter(|(k, _)| k == "PATH" || k == "HOME" || k == "USERPROFILE")
            .map(|(k, v)| {
                let v = if k == "PATH" { no_orca_path(&v) } else { v };
                (k, v)
            })
            .collect();
        let opts = Opts {
            engine: Config {
                data: DataDir(self.data.clone()),
                cap: 2,
                git: self.scratch.git_env(),
                orca: pernix_orca::Config {
                    user_data_dir: Some(self.fake.user_data_dir().to_path_buf()),
                    orca_cli: Some(self.orca_cli.clone()),
                    cli_env: pernix_orca::CliEnv(cli_env.into_boxed_slice()),
                    timeouts: pernix_orca::Timeouts::default(),
                },
                orca_install_dir: self.orca_install_dir.clone(),
                clock: Arc::clone(&self.clock) as Arc<dyn Clock>,
                entropy: Arc::clone(&self.entropy) as Arc<dyn Entropy>,
                github: Arc::clone(&self.github),
            },
            ui_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            signals: false,
            procs: self.procs.clone(),
            ack_hook: self.ack_hook.clone(),
            meter_source: self.meter_source.clone(),
            meter_gap_ms: self.meter_gap_ms,
            stall: self.stall,
            counts_allocs: self.counts_allocs,
            starts_at_login: None,
            web: self.web,
            host: self.host.clone(),
            net: self.net.clone(),
            listen_every: None,
            listen_limits: self.listen_limits,
            help_text: self.help_text,
            help_folder: self.help_folder.clone(),
            help_windows: self.help_windows,
            // pernixd finds agents on this process's PATH and HOME: an empty hook keeps the
            // computer's claude, codex, agy and opencode out of every test, also after a restart.
            // A test that needs one sets its own.
            assist_hook: Some(pernix_api::assist::Hook {
                agents: Vec::new(),
                limit: None,
                done: std::sync::mpsc::channel().0,
            }),
        };
        assert_scratch_orca(&opts, &self.scratch.root);
        opts
    }

    pub fn start(&mut self) -> &Running {
        assert!(self.running.is_none(), "daemon already running");
        let running = pernix_api::start(self.opts()).expect("start daemon");
        running.wait_loaded();
        self.running.insert(running)
    }

    /// Clean shutdown; `start` again for a restart over the same data dir.
    pub fn stop(&mut self) {
        if let Some(r) = self.running.take() {
            r.shutdown().expect("shutdown daemon");
        }
    }

    fn running(&self) -> &Running {
        self.running.as_ref().expect("daemon not started")
    }

    /// Client on the UI listener (`Host` set to the bound address).
    pub fn ui(&self) -> Client {
        let addr = self.running().ui_addr;
        Client {
            target: Target::Tcp(addr),
            headers: vec![("host".into(), addr.to_string())],
        }
    }

    /// Client on the CLI listener with `X-Pernix-Token` from `<data>/cli.token`.
    pub fn cli(&self) -> Client {
        let path = self.running().cli.clone();
        let token = std::fs::read_to_string(self.data.join("cli.token")).expect("cli.token");
        #[cfg(unix)]
        let target = Target::Unix(path);
        #[cfg(windows)]
        let target = Target::Pipe(path);
        Client {
            target,
            headers: vec![
                ("host".into(), "localhost".into()),
                ("x-pernix-token".into(), token.trim().into()),
            ],
        }
    }
}

/// Scripted process table: every pid is a same-uid root process with no Orca env or image, so
/// the real `classify` answers `Outside` (`Human` + `cli-human`) for this in-process client.
#[derive(Debug)]
pub struct OutsidePeer {
    me: u32,
}

pub fn outside_peer() -> Arc<dyn ProcInfo + Send + Sync> {
    #[allow(
        clippy::default_constructed_unit_structs,
        reason = "a unit struct except on Windows"
    )]
    let os = pernix_api::peer::Os::default();
    let me = os.uid(std::process::id()).expect("own uid");
    Arc::new(OutsidePeer { me })
}

impl ProcInfo for OutsidePeer {
    fn uid(&self, _: u32) -> std::io::Result<u32> {
        Ok(self.me)
    }
    fn parent(&self, _: u32) -> std::io::Result<Option<u32>> {
        Ok(None)
    }
    fn exec_env(&self, _: u32) -> std::io::Result<Option<ExecEnv>> {
        Ok(None)
    }
    fn arg1(&self, _: u32) -> std::io::Result<Option<Box<str>>> {
        Ok(None)
    }
    fn session_leader(&self, _: u32) -> std::io::Result<Option<u32>> {
        Ok(None)
    }
    fn image(&self, _: u32) -> std::io::Result<Image> {
        Ok(Image {
            basename: "pnx-test".into(),
            path: None,
        })
    }
}

/// One scripted process: exe basename and exec-time env (`None` = hidden, ER1).
#[derive(Clone, Debug)]
pub struct Hop {
    pub image: &'static str,
    pub env: Option<ExecEnv>,
    /// Exe path (`Image::path`); `None` = unreadable.
    pub path: Option<&'static str>,
    /// Start time (`ProcInfo::start`).
    pub start: u64,
}

/// Scripted ancestry of this in-process client: hop 0 is this process, hop `i + 1` the parent
/// of hop `i`, the last hop has no parent (walk root). Every hop has this process's uid.
/// `set` replaces the hops between requests.
#[derive(Debug)]
pub struct Chain {
    me: u32,
    hops: std::sync::Mutex<Vec<Hop>>,
}

const HOP_PID: u32 = 0x4000_0000;

pub fn chain(hops: Vec<Hop>) -> Arc<Chain> {
    #[allow(
        clippy::default_constructed_unit_structs,
        reason = "a unit struct except on Windows"
    )]
    let os = pernix_api::peer::Os::default();
    let me = os.uid(std::process::id()).expect("own uid");
    Arc::new(Chain {
        me,
        hops: std::sync::Mutex::new(hops),
    })
}

impl Chain {
    pub fn set(&self, hops: Vec<Hop>) {
        *self.hops.lock().expect("hops") = hops;
    }

    /// Any real process (below `HOP_PID`) is hop 0: the peer of this client.
    fn ix(pid: u32) -> usize {
        pid.checked_sub(HOP_PID).map_or(0, |i| i as usize)
    }

    fn hop(&self, pid: u32) -> std::io::Result<(Hop, usize)> {
        let hops = self.hops.lock().expect("hops");
        hops.get(Chain::ix(pid))
            .map(|h| (h.clone(), hops.len()))
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
    }
}

impl ProcInfo for Chain {
    fn uid(&self, pid: u32) -> std::io::Result<u32> {
        self.hop(pid).map(|_| self.me)
    }
    fn parent(&self, pid: u32) -> std::io::Result<Option<u32>> {
        let (_, len) = self.hop(pid)?;
        let i = Chain::ix(pid) + 1;
        Ok((i < len).then(|| HOP_PID + u32::try_from(i).expect("hop")))
    }
    fn exec_env(&self, pid: u32) -> std::io::Result<Option<ExecEnv>> {
        self.hop(pid).map(|(h, _)| h.env)
    }
    fn arg1(&self, _: u32) -> std::io::Result<Option<Box<str>>> {
        Ok(None)
    }
    fn session_leader(&self, _: u32) -> std::io::Result<Option<u32>> {
        Ok(None)
    }
    fn image(&self, pid: u32) -> std::io::Result<Image> {
        self.hop(pid).map(|(h, _)| Image {
            basename: h.image.into(),
            path: h.path.map(Into::into),
        })
    }
    fn start(&self, pid: u32) -> std::io::Result<u64> {
        self.hop(pid).map(|(h, _)| h.start)
    }
}

/// Scripted process table that reads nothing: every call is EPERM, so `classify` fails closed
/// (`Unknown`, `peer-unknown`).
#[derive(Debug)]
pub struct UnreadablePeer;

pub fn unreadable_peer() -> Arc<dyn ProcInfo + Send + Sync> {
    Arc::new(UnreadablePeer)
}

fn eperm<T>() -> std::io::Result<T> {
    Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
}

impl ProcInfo for UnreadablePeer {
    fn uid(&self, _: u32) -> std::io::Result<u32> {
        eperm()
    }
    fn parent(&self, _: u32) -> std::io::Result<Option<u32>> {
        eperm()
    }
    fn exec_env(&self, _: u32) -> std::io::Result<Option<ExecEnv>> {
        eperm()
    }
    fn arg1(&self, _: u32) -> std::io::Result<Option<Box<str>>> {
        eperm()
    }
    fn session_leader(&self, _: u32) -> std::io::Result<Option<u32>> {
        eperm()
    }
    fn image(&self, _: u32) -> std::io::Result<Image> {
        eperm()
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        if let Some(r) = self.running.take() {
            let _ = r.shutdown();
        }
        if !self.gh_allowed && !std::thread::panicking() {
            assert!(
                !self.gh_dir.join(GH_MARKER).exists(),
                "recorder ran gh in a test that did not call allow_gh()"
            );
        }
    }
}

#[derive(Clone, Debug)]
pub enum Target {
    Tcp(SocketAddr),
    #[cfg(unix)]
    Unix(PathBuf),
    #[cfg(windows)]
    Pipe(PathBuf),
}

/// HTTP/1.1 client, one connection per request.
#[derive(Clone, Debug)]
pub struct Client {
    pub target: Target,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl Reply {
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("json body")
    }
}

impl Client {
    pub fn header(mut self, name: &str, value: &str) -> Client {
        self.headers.push((name.to_ascii_lowercase(), value.into()));
        self
    }

    pub async fn get(&self, path: &str) -> Reply {
        self.send("GET", path, Bytes::new()).await
    }

    pub async fn post_json(&self, path: &str, body: &serde_json::Value) -> Reply {
        self.clone()
            .header("content-type", "application/json")
            .send("POST", path, Bytes::from(body.to_string()))
            .await
    }

    pub async fn send(&self, method: &str, path: &str, body: Bytes) -> Reply {
        let mut req = hyper::Request::builder().method(method).uri(path);
        for (k, v) in &self.headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let req = req.body(Full::new(body)).expect("request");
        let resp = match &self.target {
            Target::Tcp(addr) => {
                let s = tokio::net::TcpStream::connect(addr)
                    .await
                    .expect("connect ui");
                exchange(s, req).await
            }
            #[cfg(unix)]
            Target::Unix(path) => {
                let s = tokio::net::UnixStream::connect(path)
                    .await
                    .expect("connect cli socket");
                exchange(s, req).await
            }
            #[cfg(windows)]
            Target::Pipe(name) => {
                // The server replaces its one waiting instance after each accept; a client in
                // that gap gets ERROR_PIPE_BUSY. Retry within PROC_WAIT, as pernix-cli conn::connect does.
                const ERROR_PIPE_BUSY: i32 = 231;
                let end = std::time::Instant::now() + PROC_WAIT;
                let s = loop {
                    match tokio::net::windows::named_pipe::ClientOptions::new().open(name) {
                        Ok(s) => break s,
                        Err(e)
                            if e.raw_os_error() == Some(ERROR_PIPE_BUSY)
                                && std::time::Instant::now() < end =>
                        {
                            tokio::time::sleep(std::time::Duration::from_millis(10)).await
                        }
                        Err(e) => panic!("open cli pipe: {e:?}"),
                    }
                };
                exchange(s, req).await
            }
        };
        let (parts, body) = resp.into_parts();
        Reply {
            status: parts.status.as_u16(),
            headers: parts.headers,
            body: body.collect().await.expect("read body").to_bytes(),
        }
    }
}

async fn exchange<S>(
    io: S,
    req: hyper::Request<Full<Bytes>>,
) -> hyper::Response<hyper::body::Incoming>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let (mut send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(io))
        .await
        .expect("handshake");
    tokio::spawn(conn);
    send.send_request(req).await.expect("send request")
}

/// `pernixd` built for this test binary; set only in `pernix-daemon` tests (`pernix-cli`
/// tests share this module but never spawn processes).
pub fn pernixd_exe() -> &'static str {
    match option_env!("CARGO_BIN_EXE_pernixd") {
        Some(p) => p,
        None => panic!("pernixd: only pernix-daemon tests spawn it"),
    }
}

/// One real `pernixd run` process over scratch state: `env_clear` + [`Scratch::vars`], UI on
/// `127.0.0.1:0`, fake `orca` CLI, empty scratch Orca user data. Killed on drop.
pub struct Proc {
    pub child: std::process::Child,
    pub data: PathBuf,
}

/// Bound for every wait on a daemon process (start, publish, exit, peer reply).
pub const PROC_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

impl Proc {
    pub fn spawn(scratch: &Scratch, data: &Path, extra: &[&OsStr]) -> Proc {
        Proc::spawn_env(scratch, data, extra, &[], None)
    }

    /// `orca_user_data`: a [`FakeRuntime`] user data dir, else an empty scratch one.
    pub fn spawn_env(
        scratch: &Scratch,
        data: &Path,
        extra: &[&OsStr],
        env: &[(&str, &str)],
        orca_user_data: Option<&Path>,
    ) -> Proc {
        Proc::spawn_err(
            scratch,
            data,
            extra,
            env,
            orca_user_data,
            std::process::Stdio::inherit(),
        )
    }

    /// [`Proc::spawn_env`] with the child's stderr sent to `stderr`.
    pub fn spawn_err(
        scratch: &Scratch,
        data: &Path,
        extra: &[&OsStr],
        env: &[(&str, &str)],
        orca_user_data: Option<&Path>,
        stderr: std::process::Stdio,
    ) -> Proc {
        let orca_cli = fake_orca(&scratch.root);
        let user_data = match orca_user_data {
            Some(u) => u.to_path_buf(),
            None => scratch.root.join("orca-user-data"),
        };
        std::fs::create_dir_all(&user_data).expect("orca user data");
        let gh_cfg = fake_gh_cfg(&scratch.root.join("gh"), GH_FAIL);
        let child = Command::new(pernixd_exe())
            .arg("run")
            .arg("--data-dir")
            .arg(data)
            .args(["--ui-addr", "127.0.0.1:0", "--orca-cli"])
            .arg(&orca_cli)
            .arg("--orca-user-data")
            .arg(&user_data)
            .arg("--gh")
            .arg(fake_gh_exe())
            .args(extra)
            .env_clear()
            .envs(child_vars(scratch))
            .env("FAKE_GH_CFG", gh_cfg)
            .envs(env.iter().copied())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(stderr)
            .spawn()
            .expect("spawn pernixd");
        Proc {
            child,
            data: data.to_path_buf(),
        }
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Waits until this process published `run/pernixd.pid` (listeners are up by then).
    pub fn wait_up(&mut self) -> &mut Proc {
        let end = std::time::Instant::now() + PROC_WAIT;
        loop {
            if pernix_svc::InstanceRec::read(&self.data).is_some_and(|r| r.pid == self.pid()) {
                return self;
            }
            if let Some(s) = self.child.try_wait().expect("try_wait") {
                panic!("pernixd exited before publishing: {s}");
            }
            assert!(std::time::Instant::now() < end, "pernixd not up in time");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    pub fn wait_exit(&mut self) -> std::process::ExitStatus {
        wait_exit(&mut self.child)
    }
}

pub fn wait_exit(child: &mut std::process::Child) -> std::process::ExitStatus {
    let end = std::time::Instant::now() + PROC_WAIT;
    loop {
        if let Some(s) = child.try_wait().expect("try_wait") {
            return s;
        }
        assert!(
            std::time::Instant::now() < end,
            "process did not exit in time"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A CLI peer the real OS classifier calls `Outside` (`Human`, `cli-human`) wherever the suite
/// runs, even inside an Orca terminal: perl forks, the child calls `setsid` and waits until it is
/// re-parented, then sends one request with the CLI token (env cleared, no claim headers). This is
/// the R4.11 residual-risk shape, used here on purpose. The parent prints the child pid (killed by
/// [`PeerGuard`]); the child's alarm stays below `PROC_WAIT` so a hung daemon leaves no orphan.
const PEER_PL: &str = r#"
use strict; use warnings; use POSIX (); use Socket; use IO::Socket::UNIX;
my ($sock, $tokf, $method, $path, $out, $body) = @ARGV; $body //= "";
my $me = $$;
my $pid = fork(); die "fork: $!" unless defined $pid;
if ($pid) { print "$pid\n"; exit 0; }
open(STDOUT, ">", "/dev/null"); open(STDERR, ">", "/dev/null"); # output() waits for EOF
alarm(20);
POSIX::setsid();
while (getppid() == $me) { select(undef, undef, undef, 0.01); }
my $resp = eval {
    open(my $t, '<', $tokf) or die "token: $!";
    my $tok = <$t>; $tok =~ s/\s+$//;
    my $s = IO::Socket::UNIX->new(Type => SOCK_STREAM, Peer => $sock) or die "connect: $!";
    print $s "$method $path HTTP/1.1\r\nHost: localhost\r\nX-Pernix-Token: $tok\r\n" . ($body eq "" ? "" : "Content-Type: application/json\r\n") . "Content-Length: " . length($body) . "\r\nConnection: close\r\n\r\n$body";
    local $/; my $r = <$s>; $r;
} // "ERR $@";
open(my $o, '>', "$out.tmp") or die; print $o $resp; close $o; rename("$out.tmp", $out);
"#;

static PEER_N: AtomicU32 = AtomicU32::new(0);

/// SIGKILLs the setsid perl peer on drop (a no-op once it has exited).
struct PeerGuard(String);

impl Drop for PeerGuard {
    fn drop(&mut self) {
        let _ = Command::new("/bin/kill")
            .args(["-9", &self.0])
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// `(status, body)` of one request from an `Outside` CLI peer to the daemon of `data`.
pub fn peer(data: &Path, method: &str, path: &str) -> (u16, String) {
    peer_body(data, method, path, "")
}

/// `peer` with a JSON request body.
pub fn peer_body(data: &Path, method: &str, path: &str, body: &str) -> (u16, String) {
    let out = data.with_file_name(format!(
        "peer-{}.out",
        PEER_N.fetch_add(1, Ordering::Relaxed)
    ));
    let st = Command::new("/usr/bin/perl")
        .arg("-e")
        .arg(PEER_PL)
        .arg(pernix_svc::paths::cli_socket(data))
        .arg(data.join("cli.token"))
        .args([method, path])
        .arg(&out)
        .arg(body)
        .env_clear()
        .output()
        .expect("spawn perl");
    assert!(st.status.success(), "peer launcher: {}", st.status);
    let _guard = PeerGuard(String::from_utf8_lossy(&st.stdout).trim().to_owned());
    let end = std::time::Instant::now() + PROC_WAIT;
    let raw = loop {
        if let Ok(b) = std::fs::read_to_string(&out) {
            break b;
        }
        assert!(std::time::Instant::now() < end, "peer reply missing");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let _ = std::fs::remove_file(&out);
    let status = raw
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("peer reply: {raw}"));
    let body = raw.split_once("\r\n\r\n").map_or("", |(_, b)| b).to_owned();
    (status, body)
}

/// JSON body of a peer reply; tolerates chunked framing by cutting to the outer braces.
pub fn peer_json(data: &Path, path: &str) -> serde_json::Value {
    let (status, body) = peer(data, "GET", path);
    assert_eq!(status, 200, "{body}");
    let (a, b) = (
        body.find('{').expect("json"),
        body.rfind('}').expect("json"),
    );
    serde_json::from_str(&body[a..=b]).expect("json body")
}

/// Log lines (timestamp prefix kept); empty when the file is absent.
pub fn log_lines(file: &Path) -> Vec<String> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ ` prefix (R9.4).
pub fn timestamped(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() > 25
        && b[..24].iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'.',
            23 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
        && b[24] == b' '
}

/// Polls `file` until a line ends with `suffix`; returns the line.
pub fn wait_line(file: &Path, suffix: &str) -> String {
    let end = std::time::Instant::now() + PROC_WAIT;
    loop {
        if let Some(l) = log_lines(file).into_iter().find(|l| l.ends_with(suffix)) {
            return l;
        }
        assert!(
            std::time::Instant::now() < end,
            "no log line ending {suffix:?} in {}: {:?}",
            file.display(),
            log_lines(file)
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// `pernix daemon ...` world (DS12): scratch HOME (default data dir `<home>/.pernix`), the
/// recording fake manager in `<root>/fake` (its `start` spawns the installed `pernixd` with
/// scratch env, fake `orca`, UI on `127.0.0.1:0`), install sources in `<root>/src`. The CLI runs
/// in process through `pernix_cli::run`. Drop stops the fake's child, then removes the scratch.
pub struct Svc {
    pub home: PathBuf,
    pub data: PathBuf,
    pub fake: PathBuf,
    pub src: PathBuf,
    pub bin: PathBuf,
    pub env: pernix_cli::Env,
    pub scratch: Scratch,
}

/// Output of one in-process CLI call.
#[derive(Debug)]
pub struct CliOut {
    pub code: u8,
    pub out: String,
    pub err: String,
}

/// Copies `from` to `to` in a `cp` child, so the write fd never exists in this multi-threaded
/// test process: a parallel test's fork cannot inherit it and make exec of `to` fail with
/// ETXTBSY on Linux. A hard link avoids the fd too, but macOS then SIGKILLs some execs of it.
pub fn cp(from: &Path, to: &Path) {
    let st = Command::new("cp")
        .arg(from)
        .arg(to)
        .status()
        .expect("spawn cp");
    assert!(st.success(), "cp {} {}: {st}", from.display(), to.display());
}

impl Svc {
    pub fn new(tag: &str) -> Svc {
        Svc::with_orca(tag, None)
    }

    /// `orca_user_data`: a [`FakeRuntime`] user data dir (repos for item writes), else empty.
    pub fn with_orca(tag: &str, orca_user_data: Option<&Path>) -> Svc {
        let scratch = Scratch::new(tag);
        let home = scratch.root.join("home");
        let fake = scratch.root.join("fake");
        let src = scratch.root.join("src");
        std::fs::create_dir_all(&fake).expect("fake dir");
        std::fs::create_dir_all(&src).expect("src dir");
        cp(Path::new(pernixd_exe()), &src.join("pernixd"));
        std::fs::write(src.join("pernix"), b"pernix cli placeholder v1\n").expect("pernix");
        let orca_cli = fake_orca(&scratch.root);
        let user_data = match orca_user_data {
            Some(u) => u.to_path_buf(),
            None => scratch.root.join("orca-user-data"),
        };
        std::fs::create_dir_all(&user_data).expect("orca user data");
        // Recorder `gh`: fake-gh in fail mode, never `PATH` (R11.2).
        let gh_cfg = fake_gh_cfg(&scratch.root.join("gh"), GH_FAIL);
        let args = [
            OsString::from("--ui-addr"),
            "127.0.0.1:0".into(),
            "--orca-cli".into(),
            orca_cli.into(),
            "--orca-user-data".into(),
            user_data.into(),
            "--gh".into(),
            fake_gh_exe().into(),
        ];
        let mut extra = String::new();
        for a in &args {
            extra.push_str(&a.to_string_lossy());
            extra.push('\n');
        }
        std::fs::write(fake.join("extra-args"), extra).expect("extra-args");
        let mut env_lines = format!("FAKE_GH_CFG={}\n", gh_cfg.display());
        for (k, v) in child_vars(&scratch) {
            env_lines.push_str(&k.to_string_lossy());
            env_lines.push('=');
            env_lines.push_str(&v.to_string_lossy());
            env_lines.push('\n');
        }
        std::fs::write(fake.join("env"), env_lines).expect("fake env");
        let env = pernix_cli::Env {
            home: Some(home.clone().into()),
            userprofile: Some(home.clone().into()),
            path: Some(child_path()),
            pernix_svc_fake: Some(fake.clone().into()),
            ..pernix_cli::Env::default()
        };
        Svc {
            data: home.join(".pernix"),
            bin: home.join(".local").join("bin"),
            home,
            fake,
            src,
            env,
            scratch,
        }
    }

    /// `pernix <args>` in process.
    pub fn cli(&self, args: &[&str]) -> CliOut {
        self.cli_env(&self.env, args)
    }

    pub fn cli_env(&self, env: &pernix_cli::Env, args: &[&str]) -> CliOut {
        let argv = std::iter::once(OsString::from("pernix")).chain(args.iter().map(OsString::from));
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = pernix_cli::run(argv, env, &mut out, &mut err);
        CliOut {
            code,
            out: String::from_utf8_lossy(&out).into_owned(),
            err: String::from_utf8_lossy(&err).into_owned(),
        }
    }

    /// `pernix daemon install --from <src>`, asserted exit 0.
    pub fn install(&self) -> CliOut {
        let src = self.src.to_string_lossy().into_owned();
        let o = self.cli(&["daemon", "install", "--from", &src]);
        assert_eq!(o.code, 0, "{o:?}");
        o
    }

    /// `<fake>/faults` content.
    pub fn faults(&self, text: &str) {
        std::fs::write(self.fake.join("faults"), text).expect("faults");
    }

    /// Ops of `<fake>/calls.jsonl` in order, `op` or `op!` when it failed.
    pub fn calls(&self) -> Vec<String> {
        let text = std::fs::read_to_string(self.fake.join("calls.jsonl")).unwrap_or_default();
        complete_lines(&text)
            .lines()
            .map(|l| {
                let v: serde_json::Value = serde_json::from_str(l).expect("call line");
                let op = v["op"].as_str().expect("op").to_owned();
                if v["ok"] == true { op } else { op + "!" }
            })
            .collect()
    }

    pub fn clear_calls(&self) {
        let _ = std::fs::remove_file(self.fake.join("calls.jsonl"));
    }

    pub fn fake_state(&self) -> serde_json::Value {
        std::fs::read(self.fake.join("state.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(serde_json::Value::Null)
    }

    pub fn record(&self) -> Option<pernix_svc::Record> {
        pernix_svc::record::read(&self.data)
    }

    pub fn instance(&self) -> Option<pernix_svc::InstanceRec> {
        pernix_svc::InstanceRec::read(&self.data)
    }

    /// The launchd/systemd definition this host's default manager uses.
    pub fn def(&self) -> pernix_svc::Def {
        let base = self.env.base();
        pernix_svc::paths::definition(&base, base.os.default_kind(), None).expect("def")
    }

    /// Polls `run/pernixd.pid` until `want` holds (a SIGKILLed daemon leaves its record).
    pub fn wait_instance(
        &self,
        want: impl Fn(&pernix_svc::InstanceRec) -> bool,
    ) -> pernix_svc::InstanceRec {
        let end = std::time::Instant::now() + PROC_WAIT;
        loop {
            if let Some(r) = self.instance().filter(|r| want(r))
                && pernix_svc::lock::instance_held(&self.data).unwrap_or(false)
            {
                return r;
            }
            assert!(
                std::time::Instant::now() < end,
                "no matching daemon in time"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// Polls until no process holds `run/pernixd.lock` (a reaped or zombie daemon both count).
    pub fn wait_down(&self) {
        let end = std::time::Instant::now() + PROC_WAIT;
        while pernix_svc::lock::instance_held(&self.data).unwrap_or(true) {
            assert!(
                std::time::Instant::now() < end,
                "daemon still holds its lock"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// The env the real `pernix` binary gets from [`outside_cli`]: scratch HOME, PATH, fake dir.
    pub fn bin_env(&self) -> Vec<(OsString, OsString)> {
        let mut v: Vec<(OsString, OsString)> = child_vars(&self.scratch)
            .into_iter()
            .filter(|(k, _)| k == "PATH" || k == "HOME" || k == "USERPROFILE")
            .collect();
        v.push(("PERNIX_SVC_FAKE".into(), self.fake.clone().into()));
        v
    }

    /// `pernix <args>` as a peer the daemon classifies `Outside` ([`outside_cli`]).
    pub fn outside(&self, args: &[&str]) -> CliOut {
        outside_cli(&self.scratch, &self.bin_env(), args)
    }

    /// Process `pid` is alive (signal 0 through `/bin/kill`; no `libc` in this crate).
    pub fn alive(pid: u32) -> bool {
        Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Polls until `pid` is gone (bounded).
    pub fn wait_dead(pid: u32) {
        let end = std::time::Instant::now() + PROC_WAIT;
        while Svc::alive(pid) {
            assert!(std::time::Instant::now() < end, "pid {pid} still alive");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

impl Drop for Svc {
    fn drop(&mut self) {
        // The fake kills only the child it spawned in this process.
        use pernix_svc::Manager as _;
        let _ = std::fs::remove_file(self.fake.join("faults"));
        let mut f = pernix_svc::Fake::new(&self.fake, self.def().kind);
        let _ = f.stop(&self.def());
        // A daemon started by an `outside` CLI process is no child of ours: kill it only
        // through the identity proof (DS13), never by name.
        if pernix_svc::lock::instance_held(&self.data).unwrap_or(false) {
            let _ = pernix_svc::kill_proven(&self.data, &Unanswered);
        }
    }
}

/// A `pernix_svc::Daemon` that never answers (cleanup: the proof then rests on the record).
struct Unanswered;

impl pernix_svc::Daemon for Unanswered {
    fn identity(&self) -> Option<pernix_svc::Identity> {
        None
    }
    fn request_stop(&self) -> Result<(), pernix_svc::StopErr> {
        Err(pernix_svc::StopErr("cleanup".into()))
    }
    fn gone(&self) -> bool {
        false
    }
}

/// `pernix` built into this target dir (`cargo test -p pernix-cli` builds it; else
/// `cargo build -p pernix-cli --bin pernix`), found like [`fake_orca`].
pub fn pernix_bin() -> PathBuf {
    let exe = std::env::current_exe().expect("test exe");
    let name = format!("pernix{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect("pernix not built: run `cargo build -p pernix-cli --bin pernix`")
}

/// Seconds the [`OUTSIDE_PL`] alarm allows one CLI call (below [`PROC_WAIT`]).
const OUTSIDE_ALARM: u32 = 25;

/// T4's setsid peer shape for the real `pernix` binary: perl forks, the child calls `setsid`,
/// waits until re-parented, then runs `pernix` with a cleared env plus `KEY=VALUE` args and
/// stays its session leader, so the daemon classifies the call `Outside` wherever the suite
/// runs. The child's alarm SIGKILLs a hung `pernix`; the launcher prints the child pid
/// ([`PeerGuard`]). Result files: `<out>.stdout`, `<out>.stderr`, `<out>` = exit code.
const OUTSIDE_PL: &str = r#"
use strict; use warnings; use POSIX ();
my $alarm = shift @ARGV; my $out = shift @ARGV; my @env; my @cmd;
while (@ARGV) { my $a = shift @ARGV; last if $a eq '--'; push @env, $a; }
@cmd = @ARGV;
my $me = $$;
my $pid = fork(); die "fork: $!" unless defined $pid;
if ($pid) { print "$pid
"; exit 0; }
open(STDOUT, ">", "/dev/null"); open(STDERR, ">", "/dev/null");
POSIX::setsid();
while (getppid() == $me) { select(undef, undef, undef, 0.01); }
my $k = fork(); exit 1 unless defined $k;
if (!$k) {
    %ENV = (); for my $kv (@env) { my ($n, $v) = split(/=/, $kv, 2); $ENV{$n} = $v; }
    open(STDOUT, ">", "$out.stdout"); open(STDERR, ">", "$out.stderr");
    exec { $cmd[0] } @cmd; exit 127;
}
$SIG{ALRM} = sub { kill 9, $k; };
alarm($alarm);
waitpid($k, 0);
my $code = ($? & 127) ? 128 + ($? & 127) : $? >> 8;
open(my $o, '>', "$out.tmp") or die; print $o $code; close $o; rename("$out.tmp", $out);
"#;

/// `pernix <args>` from an `Outside` peer; bounded by the perl alarm and [`PROC_WAIT`].
pub fn outside_cli(scratch: &Scratch, env: &[(OsString, OsString)], args: &[&str]) -> CliOut {
    let out = scratch.root.join(format!(
        "outside-{}",
        PEER_N.fetch_add(1, Ordering::Relaxed)
    ));
    let mut cmd = Command::new("/usr/bin/perl");
    cmd.arg("-e")
        .arg(OUTSIDE_PL)
        .arg(OUTSIDE_ALARM.to_string())
        .arg(&out);
    for (k, v) in env {
        let mut kv = k.clone();
        kv.push("=");
        kv.push(v);
        cmd.arg(kv);
    }
    cmd.arg("--").arg(pernix_bin()).args(args).env_clear();
    let st = cmd.output().expect("spawn perl");
    assert!(st.status.success(), "outside launcher: {}", st.status);
    let _guard = PeerGuard(String::from_utf8_lossy(&st.stdout).trim().to_owned());
    let end = std::time::Instant::now() + PROC_WAIT;
    let code = loop {
        if let Ok(c) = std::fs::read_to_string(&out) {
            break c.trim().parse::<u8>().expect("exit code");
        }
        assert!(
            std::time::Instant::now() < end,
            "outside pernix {args:?} hung"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let read = |ext: &str| {
        let p = out.with_extension(ext);
        let t = std::fs::read_to_string(&p).unwrap_or_default();
        let _ = std::fs::remove_file(&p);
        t
    };
    let _ = std::fs::remove_file(&out);
    CliOut {
        code,
        out: read("stdout"),
        err: read("stderr"),
    }
}

/// The newline-terminated lines of `text`: a fake in another process may still be writing the last.
pub fn complete_lines(text: &str) -> &str {
    &text[..text.rfind('\n').map_or(0, |i| i + 1)]
}
