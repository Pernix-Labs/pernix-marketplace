//! The only process spawner of the store: resolves `git`, fixed flags and env, timeouts,
//! busy retry, stdin feeding (D1).

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{GitOp, StoreError};

/// Env overrides for every git child; tests inject a scratch HOME and config (R18).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitEnv {
    /// Start from an empty env instead of the user's.
    pub clear: bool,
    pub set: Vec<(OsString, OsString)>,
    pub remove: Vec<OsString>,
    /// Network jobs drop credential helpers that can raise an OS dialog (P5 DE10, R13.2).
    pub credential_filter: bool,
}

/// Every git child ever spawned by this process (R9.6 zero-spawn assertions).
pub(crate) static SPAWNS: AtomicU64 = AtomicU64::new(0);

pub(crate) const MIN_VERSION: (u32, u32, u32) = (2, 31, 0);
const NEED: &str = "2.31.0";
const LOCAL_TIMEOUT: Duration = Duration::from_secs(30);
const NETWORK_TIMEOUT: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(20);
/// Exit check spacing once both pipes hit EOF: exit is imminent, so poll tightly.
const EXIT_POLL: Duration = Duration::from_micros(200);
/// How long a finished child's pipes may stay open (a grandchild holds them) before we stop
/// waiting and return what was drained.
const DRAIN_GRACE: Duration = Duration::from_secs(1);
const BUSY_LADDER_MS: [u64; 6] = [20, 40, 80, 160, 320, 640];
const STALE_LOCK: Duration = Duration::from_secs(10);
const STDERR_MAX: usize = 512;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A resolved git binary plus the fixed prefix and env every call uses.
#[derive(Clone, Debug)]
pub(crate) struct Git {
    pub(crate) bin: PathBuf,
    /// `git version` text after `git version `.
    pub(crate) version: Box<str>,
    /// Final child env (D1 edits, then the caller's `GitEnv`).
    env: BTreeMap<OsString, OsString>,
    /// `GitEnv::credential_filter`.
    pub(crate) credential_filter: bool,
    /// `<common>`: hooks path root and stale-lock scope.
    pub(crate) common: Option<PathBuf>,
    /// Admin dir name of the data worktree under `<common>/worktrees/`.
    pub(crate) data_wt: Option<OsString>,
}

/// What a finished child left behind.
struct Out {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Git {
    /// Finds git (`--exec-path` first, D1), checks the version and fixes the env.
    pub(crate) fn resolve(env: &GitEnv, common_dir: Option<&Path>) -> Result<Self, StoreError> {
        let mut git = Self {
            bin: PathBuf::from("git"),
            version: "".into(),
            env: child_env(env),
            credential_filter: env.credential_filter,
            common: common_dir.map(Path::to_path_buf),
            data_wt: None,
        };
        let exec = git.raw(&["--exec-path"])?;
        if exec.code == Some(0) {
            let dir = String::from_utf8_lossy(&exec.stdout).trim().to_owned();
            let direct = Path::new(&dir).join(if cfg!(windows) { "git.exe" } else { "git" });
            if direct.is_file() {
                git.bin = direct;
            }
        }
        let out = git.raw(&["version"])?;
        let text = String::from_utf8_lossy(&out.stdout);
        let found = text.trim().trim_start_matches("git version ").trim();
        match parse_version(found) {
            Some(v) if v >= MIN_VERSION => {}
            _ => {
                return Err(StoreError::GitUnsupported {
                    found: found.into(),
                    need: NEED,
                });
            }
        }
        git.version = found.into();
        let has_ssh = |k: &str| git.env.contains_key(OsStr::new(k));
        if !has_ssh("GIT_SSH_COMMAND") && !has_ssh("GIT_SSH") {
            // shortcut: with no common dir only global/system config is read; fine while open passes it.
            let mut args: Vec<OsString> = Vec::new();
            if let Some(c) = &git.common {
                args.push("--git-dir".into());
                args.push(c.into());
            }
            args.extend(["config", "--get", "core.sshCommand"].map(OsString::from));
            if git.raw(&args)?.code != Some(0) {
                git.env.insert(
                    "GIT_SSH_COMMAND".into(),
                    "ssh -o BatchMode=yes -o ConnectTimeout=15".into(),
                );
            }
        }
        Ok(git)
    }

    /// Spawns with the bare env, no prefix, no retry; `GitMissing` when git is absent.
    fn raw(&self, args: &[impl AsRef<OsStr>]) -> Result<Out, StoreError> {
        let mut cmd = Command::new(&self.bin);
        cmd.args(args).env_clear().envs(&self.env);
        spawn_wait(cmd, None, LOCAL_TIMEOUT)
            .map_err(|e| missing_or_io(&e, &self.bin))?
            .ok_or(StoreError::GitTimeout {
                op: GitOp::Bootstrap,
            })
    }

    /// `git <prefix> <args>` in `dir`, stdout on success.
    pub(crate) fn run(
        &self,
        op: GitOp,
        dir: &Path,
        args: &[impl AsRef<OsStr>],
    ) -> Result<Vec<u8>, StoreError> {
        self.exec(op, dir, args, None, None, timeout(op))
    }

    /// `run` with `input` fed to stdin.
    pub(crate) fn run_input(
        &self,
        op: GitOp,
        dir: &Path,
        args: &[impl AsRef<OsStr>],
        input: &[u8],
    ) -> Result<Vec<u8>, StoreError> {
        self.exec(op, dir, args, Some(input), None, timeout(op))
    }

    /// Object contents by oid through one `cat-file --batch`.
    pub(crate) fn cat_batch(
        &self,
        op: GitOp,
        dir: &Path,
        oids: &[&str],
    ) -> Result<Vec<(String, Vec<u8>)>, StoreError> {
        let mut input = Vec::new();
        for oid in oids {
            input.extend_from_slice(oid.as_bytes());
            input.push(b'\n');
        }
        let out = self.run_input(op, dir, &["cat-file", "--batch"], &input)?;
        parse_batch(op, &out)
    }

    /// The full call: prefix, env, optional `GIT_INDEX_FILE`, timeout, busy retry, stale locks.
    pub(crate) fn exec(
        &self,
        op: GitOp,
        dir: &Path,
        args: &[impl AsRef<OsStr>],
        input: Option<&[u8]>,
        index_file: Option<&Path>,
        limit: Duration,
    ) -> Result<Vec<u8>, StoreError> {
        let mut ladder = BUSY_LADDER_MS.iter();
        let mut cleared = false;
        loop {
            let cmd = self.command(dir, args, index_file);
            let out = spawn_wait(cmd, input, limit)
                .map_err(|e| missing_or_io(&e, &self.bin))?
                .ok_or(StoreError::GitTimeout { op })?;
            if out.code == Some(0) {
                return Ok(out.stdout);
            }
            let stderr = String::from_utf8_lossy(&out.stderr);
            if !is_busy(&stderr) {
                return Err(git_error(op, &out));
            }
            if !cleared && self.clear_stale(&stderr) {
                cleared = true;
                continue;
            }
            match ladder.next() {
                Some(ms) => thread::sleep(Duration::from_millis(*ms)),
                None => return Err(StoreError::GitBusy { op }),
            }
        }
    }

    /// A copy whose children also get `kv` as `GIT_CONFIG_COUNT` pairs, in order: command scope
    /// like `-c`, but off the argv other local users can read.
    pub(crate) fn with_config(&self, kv: &[(String, String)]) -> Git {
        let mut g = self.clone();
        g.env
            .insert("GIT_CONFIG_COUNT".into(), kv.len().to_string().into());
        for (i, (k, v)) in kv.iter().enumerate() {
            g.env.insert(format!("GIT_CONFIG_KEY_{i}").into(), k.into());
            g.env
                .insert(format!("GIT_CONFIG_VALUE_{i}").into(), v.into());
        }
        g
    }

    /// Builds the child: fixed `-c` prefix and env of D1, stdio, window flag.
    pub(crate) fn command(
        &self,
        dir: &Path,
        args: &[impl AsRef<OsStr>],
        index_file: Option<&Path>,
    ) -> Command {
        let hooks = match &self.common {
            Some(c) => c.join("pernix").join("no-hooks"),
            None => std::env::temp_dir().join("pernix").join("no-hooks"),
        };
        let mut hooks_kv = OsString::from("core.hooksPath=");
        hooks_kv.push(&hooks);
        let mut cmd = Command::new(&self.bin);
        cmd.arg("-c").arg(hooks_kv);
        for kv in [
            "gc.auto=0",
            "maintenance.auto=false",
            "core.autocrlf=false",
            "core.safecrlf=false",
            "core.fsmonitor=false",
            "commit.gpgSign=false",
            "user.useConfigOnly=true",
            "core.askPass=",
            "credential.interactive=never",
            "advice.detachedHead=false",
        ] {
            cmd.args(["-c", kv]);
        }
        if cfg!(windows) {
            cmd.args(["-c", "core.longpaths=true"]);
        }
        cmd.args(args).current_dir(dir).env_clear().envs(&self.env);
        if let Some(ix) = index_file {
            cmd.env("GIT_INDEX_FILE", ix);
        }
        cmd
    }

    /// Removes a lock older than 10 s left by a killed child, only in the store's own spots (D1).
    fn clear_stale(&self, stderr: &str) -> bool {
        let (Some(common), Some(lock)) = (&self.common, lock_path(stderr)) else {
            return false;
        };
        let (Ok(common), Ok(lock)) = (common.canonicalize(), Path::new(lock).canonicalize()) else {
            return false;
        };
        let in_data_wt = self
            .data_wt
            .as_ref()
            .is_some_and(|id| lock.starts_with(common.join("worktrees").join(id)));
        let ref_lock = lock == common.join("refs").join("heads").join("pernix.lock");
        let old = std::fs::metadata(&lock)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > STALE_LOCK));
        (in_data_wt || ref_lock) && old && std::fs::remove_file(&lock).is_ok()
    }
}

/// Spawn counter for R9.6 tests.
#[cfg(test)]
pub(crate) fn spawns() -> u64 {
    SPAWNS.load(Ordering::Relaxed)
}

fn timeout(op: GitOp) -> Duration {
    match op {
        GitOp::Fetch | GitOp::Push => NETWORK_TIMEOUT,
        _ => LOCAL_TIMEOUT,
    }
}

/// User env (or none), minus `GIT_*` and askpass vars, plus the fixed vars, then the caller's edits.
fn child_env(env: &GitEnv) -> BTreeMap<OsString, OsString> {
    let keep = ["GIT_SSH", "GIT_SSH_COMMAND", "GIT_SSH_VARIANT"];
    let mut map: BTreeMap<OsString, OsString> = if env.clear {
        BTreeMap::new()
    } else {
        std::env::vars_os().collect()
    };
    map.retain(|k, _| {
        let k = k.to_string_lossy();
        let git = k.starts_with("GIT_") && !keep.contains(&k.as_ref());
        !git && k != "SSH_ASKPASS"
    });
    for (k, v) in [
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GCM_INTERACTIVE", "never"),
        ("SSH_ASKPASS_REQUIRE", "never"),
        ("LC_ALL", "C"),
        ("LANGUAGE", ""),
    ] {
        map.insert(k.into(), v.into());
    }
    for (k, v) in &env.set {
        map.insert(k.clone(), v.clone());
    }
    for k in &env.remove {
        map.remove(k);
    }
    map
}

/// Runs to exit or `limit`; `Ok(None)` = killed on timeout. Pipes drain on detached threads and are
/// awaited at most `DRAIN_GRACE` after exit, so a grandchild that keeps them open (an ssh
/// ControlMaster) cannot stall the call.
fn spawn_wait(
    mut cmd: Command,
    input: Option<&[u8]>,
    limit: Duration,
) -> std::io::Result<Option<Out>> {
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn()?;
    SPAWNS.fetch_add(1, Ordering::Relaxed);
    let (eof_tx, eof) = mpsc::channel();
    let stdout = drain(child.stdout.take(), eof_tx.clone());
    let stderr = drain(child.stderr.take(), eof_tx);
    if let (Some(mut pipe), Some(bytes)) = (child.stdin.take(), input) {
        let bytes = bytes.to_vec();
        // Detached: write errors (child exited early) surface as the child's own exit status, and
        // a grandchild holding stdin must not stall the call.
        thread::spawn(move || drop(pipe.write_all(&bytes)));
    }
    let Some(code) = wait(&mut child, &eof, limit)? else {
        return Ok(None);
    };
    // Both drains done disconnects the channel; a held pipe times out instead.
    let _ = eof.recv_timeout(DRAIN_GRACE);
    let take =
        |b: &Arc<Mutex<Vec<u8>>>| std::mem::take(&mut *b.lock().unwrap_or_else(|e| e.into_inner()));
    Ok(Some(Out {
        code,
        stdout: take(&stdout),
        stderr: take(&stderr),
    }))
}

/// Reads `pipe` to EOF into the shared buffer; dropping `eof` at the end wakes `wait`.
fn drain(pipe: Option<impl Read + Send + 'static>, eof: Sender<()>) -> Arc<Mutex<Vec<u8>>> {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let out = Arc::clone(&buf);
    thread::spawn(move || {
        if let Some(mut p) = pipe {
            let mut chunk = [0u8; 8192];
            loop {
                match p.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => out
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .extend_from_slice(&chunk[..n]),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        }
        drop(eof);
    });
    buf
}

/// Sleeps until both pipes close (the child is exiting) or 20 ms pass, then checks for exit;
/// kills at `limit` and returns `None`. No fixed floor per call.
fn wait(
    child: &mut Child,
    eof: &Receiver<()>,
    limit: Duration,
) -> std::io::Result<Option<Option<i32>>> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status.code()));
        }
        let left = limit.saturating_sub(start.elapsed());
        if left.is_zero() {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        match eof.recv_timeout(left.min(POLL)) {
            Err(RecvTimeoutError::Disconnected) => thread::sleep(left.min(EXIT_POLL)),
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn missing_or_io(e: &std::io::Error, bin: &Path) -> StoreError {
    match e.kind() {
        std::io::ErrorKind::NotFound => StoreError::GitMissing,
        kind => StoreError::Io {
            path: bin.to_path_buf(),
            kind,
        },
    }
}

fn git_error(op: GitOp, out: &Out) -> StoreError {
    let cut = &out.stderr[..out.stderr.len().min(STDERR_MAX)];
    StoreError::Git {
        op,
        code: out.code,
        stderr: String::from_utf8_lossy(cut).into(),
    }
}

/// `2.54.0 (Apple Git-157)`, `2.47.1.windows.1` → (major, minor, patch).
pub(crate) fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text.split_whitespace().next()?.split('.');
    let mut num = || parts.next()?.parse::<u32>().ok();
    Some((num()?, num()?, num().unwrap_or(0)))
}

/// Lock contention by another git (D1): only a held `.lock` file. Other `cannot lock ref`
/// failures (CAS mismatch, D/F conflict) stay a plain `Git` error.
pub(crate) fn is_busy(stderr: &str) -> bool {
    let cas = stderr.contains("but expected") || stderr.contains("reference already exists");
    lock_path(stderr).is_some() && !cas
}

/// The path in `Unable to create '<path>.lock'`.
fn lock_path(stderr: &str) -> Option<&str> {
    let rest = stderr.split("Unable to create '").nth(1)?;
    let path = &rest[..rest.find('\'')?];
    path.ends_with(".lock").then_some(path)
}

/// `cat-file --batch` output: `<oid> <type> <size>\n<bytes>\n` per object.
fn parse_batch(op: GitOp, mut out: &[u8]) -> Result<Vec<(String, Vec<u8>)>, StoreError> {
    let bad = |what: &[u8]| StoreError::Git {
        op,
        code: None,
        stderr: String::from_utf8_lossy(&what[..what.len().min(STDERR_MAX)]).into(),
    };
    let mut objs = Vec::new();
    while !out.is_empty() {
        let nl = out
            .iter()
            .position(|b| *b == b'\n')
            .ok_or_else(|| bad(out))?;
        let header = &out[..nl];
        let text = String::from_utf8_lossy(header);
        let mut f = text.split(' ');
        let (Some(oid), Some(_kind), Some(size)) = (f.next(), f.next(), f.next()) else {
            return Err(bad(header)); // `<oid> missing`
        };
        let size: usize = size.parse().map_err(|_| bad(header))?;
        let body = out.get(nl + 1..nl + 1 + size).ok_or_else(|| bad(header))?;
        objs.push((oid.to_owned(), body.to_vec()));
        out = out.get(nl + 2 + size..).unwrap_or_default();
    }
    Ok(objs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::Scratch;
    use std::fs::{self, File};
    use std::time::SystemTime;

    fn scratch_git(s: &Scratch, common: Option<&Path>) -> Git {
        let (clear, set) = s.env();
        let env = GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        };
        Git::resolve(&env, common).expect("resolve git")
    }

    #[test]
    fn argv_and_env_carry_every_d1_override() {
        let s = Scratch::new();
        let common = s.root.join("common");
        // The test process env is the "user" env; GIT_* and askpass vars must not pass through.
        let leaky = GitEnv {
            clear: false,
            set: vec![("KEEP_ME".into(), "1".into())],
            remove: vec!["LANGUAGE".into()],
            credential_filter: false,
        };
        let mut env = child_env(&leaky);
        for k in ["GIT_DIR", "GIT_ASKPASS", "SSH_ASKPASS", "GIT_INDEX_FILE"] {
            assert!(!env.contains_key(OsStr::new(k)), "{k} leaked");
        }
        assert_eq!(env.get(OsStr::new("KEEP_ME")), Some(&"1".into()));
        assert!(
            !env.contains_key(OsStr::new("LANGUAGE")),
            "caller remove applies last"
        );
        // Keep list survives the GIT_* sweep.
        env = child_env(&GitEnv {
            clear: true,
            set: vec![("GIT_SSH_VARIANT".into(), "ssh".into())],
            remove: Vec::new(),
            credential_filter: false,
        });
        assert!(env.contains_key(OsStr::new("GIT_SSH_VARIANT")));

        let git = scratch_git(&s, Some(&common));
        let cmd = git.command(&s.root, &["status"], Some(Path::new("/x/index")));
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let hooks = format!(
            "core.hooksPath={}",
            common.join("pernix").join("no-hooks").display()
        );
        let mut want = vec![
            hooks.as_str(),
            "gc.auto=0",
            "maintenance.auto=false",
            "core.autocrlf=false",
            "core.safecrlf=false",
            "core.fsmonitor=false",
            "commit.gpgSign=false",
            "user.useConfigOnly=true",
            "core.askPass=",
            "credential.interactive=never",
            "advice.detachedHead=false",
        ];
        if cfg!(windows) {
            want.push("core.longpaths=true");
        }
        for kv in &want {
            let at = args.iter().position(|a| a == kv).expect(kv);
            assert_eq!(args[at - 1], "-c", "{kv}");
        }
        assert_eq!(args.last().map(String::as_str), Some("status"));
        let envs: BTreeMap<String, Option<String>> = cmd
            .get_envs()
            .map(|(k, v)| {
                let v = v.map(|v| v.to_string_lossy().into_owned());
                (k.to_string_lossy().into_owned(), v)
            })
            .collect();
        for (k, v) in [
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GCM_INTERACTIVE", "never"),
            ("SSH_ASKPASS_REQUIRE", "never"),
            ("LC_ALL", "C"),
            ("LANGUAGE", ""),
            (
                "GIT_SSH_COMMAND",
                "ssh -o BatchMode=yes -o ConnectTimeout=15",
            ),
            ("GIT_INDEX_FILE", "/x/index"),
        ] {
            assert_eq!(envs.get(k), Some(&Some(v.to_owned())), "{k}");
        }
        // Scratch config reaches the child: caller set wins over the GIT_* sweep.
        assert!(envs.contains_key("GIT_CONFIG_GLOBAL"));
    }

    #[test]
    fn ssh_default_skipped_when_user_has_one() {
        let s = Scratch::new();
        let (clear, mut set) = s.env();
        set.push(("GIT_SSH_COMMAND".into(), "my-ssh".into()));
        let git = Git::resolve(
            &GitEnv {
                clear,
                set,
                remove: Vec::new(),
                credential_filter: false,
            },
            None,
        )
        .expect("resolve");
        assert_eq!(
            git.env.get(OsStr::new("GIT_SSH_COMMAND")),
            Some(&"my-ssh".into())
        );

        fs::write(
            s.root.join("gitconfig-global"),
            "[core]\n\tsshCommand = cfg-ssh\n",
        )
        .expect("config");
        let git = scratch_git(&s, None);
        assert!(!git.env.contains_key(OsStr::new("GIT_SSH_COMMAND")));
    }

    #[test]
    fn version_parsing() {
        assert_eq!(parse_version("2.54.0 (Apple Git-157)"), Some((2, 54, 0)));
        assert_eq!(parse_version("2.47.1.windows.1"), Some((2, 47, 1)));
        assert_eq!(parse_version("2.31"), Some((2, 31, 0)));
        assert_eq!(parse_version("junk"), None);
        assert!(parse_version("2.30.9").expect("v") < MIN_VERSION);
        assert!(parse_version("2.31.0").expect("v") >= MIN_VERSION);
    }

    #[test]
    fn stderr_classification() {
        let held = "fatal: Unable to create '/r/.git/index.lock': File exists.\n\nAnother git process seems to be running";
        assert!(is_busy(held));
        assert_eq!(lock_path(held), Some("/r/.git/index.lock"));
        assert!(is_busy(
            "error: cannot lock ref 'refs/heads/pernix': Unable to create '/r/.git/refs/heads/pernix.lock': File exists."
        ));
        assert!(!is_busy(
            "fatal: update_ref failed for ref 'refs/heads/pernix': cannot lock ref 'refs/heads/pernix': is at 1111 but expected 2222"
        ));
        assert!(!is_busy(
            "error: cannot lock ref 'refs/heads/a/b': 'refs/heads/a' exists; cannot create 'refs/heads/a/b'"
        ));
        assert!(!is_busy("fatal: not a git repository"));
    }

    #[test]
    fn batch_parsing() {
        let out = b"aa blob 3\nabc\nbb blob 0\n\n";
        let objs = parse_batch(GitOp::Merge, out).expect("parse");
        assert_eq!(
            objs,
            vec![("aa".into(), b"abc".to_vec()), ("bb".into(), Vec::new())]
        );
        assert!(parse_batch(GitOp::Merge, b"cc missing\n").is_err());
    }

    #[test]
    fn real_git_resolves_runs_and_cats() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let git = scratch_git(&s, None);
        assert!(parse_version(&git.version).expect("version") >= MIN_VERSION);
        assert!(git.bin.is_absolute() || git.bin == Path::new("git"));

        let before = spawns();
        let head = git
            .run(GitOp::Commit, &repo, &["rev-parse", "HEAD"])
            .expect("rev-parse");
        assert!(spawns() > before); // global counter: parallel tests also spawn
        let head = String::from_utf8(head).expect("utf-8");
        let head = head.trim();

        let blob = git
            .run_input(
                GitOp::Save,
                &repo,
                &["hash-object", "-w", "--stdin"],
                b"hi\n",
            )
            .expect("hash-object");
        let blob = String::from_utf8(blob).expect("utf-8");
        let objs = git
            .cat_batch(GitOp::Merge, &repo, &[blob.trim(), head])
            .expect("cat");
        assert_eq!(objs[0].1, b"hi\n");
        assert!(objs[1].1.starts_with(b"tree "));

        let err = git
            .run(GitOp::Config, &repo, &["no-such-command"])
            .unwrap_err();
        assert!(matches!(err, StoreError::Git { op: GitOp::Config, code: Some(c), .. } if c != 0));
    }

    #[test]
    fn rev_parse_median_under_15ms_in_release() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let git = scratch_git(&s, None);
        let mut times: Vec<Duration> = (0..20)
            .map(|_| {
                let t = Instant::now();
                git.run(GitOp::Commit, &repo, &["rev-parse", "HEAD"])
                    .expect("rev-parse");
                t.elapsed()
            })
            .collect();
        times.sort();
        let median = times[10];
        eprintln!("git rev-parse HEAD: median {median:?} over 20 runs");
        if cfg!(not(debug_assertions)) {
            assert!(median < Duration::from_millis(15), "median {median:?}");
        }
    }

    #[test]
    fn df_ref_conflict_is_git_not_busy() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let git = scratch_git(&s, None);
        git.run(GitOp::Commit, &repo, &["branch", "a"])
            .expect("branch a");
        let err = git
            .run(
                GitOp::Commit,
                &repo,
                &["update-ref", "refs/heads/a/b", "HEAD"],
            )
            .unwrap_err();
        assert!(
            matches!(
                err,
                StoreError::Git {
                    op: GitOp::Commit,
                    ..
                }
            ),
            "{err:?}"
        );
    }

    // Windows std resolves the program against the parent's PATH, not the child's, so it finds the runner's git.
    #[cfg(not(windows))]
    #[test]
    fn missing_git() {
        let env = GitEnv {
            clear: true,
            set: vec![("PATH".into(), "/nonexistent-pernix".into())],
            remove: Vec::new(),
            credential_filter: false,
        };
        assert_eq!(
            Git::resolve(&env, None).unwrap_err(),
            StoreError::GitMissing
        );
    }

    #[test]
    fn hooks_never_run() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let marker = s.root.join("hook-ran");
        let hook = repo.join(".git").join("hooks").join("pre-commit");
        fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).expect("hook");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).expect("chmod");
        }
        let git = scratch_git(&s, Some(&repo.join(".git")));
        git.run(
            GitOp::Commit,
            &repo,
            &["commit", "-q", "--allow-empty", "-m", "x"],
        )
        .expect("commit");
        assert!(!marker.exists());
    }

    /// Repo plus a data worktree whose admin dir is `<common>/worktrees/data`.
    fn with_data_wt(s: &Scratch) -> (PathBuf, PathBuf, Git) {
        let repo = s.repo("r");
        let wt = s.root.join("data");
        s.ok(
            &repo,
            &["worktree", "add", "-q", "--detach", &wt.to_string_lossy()],
        );
        let common = repo.join(".git");
        let mut git = scratch_git(s, Some(&common));
        git.data_wt = Some("data".into());
        let lock = common.join("worktrees").join("data").join("index.lock");
        File::create(&lock).expect("lock");
        (wt, lock, git)
    }

    #[test]
    fn fresh_lock_is_busy_after_ladder() {
        let s = Scratch::new();
        let (wt, lock, git) = with_data_wt(&s);
        fs::write(wt.join("f"), "x").expect("file");
        let t = Instant::now();
        let err = git.run(GitOp::Save, &wt, &["add", "f"]).unwrap_err();
        assert_eq!(err, StoreError::GitBusy { op: GitOp::Save });
        assert!(t.elapsed() >= Duration::from_millis(1260));
        assert!(lock.exists(), "a live lock is never removed");
    }

    #[test]
    fn stale_lock_in_data_wt_is_removed() {
        let s = Scratch::new();
        let (wt, lock, git) = with_data_wt(&s);
        let old = SystemTime::now() - Duration::from_secs(60);
        File::options()
            .write(true)
            .open(&lock)
            .and_then(|f| f.set_modified(old))
            .expect("age lock");
        fs::write(wt.join("f"), "x").expect("file");
        git.run(GitOp::Save, &wt, &["add", "f"])
            .expect("add after stale lock");
        assert!(!lock.exists());
    }

    #[test]
    fn timeout_kills() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let git = scratch_git(&s, None);
        let t = Instant::now();
        let err = git
            .exec(
                GitOp::Fetch,
                &repo,
                &["-c", "alias.zz=!sleep 5", "zz"],
                None,
                None,
                Duration::from_secs(1),
            )
            .unwrap_err();
        assert_eq!(err, StoreError::GitTimeout { op: GitOp::Fetch });
        assert!(t.elapsed() < Duration::from_secs(4));
    }

    /// A grandchild that outlives git and holds stdout/stderr (an ssh ControlMaster) must not
    /// hold the call past `DRAIN_GRACE`.
    #[cfg(unix)]
    #[test]
    fn held_pipe_returns_after_grace() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let git = scratch_git(&s, None);
        let t = Instant::now();
        let out = git
            .exec(
                GitOp::Fetch,
                &repo,
                &["-c", "alias.zz=!sleep 30 & echo ok", "zz"],
                None,
                None,
                Duration::from_secs(20),
            )
            .expect("alias runs");
        assert_eq!(out, b"ok\n");
        assert!(
            t.elapsed() < DRAIN_GRACE + Duration::from_secs(2),
            "{:?}",
            t.elapsed()
        );
    }
}
