//! `gh::Gh` against the cargo-built `fake-gh`, run in place by absolute path (R10.3, R11.2).

use std::fmt::Write as _;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use pernix_store::gh::{Fail, Gh};
use pernix_store::{GitEnv, parse_utc_seconds};

const TOKEN: &str = "fake-token-1";
const OK: &str = r#"{"data":{"rateLimit":{"limit":5000,"remaining":4999,"resetAt":"2026-01-01T00:00:00Z"},"i0":null}}"#;
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const FIXED: [&str; 8] = [
    "GH_PROMPT_DISABLED",
    "GH_NO_UPDATE_NOTIFIER",
    "GH_SPINNER_DISABLED",
    "NO_COLOR",
    "CLICOLOR",
    "GH_PAGER",
    "PAGER",
    "GIT_TERMINAL_PROMPT",
];
const TOKEN_VARS: [&str; 5] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
    "GH_HOST",
];

static NEXT: AtomicU32 = AtomicU32::new(0);

/// Scratch dir with a HOME, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("pernix-gh-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // The guard owns `root` before the step below, which can panic.
        let s = Self(root);
        std::fs::create_dir_all(s.0.join("home")).expect("scratch home");
        s
    }

    fn file(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).expect("write scratch file");
    }

    /// `rules`: `(argv prefix, exit, stdout text or None, stderr, sleep ms)`.
    fn cfg(&self, rules: &[(&str, u8, Option<&str>, &str, u64)]) {
        let mut cfg = String::new();
        for (i, (prefix, code, out, err, sleep)) in rules.iter().enumerate() {
            let out = out.map_or("-".to_owned(), |text| {
                let name = format!("out{i}");
                self.file(&name, text);
                name
            });
            let _ = writeln!(cfg, "{prefix}\t{code}\t{out}\t{err}\t{sleep}");
        }
        self.file("fake-gh.cfg", &cfg);
    }

    /// Token vars set on purpose: `Gh` must drop them.
    fn env(&self) -> GitEnv {
        let mut set = vec![
            ("HOME".into(), self.0.join("home").into()),
            ("FAKE_GH_CFG".into(), self.0.join("fake-gh.cfg").into()),
        ];
        for k in TOKEN_VARS {
            set.push((k.into(), "fake-token-2".into()));
        }
        GitEnv {
            clear: true,
            set,
            ..GitEnv::default()
        }
    }

    /// Real limits (10 s, 30 s) unless a case tests a timeout.
    fn cli(&self, limits: Option<(u64, u64)>) -> Gh {
        let cli = Gh::new(Some(fake_gh()), &self.env());
        match limits {
            Some((t, q)) => cli.with_limits(Duration::from_millis(t), Duration::from_millis(q)),
            None => cli,
        }
    }

    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.0.join("fake-gh.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The built bin, found by an ancestor scan of the test exe; never copied.
fn fake_gh() -> PathBuf {
    let exe = std::env::current_exe().expect("test exe");
    let name = format!("fake-gh{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .skip(1)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .expect("fake-gh not built: cargo build -p pernix-store --features fake --bin fake-gh")
}

fn body() -> Vec<u8> {
    format!(r#"{{"query":"q","variables":{{"o0":"o","r0":"r","n0":7,"s0":"{SHA}"}}}}"#).into_bytes()
}

fn ok_rules() -> Vec<(&'static str, u8, Option<&'static str>, &'static str, u64)> {
    vec![
        ("auth token", 0, Some("fake-token-1\n"), "", 0),
        ("api graphql", 0, Some(OK), "", 0),
    ]
}

fn round(s: &Scratch) -> Result<Vec<u8>, Fail> {
    round_in(s, None)
}

fn round_in(s: &Scratch, limits: Option<(u64, u64)>) -> Result<Vec<u8>, Fail> {
    s.cli(limits)
        .round("alpha", &body(), &AtomicBool::new(false))
}

/// `(argv, env names, GH_TOKEN=.., stdin=..)` per logged call.
fn fields(line: &str) -> (&str, Vec<&str>, &str, &str) {
    let f: Vec<&str> = line.split('\t').collect();
    assert_eq!(f.len(), 4, "{line}");
    (f[0], f[1].split(' ').collect(), f[2], f[3])
}

#[test]
fn token_read_uses_login_user_flag() {
    let s = Scratch::new();
    s.cfg(&ok_rules());
    assert_eq!(round(&s).as_deref(), Ok(OK.as_bytes()));
    let log = s.log();
    assert_eq!(
        fields(&log[0]).0,
        "auth token --hostname github.com --user alpha"
    );
}

#[test]
fn token_only_in_query_child_env() {
    let s = Scratch::new();
    s.cfg(&ok_rules());
    round(&s).expect("round");
    let log = s.log();
    assert_eq!(log.len(), 2);
    assert_eq!(fields(&log[0]).2, "GH_TOKEN=no");
    assert_eq!(fields(&log[1]).2, "GH_TOKEN=yes");
    for line in &log {
        assert!(!line.contains("fake-token"), "token leaked: {line}");
    }
}

#[test]
fn gh_child_env_and_stdin() {
    let s = Scratch::new();
    s.cfg(&ok_rules());
    round(&s).expect("round");
    let log = s.log();
    let (read, query) = (fields(&log[0]), fields(&log[1]));
    assert_eq!(query.0, "api graphql --hostname github.com --input -");
    assert_eq!(read.3, "stdin=0");
    assert_eq!(query.3, format!("stdin={}", body().len()));
    for (argv, names, ..) in [&read, &query] {
        for k in FIXED {
            assert!(names.contains(&k), "{k} missing: {names:?}");
        }
        for k in &TOKEN_VARS[1..] {
            assert!(!names.contains(k), "{k} leaked: {names:?}");
        }
        for private in [SHA, " o ", " r ", "7", TOKEN] {
            assert!(!argv.contains(private), "{private} in argv {argv}");
        }
    }
    assert!(!read.1.contains(&"GH_TOKEN"));
}

#[test]
fn two_spawns_per_round() {
    let s = Scratch::new();
    s.cfg(&ok_rules());
    round(&s).expect("round");
    assert_eq!(s.log().len(), 2);
}

#[test]
fn token_read_timeout_is_token_stall() {
    let s = Scratch::new();
    s.cfg(&[("auth token", 0, Some("fake-token-1\n"), "", 5_000)]);
    let t = Instant::now();
    assert_eq!(round_in(&s, Some((1_000, 30_000))), Err(Fail::TokenStall));
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    assert_eq!(s.log().len(), 1, "no query after a stalled read");
}

/// A read killed by a signal from outside is no sign-in failure.
#[cfg(unix)]
#[test]
fn token_read_killed_by_signal_is_token_stall() {
    use std::os::unix::fs::PermissionsExt;
    let s = Scratch::new();
    let bin = s.0.join("gh-killed");
    std::fs::write(&bin, "#!/bin/sh\nkill -9 $$\n").expect("stub");
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let gh = Gh::new(Some(bin), &s.env());
    let never = AtomicBool::new(false);
    assert_eq!(gh.round("alpha", &body(), &never), Err(Fail::TokenStall));
}

#[test]
fn gh_cli_classification_table() {
    let reset = parse_utc_seconds("2026-01-01T00:00:00Z");
    let rate_body = r#"{"data":{"rateLimit":{"limit":5000,"remaining":0,"resetAt":"2026-01-01T00:00:00Z"}},"errors":[{"type":"RATE_LIMITED","message":"x"}]}"#;
    let partial = r#"{"data":{"i0":null},"errors":[{"type":"NOT_FOUND","path":["i0"]}]}"#;
    type Rule = (&'static str, u8, Option<&'static str>, &'static str, u64);
    let token: Rule = ("auth token", 0, Some("fake-token-1\n"), "", 0);
    let query = |code, out, err, sleep| -> Vec<Rule> {
        vec![token, ("api graphql", code, out, err, sleep)]
    };
    let cases: Vec<(&str, Vec<Rule>, Result<&str, Fail>)> = vec![
        (
            "too old",
            vec![("auth token", 1, None, "unknown flag: --user", 0)],
            Err(Fail::GhMissing),
        ),
        (
            "read fails",
            vec![("auth token", 1, None, "no oauth token", 0)],
            Err(Fail::Auth),
        ),
        (
            "empty token",
            vec![("auth token", 0, Some("\n"), "", 0)],
            Err(Fail::BadOutput),
        ),
        (
            "read fails for another reason",
            vec![("auth token", 1, None, "fork/exec: too many open files", 0)],
            Err(Fail::BadOutput),
        ),
        (
            "401",
            query(1, None, "gh: Bad credentials (HTTP 401)", 0),
            Err(Fail::Auth),
        ),
        (
            "403 rate",
            query(1, None, "gh: API rate limit exceeded (HTTP 403)", 0),
            Err(Fail::RateLimited { until: None }),
        ),
        (
            "429 rate",
            query(1, None, "gh: secondary rate limit (HTTP 429)", 0),
            Err(Fail::RateLimited { until: None }),
        ),
        (
            "body rate",
            query(1, Some(rate_body), "gh: rate limited", 0),
            Err(Fail::RateLimited { until: reset }),
        ),
        (
            "5xx",
            query(1, None, "gh: Bad Gateway (HTTP 502)", 0),
            Err(Fail::Offline),
        ),
        (
            "connect",
            query(
                1,
                None,
                "error connecting to api.github.com: dial tcp: lookup",
                0,
            ),
            Err(Fail::Offline),
        ),
        (
            "query timeout",
            query(0, Some(OK), "", 5_000),
            Err(Fail::Offline),
        ),
        (
            "not json",
            query(0, Some("<html>"), "", 0),
            Err(Fail::BadOutput),
        ),
        (
            "no data",
            query(1, Some(r#"{"errors":[{"type":"X"}]}"#), "gh: x", 0),
            Err(Fail::BadOutput),
        ),
        ("partial", query(1, Some(partial), "gh: x", 0), Ok(partial)),
        ("ok", query(0, Some(OK), "", 0), Ok(OK)),
    ];
    for (name, rules, want) in cases {
        let s = Scratch::new();
        s.cfg(&rules);
        // Only the query-timeout case sleeps; a short query limit keeps it fast.
        let got = round_in(&s, Some((10_000, 1_000)));
        assert_eq!(
            got.as_deref().map_err(|e| *e),
            want.map(str::as_bytes),
            "{name}"
        );
    }

    let s = Scratch::new();
    s.cfg(&ok_rules());
    let missing = Gh::new(Some(s.0.join("nothing")), &s.env());
    let never = AtomicBool::new(false);
    assert_eq!(
        missing.round("alpha", &body(), &never),
        Err(Fail::GhMissing)
    );
    let cancel = AtomicBool::new(true);
    assert_eq!(
        s.cli(None).round("alpha", &body(), &cancel),
        Err(Fail::Cancelled)
    );
    assert!(s.log().is_empty(), "nothing spawned");
}

/// A `gh` on the child's `PATH` writes a marker if run; `Some(p)` must never reach it.
#[cfg(unix)]
#[test]
fn gh_explicit_path_never_reads_path() {
    use std::os::unix::fs::PermissionsExt;
    let s = Scratch::new();
    s.cfg(&ok_rules());
    let bin = s.0.join("bin");
    std::fs::create_dir_all(&bin).expect("bin dir");
    let marker = s.0.join("path-gh-ran");
    let trap = bin.join("gh");
    std::fs::write(&trap, format!("#!/bin/sh\n: > '{}'\n", marker.display())).expect("trap");
    std::fs::set_permissions(&trap, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let mut env = s.env();
    env.set.push(("PATH".into(), bin.into()));
    let never = AtomicBool::new(false);
    let fake = Gh::new(Some(fake_gh()), &env);
    assert_eq!(
        fake.round("alpha", &body(), &never).as_deref(),
        Ok(OK.as_bytes())
    );
    let bare = Gh::new(Some(PathBuf::from("gh")), &env);
    assert_eq!(bare.round("alpha", &body(), &never), Err(Fail::GhMissing));
    assert!(!Path::new(&marker).exists(), "PATH gh ran");
}
