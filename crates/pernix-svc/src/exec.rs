//! DS3 real executors. Compiled only with `PERNIX_LIVE_SVC=1`; the only code that spawns a
//! service manager. Absolute program paths, stdin null, output captured, 30 s bound.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use crate::argv::{Cmd, Prog, argv};
use crate::manager::{Def, Kind, Manager, Op, State, SvcError};

const BOUND: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub(crate) struct Real {
    kind: Kind,
    uid: u32,
    system_root: Option<OsString>,
}

impl Real {
    pub(crate) fn new(kind: Kind) -> Real {
        Real {
            kind,
            #[cfg(unix)]
            uid: crate::owner::euid(),
            #[cfg(not(unix))]
            uid: 0,
            system_root: std::env::var_os("SystemRoot"),
        }
    }

    fn fail(op: Op, detail: String) -> SvcError {
        SvcError::Op {
            op: op.as_str(),
            detail,
        }
    }

    /// Runs one command; `Ok(output)` whatever its exit status.
    fn run(&self, op: Op, def: &Def, c: &Cmd) -> Result<Output, SvcError> {
        // C5: paths outside the account home mean a test; the label and uid domain are not
        // scratch-scoped. Windows is unchecked: the token profile dir needs a windows-sys
        // feature (Win32_UI_Shell) the workspace does not enable.
        #[cfg(unix)]
        crate::owner::under_home(
            std::iter::once(def.exe.as_path()).chain(def.file.as_deref()),
            crate::owner::account_home().as_deref(),
        )
        .map_err(|e| Self::fail(op, e))?;
        let prog = c.prog.path(def, self.system_root.as_deref(), Path::exists);
        if c.prog == Prog::Daemon {
            return spawn_detached(&prog, &c.args)
                .map(|()| Output {
                    status: std::process::ExitStatus::default(),
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                })
                .map_err(|e| Self::fail(op, format!("{}: {e}", prog.display())));
        }
        crate::version::run_bounded(Command::new(&prog).args(&c.args), BOUND)
            .map_err(|e| Self::fail(op, format!("{}: {e}", prog.display())))
    }

    /// Runs every command of `op`; the first non-tolerated failure is the error.
    fn all(&self, op: Op, def: &Def) -> Result<Vec<Output>, SvcError> {
        let mut outs = Vec::new();
        for c in argv(self.kind, op, def, self.uid) {
            let out = self.run(op, def, &c)?;
            if !out.status.success() && !c.tolerate {
                let text = String::from_utf8_lossy(if out.stderr.is_empty() {
                    &out.stdout
                } else {
                    &out.stderr
                });
                if self.kind == Kind::Systemd && no_user_bus(&text) {
                    return Err(SvcError::NoUserManager);
                }
                return Err(Self::fail(
                    op,
                    format!("exit {}: {}", out.status, text.trim()),
                ));
            }
            outs.push(out);
        }
        Ok(outs)
    }
}

fn no_user_bus(text: &str) -> bool {
    text.contains("Failed to connect to bus") || text.contains("No medium found")
}

fn spawn_detached(exe: &Path, args: &[OsString]) -> std::io::Result<()> {
    let mut c = Command::new(exe);
    c.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        c.creation_flags(DETACHED_PROCESS);
    }
    c.spawn().map(drop)
}

impl Manager for Real {
    fn register(&mut self, def: &Def, _bytes: &[u8]) -> Result<(), SvcError> {
        // The caller wrote the definition file (or the Run value comes from `def`).
        self.all(Op::Register, def).map(drop)
    }

    fn unregister(&mut self, def: &Def) -> Result<(), SvcError> {
        self.all(Op::Unregister, def).map(drop)
    }

    fn enable(&mut self, def: &Def) -> Result<(), SvcError> {
        self.all(Op::Enable, def).map(drop)
    }

    fn disable(&mut self, def: &Def) -> Result<(), SvcError> {
        self.all(Op::Disable, def).map(drop)
    }

    fn start(&mut self, def: &Def) -> Result<(), SvcError> {
        self.all(Op::Start, def).map(drop)
    }

    fn stop(&mut self, def: &Def) -> Result<(), SvcError> {
        self.all(Op::Stop, def).map(drop)
    }

    fn query(&mut self, def: &Def) -> Result<State, SvcError> {
        let c = argv(self.kind, Op::Query, def, self.uid);
        let Some(c) = c.first() else {
            return Ok(State::default());
        };
        let out = self.run(Op::Query, def, c)?;
        let text = String::from_utf8_lossy(&out.stdout);
        if self.kind == Kind::Systemd {
            if no_user_bus(&String::from_utf8_lossy(&out.stderr)) {
                return Err(SvcError::NoUserManager);
            }
            if !out.status.success() {
                return Err(Self::fail(Op::Query, format!("exit {}", out.status)));
            }
            return Ok(parse_systemd(&text));
        }
        if !out.status.success() {
            return Ok(State::default());
        }
        Ok(if self.kind == Kind::Launchd {
            parse_launchd(&text)
        } else {
            // Task Scheduler and the Run key report no pid; `status` gets it from healthz.
            State {
                loaded: true,
                running: None,
            }
        })
    }
}

fn parse_launchd(text: &str) -> State {
    let field = |k: &str| {
        text.lines()
            .filter_map(|l| l.trim().strip_prefix(k))
            .find_map(|v| v.trim_start().strip_prefix('=').map(str::trim))
    };
    let running = field("state") == Some("running");
    State {
        loaded: true,
        running: field("pid")
            .and_then(|p| p.parse().ok())
            .filter(|_| running),
    }
}

fn parse_systemd(text: &str) -> State {
    let field = |k: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
    };
    State {
        loaded: field("LoadState") == Some("loaded"),
        running: field("MainPID")
            .and_then(|p| p.parse().ok())
            .filter(|&p: &u32| p != 0 && field("ActiveState") == Some("active")),
    }
}
