//! Fetch and push jobs, results, stderr classification, URL owner, push policy (R10, R11, D15).

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::crash::{self, CrashPoint};
use crate::error::{GitOp, StoreError};
use crate::git::Git;
use crate::worktree::REMOTE_BRANCH;

/// The only remote the store talks to (D15).
pub(crate) const ORIGIN: &str = "origin";

/// A fetch that runs without borrowing `Repo` (D2).
#[derive(Debug)]
pub struct FetchJob {
    pub(crate) git: Git,
    pub(crate) dir: PathBuf,
}

impl FetchJob {
    /// Moves only `refs/remotes/origin/pernix`; the store merges (D4).
    pub fn run(&self) -> FetchResult {
        let args = [
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-recurse-submodules",
            ORIGIN,
            "+refs/heads/pernix:refs/remotes/origin/pernix",
        ];
        let (git, filtered) = match helper_args(&self.git, &self.dir) {
            Ok(h) => h,
            Err(e) => return FetchResult(Err(e)),
        };
        let r = match git.run(GitOp::Fetch, &self.dir, &args) {
            Ok(_) => git
                .run(GitOp::Fetch, &self.dir, &["rev-parse", REMOTE_BRANCH])
                .map(|out| Some(String::from_utf8_lossy(out.trim_ascii()).into_owned())),
            Err(StoreError::Git { stderr, .. }) if stderr.contains("couldn't find remote ref") => {
                Ok(None) // R10.11: the remote has no data branch yet
            }
            Err(e) => Err(needs_credentials(classify(e), GitOp::Fetch, filtered)),
        };
        FetchResult(r)
    }
}

/// A push that runs without borrowing `Repo` (D2).
#[derive(Debug)]
pub struct PushJob {
    pub(crate) git: Git,
    pub(crate) dir: PathBuf,
    /// The local tip being pushed.
    pub(crate) tip: String,
    pub(crate) crash: Option<CrashPoint>,
}

impl PushJob {
    /// Pushes only the data branch, never forced (R11.3).
    pub fn run(&self) -> PushResult {
        // Rejection hints are the only non-ff signal left: the porcelain stdout is dropped on a
        // non-zero exit, so a user config that turns them off is overridden here.
        let args = [
            "-c",
            "advice.pushUpdateRejected=true",
            "-c",
            "advice.pushNonFFCurrent=true",
            "-c",
            "advice.pushNonFFMatching=true",
            "-c",
            "advice.pushFetchFirst=true",
            "push",
            "--porcelain",
            "--no-verify",
            ORIGIN,
            "refs/heads/pernix:refs/heads/pernix",
        ];
        let (git, filtered) = match helper_args(&self.git, &self.dir) {
            Ok(h) => h,
            Err(e) => {
                return PushResult {
                    tip: self.tip.clone(),
                    r: Err(PushFail::Other(e)),
                };
            }
        };
        let r = if self.crash == Some(CrashPoint::PushSpawned) {
            // R17.6: a zero time limit kills the child git right after spawn, mid-push.
            git.exec(GitOp::Push, &self.dir, &args, None, None, Duration::ZERO)
        } else {
            git.run(GitOp::Push, &self.dir, &args)
        };
        crash::hit(self.crash, CrashPoint::PushSpawned);
        PushResult {
            tip: self.tip.clone(),
            r: r.map(drop).map_err(|e| match classify_push(e) {
                PushFail::Other(e) => PushFail::Other(needs_credentials(e, GitOp::Push, filtered)),
                ff => ff,
            }),
        }
    }
}

/// A credential helper known to raise an OS dialog (P5 DE10), dropped from network jobs.
#[derive(Clone, Copy, Debug)]
pub struct Prompting {
    pub name: &'static str,
    pub matches: fn(&HelperCmd<'_>) -> bool,
}

/// A configured `credential.*helper` value, parsed once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HelperCmd<'a> {
    /// `!` shell helper.
    pub shell: bool,
    /// First word, quotes removed, basename, minus `git-credential-` and `.exe`.
    pub program: &'a str,
    /// The words after the first.
    pub rest: &'a str,
}

impl<'a> HelperCmd<'a> {
    pub fn parse(value: &'a str) -> Self {
        let v = value.trim_start();
        let (shell, v) = v
            .strip_prefix('!')
            .map_or((false, v), |r| (true, r.trim_start()));
        let (word, rest) = match v.chars().next() {
            Some(q @ ('\'' | '"')) => {
                let inner = &v[1..];
                inner.split_once(q).unwrap_or((inner, ""))
            }
            _ => v.split_once(char::is_whitespace).unwrap_or((v, "")),
        };
        let base = word.rsplit(['/', '\\']).next().unwrap_or(word);
        let base = base.strip_prefix("git-credential-").unwrap_or(base);
        let program = base.strip_suffix(".exe").unwrap_or(base);
        Self {
            shell,
            program,
            rest: rest.trim(),
        }
    }
}

/// Helpers treated as prompting (design `PROMPTING` table, R13.2). `gh auth git-credential` is
/// not listed: the daemon uses it (human ruling on O1, option 2).
pub const PROMPTING: &[Prompting] = &[
    Prompting {
        name: "osxkeychain",
        matches: |h| h.program == "osxkeychain",
    },
    Prompting {
        name: "libsecret",
        matches: |h| h.program == "libsecret",
    },
    Prompting {
        name: "gnome-keyring",
        matches: |h| h.program == "gnome-keyring",
    },
];

/// The `PROMPTING` entry matching `value`, if any.
fn prompting(value: &str) -> Option<&'static str> {
    let h = HelperCmd::parse(value);
    PROMPTING.iter().find(|p| (p.matches)(&h)).map(|p| p.name)
}

/// DE10 config, as env so a helper value never reaches argv: `credential.helper=` (clears every
/// configured helper, URL-scoped included), then each configured helper not in `PROMPTING`, same
/// key and config order. Also returns the names that filtered something. `git` unchanged when
/// the filter is off.
fn helper_args(git: &Git, dir: &Path) -> Result<(Git, Vec<Box<str>>), StoreError> {
    if !git.credential_filter {
        return Ok((git.clone(), Vec::new()));
    }
    let args = [
        "config",
        "--null",
        "--get-regexp",
        r"^credential\.(.+\.)?helper$",
    ];
    let out = match git.run(GitOp::Config, dir, &args) {
        Ok(out) => out,
        Err(StoreError::Git { code: Some(1), .. }) => Vec::new(), // no helper configured
        Err(e) => return Err(e),
    };
    // shortcut: lossy UTF-8 would mangle one re-added helper (it then fails, never prompts);
    // upgrade if a user reports one.
    let out = String::from_utf8_lossy(&out);
    let mut kv = vec![("credential.helper".to_owned(), String::new())];
    let mut filtered: Vec<Box<str>> = Vec::new();
    for entry in out.split('\0').filter(|e| !e.is_empty()) {
        // A valueless helper key is a git config error either way; it is dropped.
        let Some((key, value)) = entry.split_once('\n') else {
            continue;
        };
        match prompting(value) {
            Some(name) if !filtered.iter().any(|f| &**f == name) => filtered.push(name.into()),
            Some(_) => {}
            None => kv.push((key.to_owned(), value.to_owned())),
        }
    }
    Ok((git.with_config(&kv), filtered))
}

/// `AuthFailed` after helpers were filtered becomes `CredentialsNeeded` (R13.3).
fn needs_credentials(e: StoreError, op: GitOp, filtered: Vec<Box<str>>) -> StoreError {
    match e {
        StoreError::AuthFailed { remote } if !filtered.is_empty() => {
            StoreError::CredentialsNeeded {
                remote,
                op,
                filtered: filtered.into(),
            }
        }
        e => e,
    }
}

/// What `FetchJob::run` saw; folded back by `Repo::merge_fetched`.
/// `Ok(None)`: the remote has no data branch.
#[derive(Debug)]
pub struct FetchResult(pub(crate) Result<Option<String>, StoreError>);

/// What `PushJob::run` saw; folded back by `Repo::record_push`.
#[derive(Debug)]
pub struct PushResult {
    pub(crate) tip: String,
    pub(crate) r: Result<(), PushFail>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PushFail {
    /// The remote moved since our last fetch (R11.4).
    NonFastForward,
    Other(StoreError),
}

/// The `origin` remote as the policy sees it.
#[derive(Clone, Copy, Debug)]
pub struct RemoteInfo<'a> {
    pub url: &'a str,
    /// Host as written in the URL, `None` when the URL form is unknown.
    pub host: Option<&'a str>,
    /// Repo owner from the URL path.
    pub owner: Option<&'a str>,
    /// The clone's `pernix.user`.
    pub login: &'a str,
    /// Local git config `pernix.push`.
    pub push_flag: bool,
}

/// Decides whether the store pushes to a remote (R11.2, D15).
pub trait PushPolicy {
    fn allows(&self, r: &RemoteInfo<'_>) -> bool;
}

/// `pernix.push == true`, or a GitHub remote whose owner is the login (DC2).
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultPolicy;

impl PushPolicy for DefaultPolicy {
    fn allows(&self, r: &RemoteInfo<'_>) -> bool {
        let github = r.host.is_some_and(|h| {
            h.eq_ignore_ascii_case("github.com") || h.eq_ignore_ascii_case("ssh.github.com")
        });
        r.push_flag || (github && r.owner.is_some_and(|o| o.eq_ignore_ascii_case(r.login)))
    }
}

/// `(host, owner)` of `scheme://[user@]host[:port]/O/R` or scp-like `[user@]host:O/R` (D15).
pub(crate) fn host_owner(url: &str) -> (Option<&str>, Option<&str>) {
    let (auth, path) = if let Some((_, rest)) = url.split_once("://") {
        let (auth, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
        (host.split_once(':').map_or(host, |(h, _)| h), path)
    } else {
        // scp-like needs a `:` before any `/` (otherwise it is a local path).
        match url.split_once(':') {
            Some((auth, path)) if !auth.contains('/') && !auth.is_empty() => {
                (auth.rsplit_once('@').map_or(auth, |(_, h)| h), path)
            }
            _ => return (None, None),
        }
    };
    let host = Some(auth).filter(|h| !h.is_empty());
    let mut segs = path.trim_start_matches('/').split('/');
    let owner = segs.next().filter(|o| !o.is_empty());
    let repo = segs.next().filter(|r| !r.is_empty());
    (host, owner.filter(|_| repo.is_some() && host.is_some()))
}

/// `AuthFailed` or `Network` for a failed fetch or push; other errors pass through.
fn classify(e: StoreError) -> StoreError {
    let StoreError::Git { stderr, .. } = &e else {
        return e;
    };
    let low = stderr.to_ascii_lowercase();
    let auth = [
        "authentication failed",
        "permission denied",
        "could not read username",
        "could not read password",
        "unable to get password from user", // `credential.interactive=never` (D1)
        "terminal prompts disabled",
        "invalid username or password",
        "returned error: 401",
        "returned error: 403",
        "host key verification failed",
    ];
    if auth.iter().any(|m| low.contains(m)) {
        return StoreError::AuthFailed {
            remote: ORIGIN.into(),
        };
    }
    let detail = stderr
        .lines()
        .map(|l| l.trim().trim_start_matches("fatal: ").trim())
        .find(|l| !l.is_empty())
        .unwrap_or("git failed");
    StoreError::Network {
        remote: ORIGIN.into(),
        detail: detail.into(),
    }
}

/// Non-fast-forward, a remote rejection with its reason (remote lines), or `classify`.
fn classify_push(e: StoreError) -> PushFail {
    let StoreError::Git { stderr, .. } = &e else {
        return PushFail::Other(e);
    };
    let non_ff = [
        "Updates were rejected because",
        "(non-fast-forward)",
        "(fetch first)",
    ];
    if non_ff.iter().any(|m| stderr.contains(m)) {
        return PushFail::NonFastForward;
    }
    if !stderr.contains("failed to push some refs") {
        return PushFail::Other(classify(e));
    }
    let remote: Vec<&str> = stderr
        .lines()
        .filter_map(|l| l.strip_prefix("remote:"))
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let auth = classify(e.clone());
    if matches!(auth, StoreError::AuthFailed { .. }) {
        return PushFail::Other(auth);
    }
    let reason = if remote.is_empty() {
        "remote rejected".to_owned()
    } else {
        remote.join("; ")
    };
    PushFail::Other(StoreError::PushRejected {
        remote: ORIGIN.into(),
        reason: reason.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_err(stderr: &str) -> StoreError {
        StoreError::Git {
            op: GitOp::Push,
            code: Some(1),
            stderr: stderr.into(),
        }
    }

    /// A re-added helper can embed a token; it must never reach the git argv (visible in `ps`).
    #[test]
    fn re_added_helpers_stay_off_argv() {
        let s = crate::testutil::Scratch::new();
        let dir = s.repo("r");
        let helper = "!f() { echo password=tok-5ecret; }; f";
        s.ok(&dir, &["config", "credential.helper", helper]);
        let (clear, set) = s.env();
        let env = crate::GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: true,
        };
        let git = Git::resolve(&env, None).unwrap();
        let (git, _) = helper_args(&git, &dir).unwrap();
        let cmd = git.command(&dir, &["fetch"], None);
        let has = |s: &std::ffi::OsStr| s.to_string_lossy().contains("tok-5ecret");
        assert!(!cmd.get_args().any(has), "{cmd:?}");
        assert!(
            cmd.get_envs().any(|(_, v)| v.is_some_and(has)),
            "helper not re-added"
        );
    }

    #[test]
    fn helper_cmd_parse_and_prompting() {
        let cases = [
            ("osxkeychain", false, "osxkeychain", ""),
            (
                "/usr/lib/git-core/git-credential-libsecret",
                false,
                "libsecret",
                "",
            ),
            (
                r"C:\bin\git-credential-gnome-keyring.exe",
                false,
                "gnome-keyring",
                "",
            ),
            ("store --file x", false, "store", "--file x"),
            ("!gh auth git-credential", true, "gh", "auth git-credential"),
            (
                r"!'C:\Program Files\GitHub CLI\gh.exe' auth git-credential",
                true,
                "gh",
                "auth git-credential",
            ),
            ("", false, "", ""),
        ];
        for (v, shell, program, rest) in cases {
            assert_eq!(
                HelperCmd::parse(v),
                HelperCmd {
                    shell,
                    program,
                    rest
                },
                "{v}"
            );
        }
        assert_eq!(prompting("osxkeychain"), Some("osxkeychain"));
        assert_eq!(prompting("!/opt/bin/gh auth git-credential"), None);
        assert_eq!(prompting("manager"), None);
    }

    #[test]
    fn owner_parsing() {
        let cases: [(&str, Option<&str>, Option<&str>); 13] = [
            (
                "git@github.com:Alice/repo.git",
                Some("github.com"),
                Some("Alice"),
            ),
            (
                "git@github.com:alice/repo",
                Some("github.com"),
                Some("alice"),
            ),
            ("github.com:alice/repo", Some("github.com"), Some("alice")),
            (
                "ssh://git@github.com/alice/repo.git",
                Some("github.com"),
                Some("alice"),
            ),
            (
                "ssh://git@ssh.github.com:443/alice/repo",
                Some("ssh.github.com"),
                Some("alice"),
            ),
            (
                "ssh://github.com/alice/repo",
                Some("github.com"),
                Some("alice"),
            ),
            (
                "https://github.com/alice/repo.git",
                Some("github.com"),
                Some("alice"),
            ),
            (
                "https://tok@GitHub.com/alice/repo",
                Some("GitHub.com"),
                Some("alice"),
            ),
            (
                "https://u:p@github.com:8443/alice/repo",
                Some("github.com"),
                Some("alice"),
            ),
            ("https://github.com/alice", Some("github.com"), None),
            ("file:///srv/remote.git", None, None),
            ("/srv/remote.git", None, None),
            ("../remote.git", None, None),
        ];
        for (url, host, owner) in cases {
            assert_eq!(host_owner(url), (host, owner), "{url}");
        }
    }

    #[test]
    fn default_policy() {
        let info = |url, login, push_flag| {
            let (host, owner) = host_owner(url);
            DefaultPolicy.allows(&RemoteInfo {
                url,
                host,
                owner,
                login,
                push_flag,
            })
        };
        assert!(info("git@github.com:Alice/r.git", "alice", false));
        assert!(info("ssh://git@ssh.github.com:443/alice/r", "alice", false));
        assert!(!info("git@github.com:pernix-labs/r.git", "alice", false));
        assert!(info("git@github.com:pernix-labs/r.git", "alice", true));
        assert!(!info("git@gitlab.com:alice/r.git", "alice", false));
        assert!(!info("/srv/r.git", "alice", false));
        assert!(info("/srv/r.git", "alice", true));
    }

    #[test]
    fn classification_samples() {
        let auth = [
            "fatal: Authentication failed for 'https://github.com/a/r.git/'",
            "git@github.com: Permission denied (publickey).\r\nfatal: Could not read from remote repository.",
            "fatal: could not read Username for 'https://github.com': terminal prompts disabled",
            "fatal: unable to access 'https://github.com/a/r/': The requested URL returned error: 403",
            "Host key verification failed.\nfatal: Could not read from remote repository.",
            "fatal: unable to get password from user",
        ];
        for s in auth {
            assert_eq!(
                classify(git_err(s)),
                StoreError::AuthFailed {
                    remote: "origin".into()
                },
                "{s}"
            );
        }
        let net = "fatal: unable to access 'https://127.0.0.1:1/x/': Failed to connect to 127.0.0.1 port 1 after 0 ms: Couldn't connect to server";
        assert!(matches!(
            classify(git_err(net)),
            StoreError::Network { detail, .. } if detail.starts_with("unable to access")
        ));
        let dns = "ssh: Could not resolve hostname github.com: nodename nor servname provided\r\nfatal: Could not read from remote repository.";
        assert!(matches!(classify(git_err(dns)), StoreError::Network { .. }));
        assert!(matches!(
            classify(StoreError::GitTimeout { op: GitOp::Fetch }),
            StoreError::GitTimeout { .. }
        ));

        let behind = "error: failed to push some refs to '../r.git'\nhint: Updates were rejected because a pushed branch tip is behind its remote\nhint: counterpart.";
        let fetch_first = "error: failed to push some refs to '../r.git'\nhint: Updates were rejected because the remote contains work that you do not\nhint: have locally.";
        assert_eq!(classify_push(git_err(behind)), PushFail::NonFastForward);
        assert_eq!(
            classify_push(git_err(fetch_first)),
            PushFail::NonFastForward
        );
        let protected = "remote: error: GH006: Protected branch update failed for refs/heads/pernix.        \nremote: error: Changes must be made through a pull request.\nerror: failed to push some refs to 'github.com:a/r.git'";
        assert_eq!(
            classify_push(git_err(protected)),
            PushFail::Other(StoreError::PushRejected {
                remote: "origin".into(),
                reason: "error: GH006: Protected branch update failed for refs/heads/pernix.; error: Changes must be made through a pull request.".into(),
            })
        );
        let silent = "error: failed to push some refs to '../r.git'";
        assert!(matches!(
            classify_push(git_err(silent)),
            PushFail::Other(StoreError::PushRejected { reason, .. }) if &*reason == "remote rejected"
        ));
        let denied = "remote: Permission to a/r.git denied to bob.\nfatal: unable to access 'https://github.com/a/r.git/': The requested URL returned error: 403";
        assert_eq!(
            classify_push(git_err(denied)),
            PushFail::Other(StoreError::AuthFailed {
                remote: "origin".into()
            })
        );
        assert!(matches!(
            classify_push(git_err(net)),
            PushFail::Other(StoreError::Network { .. })
        ));
    }
}
