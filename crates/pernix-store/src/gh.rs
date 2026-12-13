//! One CI-recorder round over the `gh` program (ci-recorder design `gh.rs`, DS3, DS4). Spawning
//! stays in the store; the engine port `ci::gh::GhCli` maps `Fail` 1:1.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pernix_model::Millis;
use serde_json::Value;

use crate::GitEnv;
use crate::child::{self, Buf, Out};
use crate::text::parse_utc_seconds;

/// Why a round failed (mirrors the engine's `ci::Fail`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    GhMissing,
    Auth,
    TokenStall,
    Offline,
    RateLimited { until: Option<Millis> },
    BadOutput,
    Cancelled,
}

/// Removed from every `gh` child: a token must come only from the stage-1 read (R2.2).
const TOKEN_VARS: [&str; 5] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
    "GH_HOST",
];
/// DS3: `gh` never prompts, pages, colours or checks for updates.
const FIXED: [(&str, &str); 8] = [
    ("GH_PROMPT_DISABLED", "1"),
    ("GH_NO_UPDATE_NOTIFIER", "1"),
    ("GH_SPINNER_DISABLED", "1"),
    ("NO_COLOR", "1"),
    ("CLICOLOR", "0"),
    ("GH_PAGER", ""),
    ("PAGER", ""),
    ("GIT_TERMINAL_PROMPT", "0"),
];
const STDERR_MAX: usize = 512;
/// `gh auth token` for a login with no stored token; any other failure is no sign-in failure.
const NO_TOKEN: &str = "no oauth token";
/// Lower-case stderr text of connect, DNS and TLS failures.
const OFFLINE: [&str; 7] = [
    "error connecting",
    "dial tcp",
    "no such host",
    "connection refused",
    "connection reset",
    "timeout",
    "tls",
];

pub struct Gh {
    /// `None`: `gh` on `PATH`, looked up per round.
    program: Option<PathBuf>,
    env: BTreeMap<OsString, OsString>,
    token_limit: Duration,
    query_limit: Duration,
}

impl Gh {
    /// `Some(p)` runs exactly `p` and never reads `PATH` (R11.2).
    pub fn new(program: Option<PathBuf>, env: &GitEnv) -> Self {
        let mut map: BTreeMap<OsString, OsString> = if env.clear {
            BTreeMap::new()
        } else {
            std::env::vars_os().collect()
        };
        map.extend(env.set.iter().cloned());
        for k in &env.remove {
            map.remove(k);
        }
        for k in TOKEN_VARS {
            map.remove(OsStr::new(k));
        }
        for (k, v) in FIXED {
            map.insert(k.into(), v.into());
        }
        // A bare name would make `Command` search `PATH`; keep it a cwd path.
        let program = program.map(|p| {
            if p.is_relative() && p.components().count() == 1 {
                Path::new(".").join(p)
            } else {
                p
            }
        });
        Self {
            program,
            env: map,
            token_limit: Duration::from_secs(10),
            query_limit: Duration::from_secs(30),
        }
    }

    /// Test seam: shorter stage limits so timeout cases run fast.
    #[cfg(feature = "fake")]
    #[must_use]
    pub fn with_limits(mut self, token: Duration, query: Duration) -> Self {
        self.token_limit = token;
        self.query_limit = query;
        self
    }

    /// Dir walk, no spawn.
    fn bin(&self) -> Option<Cow<'_, Path>> {
        if let Some(p) = &self.program {
            return Some(Cow::Borrowed(p));
        }
        let name = format!("gh{}", std::env::consts::EXE_SUFFIX);
        std::env::split_paths(&std::env::var_os("PATH")?)
            .filter(|d| d.is_absolute())
            .map(|d| d.join(&name))
            .find(|p| p.is_file())
            .map(Cow::Owned)
    }

    /// `Ok(None)` = killed at `limit`.
    fn spawn(
        &self,
        bin: &Path,
        args: &[&str],
        token: Option<&str>,
        input: Option<&[u8]>,
        limit: Duration,
        cancel: &AtomicBool,
    ) -> Result<Option<Out>, Fail> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Fail::Cancelled);
        }
        let mut cmd = Command::new(bin);
        cmd.args(args).env_clear().envs(&self.env);
        if let Some(t) = token {
            cmd.env("GH_TOKEN", t);
        }
        match child::run(cmd, input, limit, Some(cancel)) {
            Ok(Some(out)) => Ok(Some(out)),
            Ok(None) if cancel.load(Ordering::Relaxed) => Err(Fail::Cancelled),
            Ok(None) => Ok(None),
            Err(_) => Err(Fail::GhMissing),
        }
    }

    /// Token read for `login`, then the GraphQL `body` on stdin; `cancel` set on daemon stop.
    pub fn round(&self, login: &str, body: &[u8], cancel: &AtomicBool) -> Result<Vec<u8>, Fail> {
        let bin = self.bin().ok_or(Fail::GhMissing)?;
        let read = ["auth", "token", "--hostname", "github.com", "--user", login];
        let out = self
            .spawn(&bin, &read, None, None, self.token_limit, cancel)?
            .ok_or(Fail::TokenStall)?;
        // Zeroed on drop, so an unwind out of the query spawn also clears it (R2.2).
        let tok = Buf(out.stdout);
        let err = head(&out.stderr);
        let token = std::str::from_utf8(&tok.0)
            .map(str::trim)
            .ok()
            .filter(|t| out.code == Some(0) && !t.is_empty());
        match token {
            _ if err.contains("unknown flag: --user") => Err(Fail::GhMissing),
            None if err.contains(NO_TOKEN) => Err(Fail::Auth),
            // Killed by a signal from outside, like a read killed at the limit.
            None if out.code.is_none() => Err(Fail::TokenStall),
            None => Err(Fail::BadOutput),
            Some(t) => {
                let query = ["api", "graphql", "--hostname", "github.com", "--input", "-"];
                self.spawn(&bin, &query, Some(t), Some(body), self.query_limit, cancel)
                    .and_then(|o| classify(o.ok_or(Fail::Offline)?))
            }
        }
    }
}

/// First `STDERR_MAX` bytes of stderr, lower case; never logged.
fn head(stderr: &[u8]) -> String {
    String::from_utf8_lossy(&stderr[..stderr.len().min(STDERR_MAX)]).to_ascii_lowercase()
}

/// Stage 2 per the design table. `gh` exits non-zero on GraphQL errors with the body on stdout,
/// so a body with `data` is a success even then (`NOT_FOUND` aliases are parsed by `map`).
fn classify(out: Out) -> Result<Vec<u8>, Fail> {
    let err = head(&out.stderr);
    if err.contains("http 401") {
        return Err(Fail::Auth);
    }
    let v: Option<Value> = serde_json::from_slice(&out.stdout).ok();
    let body_rate = v
        .as_ref()
        .and_then(|v| v.get("errors")?.as_array())
        .is_some_and(|es| {
            es.iter()
                .any(|e| e.get("type").and_then(Value::as_str) == Some("RATE_LIMITED"))
        });
    let http_rate =
        (err.contains("http 403") || err.contains("http 429")) && err.contains("rate limit");
    if body_rate || http_rate {
        // shortcut: `retry-after` is a header `gh api` does not print without `--include`; the ladder covers it.
        let until = v
            .as_ref()
            .and_then(|v| v.pointer("/data/rateLimit/resetAt")?.as_str())
            .and_then(parse_utc_seconds);
        return Err(Fail::RateLimited { until });
    }
    if err.contains("http 5") || OFFLINE.iter().any(|t| err.contains(t)) {
        return Err(Fail::Offline);
    }
    match v {
        Some(v) if v.get("data").is_some_and(Value::is_object) => Ok(out.stdout),
        _ => Err(Fail::BadOutput),
    }
}
