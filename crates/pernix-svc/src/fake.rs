//! R3.1, R3.4 recording fake, selected by `PERNIX_SVC_FAKE=<dir>` in non-live builds.
//!
//! `<dir>/calls.jsonl`: one line per op, in order. `<dir>/state.json`: registered argv,
//! definition hash, enabled, child pid. `start` spawns the registered argv plus the lines of
//! `<dir>/extra-args`, with `env_clear` and the `KEY=VALUE` lines of `<dir>/env`; `stop` kills
//! only that child. `<dir>/faults` lines: `fail <op>` (op fails after being recorded) and
//! `start-noop` (the next start succeeds, spawns nothing, and removes the line); other lines
//! belong to other readers.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::manager::{Def, Kind, Manager, Op, State, SvcError};

/// Children this process spawned; `stop` kills and reaps only these.
static CHILDREN: Mutex<Vec<Child>> = Mutex::new(Vec::new());

#[derive(Debug)]
pub struct Fake {
    dir: PathBuf,
    kind: Kind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FakeState {
    pub registered: Option<Registered>,
    pub enabled: bool,
    pub child: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registered {
    pub name: String,
    pub file: Option<PathBuf>,
    pub argv: Vec<String>,
    /// FNV-1a 64 of the definition bytes, hex.
    pub hash: String,
    pub len: usize,
}

#[derive(Serialize)]
struct Call<'a> {
    op: &'a str,
    kind: &'a str,
    name: &'a str,
    ok: bool,
}

fn fnv(bytes: &[u8]) -> String {
    let h = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{h:016x}")
}

fn lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Live child pid from the registry, reaping any that exited.
fn alive(pid: u32) -> bool {
    let mut kids = CHILDREN.lock().unwrap_or_else(PoisonError::into_inner);
    kids.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
    kids.iter().any(|c| c.id() == pid)
}

impl Fake {
    pub fn new(dir: &Path, kind: Kind) -> Fake {
        Fake {
            dir: dir.to_path_buf(),
            kind,
        }
    }

    /// Current state (absent or corrupt file = empty state).
    pub fn state(&self) -> FakeState {
        std::fs::read(self.dir.join("state.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save(&self, op: Op, st: &FakeState) -> Result<(), SvcError> {
        let bytes = serde_json::to_vec_pretty(st).map_err(|e| err(op, e))?;
        std::fs::write(self.dir.join("state.json"), bytes).map_err(|e| err(op, e))
    }

    /// Records the call, then applies `fail <op>`.
    fn record(&self, op: Op, def: &Def) -> Result<(), SvcError> {
        let fails = lines(&self.dir.join("faults"))
            .iter()
            .any(|l| l.strip_prefix("fail ").map(str::trim) == Some(op.as_str()));
        let call = Call {
            op: op.as_str(),
            kind: self.kind.as_str(),
            name: def.name,
            ok: !fails,
        };
        let mut line = serde_json::to_vec(&call).map_err(|e| err(op, e))?;
        line.push(b'\n');
        std::fs::create_dir_all(&self.dir).map_err(|e| err(op, e))?;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join("calls.jsonl"))
            .and_then(|mut f| f.write_all(&line))
            .map_err(|e| err(op, e))?;
        if fails {
            return Err(err(op, "fault injected"));
        }
        Ok(())
    }

    fn update(&self, op: Op, def: &Def, f: impl FnOnce(&mut FakeState)) -> Result<(), SvcError> {
        self.record(op, def)?;
        let mut st = self.state();
        f(&mut st);
        self.save(op, &st)
    }
}

fn err(op: Op, e: impl std::fmt::Display) -> SvcError {
    SvcError::Op {
        op: op.as_str(),
        detail: e.to_string(),
    }
}

impl Manager for Fake {
    fn register(&mut self, def: &Def, bytes: &[u8]) -> Result<(), SvcError> {
        let argv = std::iter::once(def.exe.clone().into_os_string())
            .chain(def.args())
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        self.update(Op::Register, def, |st| {
            st.registered = Some(Registered {
                name: def.name.to_owned(),
                file: def.file.clone(),
                argv,
                hash: fnv(bytes),
                len: bytes.len(),
            });
        })
    }

    fn unregister(&mut self, def: &Def) -> Result<(), SvcError> {
        self.update(Op::Unregister, def, |st| {
            st.registered = None;
            st.enabled = false;
        })
    }

    fn enable(&mut self, def: &Def) -> Result<(), SvcError> {
        self.update(Op::Enable, def, |st| st.enabled = true)
    }

    fn disable(&mut self, def: &Def) -> Result<(), SvcError> {
        self.update(Op::Disable, def, |st| st.enabled = false)
    }

    fn start(&mut self, def: &Def) -> Result<(), SvcError> {
        self.record(Op::Start, def)?;
        let mut st = self.state();
        let Some(reg) = &st.registered else {
            return Err(err(Op::Start, "not registered"));
        };
        if !st.enabled {
            return Err(err(Op::Start, "disabled"));
        }
        if st.child.is_some_and(alive) {
            return Ok(());
        }
        st.child = None;
        let faults = lines(&self.dir.join("faults"));
        if faults.iter().any(|l| l == "start-noop") {
            // One-shot: the start after it (a rollback) spawns again, with no test thread racing
            // to lift the fault in between.
            let rest: Vec<&str> = faults
                .iter()
                .map(String::as_str)
                .filter(|l| *l != "start-noop")
                .collect();
            std::fs::write(self.dir.join("faults"), rest.join("\n"))
                .map_err(|e| err(Op::Start, e))?;
            return self.save(Op::Start, &st);
        }
        let (exe, args) = reg
            .argv
            .split_first()
            .ok_or_else(|| err(Op::Start, "empty argv"))?;
        let env: Vec<(String, String)> = lines(&self.dir.join("env"))
            .into_iter()
            .filter_map(|l| l.split_once('=').map(|(k, v)| (k.to_owned(), v.to_owned())))
            .collect();
        let child = Command::new(exe)
            .args(args)
            .args(lines(&self.dir.join("extra-args")))
            .env_clear()
            .envs(env)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| err(Op::Start, format!("{exe}: {e}")))?;
        st.child = Some(child.id());
        CHILDREN
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(child);
        self.save(Op::Start, &st)
    }

    fn stop(&mut self, def: &Def) -> Result<(), SvcError> {
        self.record(Op::Stop, def)?;
        let mut st = self.state();
        if let Some(pid) = st.child.take() {
            let mut kids = CHILDREN.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(i) = kids.iter().position(|c| c.id() == pid) {
                let mut c = kids.swap_remove(i);
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        self.save(Op::Stop, &st)
    }

    fn query(&mut self, def: &Def) -> Result<State, SvcError> {
        self.record(Op::Query, def)?;
        let st = self.state();
        Ok(State {
            loaded: st.registered.is_some(),
            running: st.child.filter(|&p| alive(p)),
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::paths::{Os, definition, test_base};

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pernix-svc-fake-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A def whose exe is `/bin/sh` so `start` spawns something harmless.
    fn sh_def(dir: &Path) -> Def {
        let mut d = definition(&test_base(Os::Macos), Kind::Launchd, None).unwrap();
        d.exe = PathBuf::from("/bin/sh");
        d.file = Some(dir.join("def.plist"));
        d
    }

    fn calls(dir: &Path) -> Vec<String> {
        lines(&dir.join("calls.jsonl"))
            .iter()
            .map(|l| {
                let v: serde_json::Value = serde_json::from_str(l).unwrap();
                format!("{}:{}", v["op"].as_str().unwrap(), v["ok"])
            })
            .collect()
    }

    #[test]
    fn records_calls_in_order_and_state() {
        let dir = scratch("order");
        let def = sh_def(&dir);
        let mut f = Fake::new(&dir, Kind::Launchd);
        f.register(&def, b"<plist/>").unwrap();
        assert_eq!(
            f.query(&def).unwrap(),
            State {
                loaded: true,
                running: None
            }
        );
        f.enable(&def).unwrap();
        f.disable(&def).unwrap();
        f.unregister(&def).unwrap();
        assert_eq!(f.query(&def).unwrap(), State::default());
        assert_eq!(
            calls(&dir),
            [
                "register:true",
                "query:true",
                "enable:true",
                "disable:true",
                "unregister:true",
                "query:true"
            ]
        );
        f.register(&def, b"<plist/>").unwrap();
        let reg = f.state().registered.unwrap();
        assert_eq!(reg.argv, ["/bin/sh", "run", "--service", "launchd"]);
        assert_eq!((reg.hash, reg.len), (fnv(b"<plist/>"), 8));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn start_spawns_with_env_and_extra_args_and_stop_kills() {
        let dir = scratch("start");
        let def = sh_def(&dir);
        let out = dir.join("out");
        std::fs::write(
            dir.join("child.sh"),
            format!(
                "echo \"$FOO|$HOME|$*\" > {}\nexec sleep 30\n",
                out.display()
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("extra-args"),
            format!("{}\n", dir.join("child.sh").display()),
        )
        .unwrap();
        std::fs::write(dir.join("env"), "FOO=bar\n").unwrap();
        let d = def;
        let mut f = Fake::new(&dir, Kind::Launchd);
        f.register(&d, b"x").unwrap();
        // `start` runs the registered argv; make it `/bin/sh` so extra-args names the script.
        let mut st = f.state();
        st.registered.as_mut().unwrap().argv = vec!["/bin/sh".to_owned()];
        f.save(Op::Register, &st).unwrap();

        assert!(f.start(&d).is_err(), "start refuses while disabled");
        f.enable(&d).unwrap();
        f.start(&d).unwrap();
        let pid = f.state().child.unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !std::fs::read_to_string(&out).is_ok_and(|s| s.ends_with('\n')) {
            assert!(std::time::Instant::now() < deadline, "child never wrote");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "bar||\n");
        assert_eq!(f.query(&d).unwrap().running, Some(pid));
        f.start(&d).unwrap();
        assert_eq!(f.state().child, Some(pid), "second start is a no-op");
        f.stop(&d).unwrap();
        assert_eq!(f.state().child, None);
        assert!(!alive(pid));
        assert_eq!(f.query(&d).unwrap().running, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn faults() {
        let dir = scratch("faults");
        let def = sh_def(&dir);
        std::fs::write(dir.join("faults"), "fail enable\nstart-noop\nother line\n").unwrap();
        let mut f = Fake::new(&dir, Kind::Launchd);
        f.register(&def, b"x").unwrap();
        assert!(matches!(
            f.enable(&def),
            Err(SvcError::Op { op: "enable", .. })
        ));
        assert!(!f.state().enabled);
        std::fs::write(dir.join("faults"), "start-noop\nother line\n").unwrap();
        f.enable(&def).unwrap();
        f.start(&def).unwrap();
        assert_eq!(f.state().child, None);
        assert_eq!(
            lines(&dir.join("faults")),
            ["other line"],
            "start-noop is one-shot"
        );
        assert_eq!(
            calls(&dir),
            ["register:true", "enable:false", "enable:true", "start:true"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn start_unregistered_fails() {
        let dir = scratch("unreg");
        let def = sh_def(&dir);
        let mut f = Fake::new(&dir, Kind::Launchd);
        assert!(f.start(&def).is_err());
        f.stop(&def).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
