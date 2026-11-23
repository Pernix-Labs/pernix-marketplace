//! DS3: exact argv per manager op (golden-tested). Only `exec.rs` runs these, and only in a
//! `PERNIX_LIVE_SVC=1` build.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::manager::{Def, Kind, Op};
use crate::paths::TASK;
use crate::render::{Spec, run_value};

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// Program of one command, always resolved to an absolute system path (R3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prog {
    Launchctl,
    Schtasks,
    Reg,
    Systemctl,
    /// `Def::exe` with `Def::args`, spawned detached (`Run` key start).
    Daemon,
}

impl Prog {
    /// Absolute path. `system_root` is `%SystemRoot%` (`C:\Windows` when unset); `exists`
    /// picks `/usr/bin/systemctl` over `/bin/systemctl`.
    pub fn path(
        self,
        def: &Def,
        system_root: Option<&OsStr>,
        exists: impl Fn(&Path) -> bool,
    ) -> PathBuf {
        let sys32 = |exe: &str| {
            let mut s = system_root
                .filter(|r| !r.is_empty())
                .unwrap_or_else(|| OsStr::new(r"C:\Windows"))
                .to_os_string();
            s.push(r"\System32\");
            s.push(exe);
            PathBuf::from(s)
        };
        match self {
            Prog::Launchctl => PathBuf::from("/bin/launchctl"),
            Prog::Schtasks => sys32("schtasks.exe"),
            Prog::Reg => sys32("reg.exe"),
            Prog::Systemctl if exists(Path::new("/usr/bin/systemctl")) => {
                PathBuf::from("/usr/bin/systemctl")
            }
            Prog::Systemctl => PathBuf::from("/bin/systemctl"),
            Prog::Daemon => def.exe.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cmd {
    pub prog: Prog,
    pub args: Vec<OsString>,
    /// Failure is expected and ignored (launchd `bootout` of a service not loaded).
    pub tolerate: bool,
}

fn cmd(prog: Prog, args: &[&dyn AsRef<OsStr>]) -> Cmd {
    Cmd {
        prog,
        args: args.iter().map(|a| a.as_ref().to_os_string()).collect(),
        tolerate: false,
    }
}

/// Commands for `op`, run in order. Empty = nothing to run (`Run` key stop: kill path).
pub fn argv(kind: Kind, op: Op, def: &Def, uid: u32) -> Vec<Cmd> {
    let domain = format!("gui/{uid}");
    let target = format!("{domain}/{}", def.name);
    let file = def.file.as_deref().unwrap_or_else(|| Path::new(""));
    let l = |a: &[&dyn AsRef<OsStr>]| cmd(Prog::Launchctl, a);
    let s = |a: &[&dyn AsRef<OsStr>]| cmd(Prog::Schtasks, a);
    let r = |a: &[&dyn AsRef<OsStr>]| cmd(Prog::Reg, a);
    let u = |a: &[&dyn AsRef<OsStr>]| cmd(Prog::Systemctl, a);
    let tolerant = |mut c: Cmd| {
        c.tolerate = true;
        c
    };
    let reg_add = || {
        let value = run_value(&Spec::of(def, None, None));
        r(&[
            &"add", &RUN_KEY, &"/v", &def.name, &"/t", &"REG_SZ", &"/d", &value, &"/f",
        ])
    };
    let reg_delete = || r(&[&"delete", &RUN_KEY, &"/v", &def.name, &"/f"]);
    match (kind, op) {
        (Kind::Launchd, Op::Register) => vec![
            tolerant(l(&[&"bootout", &target])),
            l(&[&"bootstrap", &domain, &file]),
        ],
        (Kind::Launchd, Op::Unregister | Op::Stop) => vec![l(&[&"bootout", &target])],
        (Kind::Launchd, Op::Enable) => vec![l(&[&"enable", &target])],
        (Kind::Launchd, Op::Disable) => vec![l(&[&"disable", &target])],
        (Kind::Launchd, Op::Start) => vec![
            tolerant(l(&[&"bootstrap", &domain, &file])),
            l(&[&"kickstart", &target]),
        ],
        (Kind::Launchd, Op::Query) => vec![l(&[&"print", &target])],

        (Kind::TaskScheduler, Op::Register) => {
            vec![s(&[&"/Create", &"/TN", &TASK, &"/XML", &file, &"/F"])]
        }
        (Kind::TaskScheduler, Op::Unregister) => vec![s(&[&"/Delete", &"/TN", &TASK, &"/F"])],
        (Kind::TaskScheduler, Op::Enable) => vec![s(&[&"/Change", &"/TN", &TASK, &"/ENABLE"])],
        (Kind::TaskScheduler, Op::Disable) => {
            vec![s(&[&"/Change", &"/TN", &TASK, &"/DISABLE"])]
        }
        (Kind::TaskScheduler, Op::Start) => vec![s(&[&"/Run", &"/TN", &TASK])],
        (Kind::TaskScheduler, Op::Stop) => vec![s(&[&"/End", &"/TN", &TASK])],
        (Kind::TaskScheduler, Op::Query) => {
            vec![s(&[
                &"/Query", &"/TN", &TASK, &"/FO", &"CSV", &"/NH", &"/V",
            ])]
        }

        (Kind::RunKey, Op::Register | Op::Enable) => vec![reg_add()],
        (Kind::RunKey, Op::Unregister | Op::Disable) => vec![reg_delete()],
        (Kind::RunKey, Op::Start) => vec![Cmd {
            prog: Prog::Daemon,
            args: def.args(),
            tolerate: false,
        }],
        (Kind::RunKey, Op::Stop) => vec![],
        (Kind::RunKey, Op::Query) => vec![r(&[&"query", &RUN_KEY, &"/v", &def.name])],

        (Kind::Systemd, Op::Register) => vec![u(&[&"--user", &"daemon-reload"])],
        (Kind::Systemd, Op::Unregister) => vec![
            u(&[&"--user", &"disable", &def.name]),
            u(&[&"--user", &"daemon-reload"]),
        ],
        (Kind::Systemd, Op::Enable) => vec![u(&[&"--user", &"enable", &def.name])],
        (Kind::Systemd, Op::Disable) => vec![u(&[&"--user", &"disable", &def.name])],
        (Kind::Systemd, Op::Start) => vec![u(&[&"--user", &"start", &def.name])],
        (Kind::Systemd, Op::Stop) => vec![u(&[&"--user", &"stop", &def.name])],
        (Kind::Systemd, Op::Query) => vec![u(&[
            &"--user",
            &"show",
            &def.name,
            &"-p",
            &"LoadState,ActiveState,MainPID",
        ])],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::{Os, definition, test_base};
    use std::fmt::Write as _;

    #[test]
    fn golden_argv() {
        let mut out = String::new();
        for (os, kind) in [
            (Os::Macos, Kind::Launchd),
            (Os::Windows, Kind::TaskScheduler),
            (Os::Windows, Kind::RunKey),
            (Os::Linux, Kind::Systemd),
        ] {
            let def = definition(&test_base(os), kind, None).unwrap();
            for op in Op::ALL {
                let cmds = argv(kind, op, &def, 501);
                if cmds.is_empty() {
                    let _ = writeln!(out, "{} {}: (none)", kind.as_str(), op.as_str());
                }
                for c in cmds {
                    let prog = c.prog.path(&def, None, |_| true);
                    let _ = write!(out, "{} {}: {}", kind.as_str(), op.as_str(), prog.display());
                    for a in &c.args {
                        let _ = write!(out, " {}", a.to_string_lossy());
                    }
                    if c.tolerate {
                        out.push_str("  (failure ignored)");
                    }
                    out.push('\n');
                }
            }
        }
        crate::render::golden("argv.txt", &out);
    }

    #[test]
    fn programs_are_absolute() {
        let def = definition(&test_base(Os::Linux), Kind::Systemd, None).unwrap();
        assert_eq!(
            Prog::Systemctl.path(&def, None, |_| false),
            Path::new("/bin/systemctl")
        );
        assert_eq!(
            Prog::Reg.path(&def, Some(OsStr::new(r"D:\Win")), |_| true),
            Path::new(r"D:\Win\System32\reg.exe")
        );
    }
}
