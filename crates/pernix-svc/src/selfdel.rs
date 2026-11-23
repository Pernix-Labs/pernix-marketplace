//! DQ2 = a: Windows uninstall cannot delete the running `pernix.exe`, so it renames it to
//! `pernix.exe.old` and starts a detached `cmd.exe` that deletes it after the CLI exits.
//! The command line is built from the path-table [`BinDir`] only, never from user input.

use std::fmt;
use std::path::PathBuf;

use crate::paths::BinDir;

/// The bin dir path holds a character `cmd.exe` would interpret, or is not UTF-8:
/// no self-delete; `pernix.exe.old` stays for the next install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsafe {
    /// `<bin>\pernix.exe.old`.
    pub left: PathBuf,
}

impl fmt::Display for Unsafe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "left {}; the next install removes it",
            self.left.display()
        )
    }
}

impl std::error::Error for Unsafe {}

/// Arguments of `cmd.exe` (passed with `raw_arg`):
/// `/d /c ping -n 3 127.0.0.1 >nul & del /f /q "<bin>\pernix.exe.old" & rd "<bin>" & rd "<bin>\.."`.
pub fn cmdline(bin: &BinDir) -> Result<String, Unsafe> {
    let left = || {
        let mut s = bin.path().as_os_str().to_owned();
        s.push("\\pernix.exe.old");
        Unsafe {
            left: PathBuf::from(s),
        }
    };
    let b = bin.path().to_str().ok_or_else(left)?;
    if b.is_empty()
        || b.chars()
            .any(|c| matches!(c, '"' | '%' | '!' | '^') || c.is_control())
    {
        return Err(left());
    }
    Ok(format!(
        r#"/d /c ping -n 3 127.0.0.1 >nul & del /f /q "{b}\pernix.exe.old" & rd "{b}" & rd "{b}\..""#
    ))
}

/// Starts `%SystemRoot%\System32\cmd.exe` detached with no window, cwd `%SystemRoot%` (so
/// `rd` can remove the bin dir).
#[cfg(windows)]
pub fn spawn(bin: &BinDir, systemroot: &std::path::Path) -> std::io::Result<Result<(), Unsafe>> {
    use std::os::windows::process::CommandExt as _;
    use std::process::{Command, Stdio};
    use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, DETACHED_PROCESS};

    let line = match cmdline(bin) {
        Ok(l) => l,
        Err(u) => return Ok(Err(u)),
    };
    Command::new(systemroot.join("System32").join("cmd.exe"))
        .raw_arg(line)
        .current_dir(systemroot)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()?;
    Ok(Ok(()))
}

/// Only [`crate::paths::bin_dir`] makes a [`BinDir`], so `cmdline` input is the path table:
///
/// ```compile_fail
/// let b = pernix_svc::BinDir(std::path::PathBuf::from(r"C:\x"));
/// ```
///
/// ```compile_fail
/// let b: pernix_svc::BinDir = std::path::PathBuf::from(r"C:\x").into();
/// ```
#[cfg(doctest)]
mod input_is_bin_path_only {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::{Base, Os, bin_dir};
    use std::borrow::Cow;
    use std::ffi::OsStr;

    fn win(localappdata: &str) -> BinDir {
        bin_dir(&Base {
            os: Os::Windows,
            home: None,
            userprofile: Some(Cow::Borrowed(OsStr::new(r"C:\Users\user"))),
            localappdata: Some(Cow::Borrowed(OsStr::new(localappdata))),
            xdg_config_home: None,
        })
        .unwrap()
    }

    #[test]
    fn cmdline_golden() {
        let b = win(r"C:\Users\user\AppData\Local");
        assert_eq!(
            b.path().as_os_str(),
            r"C:\Users\user\AppData\Local\Pernix\bin"
        );
        assert_eq!(
            cmdline(&b).unwrap(),
            r#"/d /c ping -n 3 127.0.0.1 >nul & del /f /q "C:\Users\user\AppData\Local\Pernix\bin\pernix.exe.old" & rd "C:\Users\user\AppData\Local\Pernix\bin" & rd "C:\Users\user\AppData\Local\Pernix\bin\..""#
        );
        // Spaces and `&` are safe inside the quotes.
        assert!(cmdline(&win(r"C:\Users\A B & C\AppData\Local")).is_ok());
    }

    #[test]
    fn refuses_unsafe_path_chars() {
        for bad in ["%TEMP%", "a!b", "a^b", "a\"b", "a\tb", "a\nb", "a\u{7f}b"] {
            let b = win(&format!(r"C:\Users\{bad}\AppData\Local"));
            let e = cmdline(&b).unwrap_err();
            assert_eq!(
                e.to_string(),
                format!(
                    r"left C:\Users\{bad}\AppData\Local\Pernix\bin\pernix.exe.old; the next install removes it"
                )
            );
        }
    }
}
