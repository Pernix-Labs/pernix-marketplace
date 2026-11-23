---
status: approved
createdAt: 2026-11-23T08:15:41Z
updatedAt: 2026-11-23T08:18:31Z
approvedAt: 2026-11-23T08:18:31Z
---

# Requirements: service

**Spec ID:** 2026-11-23-service
**Author:** architect worker, task_bc320009e4cc

## Introduction

Breakdown row P8 of Pernix (`proposal.md` §4). Runs `pernixd` as a per-user service started at login. Fills `crates/pernix-svc` (paths, service definitions, service-manager seam, install lock, binary swap) and the parts of `crates/pernix-daemon` (single instance, log file, graceful stop on every OS, GUI-subsystem exe on Windows, `startsAtLogin`) and `crates/pernix-cli` (`pernix daemon install|uninstall|start|stop|restart|status`, unreachable hints, restart on protocol mismatch) it needs. Managers: macOS launchd user agent, Windows Task Scheduler (HKCU `Run` fallback), Linux `systemd --user`. One PR, merges and passes tests alone. No test or worker touches a real service manager; the real install is a manual plan for the human.

## Alignment with Product Vision

- K18: Rust, no new runtime cost. Daemon hot paths (requests, Orca tick, watch) unchanged; zero-allocation tick and watch budgets stay green.
- K14: new CLI commands; local-only forms listed in the parity test (P6 R4.4); a new route, if any, gets its command.
- Proposal §1.8: "`pernixd`, a per-user daemon started at login"; login service on macOS, Windows, Linux.
- Architecture §10 items 3-5 (install dirs, services, update by stop-swap-start, install lock exit 75), D8 (GUI-subsystem `pernixd.exe`), R5 (Windows restart semantics unverified: keep ADR 0003 trigger repetition), §3 `pernix-svc` row (paths, service install, single instance, update swap).
- Design 12 System status: Daemon card "Starts at login: Yes · launchd", "CLI socket"; error page and CLI print `pernix daemon status`.
- orca-dashboard (claude-marketplace `docs/architecture/orca-dashboard.md` §3.1-3.3), ported as rules: launchd `KeepAlive {SuccessfulExit:false}`, `ThrottleInterval 60`, plist written only when bytes differ (Background Items notice M5r), launchd `PATH` carries the `orca` dir; Task Scheduler `LogonTrigger` + `RegistrationTrigger` PT1M repetition, `IgnoreNew`, `InteractiveToken`, `LeastPrivilege`, HKCU `Run` fallback; `install.lock` + exit 75; stop kills only a pid whose identity is proven.
- Merged contracts: P1 D2 (`pernix-svc` L0, no internal deps), D4 (only `pernix-orca`, `pernix-svc` spawn; `pernix-cli` spawns via `svc`), lint table (`unsafe_code = "deny"`, local `#[allow]` with reason), `windows-sys` row (P8: Task Scheduler, single-instance); P5 design Daemon (data dir files, `run/pernixd.sock`, `run/pipe`, stale-socket probe, shutdown drain 5 s + commit each slot), P5 R7 `/healthz` `{app, version, protocol, pid, boot}`, R15.1 `startsAtLogin: null` (P8 fills), R4.11 residual risk (launchd parent passes as `Human`); P6 NG2 (daemon auto-start, service install, data-dir platform paths, restart on protocol mismatch: P8), P6 `conn::data_dir` single function, R1.3 unreachable line, R15 exit table, CLI deps allowlist (`pernix-svc` allowed); P7 NG3 (same).
- Plan backlog: "real push via credential helper may raise a dialog (check in P5/P8)"; MT-PEER-1 "ask the human at first daemon run (P8)".

## Goals

- **G1.** One path table per OS in `pernix-svc` is the only source of data, bin, log and service-definition paths for `pernix` and `pernixd`.
- **G2.** `pernix daemon install` registers `pernixd` with the OS manager so it starts at login and restarts after a crash, on macOS, Windows and Linux, from generated definitions checked as text.
- **G3.** `pernix daemon install` over an installed version swaps binaries with stop-swap-start, verifies the new daemon through `/healthz`, and rolls back on failure.
- **G4.** `pernix daemon uninstall` leaves no service registration, binary, log or lock behind, and never touches item data in repos.
- **G5.** `start`, `stop`, `restart` and `status` work the same on every OS; `stop` is graceful on every OS, Windows GUI exe included.
- **G6.** At most one `pernixd` runs per data dir; a second start exits 0 without disturbing the first.
- **G7.** Daemon output, panics included, lands in a bounded log file at a fixed path on every OS.
- **G8.** `pernixd.exe` is a GUI-subsystem exe and never opens a console window.
- **G9.** System status reports whether the daemon starts at login and through which manager.
- **G10.** Every test reaches service managers only through a recording fake; tests prove the real managers are unreachable from test builds.
- **G11.** Closeout holds a manual test plan for the human's real install, upgrade, uninstall and first daemon run.

## Non-goals

- **NG1.** Release build, signing, notarization, checksum manifest, download, sh/ps1 bootstrap, SessionStart hook, `PERNIX_BIN`. P9.
- **NG2.** Editing the user `PATH` (shell rc files, HKCU `Environment`). P9 bootstrap owns where `pernix` is found; P8 only fixes the bin dir.
- **NG3.** Starting workers, `pernix item start`. P11.
- **NG4.** Changes under `web/` beyond regenerated `web/src/api/*.ts` from `cargo xtask gen-ts`. item-form spec owns `web/` in parallel.
- **NG5.** Auto-update from the plugin cache (orca-dashboard §3.3 runner, helper task, result files). Replaced by bootstrap-driven `install` (architecture §10.5); trigger is P9.
- **NG6.** Linux autostart without `systemd --user` (XDG autostart, cron `@reboot`). Install fails with a typed error and the manual `pernixd run` line.
- **NG7.** System-wide (root, LaunchDaemon, Windows service, system unit) installs, linger, elevation. Per-user only (architecture §10.3).
- **NG8.** Real-manager tests on any OS, CI runners included. macOS CI steps run locally on the human's Mac (CI ruling), so a CI-only real install would run there. Covered by the R14 manual plan.
- **NG9.** Self-measurement footer, watchdog, soak. P14.
- **NG10.** A config file. Daemon settings stay `pernixd run` flags carried in the service definition (R2.2); the install record (R1.4) is the only new file.

## Definitions

- **Manager.** OS service manager: launchd (macOS, `gui/<uid>` domain), Task Scheduler (Windows), HKCU `Run` (Windows fallback, no crash restart), `systemd --user` (Linux).
- **Definition.** Bytes the manager reads: launchd plist, Task Scheduler XML, systemd unit, `Run` value.
- **Registration.** Definition installed plus manager state (loaded, task present, unit enabled).
- **Install record.** `<data>/service.json` (R1.4).
- **Swap.** Replace installed binaries with new ones while the service is stopped (R4).
- **Identity check.** `/healthz` over the CLI listener of this data dir returns `app: "pernix"` and the expected `pid`/`version`/`boot`.

## Requirements

### Requirement 1: Paths

**User Story:** As the CLI, daemon and bootstrap, I want one path table per OS, so that every component finds the same files.

#### Acceptance Criteria

1. `pernix-svc` SHALL expose one function per path kind, computed from an injected environment (`HOME`/`USERPROFILE`, `LOCALAPPDATA`, `XDG_CONFIG_HOME`), no process env read inside, no spawn:

| Kind | macOS | Windows | Linux |
|---|---|---|---|
| data dir | `$HOME/.pernix` | `%USERPROFILE%\.pernix` | `$HOME/.pernix` |
| bin dir | `$HOME/.local/bin` | `%LOCALAPPDATA%\Pernix\bin` | `$HOME/.local/bin` |
| log dir | `<data>/logs` | `<data>\logs` | `<data>/logs` |
| definition | `$HOME/Library/LaunchAgents/<label>.plist` | task `<task name>` (+ copy `<data>\service\task.xml`); fallback HKCU `...\Run` value `<run name>` | `${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/pernixd.service` |

   Data dir is unchanged from P5/P6 (Q1). Label, task name and run name are fixed constants in `pernix-svc`.
2. WHEN `--data-dir` is given THEN data dir and log dir SHALL follow it; bin dir and definition SHALL NOT.
3. `pernix-cli` `conn::data_dir` and `pernix_engine::DataDir::from_home` SHALL both call the R1.1 function; the existing P6 equality test SHALL keep passing.
4. WHEN install succeeds THEN it SHALL write `<data>/service.json` (0600, owner-only DACL): schema number, manager, label/task/unit name, definition path, bin dir, installed version, protocol, `--data-dir` when non-default, install time. Readers SHALL accept unknown fields and treat a corrupt record as absent.
5. WHEN a socket path would exceed `SUN_LEN` THEN install SHALL fail before any change with the P6 "socket path too long" reason.

### Requirement 2: Service definitions

**User Story:** As the human, I want the daemon to start at login and come back after a crash, so that the board is always there.

#### Acceptance Criteria

1. WHEN install renders definitions THEN each SHALL be a pure function of (paths, flags, captured env) returning bytes, golden-tested per OS on every host OS.
2. The definition SHALL run `<bin dir>/pernixd run --service <manager>` plus `--data-dir <dir>` only when non-default. No other flag.
3. **launchd**: `RunAtLoad`, `KeepAlive {SuccessfulExit: false}`, `ThrottleInterval 60`, `ProcessType Background`, no `StandardOutPath`/`StandardErrorPath` (R9 owns logs). `EnvironmentVariables` SHALL hold only `PATH` = dirs of `orca`, `git`, `gh` resolved from the installer's `PATH` (real paths, deduped, outside the default dirs) + `/usr/bin:/bin:/usr/sbin:/sbin`.
4. **Task Scheduler**: `LogonTrigger` (current user) and `RegistrationTrigger`, each PT1M repetition, no duration; `MultipleInstancesPolicy IgnoreNew`; `LogonType InteractiveToken`; `RunLevel LeastPrivilege`; `ExecutionTimeLimit PT0S`; battery stops off; `StartWhenAvailable`; action = GUI-subsystem `pernixd.exe` direct, no `conhost`. ADR 0003 repetition stays (architecture R5).
5. IF Task Scheduler refuses registration THEN install SHALL write the HKCU `Run` value with the same command line, start the daemon detached, record manager `run-key`, and `status` SHALL say "no crash restart".
6. **systemd**: `Type=simple`, `Restart=on-failure`, `RestartSec=60`, `WantedBy=default.target`, `Environment=PATH=` per R2.3 rule with Linux default dirs.
7. Captured env SHALL NEVER include `ORCA_*`, `CLAUDE_*`, `PERNIX_*`, tokens, or any variable outside R2.3/R2.6; install run inside an Orca terminal SHALL produce the same bytes as outside (test).
8. WHEN install would write a definition whose bytes equal the existing file THEN it SHALL NOT rewrite it (mtime unchanged; no repeat Background Items notice, M5r).
9. WHEN tests run on macOS THEN the rendered plist, written to a scratch dir, SHALL pass `plutil -lint`. Other formats: golden text only.

### Requirement 3: Manager seam and safety

**User Story:** As the foreman, I want tests that can never touch the human's real services, so that no run installs, starts or removes anything on this Mac.

#### Acceptance Criteria

1. `pernix-svc` SHALL reach managers only through one trait (operations: register, unregister, enable, disable, start, stop, query) with one real implementation per manager and one recording fake that stores every call in order.
2. Real implementations SHALL invoke absolute system paths only (`/bin/launchctl`, `%SystemRoot%\System32\schtasks.exe`, `systemctl` resolved from fixed system dirs), never `PATH` lookup, and SHALL be the only code that spawns them.
3. Test builds of `pernix` and `pernixd` SHALL NOT be able to select a real implementation; design.md states the mechanism. A test SHALL prove it (e.g. a tripwire that fails if a real manager path is spawned).
4. WHEN tests exercise install, uninstall, start, stop, restart or status THEN the fake MAY start and stop scratch `pernixd` as plain child processes (scratch HOME, scratch data dir, `127.0.0.1:0`), so swap and identity checks run for real.
5. No test or worker SHALL run `launchctl` (any verb against the real user domain), `schtasks`, `systemctl`, `reg`, write `~/Library/LaunchAgents`, a real `systemd/user` dir or HKCU, add login items, or run anything that can raise an OS dialog or a Background Items notice.

### Requirement 4: Install and binary swap

**User Story:** As the bootstrap (P9) and the human, I want one idempotent install command that also upgrades, so that a new version replaces the old one safely.

#### Acceptance Criteria

1. `pernix daemon install [--from <dir>] [--data-dir P]` SHALL take `pernixd` and `pernix` from `--from`, else from the directory of the running `pernix` executable, and refuse (exit `usage`) when either is missing or `pernixd --version` does not print the same version as the running `pernix`.
2. WHEN install starts THEN it SHALL take `<data>/install.lock` (content `{pid, command, startedAt}`, 0600, never seen empty); IF held by a live holder THEN it SHALL change nothing and exit `locked` (75, new row in the P6 R15 table). Stale rules (dead pid, older than 30 min, empty and older than 5 s) per orca-dashboard D5. `uninstall`, `start`, `stop`, `restart` take the same lock.
3. WHEN install runs THEN steps SHALL be: copy new binaries to `<bin>/*.new` (fsync) → graceful stop of any daemon on this data dir, service-run or manual (R6.2) → rename current binaries to `*.old` → rename `*.new` into place → write definition (R2.8) and register → start → identity check reports the new version and a new boot within a bound design.md fixes → delete `*.old` → write install record.
4. IF any step after the first rename fails, or the identity check fails THEN install SHALL restore `*.old`, restore the previous definition bytes and registration, start the old daemon when one ran before, exit non-zero naming the failed step, and leave bin dir byte-equal to before (test).
5. WHEN the installed version, definition bytes and registration already match and the daemon answers the identity check THEN install SHALL change nothing and exit 0.
6. On Windows the running `pernix.exe`/`pernixd.exe` SHALL be renamed aside, never deleted while running; leftover `*.old` SHALL be removed by the next install or uninstall.
7. WHEN install succeeds THEN it SHALL print one line per changed thing (binaries, definition, registration) and the UI URL command (`pernix open`); with `--json`, one typed document.

### Requirement 5: Uninstall

**User Story:** As the human, I want uninstall to leave nothing behind, so that removing Pernix is clean.

#### Acceptance Criteria

1. WHEN `pernix daemon uninstall` runs THEN it SHALL gracefully stop the daemon of this data dir (R6.2), unregister and delete the definition (and the `Run` value and task XML copy), delete `pernixd` and `pernix` from the bin dir (Windows: rename aside the running `pernix.exe`, delete at next run of any `pernix`), delete the log dir, `install.lock`, `service.json`, `run/`.
2. The data dir's other files (tokens, sessions, logins, repos list, watch journal) SHALL stay unless `--purge` is given; with `--purge` the whole data dir SHALL go (Q4).
3. Uninstall SHALL NEVER touch any repo, its `.pernix/` worktree, the `pernix` branch, `.git/config` `pernix.user`, or anything outside the R1.1 paths.
4. WHEN nothing is installed THEN uninstall SHALL exit 0 and say so; partial leftovers (definition without binary, binary without registration) SHALL be removed.

### Requirement 6: Start, stop, restart

**User Story:** As the human or an agent, I want the same verbs on every OS, so that I control the daemon without knowing the manager.

#### Acceptance Criteria

1. `pernix daemon start|stop|restart` SHALL act through the manager named in the install record; IF none THEN exit `local` (5) with `pernix daemon install` in the line.
2. WHEN stop runs THEN it SHALL first ask the daemon to exit gracefully over the CLI listener (P5 shutdown: stop accept, drain in-flight ≤ 5 s, commit each slot, exit 0), on every OS incl. the GUI-subsystem Windows exe; IF it still runs after a bound design.md fixes THEN it SHALL use the manager's stop, and kill a pid only after an identity check proved it.
3. WHEN stop succeeds THEN the daemon SHALL stay stopped until `start`, `restart` or `install`, across logins too (manager disable: `launchctl disable`, task disabled, `systemctl --user disable`) (Q2).
4. WHEN start runs THEN it SHALL re-enable the registration, start the daemon, and wait for the identity check within the R4.3 bound.
5. `restart` = stop then start under one lock.
6. WHEN any of these runs THEN no item write accepted before it SHALL be lost (test: write, stop, restart, read back, committed).

### Requirement 7: Status

**User Story:** As the human, I want one command that tells me whether the daemon is installed, running and healthy, so that I can fix it from the error page.

#### Acceptance Criteria

1. WHEN `pernix daemon status` runs THEN it SHALL print the P6 R1.4 health fields plus: manager, registration state (installed, enabled, missing pieces), definition path, bin dir, installed version vs CLI version, data dir, log file path, CLI socket path; `--json` one typed document.
2. WHEN the daemon is down THEN status SHALL still print the service block and exit `unreachable` (3), with the next command to run (`pernix daemon start` when installed and stopped, `pernix daemon install` when not installed).
3. Status SHALL spawn at most one manager query and SHALL NOT change any state.

### Requirement 8: Single instance

**User Story:** As the human, I want exactly one daemon per data dir, so that two writers never race on item files.

#### Acceptance Criteria

1. WHEN `pernixd run` starts THEN it SHALL take an OS lock on `<data>/run/pernixd.lock` (released by the OS on crash) before tokens, listeners or the store.
2. IF the lock is held THEN the new process SHALL log one line naming the holder pid, open no listener, touch no file, and exit 0 (so launchd `SuccessfulExit:false` and systemd `on-failure` do not loop).
3. WHEN the holder died (SIGKILL) THEN the next start SHALL take the lock and replace the stale socket (P5 stale-socket rule) (test).
4. Two daemons with different data dirs SHALL run side by side (scratch ports) (test).

### Requirement 9: Logs

**User Story:** As the human, I want the daemon's output in one known file, so that I can read why it failed.

#### Acceptance Criteria

1. WHEN `pernixd run --service <m>` starts (and with `--log-file P` by hand) THEN everything the process writes to stderr, panics included, SHALL go to `<log dir>/pernixd.log` (0600, owner-only DACL) on every OS.
2. The log SHALL be bounded: rotate to `pernixd.log.1` past a size design.md fixes (one old file kept), checked at start and on write.
3. Without `--service`/`--log-file`, `pernixd run` SHALL keep writing to stderr (tests, manual runs).
4. Log lines SHALL carry a UTC timestamp and hold no token, cookie, session id or CLI token (P5 R5.12).

### Requirement 10: Windows GUI-subsystem exe

**User Story:** As the Windows human, I want no console window to flash or stay open, so that the daemon is invisible.

#### Acceptance Criteria

1. `pernixd.exe` SHALL be built with `windows_subsystem = "windows"` in every profile; `pernix.exe` stays a console exe.
2. WHEN `pernixd --version` runs with redirected stdout THEN it SHALL print the version line (install R4.1 relies on it).
3. A test SHALL fail if the attribute is removed; Windows evidence is cross-clippy plus that test (CI ruling).
4. Graceful stop on Windows SHALL NOT depend on console control events (R6.2).

### Requirement 11: CLI unreachable and protocol mismatch

**User Story:** As an agent, I want the CLI to recover from a daemon left on an old version, so that an upgrade does not strand me.

#### Acceptance Criteria

1. WHEN the CLI finds no daemon THEN it SHALL NOT start one (Q3); the P6 R1.3 line SHALL add the R7.2 next command.
2. WHEN `/healthz` reports another `protocol` AND the install record's version equals the CLI's version THEN the CLI SHALL restart the service once (R6.5), re-check, and continue; otherwise exit `protocol` (4) naming both versions and `pernix daemon install`.
3. A restart from R11.2 SHALL happen at most once per CLI process and SHALL take the install lock; lock busy → wait up to the R4.3 bound, then exit `locked`.

### Requirement 12: System status `startsAtLogin`

**User Story:** As the human on screen 12, I want "Starts at login" to be true, so that I know the board survives a reboot.

#### Acceptance Criteria

1. WHEN System status is read THEN `startsAtLogin` SHALL be `{manager, crashRestart}` from the install record read at start, or `null` when not installed; served from memory (P5 R15.4).
2. WHEN `--service` names a manager the install record does not THEN System status SHALL show the record's value and log the mismatch once.
3. WHEN the wire type changes THEN `cargo xtask gen-ts` output SHALL be committed and the P5 drift test SHALL pass; no other `web/` change.

### Requirement 13: Tests

**User Story:** As the foreman, I want every rule proven by hermetic tests, so that the PR merges on local evidence.

#### Acceptance Criteria

1. Tests SHALL use scratch HOME, scratch data, bin and definition dirs, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`, the R3 fake, loopback ephemeral ports; never the live Orca socket, real `orca`, `claude`, `agy`, `opencode`, `gh`, any real manager.
2. Tests SHALL cover: R1 path table per OS (pure, all OS on every host); R2 goldens per manager, env allowlist incl. Orca-terminal env, bytes-equal no rewrite, `plutil -lint` on macOS; R3 tripwire; R4 fresh install, upgrade, no-op, rollback at each step, lock busy exit 75, stale lock, version mismatch refusal; R5 uninstall full, partial leftovers, `--purge`, repo dirs untouched; R6 graceful stop through the CLI listener, fallback stop after bound, identity-checked kill, stop persists, start waits for identity, no lost write; R7 output both up and down, `--json` decodes; R8 lock, exit 0, SIGKILL recovery, two data dirs; R9 log redirect incl. panic, rotation, no secret; R10 attribute test; R11 hint lines, restart once on mismatch, refusal on version mismatch; R12 System status field and TS drift; parity with new local forms.
3. Every gate run (test, clippy, CI step) SHALL run under a hard timeout design.md fixes.

### Requirement 14: Manual test plan (closeout)

**User Story:** As the human, I want a short plan for the real install, so that the parts no agent may run get checked once on my Mac.

#### Acceptance Criteria

1. Closeout SHALL add manual cases under `docs/test-cases/product/` (MT-PEER-1 format), each marked "human only, never run by an agent": macOS real install, Background Items notice count (one at first install, none on unchanged upgrade), crash restart via `KeepAlive` (kill -9, back within ~60 s), upgrade swap, stop persists across logout/login, uninstall leaves nothing, real `git push` from the launchd daemon through the gh credential helper raises no dialog (plan backlog), MT-PEER-1 at first daemon run; Windows PC (human-owned list): Task Scheduler install, no console window, crash restart via repetition, `Run` fallback; Linux: `systemd --user` install.
2. The PR thread SHALL point to these cases (foreman "then" for P54).

## Non-Functional Requirements

### Code Architecture and Modularity
- `pernix-svc` stays L0, no internal deps (P1 D2). Definition rendering, path table, env capture and swap planning are pure functions; spawning only in the real manager impls and the `pernixd --version` probe.
- `pernix-cli` deps allowlist unchanged (`pernix-svc` already allowed). `pernix` links no `pernix-api`/`tokio`.
- New dependencies only with a P1 pin row and reason (K18). `windows-sys` features added only as needed.
- `unsafe` only where std has no API (e.g. stderr redirect), local `#[allow]` with reason.

### Performance
- No new work on daemon request, tick or watch paths; P4-P7 allocation tests stay green.
- Log writes add no allocation per line beyond formatting; rotation check is a size compare.
- `pernix daemon status` with daemon up: one `/healthz` + at most one manager query.

### Security
- Definitions, install record, lock and log owner-only (0600 / owner-only DACL); bin dir per user, no elevation.
- Captured env allowlist (R2.7). No secret in definitions, record, log or output.
- Kill only after identity check (R6.2); stale pid never kills a reused pid.
- No real user name, home path, private repo name or token-shaped literal in committed files or goldens (goldens use placeholder HOME).

### Reliability
- Install is all-or-nothing (R4.4); crash mid-install leaves `*.new`/`*.old` that the next install resolves.
- Crash restart: launchd ≤ ~60 s, Task Scheduler ≤ 60 s via repetition, systemd 60 s.
- Daemon that starts before Orca keeps P5 behaviour (Orca unavailable state, backoff).

### Usability
- `pernix daemon --help` lists every verb; every failure line names the next command.
- Same verbs and output shape on every OS.

## Open questions

1. [ ] **Q1. Data dir location.** Options: (a) keep `~/.pernix` on every OS (P5/P6 today, design 12 "~/.pernix/pernixd.sock", proposal §1.7), logs under `<data>/logs`; (b) OS conventions (`~/Library/Application Support/Pernix` + `~/Library/Logs/Pernix`, `%LOCALAPPDATA%\Pernix`, XDG data/state), with a one-time move of existing files. Recommended: (a): no migration, matches design, one dir to purge.
2. [ ] **Q2. Does `stop` survive logout/reboot?** Options: (a) yes, stopped until `start`/`restart`/`install` (native disable on all three managers, R6.3); (b) no, next login starts it again (Windows needs extra state because PT1M repetition re-fires). Recommended: (a): one model on every OS, `status` shows "stopped (disabled)".
3. [ ] **Q3. CLI auto-start when no daemon answers.** Options: (a) never; the line names `pernix daemon start`/`install` (R11.1); (b) start the service when installed and enabled. Recommended: (a): auto-start would undo a deliberate `stop`, and crash restart is the manager's job. Restart on protocol mismatch (R11.2) stays.
4. [ ] **Q4. Uninstall and user data.** Options: (a) keep data dir (tokens, sessions, logins, repos list, watch journal) unless `--purge`; (b) always delete it. Item data in repos is never touched either way (R5.3). Recommended: (a).
