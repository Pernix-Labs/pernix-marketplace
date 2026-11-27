//! R13 credential helpers: prompting helpers are dropped from network jobs, others run with the
//! non-interactive settings (P5 DE10). Fake helpers on a scratch PATH, a loopback HTTP stub
//! answering 401; no real keychain, config or credentials.

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::ffi::OsString;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, thread};

use pernix_model::{ItemType, Millis, Status};
use pernix_store::{GitEnv, GitOp, PROMPTING, PushPolicy, RemoteInfo, Repo, RepoOpts, StoreError};
use support::testutil::Scratch;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-credential-helper");
const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

struct Allow;
impl PushPolicy for Allow {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        true
    }
}

/// Loopback HTTP server answering every request `401` with a Basic challenge; returns the port.
fn stub_401() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    thread::spawn(move || {
        for mut c in l.incoming().flatten() {
            let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
            let mut req = Vec::new();
            let mut buf = [0u8; 1024];
            while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                match c.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => req.extend_from_slice(&buf[..n]),
                }
            }
            let _ = c.write_all(
                b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"t\"\r\n\
                  Content-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    port
}

/// Scratch with `<root>/bin` (fake helper copies) first on PATH.
struct Env {
    s: Scratch,
    bin: PathBuf,
}

impl Env {
    fn new(helpers: &[&str]) -> Self {
        let s = Scratch::new();
        let bin = s.root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        for h in helpers {
            let to = bin.join(format!("{h}{EXE}"));
            // hard link, not copy: a parallel test's fork inheriting the copy's write fd makes exec fail with ETXTBSY
            let _ = fs::remove_file(&to); // a stale link must not become a copy onto itself
            fs::hard_link(FAKE, &to)
                .or_else(|_| fs::copy(FAKE, &to).map(drop))
                .unwrap();
        }
        Self { s, bin }
    }

    fn vars(&self) -> Vec<(OsString, OsString)> {
        let (_, mut vars) = self.s.env();
        let rest = std::env::var_os("PATH").unwrap_or_default();
        let path = std::env::join_paths(
            std::iter::once(self.bin.clone()).chain(std::env::split_paths(&rest)),
        )
        .unwrap();
        vars.retain(|(k, _)| k != "PATH");
        vars.push(("PATH".into(), path));
        vars
    }

    fn global(&self, config: &str) {
        fs::write(self.s.root.join("gitconfig-global"), config).unwrap();
    }

    /// What the copy `name` recorded, `None` when never invoked.
    fn record(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.bin.join(format!("{name}{EXE}.record"))).ok()
    }

    fn open(&self, main: &Path, filter: bool) -> Repo {
        let o = RepoOpts {
            path: main,
            login: Some("alice"),
            own_logins: &[],
            policy: &Allow,
            git: GitEnv {
                clear: true,
                set: self.vars(),
                remove: Vec::new(),
                credential_filter: filter,
            },
            crash_at: None,
        };
        Repo::open(&o, Millis(0)).unwrap().0
    }

    /// Repo with one committed item and `origin` at the stub.
    fn repo(&self, port: u16) -> PathBuf {
        let main = self.s.repo("r");
        let mut repo = self.open(&main, true);
        let mut i = rules::fixture(ItemType::Spec, Status::Planned);
        i.id = rules::id(1);
        repo.create(&i, Millis(1)).unwrap();
        repo.commit(Millis(1)).unwrap();
        drop(repo);
        let url = format!("http://127.0.0.1:{port}/r.git");
        self.s.ok(&main, &["remote", "add", "origin", &url]);
        main
    }
}

fn push(repo: &mut Repo) -> StoreError {
    let job = repo.push_job().expect("push due");
    repo.record_push(job.run(), Millis(2)).unwrap_err()
}

fn fetch(repo: &mut Repo) -> StoreError {
    let job = repo.fetch_job().expect("origin");
    repo.merge_fetched(job.run(), Millis(2)).unwrap_err()
}

fn needs(op: GitOp, names: &[&str]) -> StoreError {
    StoreError::CredentialsNeeded {
        remote: "origin".into(),
        op,
        filtered: names.iter().map(|n| (*n).into()).collect(),
    }
}

fn auth_failed() -> StoreError {
    StoreError::AuthFailed {
        remote: "origin".into(),
    }
}

/// Invoked with the non-interactive settings of P3 D1 (R13.1).
fn assert_non_interactive(rec: &str) {
    for want in ["env GIT_TERMINAL_PROMPT=0\n", "env GCM_INTERACTIVE=never\n"] {
        assert!(rec.contains(want), "{want:?} missing in:\n{rec}");
    }
    assert!(rec.contains("arg get\n"), "{rec}");
}

/// DE10 evidence: on this git, `-c credential.helper=` clears a URL-scoped helper.
#[test]
fn empty_helper_clears_url_scoped_helper() {
    let e = Env::new(&["git-credential-pernixtest"]);
    e.global("[credential \"http://127.0.0.1:9\"]\n\thelper = pernixtest\n");
    let fill = |extra: &[&str]| {
        let mut c = Command::new("git");
        c.args(extra)
            .args(["credential", "fill"])
            .current_dir(&e.s.root)
            .env_clear()
            .envs(e.vars())
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = c.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"protocol=http\nhost=127.0.0.1:9\n\n")
            .unwrap();
        child.wait().unwrap();
    };
    fill(&[]);
    assert!(e.record("git-credential-pernixtest").is_some(), "control");
    fs::remove_file(e.bin.join(format!("git-credential-pernixtest{EXE}.record"))).unwrap();
    fill(&["-c", "credential.helper="]);
    assert_eq!(e.record("git-credential-pernixtest"), None);
}

/// R13.4: prompting helper never invoked, the other one invoked non-interactively, no wait
/// past the git timeout, typed `CredentialsNeeded` for push and fetch.
#[test]
fn prompting_helper_dropped_other_helper_kept() {
    let port = stub_401();
    let e = Env::new(&["git-credential-osxkeychain", "git-credential-pernixtest"]);
    // Absolute path: a bare name resolves through git's exec-path first, where a real
    // keychain helper may live; the fake must be the only one that could ever run.
    let keychain = e.bin.join(format!("git-credential-osxkeychain{EXE}"));
    e.global(&format!(
        "[credential]\n\thelper = \"{}\"\n\
         [credential \"http://127.0.0.1:{port}\"]\n\thelper = pernixtest\n",
        keychain.to_string_lossy().replace('\\', "/")
    ));
    let main = e.repo(port);
    let mut repo = e.open(&main, true);
    let t = Instant::now();
    assert_eq!(push(&mut repo), needs(GitOp::Push, &["osxkeychain"]));
    assert_eq!(fetch(&mut repo), needs(GitOp::Fetch, &["osxkeychain"]));
    assert!(t.elapsed() < Duration::from_secs(60), "{:?}", t.elapsed());
    assert_eq!(e.record("git-credential-osxkeychain"), None);
    assert_non_interactive(&e.record("git-credential-pernixtest").expect("invoked"));
    drop(repo);

    // Control: with the filter off the fake keychain helper does run.
    let mut repo = e.open(&main, false);
    assert_eq!(push(&mut repo), auth_failed());
    assert!(e.record("git-credential-osxkeychain").is_some());
}

struct Row {
    /// `PROMPTING` name, `None` for a helper that is not listed.
    entry: Option<&'static str>,
    /// Fake helper copy name (without `.exe`).
    file: &'static str,
    /// Configured value; `{bin}` is the fake helper dir. Listed helpers use the absolute fake
    /// path so a regression runs the fake, never a real helper from git's exec-path.
    helper: &'static str,
}

const ROWS: &[Row] = &[
    Row {
        entry: Some("osxkeychain"),
        file: "git-credential-osxkeychain",
        helper: "{bin}/git-credential-osxkeychain{exe}",
    },
    Row {
        entry: Some("libsecret"),
        file: "git-credential-libsecret",
        helper: "{bin}/git-credential-libsecret{exe}",
    },
    Row {
        entry: Some("gnome-keyring"),
        file: "git-credential-gnome-keyring",
        helper: "{bin}/git-credential-gnome-keyring{exe}",
    },
    Row {
        entry: None,
        file: "git-credential-pernixtest",
        helper: "pernixtest",
    },
    // Not listed (human ruling on O1): the daemon uses `gh auth git-credential`.
    Row {
        entry: None,
        file: "gh",
        helper: "!gh auth git-credential",
    },
    Row {
        entry: None,
        file: "gh",
        helper: "!'{bin}/gh' auth git-credential",
    },
];

#[test]
fn prompting_table() {
    let port = stub_401();
    for row in ROWS {
        let e = Env::new(&[row.file]);
        let bin = e.bin.to_string_lossy().replace('\\', "/");
        let helper = row.helper.replace("{bin}", &bin).replace("{exe}", EXE);
        e.global(&format!(
            "[credential \"http://127.0.0.1:{port}\"]\n\thelper = \"{}\"\n",
            helper.replace('\\', "\\\\").replace('"', "\\\"")
        ));
        let main = e.repo(port);
        let mut repo = e.open(&main, true);
        let err = push(&mut repo);
        let rec = e.record(row.file);
        match row.entry {
            Some(name) => {
                assert_eq!(err, needs(GitOp::Push, &[name]), "{helper}");
                assert_eq!(rec, None, "{helper} invoked");
            }
            None => {
                assert_eq!(err, auth_failed(), "{helper}");
                assert_non_interactive(&rec.unwrap_or_else(|| panic!("{helper} not invoked")));
            }
        }
    }
}

/// A new `PROMPTING` entry without a `prompting_table` row fails here.
#[test]
fn every_prompting_entry_has_a_row() {
    for p in PROMPTING {
        assert!(
            ROWS.iter().any(|r| r.entry == Some(p.name)),
            "no row for {}",
            p.name
        );
    }
}
