//! R1 path table. Pure: every function reads only the injected [`Base`] (or a data dir), and
//! the OS is a value, so every OS row is tested on every host.

use std::borrow::Cow;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::manager::{Def, Kind};

/// launchd label.
pub const LABEL: &str = "io.github.pernix-labs.pernixd";
/// Task Scheduler task name.
pub const TASK: &str = r"\Pernix\pernixd";
/// HKCU `Run` value name (Task Scheduler fallback).
pub const RUN_VALUE: &str = "Pernix";
/// systemd user unit name.
pub const UNIT: &str = "pernixd.service";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Macos,
    Windows,
    Linux,
}

impl Os {
    pub const HOST: Os = if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::Macos
    } else {
        Os::Linux
    };

    fn sep(self) -> &'static str {
        if self == Os::Windows { "\\" } else { "/" }
    }

    /// Manager `install` uses on this OS (Windows falls back to `RunKey` at install time).
    pub fn default_kind(self) -> Kind {
        match self {
            Os::Macos => Kind::Launchd,
            Os::Windows => Kind::TaskScheduler,
            Os::Linux => Kind::Systemd,
        }
    }
}

/// The environment the table reads. Empty values count as unset.
#[derive(Clone, Debug)]
pub struct Base<'a> {
    pub os: Os,
    pub home: Option<Cow<'a, OsStr>>,
    pub userprofile: Option<Cow<'a, OsStr>>,
    pub localappdata: Option<Cow<'a, OsStr>>,
    pub xdg_config_home: Option<Cow<'a, OsStr>>,
}

impl Base<'static> {
    /// Host OS and process env (for `pernixd`; the CLI builds a `Base` from its injected `Env`).
    pub fn from_os() -> Self {
        let var = |k: &str| std::env::var_os(k).map(Cow::Owned);
        Base {
            os: Os::HOST,
            home: var("HOME"),
            userprofile: var("USERPROFILE"),
            localappdata: var("LOCALAPPDATA"),
            xdg_config_home: var("XDG_CONFIG_HOME"),
        }
    }
}

impl Base<'_> {
    fn home(&self) -> Option<&OsStr> {
        let v = if self.os == Os::Windows {
            &self.userprofile
        } else {
            &self.home
        };
        set(v)
    }

    fn join(&self, base: &OsStr, parts: &[&str]) -> PathBuf {
        let sep = self.os.sep();
        let mut s = base.to_os_string();
        for p in parts {
            if !s.as_encoded_bytes().ends_with(sep.as_bytes()) {
                s.push(sep);
            }
            s.push(p);
        }
        PathBuf::from(s)
    }

    fn is_absolute(&self, p: &OsStr) -> bool {
        let b = p.as_encoded_bytes();
        match self.os {
            Os::Windows => b.len() >= 3 && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'),
            _ => b.first() == Some(&b'/'),
        }
    }
}

fn set<'b>(v: &'b Option<Cow<'_, OsStr>>) -> Option<&'b OsStr> {
    v.as_deref().filter(|s| !s.is_empty())
}

/// Default data dir: `$HOME/.pernix`, `%USERPROFILE%\.pernix` (Q1).
pub fn data_dir(b: &Base<'_>) -> Option<PathBuf> {
    b.home().map(|h| b.join(h, &[".pernix"]))
}

/// Install dir of `pernix` and `pernixd`. Only [`bin_dir`] makes one (DQ2: the Windows
/// self-delete line is built from this value only, never from user input).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinDir(PathBuf);

impl BinDir {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

/// `$HOME/.local/bin`; Windows `%LOCALAPPDATA%\Pernix\bin` (`%USERPROFILE%\AppData\Local` when unset).
pub fn bin_dir(b: &Base<'_>) -> Option<BinDir> {
    let p = if b.os == Os::Windows {
        match set(&b.localappdata) {
            Some(l) => b.join(l, &["Pernix", "bin"]),
            None => b.join(b.home()?, &["AppData", "Local", "Pernix", "bin"]),
        }
    } else {
        b.join(b.home()?, &[".local", "bin"])
    };
    Some(BinDir(p))
}

/// `<data>/logs`; follows `--data-dir` (R1.2).
pub fn log_dir(data: &Path) -> PathBuf {
    data.join("logs")
}

/// `<data>/logs/pernixd.log`.
pub fn log_file(data: &Path) -> PathBuf {
    log_dir(data).join("pernixd.log")
}

/// `<data>/run/pernixd.sock` (unix CLI listener).
pub fn cli_socket(data: &Path) -> PathBuf {
    data.join("run").join("pernixd.sock")
}

/// The socket path fits `sockaddr_un.sun_path` with its NUL (macOS 104, Linux 108). Windows: pipe.
pub fn sun_len_ok(os: Os, socket: &Path) -> bool {
    let max = match os {
        Os::Macos => 103,
        Os::Linux => 107,
        Os::Windows => return true,
    };
    socket.as_os_str().len() <= max
}

/// Where and what the manager registers. `data_dir` is `Some` only for a non-default
/// `--data-dir`; it changes the daemon args and the task XML copy, never the definition path.
pub fn definition(b: &Base<'_>, kind: Kind, data_dir: Option<&Path>) -> Option<Def> {
    let exe_name = if b.os == Os::Windows {
        "pernixd.exe"
    } else {
        "pernixd"
    };
    let exe = b.join(bin_dir(b)?.0.as_os_str(), &[exe_name]);
    let (name, file) = match kind {
        Kind::Launchd => (
            LABEL,
            Some(b.join(
                b.home()?,
                &["Library", "LaunchAgents", &format!("{LABEL}.plist")],
            )),
        ),
        Kind::Systemd => {
            let config = match set(&b.xdg_config_home).filter(|x| b.is_absolute(x)) {
                Some(x) => b.join(x, &[]),
                None => b.join(b.home()?, &[".config"]),
            };
            (
                UNIT,
                Some(b.join(config.as_os_str(), &["systemd", "user", UNIT])),
            )
        }
        Kind::TaskScheduler => {
            let data = match data_dir {
                Some(d) => d.to_path_buf(),
                None => self::data_dir(b)?,
            };
            (
                TASK,
                Some(b.join(data.as_os_str(), &["service", "task.xml"])),
            )
        }
        Kind::RunKey => (RUN_VALUE, None),
    };
    Some(Def {
        kind,
        name,
        file,
        exe,
        data_dir: data_dir.map(Path::to_path_buf),
    })
}

#[cfg(test)]
pub(crate) fn test_base(os: Os) -> Base<'static> {
    let s = |v: &'static str| Some(Cow::Borrowed(OsStr::new(v)));
    match os {
        Os::Windows => Base {
            os,
            home: None,
            userprofile: s(r"C:\Users\user"),
            localappdata: s(r"C:\Users\user\AppData\Local"),
            xdg_config_home: None,
        },
        _ => Base {
            os,
            home: s("/home/user"),
            userprofile: None,
            localappdata: None,
            xdg_config_home: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn table_macos() {
        let b = test_base(Os::Macos);
        assert_eq!(data_dir(&b), Some(p("/home/user/.pernix")));
        assert_eq!(
            bin_dir(&b).unwrap().path(),
            Path::new("/home/user/.local/bin")
        );
        let d = definition(&b, Kind::Launchd, None).unwrap();
        assert_eq!(
            d.file,
            Some(p(
                "/home/user/Library/LaunchAgents/io.github.pernix-labs.pernixd.plist"
            ))
        );
        assert_eq!(d.exe, p("/home/user/.local/bin/pernixd"));
        assert_eq!(d.name, LABEL);
        assert_eq!(Os::Macos.default_kind(), Kind::Launchd);
    }

    #[test]
    fn table_linux() {
        let b = test_base(Os::Linux);
        assert_eq!(data_dir(&b), Some(p("/home/user/.pernix")));
        assert_eq!(
            bin_dir(&b).unwrap().path(),
            Path::new("/home/user/.local/bin")
        );
        let d = definition(&b, Kind::Systemd, None).unwrap();
        assert_eq!(
            d.file,
            Some(p("/home/user/.config/systemd/user/pernixd.service"))
        );
        assert_eq!(d.name, UNIT);
        assert_eq!(Os::Linux.default_kind(), Kind::Systemd);
    }

    #[test]
    fn table_windows() {
        let b = test_base(Os::Windows);
        let win = |s: &str| p(s).into_os_string();
        assert_eq!(
            data_dir(&b).unwrap().into_os_string(),
            win(r"C:\Users\user\.pernix")
        );
        assert_eq!(
            bin_dir(&b).unwrap().path().as_os_str(),
            win(r"C:\Users\user\AppData\Local\Pernix\bin")
        );
        let d = definition(&b, Kind::TaskScheduler, None).unwrap();
        assert_eq!(d.name, TASK);
        assert_eq!(
            d.file.unwrap().into_os_string(),
            win(r"C:\Users\user\.pernix\service\task.xml")
        );
        assert_eq!(
            d.exe.into_os_string(),
            win(r"C:\Users\user\AppData\Local\Pernix\bin\pernixd.exe")
        );
        let r = definition(&b, Kind::RunKey, None).unwrap();
        assert_eq!((r.name, r.file), (RUN_VALUE, None));
        assert_eq!(Os::Windows.default_kind(), Kind::TaskScheduler);
    }

    #[test]
    fn localappdata_fallback() {
        let mut b = test_base(Os::Windows);
        b.localappdata = Some(Cow::Borrowed(OsStr::new("")));
        assert_eq!(
            bin_dir(&b).unwrap().path().as_os_str(),
            OsStr::new(r"C:\Users\user\AppData\Local\Pernix\bin")
        );
        b.localappdata = None;
        assert_eq!(
            bin_dir(&b).unwrap().path().as_os_str(),
            OsStr::new(r"C:\Users\user\AppData\Local\Pernix\bin")
        );
        b.userprofile = None;
        assert_eq!(bin_dir(&b), None);
        assert_eq!(data_dir(&b), None);
    }

    #[test]
    fn xdg_config_home() {
        let mut b = test_base(Os::Linux);
        b.xdg_config_home = Some(Cow::Borrowed(OsStr::new("/xdg")));
        let f = definition(&b, Kind::Systemd, None).unwrap().file;
        assert_eq!(f, Some(p("/xdg/systemd/user/pernixd.service")));
        b.xdg_config_home = Some(Cow::Borrowed(OsStr::new("relative/cfg")));
        let f = definition(&b, Kind::Systemd, None).unwrap().file;
        assert_eq!(
            f,
            Some(p("/home/user/.config/systemd/user/pernixd.service"))
        );
    }

    #[test]
    fn data_dir_flag_scope() {
        let b = test_base(Os::Macos);
        let flag = Path::new("/scratch/data");
        assert_eq!(log_dir(flag), p("/scratch/data/logs"));
        assert_eq!(log_file(flag), p("/scratch/data/logs/pernixd.log"));
        assert_eq!(cli_socket(flag), p("/scratch/data/run/pernixd.sock"));
        let with = definition(&b, Kind::Launchd, Some(flag)).unwrap();
        let without = definition(&b, Kind::Launchd, None).unwrap();
        assert_eq!(with.file, without.file);
        assert_eq!(with.exe, without.exe);
        assert_eq!(with.data_dir.as_deref(), Some(flag));
        let args: Vec<_> = with.args().into_iter().collect();
        assert_eq!(
            args,
            ["run", "--service", "launchd", "--data-dir", "/scratch/data"]
        );
        assert_eq!(without.args(), ["run", "--service", "launchd"]);
    }

    #[test]
    fn empty_home_is_unset() {
        let mut b = test_base(Os::Linux);
        b.home = Some(Cow::Borrowed(OsStr::new("")));
        assert_eq!(data_dir(&b), None);
        assert!(definition(&b, Kind::Systemd, None).is_none());
    }

    #[test]
    fn sun_len() {
        let at = |n: usize| PathBuf::from(format!("/{}", "a".repeat(n - 1)));
        assert!(sun_len_ok(Os::Macos, &at(103)));
        assert!(!sun_len_ok(Os::Macos, &at(104)));
        assert!(sun_len_ok(Os::Linux, &at(104)));
        assert!(sun_len_ok(Os::Linux, &at(107)));
        assert!(!sun_len_ok(Os::Linux, &at(108)));
        assert!(sun_len_ok(Os::Windows, &at(108)));
    }
}
