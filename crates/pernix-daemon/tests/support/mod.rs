//! Integration-test support (design "Testing Strategy"): one in-process daemon on scratch
//! state. Scratch HOME and empty git config, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`,
//! fake Orca runtime and fake `orca` CLI, UI on `127.0.0.1:0`, CLI socket/pipe under the
//! scratch dir, local bare remotes, injected clock and entropy, hyper client over TCP,
//! unix socket or named pipe. Never the real orca, gh, claude, agy or opencode.
#![allow(dead_code)] // each test binary uses a subset

pub mod world;

use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::http::HeaderMap;
use hyper_util::rt::TokioIo;
use pernix_api::peer::{Image, ProcInfo};
use pernix_api::{Opts, Running};
use pernix_engine::model::Millis;
use pernix_engine::{Clock, Config, DataDir, Entropy};
use pernix_orca::fake::FakeRuntime;
use pernix_store::GitEnv;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// Temp dir `pnx-<pid>-<n>` with a scratch HOME and empty git config files; removed on drop.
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
        std::fs::create_dir_all(root.join("home")).expect("scratch home");
        std::fs::write(root.join("tag"), tag).expect("scratch tag");
        std::fs::write(root.join("gitconfig-global"), "").expect("scratch global config");
        std::fs::write(root.join("gitconfig-system"), "").expect("scratch system config");
        Scratch { root }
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
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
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
    std::fs::copy(built, &cli).expect("copy fake-orca");
    std::fs::write(bin.join("fake-orca.cfg"), "").expect("fake-orca.cfg");
    cli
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
        let data = scratch.root.join("data");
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
            scratch,
        }
    }

    pub fn opts(&self) -> Opts {
        let cli_env: Vec<(OsString, OsString)> = self
            .scratch
            .vars()
            .into_iter()
            .filter(|(k, _)| k == "PATH" || k == "HOME" || k == "USERPROFILE")
            .collect();
        Opts {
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
                orca_install_dir: None,
                clock: Arc::clone(&self.clock) as Arc<dyn Clock>,
                entropy: Arc::clone(&self.entropy) as Arc<dyn Entropy>,
            },
            ui_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            signals: false,
            procs: self.procs.clone(),
            ack_hook: self.ack_hook.clone(),
            starts_at_login: None,
        }
    }

    pub fn start(&mut self) -> &Running {
        assert!(self.running.is_none(), "daemon already running");
        let running = pernix_api::start(self.opts()).expect("start daemon");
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
    fn orca_env(&self, _: u32) -> std::io::Result<Option<Box<str>>> {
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
    fn orca_env(&self, _: u32) -> std::io::Result<Option<Box<str>>> {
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
                let s = tokio::net::windows::named_pipe::ClientOptions::new()
                    .open(name)
                    .expect("open cli pipe");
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
