# Shipped amendments to design.md: service

**Spec ID:** 2026-11-23-service
**Design:** [design.md](./design.md)

Record-only, closeout 2026-11-23. None changes a requirement. `design.md` is approved and frozen, so the shipped deviations are listed here.

## Shipped amendments

- **SA1 Logger rotation (R8.2 fix, `207c994`).** `Logger::install` only appends. Rotation runs in `Logger::rotate`, which `pernixd` calls after `Instance::acquire`. A second start on a held data dir never rotates the holder's live log. Replaces "rotate at start" in design.md "Logger (R9, DS9)".
- **SA2 DS12 test split (foreman ruling O3).** Tests that need a classified Outside peer (`stop_logs_actor_line`, restart without lost write, protocol mismatch restart then continue) run the real `pernix` binary through the setsid perl peer harness in `crates/pernix-daemon/tests/support`. The rest drive `pernix_cli::run` in process. `pernixd` has no peer-identity env switch.
- **SA3 `Instance::hold_until_exit` (Linux upgrade fix, `9428016`).** `pernixd` removes `run/pernixd.pid` at shutdown but keeps the instance lock until the process exits, so "lock free" means "exited". Replaces "removed on drop" for the lock in the `lock.rs` row.
- **SA4 Identity needs the instance record (`71223ea`).** Install S9 and `start` accept an identity only when `run/pernixd.pid` names the answering pid and boot (`InstanceRec::names`). Otherwise: `daemon pid <n> boot <hex> has no matching <path>`.
- **SA5 `owner::euid` on Windows (`9428016`).** Exists as `const fn euid() -> u32 { 0 }`. `purge::resolve` ignores it there and compares the owner SID with the token user SID (C2).
- **SA6 Status without install record (`53e9367`).** Prints the R7 shape with `service   not installed` and `binaries  <bin> · cli <v>`, and when down `next: pernix daemon install`. `--json` `SvcStatus` has `service: null`. Replaces "`status`: `service not installed`" in design.md "Error Handling".
- **SA7 Test prerequisites.** After a clean target dir, test helpers need the fake orca built first: `cargo build -p pernix-orca --features fake`. Linux container tests run as a non-root user (root defeats the C2 owner and mode checks).
- **SA8 Record before lock (`f764cb9`).** `stop`, `start` and `restart` read the install record before taking the install lock, so a missing data dir or record returns `not installed; run pernix daemon install` and creates nothing. Amends the stop order "`InstallLock` → `record`".
- **SA9 `home-unknown` refusal (`f764cb9`).** `purge::resolve` refuses with `home-unknown` when home is unset or does not canonicalize, instead of skipping the home and ancestor checks (C2 fails closed).
- **SA10 Shipped CLI lines.** Install ends with `daemon: running pid <n> boot <16 hex>` and `open the board: pernix open`. The upgrade line is `binaries: replaced <old> with <new> in <bin>`. A Run key install prints `definition: run value <name>`. Status prints a fifth line `          definition <path>[ (missing)]` and a ` · no crash restart` suffix for the Run key. `stop` and `restart` print `stopped (disabled)`, optionally followed by ` by the service manager`, `: killed pid <n>` or `; it was not running`. Uninstall prints the same without `(disabled)`, then `unregistered <manager> <name>` and `removed <path>` lines, or `nothing to uninstall`. The manual cases `docs/test-cases/product/MT-SVC-1..11-*.md` carry these lines.
- **SA11 Tripwire scope (`9428016`, `53e9367`).** `crates/pernix-cli/tests/svc_tripwire.rs` also asserts that install and uninstall write no `service.json` and that a manager refusal exits 5 with no marker.
- **SA12 `install.lock` kept (review F7).** Plain uninstall keeps `<data>/install.lock` and deletes the data dir entries while still holding the lock; the sidecar goes with the lock. `--purge` deletes `install.lock` last, under the lock, and only when the dir is otherwise empty, then removes the dir. Replaces "`install.lock`" in design.md "Uninstall and purge" step 4.
- **SA13 Windows managed daemon (review F2, F3).** Task Scheduler and the `Run` key report no pid, so a loaded registration with an answering old daemon counts as managed: the R4.5 no-op applies and a failed upgrade restarts the old daemon. Rollback from Register, Start, Identity or Record stops the new daemon with the full stop sequence (graceful request, manager stop, proven kill) instead of the manager stop alone.
- **SA14 Retire the other manager (review F4).** When the install record names another manager than the one just installed (Task Scheduler vs `Run` key), install then disables that registration, unregisters it if still loaded and deletes its definition file. Failures print as `warning:` lines.
- **SA15 Control characters (review F5).** Install S1 refuses a data dir, exe, definition or `--data-dir` path holding a control character: `path holds a control character: "<path>"` (exit 2). `capture::path_env` skips such `PATH` dirs.
- **SA16 Kill guard (review F6).** `kill_proven` refuses a recorded pid of 0 or its own pid: `pernixd pid <n> not proven (pid); stop it by hand`.
- **SA17 Scratch HOME guard (review F1).** On unix the live executor refuses every manager command when `HOME` differs from the account home (`getpwuid_r`): `<op> failed: HOME is not the account home (...)`. Windows is not checked (the token profile dir needs a windows-sys feature the workspace does not enable). `svc_tripwire.rs` holds a compile-time `assert!(!pernix_svc::LIVE)`.

## Superseded statements in merged specs

Frozen docs, not edited. What shipped instead:

| Location | Statement | Shipped |
|---|---|---|
| `docs/specs/2026-11-22-cli/requirements.md:55` | default data dir "equal to `pernix_engine::DataDir::from_home()`" | `DataDir::from_home` is deleted (DS10). The default is `pernix_svc::paths::data_dir`, same `$HOME/.pernix` (`%USERPROFILE%\.pernix`). |
| `docs/specs/2026-11-22-cli/requirements.md:123` | test asserts default equals `DataDir::from_home()` | The test compares `conn::data_dir` with `pernix_svc::paths::data_dir`. |
| `docs/specs/2026-11-22-cli/design.md:27` | `pernix-engine` dev-dependency for the `DataDir::from_home()` equality test | Equality test is against `pernix_svc::paths::data_dir`. |
| `docs/specs/2026-11-22-cli/design.md:323` | unreachable line `pernixd not reachable at <path>; check: pernix daemon status` | `pernixd not reachable at <path>[: <reason>]; next: <command>`, the command from the install record: `pernix daemon status` (installed, enabled), `pernix daemon start` (installed, disabled), `pernix daemon install` (none). |
| `docs/specs/2026-11-22-cli/design.md:354` | `data_dir` default == `pernix_engine::DataDir::from_home()` | As row 2. |
| `docs/specs/2026-11-21-engine-api/design.md` | no P8 pointer (`PROTOCOL` 1, 21 `ROUTES`, `startsAtLogin: boolean \| null`) | `PROTOCOL` 2, `POST /api/daemon/stop` (22 `ROUTES`), `DaemonInfo.startsAtLogin: StartsAtLogin \| null`, `Opts.starts_at_login`, `DataDir::from_home` removed. See design.md "Amendments to merged contracts". |
