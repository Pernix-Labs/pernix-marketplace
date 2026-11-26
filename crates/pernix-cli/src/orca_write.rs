//! Orca writer (C9, ruling R-W): `orca orchestration worker-start`, from the CLI only.
//! `pernixd` never links this crate, so the daemon cannot start workers (R8.1).

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pernix_model::text::{
    DispatchId, Handle, TaskId, parse_dispatch_id, parse_handle, parse_task_id,
};
use pernix_model::wire::Placement;
use serde_json::{Map, Value};

use crate::Env;
use crate::spawn;

/// Orca's own wait for the first turn, passed as `--timeout-ms` (D4).
pub const ORCA_WAIT_MS: &str = "120000";
/// CLI hard kill: Orca's wait + 30 s (D4).
pub const KILL_AFTER: Duration = Duration::from_secs(150);

/// `worker-start` inputs (D2).
#[derive(Clone, Copy, Debug)]
pub struct WorkerStart<'a> {
    pub agent: &'a str,
    pub model: Option<&'a str>,
    /// Passed only together with `model`.
    pub effort: Option<&'a str>,
    /// Caller terminal handle.
    pub from: &'a str,
    pub repo_path: &'a str,
    pub placement: Placement,
    /// Passed only with [`Placement::NewChild`].
    pub base_branch: Option<&'a str>,
    pub name: &'a str,
    pub task_title: &'a str,
    pub spec_file: &'a Path,
}

/// A parsed `worker-start` receipt (D3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub dispatch: DispatchId,
    pub task: TaskId,
    /// `ready` = first turn seen; anything else is still a started dispatch.
    pub state: Box<str>,
    pub terminal: Handle,
}

#[derive(Debug)]
pub enum StartError {
    NotFound,
    Spawn(io::Error),
    Timeout,
    /// Non-zero exit or `ok` not `true`. `error`: JSON of Orca's `error`, `stage`, `failedStage`,
    /// `effects`, `residualResources` when present, else the raw output. Scrub before printing.
    Failed {
        code: Option<i32>,
        error: Box<str>,
    },
    /// Exit 0, `ok: true`, receipt failed the shape check: the raw stdout. Scrub before printing.
    BadReceipt(Box<str>),
}

/// The `orca` to run (D7): fake builds take only an absolute `PERNIX_TEST_ORCA` and never read
/// `PATH` or app paths; normal builds resolve like the reader and ignore the injection.
pub fn orca_source(fake: bool, env: &Env) -> Option<PathBuf> {
    if fake {
        return env
            .pernix_test_orca
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_absolute());
    }
    pernix_orca::resolve_cli(env.path.as_deref(), env.home.as_deref())
}

/// `worker-start` argv (D2), without the program name.
pub fn argv(w: &WorkerStart<'_>) -> Vec<OsString> {
    let mut a: Vec<OsString> = Vec::with_capacity(24);
    let mut push = |k: &str, v: &OsStr| {
        a.push(k.into());
        a.push(v.into());
    };
    push("orchestration", OsStr::new("worker-start"));
    push("--spec-file", w.spec_file.as_os_str());
    push("--agent", w.agent.as_ref());
    if let Some(m) = w.model {
        push("--model", m.as_ref());
        if let Some(e) = w.effort {
            push("--effort", e.as_ref());
        }
    }
    match w.placement {
        Placement::NewChild => {
            push("--worktree", "new-child".as_ref());
            if let Some(b) = w.base_branch {
                push("--base-branch", b.as_ref());
            }
        }
        Placement::NewTopLevel => push("--worktree", "new-top-level".as_ref()),
    }
    push("--repo", format!("path:{}", w.repo_path).as_ref());
    push("--name", w.name.as_ref());
    push("--task-title", w.task_title.as_ref());
    push("--from", w.from.as_ref());
    push("--timeout-ms", ORCA_WAIT_MS.as_ref());
    a.push("--json".into());
    a
}

/// Runs `worker-start` (caller env inherited, R4.5) and checks the receipt (D3).
pub fn worker_start(
    exe: &Path,
    args: &WorkerStart<'_>,
    timeout: Duration,
) -> Result<Receipt, StartError> {
    let argv = argv(args);
    let refs: Vec<&OsStr> = argv.iter().map(OsString::as_os_str).collect();
    let out = spawn::run_inherit(exe, &refs, timeout).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => StartError::NotFound,
        io::ErrorKind::TimedOut => StartError::Timeout,
        _ => StartError::Spawn(e),
    })?;
    let env: Option<Value> = serde_json::from_slice(&out.stdout).ok();
    let ok = env.as_ref().and_then(|v| v["ok"].as_bool()) == Some(true);
    if !out.status.success() || !ok {
        return Err(StartError::Failed {
            code: out.status.code(),
            error: failure(env.as_ref(), &out.stdout, &out.stderr),
        });
    }
    let r = env.as_ref().map(|v| &v["result"]);
    let field = |k: &str| r.and_then(|r| r[k].as_str());
    let parsed = (|| {
        Some(Receipt {
            dispatch: parse_dispatch_id(field("dispatchId")?).ok()?,
            task: parse_task_id(field("taskId")?).ok()?,
            state: field("state")?.into(),
            terminal: parse_handle(field("terminal")?).ok()?,
        })
    })();
    parsed.ok_or_else(|| StartError::BadReceipt(String::from_utf8_lossy(&out.stdout).into()))
}

/// Orca's failure fields as one JSON object, else the raw output.
fn failure(env: Option<&Value>, stdout: &[u8], stderr: &[u8]) -> Box<str> {
    const KEYS: [&str; 5] = [
        "error",
        "stage",
        "failedStage",
        "effects",
        "residualResources",
    ];
    let fields: Map<String, Value> = KEYS
        .iter()
        .filter_map(|k| Some(((*k).to_owned(), env?.get(*k)?.clone())))
        .collect();
    if !fields.is_empty() {
        return Value::Object(fields).to_string().into();
    }
    let raw = if stdout.trim_ascii().is_empty() {
        stderr
    } else {
        stdout
    };
    String::from_utf8_lossy(raw.trim_ascii()).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Instant;

    const TERM: &str = "term_00000000-0000-4000-8000-000000000001";

    struct Fake {
        dir: PathBuf,
        exe: PathBuf,
        spec: PathBuf,
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    /// `fake-orca` copied to a scratch dir as `orca`, answering `key` with `fixture` / `code`.
    fn fake(fixture: &str, code: u8, extra: &str) -> Fake {
        let mut r = [0u8; 8];
        getrandom::fill(&mut r).unwrap();
        let tag = u64::from_le_bytes(r);
        let dir = std::env::temp_dir().join(format!("pernix-orca-write-{tag:016x}"));
        fs::create_dir_all(&dir).unwrap();
        let name = format!("fake-orca{}", std::env::consts::EXE_SUFFIX);
        let built = std::env::current_exe()
            .unwrap()
            .ancestors()
            .skip(1)
            .map(|d| d.join(&name))
            .find(|p| p.is_file())
            .expect(
                "fake-orca not built: cargo build -p pernix-orca --features fake --bin fake-orca",
            );
        let exe = dir.join(format!("orca{}", std::env::consts::EXE_SUFFIX));
        fs::copy(built, &exe).unwrap();
        let spec = dir.join("spec.md");
        fs::write(&spec, "prompt").unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/orca/worker-start")
            .join(fixture);
        let key = argv(&start(&spec))
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
            .replace(&*spec.to_string_lossy(), "@SPEC");
        fs::write(
            dir.join("fake-orca.cfg"),
            format!("{extra}{key}\t{}\t{code}\n", fixture.display()),
        )
        .unwrap();
        Fake { dir, exe, spec }
    }

    fn start(spec: &Path) -> WorkerStart<'_> {
        WorkerStart {
            agent: "claude",
            model: Some("opus-5.5"),
            effort: Some("high"),
            from: TERM,
            repo_path: "/repo",
            placement: Placement::NewChild,
            base_branch: Some("main"),
            name: "a1-1",
            task_title: "a1 Do the thing",
            spec_file: spec,
        }
    }

    fn run(f: &Fake) -> Result<Receipt, StartError> {
        worker_start(&f.exe, &start(&f.spec), Duration::from_secs(20))
    }

    fn log(f: &Fake) -> String {
        fs::read_to_string(f.dir.join("fake-orca.log")).unwrap()
    }

    #[test]
    fn argv_matches_d2() {
        let spec = Path::new("/s/spec.md");
        let got = |w: &WorkerStart<'_>| -> Vec<String> {
            argv(w)
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            got(&start(spec)).join(" "),
            format!(
                "orchestration worker-start --spec-file /s/spec.md --agent claude --model opus-5.5 \
                 --effort high --worktree new-child --base-branch main --repo path:/repo \
                 --name a1-1 --task-title a1 Do the thing --from {TERM} --timeout-ms 120000 --json"
            )
        );
        // No model: no effort. Top-level: no base branch.
        let bare = WorkerStart {
            model: None,
            placement: Placement::NewTopLevel,
            ..start(spec)
        };
        let a = got(&bare);
        for absent in ["--model", "--effort", "--base-branch"] {
            assert!(!a.iter().any(|x| x == absent), "{absent} in {a:?}");
        }
        assert!(a.windows(2).any(|w| w == ["--worktree", "new-top-level"]));
        assert!(
            a.windows(2)
                .any(|w| w == ["--task-title", "a1 Do the thing"])
        );
    }

    #[test]
    fn ready_receipt_parses() {
        let f = fake("ready.json", 0, "");
        let r = run(&f).unwrap();
        assert_eq!(r.dispatch.as_str(), "ctx_000000000001");
        assert_eq!(r.task.as_str(), "task_000000000001");
        assert_eq!(&*r.state, "ready");
        assert_eq!(r.terminal.as_str(), TERM);
        assert_eq!(
            fs::read_to_string(f.dir.join("fake-orca.spec")).unwrap(),
            "prompt"
        );
        assert!(log(&f).contains("worker-start"));
    }

    #[test]
    fn extra_fields_tolerated_and_other_state_kept() {
        let f = fake("extra-fields.json", 0, "");
        assert_eq!(&*run(&f).unwrap().state, "ready");
        let f = fake("turn-unobserved.json", 0, "");
        assert_eq!(&*run(&f).unwrap().state, "dispatched");
    }

    #[test]
    fn bad_shape_is_bad_receipt() {
        let f = fake("bad-shape.json", 0, "");
        match run(&f) {
            Err(StartError::BadReceipt(raw)) => assert!(raw.contains("task_000000000001"), "{raw}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn failure_fields_reported() {
        for code in [1, 0] {
            let f = fake("failed.json", code, "");
            match run(&f) {
                Err(StartError::Failed { code: c, error }) => {
                    assert_eq!(c, Some(i32::from(code)));
                    let v: Value = serde_json::from_str(&error).unwrap();
                    assert_eq!(v["error"]["code"], "spawn_failed");
                    assert_eq!(v["failedStage"], "spawn");
                    assert_eq!(v["effects"][0], "task_000000000001 created");
                    assert_eq!(v["residualResources"][0], TERM);
                }
                other => panic!("{other:?}"),
            }
        }
        // A good receipt with a non-zero exit is still a failure.
        let f = fake("ready.json", 3, "");
        assert!(matches!(
            run(&f),
            Err(StartError::Failed { code: Some(3), .. })
        ));
    }

    #[test]
    fn unknown_argv_raw_output_kept() {
        let f = fake("ready.json", 0, "");
        let other = WorkerStart {
            name: "a1-2",
            ..start(&f.spec)
        };
        match worker_start(&f.exe, &other, Duration::from_secs(20)) {
            Err(StartError::Failed {
                code: Some(2),
                error,
            }) => {
                assert!(error.contains("unknown argv"), "{error}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn timeout_kills() {
        let f = fake("ready.json", 0, "sleep-ms 10000\n");
        let t = Instant::now();
        let got = worker_start(&f.exe, &start(&f.spec), Duration::from_millis(300));
        assert!(matches!(got, Err(StartError::Timeout)), "{got:?}");
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    }

    #[test]
    fn missing_exe_is_not_found() {
        let got = worker_start(
            Path::new("/nonexistent/orca"),
            &start(Path::new("/s")),
            Duration::from_secs(1),
        );
        assert!(matches!(got, Err(StartError::NotFound)), "{got:?}");
    }

    #[test]
    fn kill_bound_is_orca_wait_plus_30s() {
        let wait: u64 = ORCA_WAIT_MS.parse().unwrap();
        assert_eq!(KILL_AFTER, Duration::from_millis(wait + 30_000));
    }
}
