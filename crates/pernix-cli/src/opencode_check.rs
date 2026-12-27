//! OpenCode's own model list, read before an OpenCode start with a model (custom-models D9, R6.4).
//! Only the name is checked: no variant, no `opencode api` call (K1).

use std::ffi::OsStr;
use std::path::Path;

use crate::Env;
use crate::spawn::{self, Prog};
use crate::start::{clip, scrub};

/// `Ok` when `opencode models --standalone`, run in `dir`, lists `model` on a line of its own.
/// The `#<effort>` of a held entry's model is not part of the match.
pub fn listed(model: &str, dir: &Path, env: &Env) -> Result<(), String> {
    let name = model.split_once('#').map_or(model, |(name, _)| name);
    let fail = |why: &str| format!("OpenCode model check failed: {}", clip(&scrub(why)));
    let args = [OsStr::new("models"), OsStr::new("--standalone")];
    let out = spawn::run_in(Prog::OpenCode, &args, dir, env).map_err(|e| fail(&e.to_string()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(out.stderr.trim_ascii());
        return Err(fail(&format!("{}: {err}", out.status)));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    if text.trim().is_empty() {
        return Err(fail("no output"));
    }
    if text.lines().any(|line| line == name) {
        return Ok(());
    }
    Err(format!(
        "OpenCode does not list model {name}. Check the name: opencode models"
    ))
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::testutil::Scratch;

    /// A fake `opencode` on a scratch `PATH`: `body` is its shell text.
    fn fake(tag: &str, body: &str) -> (Scratch, Env) {
        let dir = Scratch::new(tag);
        let exe = dir.join("opencode");
        std::fs::write(&exe, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let env = Env {
            path: Some(dir.as_os_str().to_owned()),
            ..Env::default()
        };
        (dir, env)
    }

    #[test]
    fn listed_name_passes() {
        let (dir, env) = fake(
            "listed",
            "echo openai/gpt-6-luna\necho anthropic/sonnet-5.5",
        );
        assert_eq!(listed("openai/gpt-6-luna", &dir, &env), Ok(()));
    }

    #[test]
    fn unlisted_name_is_refused_by_its_name() {
        let (dir, env) = fake("unlisted", "echo openai/gpt-6-luna");
        assert_eq!(
            listed("openai/gpt-6", &dir, &env),
            Err(
                "OpenCode does not list model openai/gpt-6. Check the name: opencode models".into()
            )
        );
    }

    #[test]
    fn non_zero_exit_fails_the_check() {
        let (dir, env) = fake("exit", "echo openai/gpt-6-luna\nexit 3");
        let err = listed("openai/gpt-6-luna", &dir, &env).unwrap_err();
        assert!(err.starts_with("OpenCode model check failed: "), "{err}");
    }
}
