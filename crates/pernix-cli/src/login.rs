//! Login resolution, storage §5 steps 2-4 (R12, design "Login resolution").

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use crate::exit::Local;
use crate::spawn::{Output, Prog};

/// Runs a program; `spawn::run` in production, scripted in unit tests.
pub trait Spawn {
    fn run(
        &mut self,
        prog: Prog,
        args: &[&OsStr],
        env_add: &[(&str, &OsStr)],
    ) -> io::Result<Output>;
}

/// One `gh auth status` account, in gh order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub login: Box<str>,
    pub active: bool,
}

#[derive(serde::Deserialize)]
struct Status {
    hosts: std::collections::HashMap<String, Vec<Host>>,
}

#[derive(serde::Deserialize)]
struct Host {
    login: Box<str>,
    #[serde(default)]
    active: bool,
}

/// Stdout of a zero-exit run, else `None`.
fn ok_stdout(
    sp: &mut dyn Spawn,
    prog: Prog,
    args: &[&str],
    env_add: &[(&str, &OsStr)],
) -> Option<Vec<u8>> {
    let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    let out = sp.run(prog, &args, env_add).ok()?;
    out.status.success().then_some(out.stdout)
}

fn trimmed(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes).ok().map(str::trim)
}

/// Every github.com account `gh` knows. `gh` missing, failing, logged out or without
/// `auth status --json` -> `Local` (the caller's line names `--login`).
pub fn accounts(sp: &mut dyn Spawn) -> Result<Vec<Account>, Local> {
    let out = ok_stdout(
        sp,
        Prog::Gh,
        &[
            "auth",
            "status",
            "--hostname",
            "github.com",
            "--json",
            "hosts",
        ],
        &[],
    )
    .ok_or(Local::Local)?;
    let mut status: Status = serde_json::from_slice(&out).map_err(|_| Local::Local)?;
    let accts: Vec<Account> = status
        .hosts
        .remove("github.com")
        .unwrap_or_default()
        .into_iter()
        .map(|h| Account {
            login: h.login,
            active: h.active,
        })
        .collect();
    if accts.is_empty() {
        return Err(Local::Local);
    }
    Ok(accts)
}

/// `None` for an empty `repo`: `git -C ""` would read the current directory's clone (R12.2).
fn git_local(sp: &mut dyn Spawn, repo: &Path, key: &str) -> Option<String> {
    let repo = repo.as_os_str();
    if repo.is_empty() {
        return None;
    }
    let args = [
        OsStr::new("-C"),
        repo,
        OsStr::new("config"),
        OsStr::new("--local"),
        OsStr::new("--get"),
        OsStr::new(key),
    ];
    let out = sp.run(Prog::Git, &args, &[]).ok()?;
    if !out.status.success() {
        return None;
    }
    trimmed(&out.stdout)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// `owner/repo` of a github.com remote URL (https, scp-style or ssh), `.git` stripped.
fn github_slug(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .or_else(|| url.strip_prefix("ssh://"))
        .or_else(|| url.strip_prefix("git://"))
        .unwrap_or(url);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, r)| r);
    let (host, path) = rest.split_once([':', '/'])?;
    if !host.eq_ignore_ascii_case("github.com") {
        return None;
    }
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, name) = path.split_once('/')?;
    (!owner.is_empty() && !name.is_empty() && !name.contains('/')).then_some(path)
}

/// s3: does `login` have push on `slug`? The token lives only in the `gh api` child env.
fn can_push(sp: &mut dyn Spawn, login: &str, slug: &str) -> bool {
    let Some(mut tok) = ok_stdout(
        sp,
        Prog::Gh,
        &["auth", "token", "--hostname", "github.com", "--user", login],
        &[],
    ) else {
        return false;
    };
    let api = format!("repos/{slug}");
    let push = trimmed(&tok).filter(|t| !t.is_empty()).and_then(|t| {
        ok_stdout(
            sp,
            Prog::Gh,
            &["api", &api, "--jq", ".permissions.push"],
            &[("GH_TOKEN", OsStr::new(t))],
        )
    });
    tok.fill(0);
    std::hint::black_box(&tok);
    push.is_some_and(|out| trimmed(&out) == Some("true"))
}

/// Login for the repo checked out at `repo`: s2 user.name, s3 push permission, s4 active.
pub fn resolve(sp: &mut dyn Spawn, repo: &Path) -> Result<Box<str>, Local> {
    let accts = accounts(sp)?;
    if let Some(name) = git_local(sp, repo, "user.name")
        && let Some(a) = accts.iter().find(|a| a.login.eq_ignore_ascii_case(&name))
    {
        return Ok(a.login.clone());
    }
    if let Some(url) = git_local(sp, repo, "remote.origin.url")
        && let Some(slug) = github_slug(&url)
    {
        let hits: Vec<&Account> = accts
            .iter()
            .filter(|a| can_push(sp, &a.login, slug))
            .collect();
        if let Some(a) = hits.iter().find(|a| a.active).or_else(|| hits.first()) {
            return Ok(a.login.clone());
        }
    }
    accts
        .iter()
        .find(|a| a.active)
        .map(|a| a.login.clone())
        .ok_or(Local::Local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spawn::ExitStatus;

    #[cfg(unix)]
    fn status(code: i32) -> ExitStatus {
        std::os::unix::process::ExitStatusExt::from_raw(code << 8)
    }
    #[cfg(windows)]
    fn status(code: i32) -> ExitStatus {
        std::os::windows::process::ExitStatusExt::from_raw(code as u32)
    }

    /// Answers `(prog, args joined by spaces)` from a script; unknown argv exits 2.
    #[derive(Default)]
    struct Scripted {
        rules: Vec<(Prog, String, i32, String)>,
        /// `(prog, args, GH_TOKEN value if set)` per call.
        calls: Vec<(Prog, String, Option<String>)>,
        gh_missing: bool,
    }

    impl Scripted {
        fn rule(mut self, prog: Prog, args: &str, code: i32, out: &str) -> Self {
            self.rules.push((prog, args.into(), code, out.into()));
            self
        }
    }

    impl Spawn for Scripted {
        fn run(
            &mut self,
            prog: Prog,
            args: &[&OsStr],
            env_add: &[(&str, &OsStr)],
        ) -> io::Result<Output> {
            let args = args
                .iter()
                .map(|a| a.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ");
            let tok = env_add
                .iter()
                .find(|(k, _)| *k == "GH_TOKEN")
                .map(|(_, v)| v.to_string_lossy().into_owned());
            self.calls.push((prog, args.clone(), tok));
            if prog == Prog::Gh && self.gh_missing {
                return Err(io::ErrorKind::NotFound.into());
            }
            let (code, out) = self
                .rules
                .iter()
                .find(|r| r.0 == prog && r.1 == args)
                .map_or((2, ""), |r| (r.2, r.3.as_str()));
            Ok(Output {
                status: status(code),
                stdout: out.as_bytes().to_vec(),
                stderr: Vec::new(),
            })
        }
    }

    const STATUS: &str = "auth status --hostname github.com --json hosts";
    const ACCTS: &str = r#"{"hosts":{"github.com":[
        {"state":"success","active":true,"host":"github.com","login":"alpha"},
        {"state":"success","active":false,"host":"github.com","login":"beta"},
        {"state":"success","active":false,"host":"github.com","login":"gamma"}]}}"#;
    const NAME: &str = "-C /r config --local --get user.name";
    const URL: &str = "-C /r config --local --get remote.origin.url";
    const API: &str = "api repos/acme/widget --jq .permissions.push";

    fn base() -> Scripted {
        Scripted::default().rule(Prog::Gh, STATUS, 0, ACCTS)
    }

    fn with_tokens(sp: Scripted, url: &str, logins: &[&str]) -> Scripted {
        let mut sp = sp.rule(Prog::Git, URL, 0, url).rule(Prog::Gh, API, 0, "");
        for login in logins {
            let tok = format!("tok-{login}\n");
            sp = sp.rule(
                Prog::Gh,
                &format!("auth token --hostname github.com --user {login}"),
                0,
                &tok,
            );
        }
        sp
    }

    fn resolve_at(sp: &mut Scripted) -> Result<Box<str>, Local> {
        resolve(sp, Path::new("/r"))
    }

    /// An empty clone path would be `git -C ""` (the current directory): skip s2/s3, go to s4.
    #[test]
    fn empty_clone_path_runs_no_git() {
        let mut sp = base()
            .rule(Prog::Git, "-C  config --local --get user.name", 0, "beta\n")
            .rule(
                Prog::Git,
                "-C  config --local --get remote.origin.url",
                0,
                "x",
            );
        assert_eq!(resolve(&mut sp, Path::new("")).as_deref(), Ok("alpha"));
        assert!(sp.calls.iter().all(|c| c.0 != Prog::Git), "{:?}", sp.calls);
    }

    #[test]
    fn s2_user_name_matches_case_insensitively() {
        let mut sp = base().rule(Prog::Git, NAME, 0, "BETA\n");
        assert_eq!(resolve_at(&mut sp).as_deref(), Ok("beta"));
        assert_eq!(sp.calls.len(), 2, "no s3 after an s2 hit");
    }

    // `gh api` argv is the same for every account, so the push answer is picked by token.
    struct PushBy<'a>(Scripted, &'a [&'a str]);
    impl Spawn for PushBy<'_> {
        fn run(
            &mut self,
            prog: Prog,
            args: &[&OsStr],
            env_add: &[(&str, &OsStr)],
        ) -> io::Result<Output> {
            let mut out = self.0.run(prog, args, env_add)?;
            if let Some((_, tok)) = env_add.iter().find(|(k, _)| *k == "GH_TOKEN") {
                let login = tok.to_string_lossy().trim_start_matches("tok-").to_owned();
                out.stdout = if self.1.contains(&login.as_str()) {
                    b"true\n".to_vec()
                } else {
                    b"false\n".to_vec()
                };
            }
            Ok(out)
        }
    }

    fn s3(pushers: &[&str]) -> (Result<Box<str>, Local>, Scripted) {
        let sp = with_tokens(
            base(),
            "git@github.com:acme/widget.git\n",
            &["alpha", "beta", "gamma"],
        );
        let mut p = PushBy(sp, pushers);
        let got = resolve(&mut p, Path::new("/r"));
        (got, p.0)
    }

    #[test]
    fn s3_single_push_wins() {
        let (got, sp) = s3(&["gamma"]);
        assert_eq!(got.as_deref(), Ok("gamma"));
        let api: Vec<_> = sp.calls.iter().filter(|c| c.1 == API).collect();
        assert_eq!(api.len(), 3);
        for (i, login) in ["alpha", "beta", "gamma"].iter().enumerate() {
            assert_eq!(
                api[i].2.as_deref(),
                Some(&*format!("tok-{login}")),
                "trimmed token"
            );
        }
        assert!(
            sp.calls
                .iter()
                .filter(|c| c.1 != API)
                .all(|c| c.2.is_none()),
            "token only on gh api"
        );
    }

    #[test]
    fn s3_several_prefers_active_else_first() {
        assert_eq!(s3(&["beta", "alpha"]).0.as_deref(), Ok("alpha"));
        assert_eq!(s3(&["gamma", "beta"]).0.as_deref(), Ok("beta"));
    }

    #[test]
    fn s3_none_falls_back_to_active() {
        assert_eq!(s3(&[]).0.as_deref(), Ok("alpha"));
    }

    #[test]
    fn s4_active_when_git_has_nothing() {
        let mut sp = base();
        assert_eq!(resolve_at(&mut sp).as_deref(), Ok("alpha"));
        let mut sp = base().rule(Prog::Git, NAME, 0, "stranger\n");
        assert_eq!(resolve_at(&mut sp).as_deref(), Ok("alpha"));
    }

    #[test]
    fn non_github_remote_skips_s3() {
        let mut sp = base().rule(Prog::Git, URL, 0, "https://gitlab.com/acme/widget.git\n");
        assert_eq!(resolve_at(&mut sp).as_deref(), Ok("alpha"));
        assert!(
            sp.calls
                .iter()
                .all(|c| !c.1.starts_with("auth token") && !c.1.starts_with("api"))
        );
    }

    #[test]
    fn gh_failure_is_local() {
        let mut sp = Scripted {
            gh_missing: true,
            ..Scripted::default()
        };
        assert_eq!(resolve_at(&mut sp), Err(Local::Local));
        let mut sp = Scripted::default().rule(Prog::Gh, STATUS, 1, "");
        assert_eq!(resolve_at(&mut sp), Err(Local::Local));
        // gh older than `auth status --json`: unknown flag, exit 1 (scripted as unknown argv).
        let mut sp = Scripted::default();
        assert_eq!(accounts(&mut sp), Err(Local::Local));
        let mut sp = Scripted::default().rule(Prog::Gh, STATUS, 0, r#"{"hosts":{}}"#);
        assert_eq!(accounts(&mut sp), Err(Local::Local));
        let mut sp = Scripted::default().rule(Prog::Gh, STATUS, 0, "not json");
        assert_eq!(accounts(&mut sp), Err(Local::Local));
    }

    #[test]
    fn accounts_in_gh_order() {
        let got = accounts(&mut base()).unwrap();
        let logins: Vec<_> = got.iter().map(|a| (&*a.login, a.active)).collect();
        assert_eq!(logins, [("alpha", true), ("beta", false), ("gamma", false)]);
    }

    #[test]
    fn github_slugs() {
        for url in [
            "https://github.com/acme/widget.git",
            "https://github.com/acme/widget",
            "https://user@GitHub.com/acme/widget/",
            "git@github.com:acme/widget.git",
            "ssh://git@github.com/acme/widget.git",
        ] {
            assert_eq!(github_slug(url), Some("acme/widget"), "{url}");
        }
        for url in [
            "https://gitlab.com/acme/widget.git",
            "git@github.example.com:acme/widget.git",
            "https://github.com/acme",
            "https://github.com/acme/widget/tree",
            "/srv/git/widget.git",
        ] {
            assert_eq!(github_slug(url), None, "{url}");
        }
    }
}
