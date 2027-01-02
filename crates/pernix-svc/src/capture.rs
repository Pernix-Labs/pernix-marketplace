//! R2.3, R2.6, R2.7: the only env a definition holds is a `PATH` built from the installer's
//! `PATH`. No other variable is an input, so `ORCA_*`, `CLAUDE_*`, `PERNIX_*` cannot enter.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::paths::Os;

/// Tools the daemon spawns, in lookup order. `claude` runs the experts and the prompt box
/// (expert-settings D2); `codex` is the second agent of Form help (assist-agent D3); `agy` checks
/// sign-in for experts (expert-agents D6). They come last so the other tools keep their dirs.
const TOOLS: [&str; 6] = ["orca", "git", "gh", "claude", "codex", "agy"];

fn defaults(os: Os) -> &'static [&'static str] {
    match os {
        Os::Macos => &["/usr/bin", "/bin", "/usr/sbin", "/sbin"],
        Os::Linux => &["/usr/local/bin", "/usr/bin", "/bin"],
        Os::Windows => &[],
    }
}

/// Dirs of the first `orca`, `git`, `gh`, `claude`, `codex`, `agy` on `installer_path` (as found, no
/// realpath, so symlinked app dirs survive upgrades), minus the OS defaults, deduped, then the
/// defaults. `None` when no hit lies outside the defaults (the definition then sets no `PATH`),
/// and on Windows (Task Scheduler and `Run` get no env).
pub fn path_env(
    installer_path: &OsStr,
    os: Os,
    is_exe: impl Fn(&Path) -> bool,
) -> Option<OsString> {
    let defaults = defaults(os);
    if defaults.is_empty() {
        return None;
    }
    // Target rules, not host ones: `os` is macOS or Linux here, so `:` splits and `/` roots.
    let dirs: Vec<PathBuf> = split(installer_path)
        .into_iter()
        .filter(|d| {
            d.as_os_str().as_encoded_bytes().first() == Some(&b'/')
                && !crate::render::has_control(d.as_os_str())
        })
        .collect();
    let mut found: Vec<&Path> = Vec::new();
    for tool in TOOLS {
        let Some(d) = dirs.iter().find(|d| is_exe(&d.join(tool))) else {
            continue;
        };
        if !defaults.iter().any(|x| Path::new(x) == d) && !found.contains(&d.as_path()) {
            found.push(d);
        }
    }
    if found.is_empty() {
        return None;
    }
    let mut out = OsString::new();
    for d in found
        .iter()
        .map(|d| d.as_os_str())
        .chain(defaults.iter().map(OsStr::new))
    {
        if !out.is_empty() {
            out.push(":");
        }
        out.push(d);
    }
    Some(out)
}

/// `:`-separated entries. Unix hosts use `split_paths` (byte-exact).
fn split(p: &OsStr) -> Vec<PathBuf> {
    #[cfg(unix)]
    return std::env::split_paths(p).collect();
    // shortcut: lossy on unpaired surrogates; only tests reach this (the CLI passes `Os::HOST`).
    #[cfg(not(unix))]
    return p.to_string_lossy().split(':').map(PathBuf::from).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A macOS/Linux `PATH` on any host (`join_paths` would use `;` on Windows).
    fn path(dirs: &[&str]) -> OsString {
        dirs.join(":").into()
    }

    fn exes<'a>(list: &'a [&'a str]) -> impl Fn(&Path) -> bool + 'a {
        move |p| list.iter().any(|e| Path::new(e) == p)
    }

    #[test]
    fn order_dedupe_defaults() {
        let p = path(&[
            "/opt/homebrew/bin",
            "/home/user/.orca/bin",
            "/usr/bin",
            "/x",
        ]);
        // gh and git in the same dir (deduped), orca later on PATH but listed first.
        let is = exes(&[
            "/home/user/.orca/bin/orca",
            "/opt/homebrew/bin/git",
            "/opt/homebrew/bin/gh",
            "/x/orca",
        ]);
        assert_eq!(
            path_env(&p, Os::Macos, is).unwrap(),
            "/home/user/.orca/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
        );
    }

    #[test]
    fn defaults_dropped_and_none() {
        let p = path(&["/usr/bin", "/opt/tools"]);
        let is = exes(&["/usr/bin/git", "/usr/bin/gh", "/opt/tools/git"]);
        assert_eq!(path_env(&p, Os::Macos, &is), None);
        assert_eq!(path_env(&p, Os::Linux, &is), None);
        assert_eq!(path_env(&path(&[]), Os::Macos, |_| true), None);
        let p = path(&["/opt/orca", "/usr/local/bin"]);
        let is = exes(&["/opt/orca/orca", "/usr/local/bin/git"]);
        assert_eq!(
            path_env(&p, Os::Linux, &is).unwrap(),
            "/opt/orca:/usr/local/bin:/usr/bin:/bin"
        );
        // /usr/local/bin is not a macOS default, so it stays.
        assert_eq!(
            path_env(&p, Os::Macos, &is).unwrap(),
            "/opt/orca:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
        );
    }

    /// expert-settings D2: `claude` is captured like the other tools.
    #[test]
    fn claude_dir_captured() {
        let p = path(&["/opt/claude", "/usr/bin"]);
        let is = exes(&["/opt/claude/claude"]);
        assert_eq!(
            path_env(&p, Os::Linux, is).unwrap(),
            "/opt/claude:/usr/local/bin:/usr/bin:/bin"
        );
    }

    /// assist-agent D3: `codex` is captured like `claude`.
    #[test]
    fn codex_dir_captured() {
        let p = path(&["/opt/codex", "/usr/bin"]);
        let is = exes(&["/opt/codex/codex"]);
        assert_eq!(
            path_env(&p, Os::Linux, is).unwrap(),
            "/opt/codex:/usr/local/bin:/usr/bin:/bin"
        );
    }

    #[test]
    fn relative_dirs_and_windows_ignored() {
        let p = path(&["bin", "/opt/orca"]);
        let is = exes(&["bin/orca", "/opt/orca/git"]);
        assert_eq!(
            path_env(&p, Os::Linux, &is).unwrap(),
            "/opt/orca:/usr/local/bin:/usr/bin:/bin"
        );
        assert_eq!(path_env(&p, Os::Windows, |_| true), None);
    }

    /// F5: a dir holding a control character never enters a definition.
    #[test]
    fn control_char_dirs_skipped() {
        let p = path(&["/opt/a\nExecStart=/x", "/opt/orca"]);
        let is = exes(&["/opt/a\nExecStart=/x/git", "/opt/orca/git"]);
        assert_eq!(
            path_env(&p, Os::Linux, &is).unwrap(),
            "/opt/orca:/usr/local/bin:/usr/bin:/bin"
        );
    }

    const CHILD: &str = "PERNIX_SVC_TEST_CAPTURE_CHILD";

    fn sample() -> String {
        let p = path(&["/opt/orca", "/usr/bin"]);
        format!(
            "capture={:?}",
            path_env(&p, Os::Macos, exes(&["/opt/orca/orca"]))
        )
    }

    /// Re-runs this test in a child with agent env set: same output (R2.7).
    #[test]
    fn same_output_with_agent_env() {
        if std::env::var_os(CHILD).is_some() {
            println!("{}", sample());
            return;
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "capture::tests::same_output_with_agent_env",
                "--nocapture",
            ])
            .env_clear()
            .env(CHILD, "1")
            .env("PATH", "/usr/bin:/bin")
            .env("ORCA_TERMINAL_HANDLE", "term_x")
            .env("CLAUDE_CODE_ENTRYPOINT", "cli")
            .env("PERNIX_TOKEN", "a".repeat(64))
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(out.status.success());
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.lines().any(|l| l == sample()), "{text}");
    }
}
