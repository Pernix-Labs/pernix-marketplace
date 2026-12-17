//! `cargo xtask perf`: the release gate on the development Mac. Runs the commands of
//! `.github/workflows/perf.yml` with the approved ceilings enforced (no `PERNIX_PERF_REPORT`),
//! every step even after a failed one, but none when pnpm does not start.
//! `tests/unit/build-workflow.test.mjs` checks that each line below is in the workflow.

use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::process::Command;

/// `[NAME=value]... program args...`; `pnpm` runs in `web/`, everything else at the repo root.
/// The web build comes first: `pernix-api` embeds `web/dist` when it exists, as in the workflow.
const STEPS: &[&str] = &[
    "pnpm install --frozen-lockfile",
    "pnpm run build",
    "cargo build --release --locked -p pernix-orca --features fake --bin fake-orca",
    "cargo build --release --locked -p pernix-store --features fake --bin fake-gh",
    "cargo test --release --locked --no-fail-fast -p pernix-cli --test perf -- --include-ignored --nocapture",
    "cargo test --release --locked --no-fail-fast -p pernix-cli --test alloc -- --ignored --exact watch_event_and_idle_allocations --nocapture",
    "cargo test --release --locked --no-fail-fast -p pernix-daemon --test perf --test watch_perf --test bell_perf -- --include-ignored --nocapture",
    "cargo test --release --locked --no-fail-fast -p pernix-store --test perf -- --include-ignored --nocapture",
    "cargo test --release --locked --no-fail-fast -p pernix-engine --test watch -- --exact long_item_replay_linear --nocapture",
    "PERNIX_PERF=1 pnpm run e2e",
    "PERNIX_SOAK_SECS=1800 PERNIX_SOAK_CPU=1 cargo test --release --locked -p pernix-daemon --test soak -- --include-ignored --nocapture",
];

/// Runs every step; `Err` names the failed ones, or says why pnpm does not start.
pub fn run() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    // Started in `web/`: there a Corepack `pnpm` on PATH loads the version `package.json` names.
    let pnpm = Command::new("pnpm")
        .arg("--version")
        .current_dir(root.join("web"))
        .status();
    let why = match pnpm {
        Ok(s) if s.success() => None,
        Ok(s) => Some(s.to_string()),
        Err(e) => Some(e.to_string()),
    };
    if let Some(why) = why {
        return Err(format!(
            "perf: pnpm does not start ({why}), no step was run: make `pnpm --version` work in web/, then rerun"
        ));
    }
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut failed = Vec::new();
    for line in STEPS {
        let _ = writeln!(std::io::stderr(), "xtask perf: {line}");
        let mut words = line.split(' ').peekable();
        let mut env = Vec::new();
        while let Some(kv) = words.next_if(|w| w.contains('=')) {
            env.extend(kv.split_once('='));
        }
        let program = words.next().unwrap_or_default();
        let bin: OsString = if program == "cargo" {
            cargo.clone()
        } else {
            program.into()
        };
        let dir = if program == "pnpm" {
            root.join("web")
        } else {
            root.clone()
        };
        let status = Command::new(bin)
            .current_dir(dir)
            .args(words)
            .envs(env)
            .env_remove("PERNIX_PERF_REPORT")
            .status();
        if let Err(e) = &status {
            let _ = writeln!(std::io::stderr(), "xtask perf: cannot run {program}: {e}");
        }
        if !status.is_ok_and(|s| s.success()) {
            failed.push(*line);
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "perf: {} of {} steps failed:\n  {}",
            failed.len(),
            STEPS.len(),
            failed.join("\n  ")
        ))
    }
}
