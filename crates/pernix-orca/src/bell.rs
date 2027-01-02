//! The doorbell: one of the daemon's Orca CLI writes, the others are in `help.rs` (watch-doorbell
//! DB1-DB5). One pinned argv
//! `orchestration send --from pernix --to <mailbox> --type status …`, built only from a
//! validated mailbox and an event count, spawned by `cli.rs` with cwd `/` and `Config.cli_env`.

use std::fmt::Write as _;
use std::path::{Path as FsPath, PathBuf};

use crate::Config;
use crate::cli::{Cli, parse_envelope};
use crate::error::ErrorKind;

/// Stdout cap for a send receipt.
const CAP: usize = 64 << 10;
const HELD: &[u8] = b"recipient_delivery_held";

/// An Orca mailbox Pernix may ring: `run:<id>` or a bare `term_…` handle. Never `dispatch:<id>`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Mailbox(Box<str>);

impl Mailbox {
    /// A coordinator run mailbox from a run id `run_[A-Za-z0-9]{1,64}`, stored as `run:<id>`.
    pub fn run(id: &str) -> Option<Mailbox> {
        let rest = id.strip_prefix("run_")?;
        ok_tail(rest, |b| b.is_ascii_alphanumeric()).then(|| Mailbox(format!("run:{id}").into()))
    }

    /// A terminal handle `term_[A-Za-z0-9-]{1,64}`.
    pub fn term(handle: &str) -> Option<Mailbox> {
        let rest = handle.strip_prefix("term_")?;
        ok_tail(rest, |b| b.is_ascii_alphanumeric() || b == b'-').then(|| Mailbox(handle.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn ok_tail(s: &str, ok: impl Fn(u8) -> bool) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(ok)
}

/// One doorbell: where, and how many events are owed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    pub to: Mailbox,
    pub events: u32,
}

/// Why a send failed: an Orca error code or a local reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Code {
    /// Orca envelope error code, `[a-z_]{1,64}`.
    Orca(Box<str>),
    Spawn,
    NotFoundExe,
    Timeout,
    Exit,
    Output,
    Panic,
    RootRepo,
}

impl Code {
    pub fn as_str(&self) -> &str {
        match self {
            Code::Orca(c) => c,
            Code::Spawn => "spawn",
            Code::NotFoundExe => "not-found-exe",
            Code::Timeout => "timeout",
            Code::Exit => "exit",
            Code::Output => "output",
            Code::Panic => "panic",
            Code::RootRepo => "root-repo",
        }
    }
}

/// Orca's answer to one send (R3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Accepted,
    Held,
    NotFound,
    Failed(Code),
}

/// `subject` and `body` with `<n>` = `n` (design "Doorbell text").
fn texts(n: u32, buf: &mut String) -> (&str, &str) {
    buf.clear();
    let _ = write!(
        buf,
        "pernix: {n} new watch events; run pernix watch --drain"
    );
    let at = buf.len();
    let _ = write!(
        buf,
        "Pernix has {n} new watch events for you. Run: pernix watch --drain"
    );
    buf.split_at(at)
}

/// The pinned argv (R2.1, R2.2, DB3). `buf` holds the subject and body.
pub fn argv<'a>(r: &'a Ring, buf: &'a mut String) -> [&'a str; 13] {
    let (subject, body) = texts(r.events, buf);
    [
        "orchestration",
        "send",
        "--from",
        "pernix",
        "--to",
        r.to.as_str(),
        "--type",
        "status",
        "--subject",
        subject,
        "--body",
        body,
        "--json",
    ]
}

/// A doorbell `Cli`: `Config.orca_cli`, exactly `Config.cli_env` (no `ORCA_*`, DB5), `timeouts.cli`.
pub fn cli(cfg: &Config) -> Cli {
    Cli::new(cfg.orca_cli.clone(), cfg.cli_env.clone(), cfg.timeouts.cli)
}

/// Send cwd (DB4): `/`; Windows: `SystemRoot` from the child env, else `C:\`.
fn cwd(cli: &Cli) -> PathBuf {
    if cfg!(windows) {
        cli.var("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\"), PathBuf::from)
    } else {
        PathBuf::from("/")
    }
}

/// Sends one doorbell. `roots`: every repo and worktree path Pernix knows; a send whose cwd
/// equals one of them is refused (`root-repo`) without spawning.
pub fn ring(cli: &mut Cli, r: &Ring, roots: &[&str]) -> Outcome {
    let dir = cwd(cli);
    // shortcut: exact path equality (component-wise, case-sensitive); fine for `/` and `C:\Windows`.
    if roots.iter().any(|p| FsPath::new(p) == dir) {
        return Outcome::Failed(Code::RootRepo);
    }
    let mut buf = String::with_capacity(160);
    let exited_ok = match cli.run_argv(&argv(r, &mut buf), Some(&dir), CAP) {
        Ok(ok) => ok,
        Err(k) => return Outcome::Failed(local(&k)),
    };
    receipt(cli.out(), exited_ok)
}

/// Receipt bytes -> outcome. An error envelope wins over the exit status, as for reads; an ok
/// envelope with a non-zero exit is rung-unknown (R3.4).
fn receipt(out: &[u8], exited_ok: bool) -> Outcome {
    match parse_envelope(out, b"") {
        Ok(_) if !exited_ok => Outcome::Failed(Code::Exit),
        // R3.6: the held warning counts wherever the receipt carries it.
        Ok(_) if out.windows(HELD.len()).any(|w| w == HELD) => Outcome::Held,
        Ok(_) => Outcome::Accepted,
        Err(ErrorKind::Remote { code, .. }) if &*code == "terminal_not_found" => Outcome::NotFound,
        Err(ErrorKind::Remote { code, .. })
            if ok_tail(&code, |b| b.is_ascii_lowercase() || b == b'_') =>
        {
            Outcome::Failed(Code::Orca(code))
        }
        Err(_) if !exited_ok => Outcome::Failed(Code::Exit),
        Err(_) => Outcome::Failed(Code::Output),
    }
}

fn local(k: &ErrorKind) -> Code {
    match k {
        ErrorKind::CliNotFound => Code::NotFoundExe,
        ErrorKind::CliSpawn(_) => Code::Spawn,
        ErrorKind::CliTimeout => Code::Timeout,
        _ => Code::Output,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CliEnv;
    use proptest::prelude::*;
    use std::time::Duration;

    const H: &str = "term_00000000-0000-0000-0000-000000000000";

    fn ring_to(to: Mailbox, events: u32) -> Ring {
        Ring { to, events }
    }

    #[test]
    fn argv_pinned() {
        let mut buf = String::new();
        let r = ring_to(Mailbox::run("run_abc123").unwrap(), 3);
        assert_eq!(
            argv(&r, &mut buf),
            [
                "orchestration",
                "send",
                "--from",
                "pernix",
                "--to",
                "run:run_abc123",
                "--type",
                "status",
                "--subject",
                "pernix: 3 new watch events; run pernix watch --drain",
                "--body",
                "Pernix has 3 new watch events for you. Run: pernix watch --drain",
                "--json",
            ]
        );
        let r = ring_to(Mailbox::term(H).unwrap(), 1);
        assert_eq!(argv(&r, &mut buf)[5], H);
    }

    #[test]
    fn type_is_status_never_dispatch_bound() {
        let mut buf = String::new();
        for to in [Mailbox::run("run_x").unwrap(), Mailbox::term(H).unwrap()] {
            let r = ring_to(to, 7);
            let a = argv(&r, &mut buf);
            let ty = a.iter().position(|x| *x == "--type").unwrap();
            assert_eq!(a[ty + 1], "status");
            for bad in [
                "worker_done",
                "question",
                "escalation",
                "dispatch",
                "decision_gate",
                "merge_ready",
                "handoff",
                "heartbeat",
            ] {
                assert!(!a.contains(&bad), "{bad}");
            }
            for flag in ["--run", "--task-id", "--dispatch-id", "--retry-request"] {
                assert!(!a.contains(&flag), "{flag}");
            }
            assert!(!a[5].starts_with("dispatch:"));
            assert_eq!(a.iter().filter(|x| x.starts_with("--")).count(), 6);
        }
    }

    const FIXED: [&str; 9] = [
        "orchestration",
        "send",
        "--from",
        "pernix",
        "--to",
        "--type",
        "status",
        "--subject",
        "--json",
    ];

    /// The text with every digit run replaced by `<n>`.
    fn shape(s: &str) -> String {
        let mut out = String::new();
        let mut digits = false;
        for c in s.chars() {
            if c.is_ascii_digit() {
                if !digits {
                    out.push_str("<n>");
                }
                digits = true;
            } else {
                out.push(c);
                digits = false;
            }
        }
        out
    }

    proptest! {
        #[test]
        fn argv_from_counts_and_mailbox_only(
            id in "[A-Za-z0-9]{1,64}",
            h in "[A-Za-z0-9-]{1,64}",
            run in any::<bool>(),
            n in any::<u32>(),
        ) {
            let to = if run {
                Mailbox::run(&format!("run_{id}")).unwrap()
            } else {
                Mailbox::term(&format!("term_{h}")).unwrap()
            };
            let r = ring_to(to.clone(), n);
            let mut buf = String::new();
            let ns = n.to_string();
            for a in argv(&r, &mut buf) {
                let ok = FIXED.contains(&a)
                    || a == "--body"
                    || a == to.as_str()
                    || (a == format!("pernix: {ns} new watch events; run pernix watch --drain")
                        && shape(a) == "pernix: <n> new watch events; run pernix watch --drain")
                    || (a == format!("Pernix has {ns} new watch events for you. Run: pernix watch --drain")
                        && shape(a) == "Pernix has <n> new watch events for you. Run: pernix watch --drain");
                prop_assert!(ok, "{a}");
            }
        }
    }

    #[test]
    fn mailbox_refuses_other_grammar() {
        for bad in [
            "dispatch:ctx_bff85450f65e",
            "ctx_bff85450f65e",
            "run_",
            "run_a b",
            "run_a-b",
            "run:run_a",
            "--x",
            "run_--x",
            "item_01HZX",
            "Fix the login bug",
            "",
        ] {
            assert_eq!(Mailbox::run(bad), None, "{bad}");
        }
        for bad in [
            "dispatch:ctx_bff85450f65e",
            "term_",
            "term_a b",
            "term_a_b",
            "term_a;b",
            "--x",
            "term_x\n--json",
            "Fix the login bug",
            "",
        ] {
            assert_eq!(Mailbox::term(bad), None, "{bad}");
        }
        let long = "a".repeat(65);
        assert_eq!(Mailbox::run(&format!("run_{long}")), None);
        assert_eq!(Mailbox::term(&format!("term_{long}")), None);
        assert!(Mailbox::run(&format!("run_{}", &long[1..])).is_some());
        assert!(Mailbox::term(&format!("term_{}", &long[1..])).is_some());
    }

    #[test]
    fn texts_golden() {
        let mut buf = String::new();
        assert_eq!(
            texts(1, &mut buf),
            (
                "pernix: 1 new watch events; run pernix watch --drain",
                "Pernix has 1 new watch events for you. Run: pernix watch --drain"
            )
        );
        let (s, b) = texts(u32::MAX, &mut buf);
        assert_eq!(
            s,
            "pernix: 4294967295 new watch events; run pernix watch --drain"
        );
        assert_eq!(s.len(), 61);
        assert!(b.ends_with("Run: pernix watch --drain"));
    }

    #[test]
    fn repo_at_root_refused() {
        let mut cli = Cli::new(
            Some(PathBuf::from("/nonexistent/orca")),
            CliEnv::default(),
            Duration::from_secs(1),
        );
        let root = cwd(&cli);
        let root = root.to_str().unwrap();
        let r = ring_to(Mailbox::term(H).unwrap(), 1);
        assert_eq!(
            ring(&mut cli, &r, &["/scratch/repo", root]),
            Outcome::Failed(Code::RootRepo)
        );
        assert_eq!(cli.spawns, 0);
        // Other roots pass the guard (then fail to find the missing exe).
        assert_eq!(
            ring(&mut cli, &r, &["/scratch/repo"]),
            Outcome::Failed(Code::NotFoundExe)
        );
    }
}
