---
status: approved
createdAt: 2026-11-23T08:25:01Z
updatedAt: 2026-11-23T08:34:16Z
approvedAt: 2026-11-23T08:34:16Z
---

# Design: service

**Spec ID:** 2026-11-23-service
**Requirements:** [requirements.md](./requirements.md)

## Overview

`pernix-svc` (L0, no internal deps) holds paths, definition rendering, env capture, the `Manager` trait with real executors and a recording fake, install lock, swap engine, uninstall/purge, instance lock and the stderr logger. `pernix-cli` adds `pernix daemon install|uninstall|start|stop|restart` (local orchestration over `pernix-svc` plus its existing CLI-listener client) and extends `daemon status`, unreachable and protocol-mismatch handling. `pernix-api` adds `POST /api/daemon/stop` (CLI listener, CLI token) and fills `startsAtLogin`. `pernix-daemon` adds single instance, `--service`/`--log-file`, logger, panic hook and the Windows GUI subsystem. Real managers compile only when the build sets `PERNIX_LIVE_SVC=1`; no test build has them.

## Gate rulings (requirements, foreman msg_cad1c741101f, 2026-11-23T08:18:31Z, binding)

- **Q1 = a.** Data dir `~/.pernix` (`%USERPROFILE%\.pernix`) on every OS; logs `<data>/logs`.
- **Q2 = a.** `stop` persists across logins through manager disable; `start`/`restart`/`install` re-enable.
- **Q3 = a.** CLI never auto-starts the daemon. Restart on protocol mismatch (R11.2) stays.
- **Q4 = a.** Uninstall keeps the data dir unless `--purge`.

### Design gate (foreman msg_8d17a96d6a5b, clarified msg_26840c9b87ae, binding)

| Ruling | Where folded | Tests |
|---|---|---|
| **DQ1 = a.** Never steal a live OS lock; busy message names holder pid, command, age. Amends R4.2. | DS8, `lock.rs`, S2, Amendments | `lock.rs::install_busy_never_stolen`, `lock.rs::busy_message_names_pid_command_age` |
| **DQ2 = a**, plus: detached `cmd.exe` line built from the path-table value only, quoted, never from user input, tested as text. Not executed on real Windows: RK5, MT-SVC-11. | Uninstall step 3, `selfdel.rs` | `selfdel.rs::cmdline_golden`, `selfdel.rs::refuses_unsafe_path_chars`, `selfdel.rs::input_is_bin_path_only` |
| **DS4 as designed for now.** Any authenticated CLI actor may stop. Every stop logs exactly `pernixd: stop requested by <actor> (<channel>)`. No new `DaemonInfo` field, no history list, nothing new in System status or `web/` until the human answers DS4 (RK6). | DS4, Stop route | `stop.rs::stop_logs_actor_line` |
| **PROTOCOL 1 → 2 accepted** (nothing released). | DS11, Protocol | P5 drift test, `parity.rs` |
| **Identity-checked kill.** Before any kill: pid's start time and executable path match the instance record `run/pernixd.pid` `{pid, start, exe, boot}`; never kill by name. | DS13, `proc.rs`, `kill.rs`, `lock.rs`, S4, Stop algorithm | `proc.rs::own_start_and_exe_stable`, `kill.rs::refused_on_reused_pid_start_time`, `kill.rs::refused_on_reused_pid_exe`, `kill.rs::refused_without_record`, `kill.rs::kills_matching_process` |
| **Note for tasks.md.** Disjoint files per task; hard timeout on every gate run. | Gate runs | n/a |

Binding conditions (requirements gate), each mapped to a section and named tests:

| # | Condition | Section | Tests |
|---|---|---|---|
| C1 | Graceful stop over CLI listener needs the CLI token; unauthenticated stop refused | [Stop route](#stop-route-pernix-api) | `pernix-daemon/tests/stop.rs`: `stop_without_token_refused`, `stop_wrong_token_refused`, `stop_on_ui_listener_not_found`, `stop_with_token_drains_and_commits`; R6 sequence: `pernix-svc/src/stop.rs::disable_before_request_stop`, `pernix-daemon/tests/svc_ops.rs::daemon_stop_disables_before_stop_request`, `pernix-cli/tests/parity.rs::daemon_verbs_are_svc_forms` |
| C2 | Uninstall/`--purge` delete only path-table paths after resolving; refuse symlink, not owned, home, repo, root | [Uninstall and purge](#uninstall-and-purge-r5-c2) | `pernix-svc/src/purge.rs` unit + `pernix-daemon/tests/svc_uninstall.rs`: `purge_refuses_symlink`, `purge_refuses_not_owned`, `purge_refuses_home`, `purge_refuses_ancestor_of_home`, `purge_refuses_root`, `purge_refuses_repo`, `purge_keeps_unknown_entries`, `uninstall_refuses_same_checks` |
| C3 | Swap never leaves no binary; rollback at every step | [Install and swap](#install-and-swap-r4-c3) | `pernix-svc/src/swap.rs` unit: `rollback_copy`, `rollback_stop`, `rollback_backup`, `rollback_replace`, `rollback_definition`, `rollback_register`, `rollback_start`, `rollback_identity_mismatch`, `binary_always_present`; process level: `svc_install.rs::rollback_start_restores_running_old` |
| C4 | Definitions hold no secret/token; modes 0600/0644 stated and tested | [Definitions](#definitions-r2-c4) | `pernix-svc/src/render.rs` unit: `no_secret_in_definitions`; `svc_install.rs::file_modes` |
| C5 | Tripwire holds in release-profile test runs and the CI container | [Tripwire](#tripwire-r3-c5) | `pernix-svc/tests/tripwire.rs`: `not_live`, `select_refuses_without_fake`, `workflows_never_build_live_tests`; `pernix-cli/tests/svc_tripwire.rs`: `binary_refuses_real_managers` |
| C6 | Manual plan: exact commands, expected output, undo per step (record-only) | [Manual test plan](#manual-test-plan-r14-c6-record-only) | manual, human only |

## Code Reuse Analysis

### Existing Components to Leverage
- **P5 `pernix_api::start` / `serve`**: shutdown path (stop accept, drain `DRAIN` 5 s, `commit_due(now, true)`) reused as is; stop route adds one more wake source to the existing `tokio::select!`.
- **P5 `routes::{ROUTES, router, Who, only, Gate}`**: stop route uses `only(&c, Listener::Cli)` + `Who` (CLI token check in `cli_token`) like `session_revoke`.
- **P5 `listen::bind_cli`** stale-socket probe: unchanged; instance lock runs before it.
- **P5 `wire::{Health, DaemonInfo}`**: identity = `Health {app, version, protocol, pid, boot}`; `DaemonInfo.starts_at_login` changes type (Protocol).
- **P6 `http::healthz`, `conn::{listener, token, connect}`, `exit::Local`, `forms::FORMS` + `local()`**: CLI side of identity checks and graceful stop; parity table gains forms.
- **P6 `Env`** (injected env, zero alloc for absent vars): gains svc vars.
- **P5/P6 test support** `pernix-daemon/tests/support::{Scratch, Daemon, fake_orca}`: scratch HOME, scrubbed vars, fake orca for process-level daemons.
- **P1** `windows-sys`, `libc`, `serde`, `serde_json` workspace pins; lint table (`unsafe_code = "deny"`, local `#[allow]` with reason); `[profile.release] panic = "abort"`.
- **std (1.100)**: `File::try_lock` (instance and install locks, released by the OS on death), `io::pipe` (logger), `fs::rename` (atomic replace), `fs::hard_link`.
- **orca-dashboard** (claude-marketplace arch §3.1-3.3, ADR 0002/0003) ported as rules: launchd keys, Task Scheduler XML keys and repetition, `Run` fallback, write-if-different, exit 75, identity-checked kill.

### Integration Points
- **P9 release-bootstrap**: builds `pernix` and `pernixd` with `PERNIX_LIVE_SVC=1`, ships both side by side, calls `pernix daemon install --from <unpacked dir>`; owns PATH edits (NG2).
- **P10/W4**: screen 12 reads `startsAtLogin {manager, crashRestart}`.
- **P14**: footer/watchdog untouched; logger thread is the only new thread.
- **web/**: only `cargo xtask gen-ts` output (`DaemonInfo.ts`, new `StartsAtLogin.ts`, `ServiceManager.ts`).

## Architecture

```mermaid
graph TD
  subgraph cli [pernix-cli]
    D[svc.rs: daemon install/uninstall/start/stop/restart/status]
    R[run.rs: unreachable hint, mismatch restart]
    H[http.rs healthz + stop request]
  end
  subgraph svc [pernix-svc L0]
    P[paths.rs]
    RD[render.rs plist/xml/unit/run]
    EV[capture.rs PATH capture]
    M[manager.rs trait Manager]
    X[exec.rs real executors cfg pernix_live_svc]
    F[fake.rs recording fake]
    S[swap.rs install engine]
    U[purge.rs uninstall/purge]
    L[lock.rs install + instance locks]
    RC[record.rs service.json]
    G[log.rs stderr logger, panic hook]
  end
  subgraph daemon [pernix-daemon]
    MAIN[main.rs: --service, --log-file, instance lock, GUI subsystem]
  end
  subgraph api [pernix-api]
    STOP[POST /api/daemon/stop]
    SYS[GET /api/system startsAtLogin]
  end
  D --> S & U & M & RC & L & P
  D --> H
  R --> RC & M & L
  S --> RD & EV & M & L & RC
  M --> X & F
  MAIN --> P & L & G & RC
  MAIN --> api
  H -. CLI listener .-> STOP
```

### Design decisions

- **DS1 Tripwire = build-time cfg, not cargo feature.** CI runs `cargo test --workspace --all-features`, so a feature would switch real managers on in CI. `crates/pernix-svc/build.rs` emits `cargo::rustc-cfg=pernix_live_svc` only when env `PERNIX_LIVE_SVC=1`, plus `rerun-if-env-changed` and `rustc-check-cfg`. Not set by `--release`, `--all-features` or the container. Rejected: feature (above); runtime env switch only (one forgotten var in a test reaches launchctl).
- **DS2 Fake selection.** Non-live build: `PERNIX_SVC_FAKE=<dir>` selects the recording fake; absent → every manager op fails `NotLive` ("built without live service managers; build with PERNIX_LIVE_SVC=1"). Live build: `PERNIX_SVC_FAKE` set → refuse every op `FakeInLiveBuild` (fail closed: a live-built test run can never fall through to real managers).
- **DS3 Real executors split.** `argv.rs` (always compiled, golden-tested) builds exact argv per op; `exec.rs` (`#[cfg(pernix_live_svc)]`) is the only code that spawns `launchctl`, `schtasks`, `reg`, `systemctl`, by absolute path. A source-scan test fails if those program names appear as string literals elsewhere.
- **DS4 Graceful stop = CLI-listener route** on every OS (GUI-subsystem exe gets no console ctrl events; R10.4). Any authenticated CLI actor may call it: P9 bootstrap runs `install` from agent sessions and must stop the old daemon. Logs exactly `pernixd: stop requested by <actor> (<channel>)` (design gate). Who may stop stays an open product question for the human (RK6); until then no new field, history entry or System status row.
- **DS5 Stop order = disable, then graceful stop, then manager stop, then identity-checked kill.** Disable first so launchd `KeepAlive`, systemd `on-failure` and Task Scheduler PT1M repetition cannot restart it (Q2).
- **DS6 Install record `enabled`** holds stop/start intent; `status` reads it instead of a second manager query (R7.3 one query).
- **DS7 Swap replaces by `rename` over the target** (atomic on unix and Windows when target not running), `*.old` made by `hard_link` (fallback copy) before replace: `pernixd` path exists at every instant (C3). Exception: running `pernix.exe` on Windows is renamed aside first (only window; `pernix.exe.old` exists then).
- **DS8 Locks = OS file locks** (`File::try_lock`) on `<data>/install.lock` and `<data>/run/pernixd.lock`; released by the OS when the holder dies, so dead-pid and empty-file stale cases cannot occur. Holder info in sidecars (`install.lock.json`, `run/pernixd.pid`), because a locked file is unreadable to others on Windows. A lock held by a live process is never stolen, whatever its age (DQ1 = a); the busy message names holder pid, command and age.
- **DS9 Logger = stderr redirected into a pipe drained by one thread** that prefixes a UTC timestamp, writes `<data>/logs/pernixd.log`, rotates past `LOG_MAX`. Panic hook writes directly to the file (abort would lose pipe contents). Thread never blocks writers: on write error it keeps draining and counts drops.
- **DS10 `DataDir::from_home` deleted.** `pernix-engine` has no edge to `pernix-svc` (P1); `pernixd` main and CLI `conn::data_dir` both call `pernix_svc::paths::data_dir` (R1.3 intent: one source). Record-only amendment.
- **DS11 Protocol 1 → 2.** `DaemonInfo.startsAtLogin` changes type (`boolean | null` → `StartsAtLogin | null`); P5 rule bumps on a changed field. Old CLI vs new daemon exits 4; R11.2 restart covers swap leftovers.
- **DS13 Kill only a proven process.** Kill = last resort after graceful and manager stop. Proof = instance lock held + `run/pernixd.pid` record `{pid, start, exe, boot}` + live `proc::start(pid) == start` + `proc::exe(pid) == exe` + (healthz unreachable, or healthz `pid`/`boot` equal to the record). Never by name, never via `kill`/`taskkill` programs: unix `libc::kill(pid, SIGKILL)` right after the check (residual race: pid reused between check and syscall, microseconds); Windows opens the process handle first, checks start time and image on that handle, then `TerminateProcess` on the same handle (no reuse window). `proc.rs` ports the P5 `pernix-api/src/peer/{macos,linux,windows}.rs` pattern (`pernix-svc` is L0 and cannot link `pernix-api`).
- **DS12 Service tests live in `pernix-daemon/tests`**, which has `CARGO_BIN_EXE_pernixd`, and drive the CLI in process through `pernix_cli::run` (dev-dep on the `pernix-cli` lib) with `--from <scratch src>`. `pernix-cli/tests/svc_tripwire.rs` runs the real `pernix` binary.

## Components and Interfaces

### `pernix-svc` (all new; `src/lib.rs` re-exports)

| File | Purpose | Interface |
|---|---|---|
| `build.rs` | DS1 cfg | `PERNIX_LIVE_SVC=1` → `cfg(pernix_live_svc)` |
| `paths.rs` | R1 table | `Base<'a> { home, userprofile, localappdata, xdg_config_home: Option<&'a OsStr> }` (`Base::from_os()` for `pernixd`); `data_dir(&Base) -> Option<PathBuf>`; `bin_dir`, `log_dir(data)`, `log_file(data)`, `definition(&Base, Manager) -> Def`; consts `LABEL = "io.github.pernix-labs.pernixd"`, `TASK = r"\Pernix\pernixd"`, `RUN_VALUE = "Pernix"`, `UNIT = "pernixd.service"`; `cli_socket(data)`, `sun_len_ok(&Path)` |
| `render.rs` | R2 pure renderers | `plist(&Spec) -> Vec<u8>`, `task_xml(&Spec) -> Vec<u8>` (UTF-16LE + BOM), `unit(&Spec) -> Vec<u8>`, `run_value(&Spec) -> String`; `Spec { exe: &Path, data_dir: Option<&Path>, manager, path_env: Option<&OsStr>, user: Option<&str> }` |
| `capture.rs` | R2.3/R2.6/R2.7 | `path_env(installer_path: &OsStr, os: Os, is_exe: impl Fn(&Path)->bool) -> Option<OsString>` |
| `manager.rs` | R3 seam | `trait Manager { fn register(&mut self, def: &Def, bytes: &[u8]) -> Result<(), SvcError>; fn unregister(&mut self, def: &Def) -> …; fn enable/disable/start/stop(&mut self, def: &Def) -> …; fn query(&mut self, def: &Def) -> Result<State, SvcError>; }`; `State { loaded: bool, running: Option<u32> }`; `enum Kind { Launchd, TaskScheduler, RunKey, Systemd }`; `select(kind, fake: Option<&Path>) -> Result<Box<dyn Manager>, SvcError>` |
| `argv.rs` | DS3 | `argv(kind, Op, &Def, uid) -> Vec<OsString>` (table below) |
| `exec.rs` | DS3, `#[cfg(pernix_live_svc)]` | `Real` impls; `Command::new(<absolute>)`, stdin null, output captured, 30 s bound |
| `fake.rs` | R3.1, R3.4 | `Fake { dir }`: `state.json` (registered argv, bytes hash, enabled, child pid), `calls.jsonl` (one line per op); `start` spawns registered argv + lines of `<dir>/extra-args` with `env_clear` + `<dir>/env`; `stop` kills its child; `<dir>/faults` lines `fail <op>`, `start-noop` |
| `lock.rs` | R4.2 (amended), R8 | `InstallLock::acquire(data, command) -> Result<InstallLock, Busy{pid, command, age}>` (never steals a live lock); `InstallLock::wait(data, command, bound)`; `Instance::acquire(data) -> Result<Instance, Held{rec: Option<InstanceRec>}>`; `Instance::publish(&self, boot)` writes `run/pernixd.pid` = `InstanceRec {pid, start, exe, boot}` after `pernix_api::start` returns the boot (tmp + rename, 0600), removed on drop; `InstanceRec::read(data) -> Option<InstanceRec>` |
| `proc.rs` | DS13 | `start(pid) -> io::Result<u64>`, `exe(pid) -> io::Result<PathBuf>`. macOS: `sysctl` `CTL_KERN, KERN_PROC, KERN_PROC_PID` → `kp_proc.p_starttime` (µs since epoch), `proc_pidpath`. Linux: `/proc/<pid>/stat` field 22 (ticks since boot, parsed after the last `)`), `read_link(/proc/<pid>/exe)` with a trailing ` (deleted)` removed. Windows: `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION \| PROCESS_TERMINATE)`, `GetProcessTimes` creation `FILETIME`, `QueryFullProcessImageNameW`. `unsafe` only in the macOS and Windows parts, local `#![allow(unsafe_code, reason = "FFI: sysctl, proc_pidpath")]` / `reason = "FFI: OpenProcess, GetProcessTimes, QueryFullProcessImageNameW"`; Linux is std only |
| `kill.rs` | DS13 | `kill_proven(data, &dyn Daemon) -> Result<Killed, NotProven{reason}>`; unix `libc::kill` (`#[allow(unsafe_code, reason = "FFI: kill(2) after start-time and exe proof")]`), Windows `TerminateProcess` on the checked handle (`reason = "FFI: TerminateProcess on the proven handle"`) |
| `selfdel.rs` | DQ2 (Windows) | `cmdline(bin: &BinDir) -> Result<String, Unsafe>`; `BinDir` is constructible only by `paths::bin_dir` (no `From<PathBuf>`); spawn `%SystemRoot%\System32\cmd.exe` with `raw_arg(cmdline)`, `CREATE_NO_WINDOW \| DETACHED_PROCESS` |
| `record.rs` | R1.4 | `Record` (Data Models); `read(data) -> Option<Record>` (corrupt → `None`); `write(data, &Record)` (tmp + fsync + rename, 0600) |
| `swap.rs` | R4 | `install(&Plan, &mut dyn Manager, &dyn Daemon, &Faults) -> Result<Report, Failed{step, rolled_back}>`; `trait Daemon { fn identity(&self) -> Option<Identity>; fn request_stop(&self) -> Result<(), StopErr>; fn gone(&self) -> bool; }`; `Faults` (empty in production; read from `<fake dir>/faults` only when fake selected) |
| `stop.rs` | R6 | `stop(&Record, &mut dyn Manager, &dyn Daemon, Bounds) -> Result<Stopped, SvcError>`; `start(...)`; `restart(...)` |
| `purge.rs` | R5, C2 | `resolve(data, &Base, euid) -> Result<Resolved, Refusal>`; `uninstall(&Resolved, purge: bool, &mut dyn Manager, &dyn Daemon) -> Report`; `KNOWN` names |
| `log.rs` | R9 | `Logger::install(file: &Path) -> io::Result<Logger>` (pipe, redirect fd 2 / `SetStdHandle`, drain thread); `panic_hook(file)`; `utc(SystemTime, &mut [u8; 24])` |
| `owner.rs` | C2 | `euid()` (unix `libc::geteuid`, `#[allow(unsafe_code)]`); Windows owner SID of path vs token user SID (`GetNamedSecurityInfoW`, `GetTokenInformation(TokenUser)`, `EqualSid`) |
| `version.rs` | R4.1 | `probe(exe) -> Result<String, SvcError>` (`<exe> --version`, 5 s bound, parse `pernixd X.Y.Z`) |

Deps: `serde`, `serde_json`; `libc` (unix); `windows-sys` (Windows). No tokio, no internal crate.

### `argv.rs` table (DS3)

| Op | launchd (`/bin/launchctl`) | Task Scheduler (`%SystemRoot%\System32\schtasks.exe`) | Run key (`%SystemRoot%\System32\reg.exe`) | systemd (`/usr/bin/systemctl`, else `/bin/systemctl`) |
|---|---|---|---|---|
| register | `bootout gui/<uid>/<label>` (ignore not-loaded) then `bootstrap gui/<uid> <plist>` | `/Create /TN \Pernix\pernixd /XML <data>\service\task.xml /F` | `add HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v Pernix /t REG_SZ /d <cmd> /f` | `--user daemon-reload` |
| unregister | `bootout gui/<uid>/<label>` | `/Delete /TN \Pernix\pernixd /F` | `delete …\Run /v Pernix /f` | `--user disable pernixd.service` + `daemon-reload` (after unit deleted) |
| enable | `enable gui/<uid>/<label>` | `/Change /TN \Pernix\pernixd /ENABLE` | `add …` (re-write value) | `--user enable pernixd.service` |
| disable | `disable gui/<uid>/<label>` | `/Change /TN \Pernix\pernixd /DISABLE` | `delete …` (value kept in record) | `--user disable pernixd.service` |
| start | `bootstrap gui/<uid> <plist>` when not loaded, then `kickstart gui/<uid>/<label>` | `/Run /TN \Pernix\pernixd` | detached spawn of `pernixd.exe` (`DETACHED_PROCESS`) | `--user start pernixd.service` |
| stop | `bootout gui/<uid>/<label>` | `/End /TN \Pernix\pernixd` | none (kill path) | `--user stop pernixd.service` |
| query | `print gui/<uid>/<label>` (`state = running`, `pid = N`) | `/Query /TN \Pernix\pernixd /FO CSV /NH /V` | `query …\Run /v Pernix` | `--user show pernixd.service -p LoadState,ActiveState,MainPID` |

`uid` from `owner::euid()`. Linux without a user manager: `query` fails → `SvcError::NoUserManager` with `pernixd run` line (NG6). Windows `register` refused (exit ≠ 0, access denied/policy) → install switches to Run key (R2.5).

### `pernix-daemon` (`src/main.rs`)

- `#![cfg_attr(windows, windows_subsystem = "windows")]` first line (R10.1).
- Flags: `--service launchd|task-scheduler|run-key|systemd`, `--log-file P` (added to `USAGE`).
- Order: parse → data dir (`--data-dir` else `pernix_svc::paths::data_dir(&Base::from_os())`) → `DataDir::create` → logger when `--service`/`--log-file` (`<data>/logs/pernixd.log` for `--service`) + panic hook → `Instance::acquire` (held → one log line `pernixd: already running for <data> (pid N)`, exit 0) → `record::read` → `startsAtLogin` → `pernix_api::start` (gets `starts_at_login`) → `wait`.
- `--service` ≠ record manager → record wins, one log line (R12.2).

### Stop route (`pernix-api`)

`pernix daemon stop` always runs the R6 stop sequence in `svc.rs` (lock, `disable`, record `enabled=false`, stop request, manager stop, identity-checked kill; [Stop, start, restart](#stop-start-restart-r6-q2)). Dispatch is clap `Daemon::Stop` → `svc::stop`; `build::plan` never plans a `Daemon` verb (returns `internal`), so no code path sends only the route. The route is one step inside that sequence and inside install S4 and uninstall. Parity (K14, P6 R4): `POST /api/daemon/stop` counts as covered because the `daemon stop` row reaches it (`route = Some(DAEMON_STOP)`, `svc = true`); no separate routed form name exists, so no command can stop the daemon without disabling it first (Q2 = a).


- `ROUTES` += `r("POST", "/api/daemon/stop", On::Cli)`; handler `daemon_stop(_g, State(c), who: Result<Who, ApiError>)`: `only(&c, Listener::Cli)?; let who = who?;` log exactly `pernixd: stop requested by <actor> (<channel>)` (`<actor>` = `human` or `agent <handle>`, `<channel>` = wire `Channel` kebab name, e.g. `cli-human`, `cli-terminal`); no other record (DS4 ruling); `c.app.stop.notify_one()`; `204`.
- `App.stop: Notify`; `serve` select adds `() = app.stop.notified() => {}`. Rest of shutdown unchanged (drain 5 s, final commit).
- No token / wrong token → `ApiError::Auth` 401 (exit 12) via existing `cli_token`; UI listener → `not-found` `route`.
- `Opts.starts_at_login: Option<wire::StartsAtLogin>` → `system()` fills `DaemonInfo.starts_at_login`.

### `pernix-cli`

| File | Change |
|---|---|
| `src/cli.rs` | `Daemon { Status, Install { from: Option<PathBuf> }, Uninstall { purge: bool }, Start, Stop, Restart }` |
| `src/forms.rs` | `Form` += `svc: bool` ("dispatched by `svc.rs`; `route` is the route it reaches as one step, `None` if none"); constructor `svc(words, route: Option<(..)>)`. Rows: `svc(&["daemon","status"], Some(HEALTH))`, `svc(&["daemon","stop"], Some(DAEMON_STOP))` (`DAEMON_STOP = ("POST","/api/daemon/stop")`), `svc(&["daemon","install"], None)`, `uninstall`, `start`, `restart` likewise `None`. No routed form maps a `daemon` verb to a plain route call |
| `src/svc.rs` (new) | runs each verb: `Base` from `Env`, `select(record.manager or OS default, env.pernix_svc_fake)`, `CliDaemon` implementing `pernix_svc::Daemon` over `http::healthz` + stop request on one connection each; human lines and `--json` (`SvcStatus`, `SvcReport` serde structs) |
| `src/lib.rs` `Env` | + `localappdata`, `xdg_config_home`, `systemroot`, `userdomain`, `username`, `pernix_svc_fake` (absent → no alloc) |
| `src/conn.rs` | `data_dir` → `pernix_svc::paths::data_dir`; unchanged signature |
| `src/run.rs` | `End::Lost` line adds next command from `record::read` (no spawn): installed+enabled → `pernix daemon status`, installed+disabled → `pernix daemon start`, none → `pernix daemon install`; protocol mismatch → R11.2 |
| `src/exit.rs` | `Local::Locked => 75` |
| `src/out.rs` | `Starts at login: Yes · launchd` / `No` |

## Data Models

### Paths (R1, Q1)

| Kind | macOS | Windows | Linux |
|---|---|---|---|
| data | `$HOME/.pernix` | `%USERPROFILE%\.pernix` | `$HOME/.pernix` |
| bin | `$HOME/.local/bin` | `%LOCALAPPDATA%\Pernix\bin` (`%USERPROFILE%\AppData\Local` when unset) | `$HOME/.local/bin` |
| logs | `<data>/logs/pernixd.log`, `.1` | same | same |
| definition | `$HOME/Library/LaunchAgents/io.github.pernix-labs.pernixd.plist` | task `\Pernix\pernixd`, copy `<data>\service\task.xml`; fallback `HKCU\…\Run` value `Pernix` | `${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/pernixd.service` (relative `XDG_CONFIG_HOME` ignored) |
| locks | `<data>/install.lock` (+ `install.lock.json`), `<data>/run/pernixd.lock` (+ `run/pernixd.pid`) | same | same |
| record | `<data>/service.json` | same | same |

### File modes (C4)

| File | Mode | Windows |
|---|---|---|
| plist, unit | 0644 (launchd refuses group/world-writable plists) | n/a |
| `service/task.xml`, `service.json`, `install.lock*`, `run/pernixd.pid`, `logs/*` | 0600 | under owner-only data dir DACL (P5) |
| `logs/`, `service/`, `run/` | 0700 | same |
| `pernix`, `pernixd` | 0755 | default |

### `service.json` (R1.4)

```json
{ "schema": 1, "manager": "launchd", "name": "io.github.pernix-labs.pernixd",
  "definition": "<abs path or task name>", "binDir": "<abs>", "version": "0.0.1", "protocol": 2,
  "dataDir": null, "enabled": true, "installedAt": 1763886301000, "runValue": null }
```
`Record` keeps unknown fields (`#[serde(flatten)] rest: Map`), `schema >= 1` accepted. `runValue` = command line for `run-key` only.

### Wire (`pernix-model::wire`, TS exported)

```rust
#[serde(rename_all = "kebab-case")]
pub enum ServiceManager { Launchd, TaskScheduler, RunKey, Systemd }
#[serde(rename_all = "camelCase")]
pub struct StartsAtLogin { pub manager: ServiceManager, pub crash_restart: bool } // false for RunKey
// DaemonInfo.starts_at_login: Option<StartsAtLogin>   (was Option<bool>)
```

### Definitions (R2, C4)

Spec fields: `exe` = `<bin>/pernixd[.exe]`, args `run --service <m>` [+ `--data-dir <d>` when non-default], `path_env` (launchd, systemd), `user` = `USERDOMAIN\USERNAME` (Task Scheduler `UserId`). Nothing else enters a definition: no env var except `PATH`, no token, no data-dir file content.

- **plist**: `Label`, `ProgramArguments`, `EnvironmentVariables {PATH}` (only when `path_env` is `Some`), `RunAtLoad true`, `KeepAlive {SuccessfulExit false}`, `ThrottleInterval 60`, `ProcessType Background`. XML-escaped; no `StandardOutPath`/`StandardErrorPath`.
- **task XML**: `RegistrationTrigger` + `LogonTrigger` (`UserId`), each `Repetition/Interval PT1M`, no `Duration`; `Principal LogonType InteractiveToken`, `RunLevel LeastPrivilege`; `Settings MultipleInstancesPolicy IgnoreNew`, `DisallowStartIfOnBatteries false`, `StopIfGoingOnBatteries false`, `ExecutionTimeLimit PT0S`, `StartWhenAvailable true`; `Exec Command` = `pernixd.exe` path, `Arguments`. UTF-16LE with BOM on disk; goldens compare the UTF-8 text.
- **unit**: `[Unit] Description=Pernix daemon`; `[Service] Type=simple`, `ExecStart="<exe>" run --service systemd`, `Environment="PATH=<…>"`, `Restart=on-failure`, `RestartSec=60`; `[Install] WantedBy=default.target`. `%` → `%%`, quotes escaped.
- **run value**: `"<exe>" run --service run-key`.

### Captured `PATH` (R2.3, R2.6, R2.7)

Pure: for `orca`, `git`, `gh` in that order, first hit on the installer's `PATH` (`is_exe`), take its directory as found (no realpath: symlinked app dirs stay valid across Orca upgrades), drop dirs in the OS default list (macOS `/usr/bin:/bin:/usr/sbin:/sbin`; Linux `/usr/local/bin:/usr/bin:/bin`), dedupe, append the default list. No hit outside defaults → `None` (plist omits `EnvironmentVariables`). Input is `PATH` only; no other var is read, so `ORCA_*`, `CLAUDE_*`, `PERNIX_*` cannot enter.

## Algorithms

### Install and swap (R4, C3)

```mermaid
sequenceDiagram
  participant C as pernix daemon install
  participant S as pernix-svc swap
  participant M as Manager
  participant D as pernixd (old/new)
  C->>S: Plan(from, bin, data, kind, def bytes)
  S->>S: S1 validate + recover interrupted, S2 InstallLock
  S->>S: S3 copy *.new (fsync, 0755)
  S->>D: S4 identity? -> disable, POST /api/daemon/stop, wait gone
  S->>S: S5 hard_link current -> *.old
  S->>S: S6 rename *.new -> current
  S->>S: S7 write definition if bytes differ
  S->>M: S8 register + enable + start
  S->>D: S9 identity: version == new, boot != old boot (<= 15 s)
  S->>S: S10 record (enabled true), delete *.old, release lock
```

| Step | Action | Fail → rollback | Binary present |
|---|---|---|---|
| S1 | sources `pernixd`, `pernix` exist; `version::probe(from/pernixd) == CLI version` (else `usage`); `sun_len_ok`; recover: `*.old` with current missing → rename back; delete stale `*.new` | nothing changed | as before |
| S2 | `InstallLock::acquire`; busy → exit 75 `another install is in progress (pid N, <cmd>, <age>); nothing changed` (live lock never stolen, DQ1) | nothing | as before |
| S3 | copy to `<bin>/pernixd.new`, `pernix.new` | delete `*.new` | old |
| S4 | old answers identity → `Manager::disable` → `request_stop` → wait `gone` ≤ 10 s → `Manager::stop` → wait ≤ 5 s → `kill::kill_proven` (DS13; not proven → S4 fails) → wait ≤ 5 s | delete `*.new`; `enable` + `start` old if it ran | old |
| S5 | `hard_link(current, *.old)` (copy on failure); Windows running `pernix.exe`: rename to `pernix.exe.old` | delete `*.new`, `*.old`; restart old | old |
| S6 | `rename(*.new, current)` | `rename(*.old, current)`; restart old | old or new (atomic) |
| S7 | render; write only if bytes differ (keep previous bytes) | restore binaries from `*.old`; restore previous bytes; restart old | old/new |
| S8 | `register`, `enable`, `start` (fresh install too) | `unregister`; restore definition; `register` previous when it existed; restore binaries; start old | old/new |
| S9 | poll `identity` every 100 ms ≤ 15 s: `app == "pernix"`, `version == new`, `boot != old boot` | `stop`, then S8 rollback | new |
| S10 | `record::write`; delete `*.old`; drop lock | `*.old` delete failure → warning only | new |

"Restart old" = `enable` + `start` through the manager when the old daemon was manager-run, else `start` nothing and print `pernixd was running by hand; start it again with pernixd run`. Rolled back → exit 5 `install failed at <step>: <reason>; rolled back to <version>`. Rollback itself failing → exit 5 with both reasons and `pernix daemon status`.

No-op (R4.5): record version == new, binaries byte-equal, definition bytes equal, query says loaded+running, identity answers → exit 0 `unchanged`.

### Stop, start, restart (R6, Q2)

- **stop** (`pernix daemon stop`, only entry; route call is step 4): `InstallLock` → `record` (none → exit 5 `not installed; run pernix daemon install`) → `disable` → record `enabled=false` → if identity answers: `request_stop` (token) → wait `gone` (healthz unreachable AND `run/pernixd.lock` free) ≤ 10 s → else `Manager::stop` ≤ 5 s → else `kill::kill_proven`: `run/pernixd.lock` still held, `InstanceRec` present, `proc::start(rec.pid) == rec.start`, `proc::exe(rec.pid) == rec.exe`, and healthz unreachable or its `pid`/`boot` equal the record → SIGKILL / `TerminateProcess` by pid (DS13); any check fails → no kill, exit 5 `pernixd pid <n> not proven (<reason>); stop it by hand`. Never by process name.
- **start**: lock → `enable` → record `enabled=true` → `start` → identity ≤ 15 s → print pid/boot.
- **restart**: one lock, stop then start.
- R6.6 no lost write: graceful path ends in `commit_due(now, true)`; kill path relies on P3 recovery (files on disk, commit at next start).

### Uninstall and purge (R5, C2)

1. `resolve(data)`: refuse, before any change, exit 5 `refusing to remove <path>: <reason>`:
   - `symlink_metadata(data)` is a symlink → `symlink`;
   - owner ≠ `euid()` (Windows: owner SID ≠ token user) → `not-owned`;
   - `canonical(data)` has no parent → `filesystem-root`;
   - `canonical(data) == canonical(home)` or `canonical(home).starts_with(canonical(data))` → `home`;
   - `data/.git` exists (dir or file) → `repo`.
   Same check runs for plain uninstall (it deletes `logs/`, `run/`, record, lock).
2. Lock, stop (as stop, without disable), `unregister`, delete definition file (plist/unit) / task XML copy / Run value.
3. Bin dir: delete only `pernixd[.exe]`, `pernix[.exe]`, `*.new`, `*.old` of those names (unlink, never follows); remove `%LOCALAPPDATA%\Pernix\bin` and `Pernix` only when empty; never remove `~/.local/bin`. Windows running `pernix.exe`: rename to `pernix.exe.old`, then `selfdel::cmdline(paths::bin_dir)` (DQ2 = a), exactly `/d /c ping -n 3 127.0.0.1 >nul & del /f /q "<bin>\pernix.exe.old" & rd "<bin>" & rd "<bin>\.."` (`rd` without `/s` removes only empty dirs). Input is the path-table `BinDir` only (never `--from`, `--data-dir` or other user input); each path double-quoted; a path holding `"`, `%`, `!`, `^` or a control char → no self-delete, `pernix.exe.old` stays, uninstall prints `left <path>; the next install removes it`. Next install also deletes leftovers.
4. Data dir, without `--purge`: delete `logs/`, `run/`, `service/`, `service.json`, `install.lock`, `install.lock.json`.
5. `--purge`: delete entries of `KNOWN` only: `cli.token`, `session.key`, `sessions`, `logins`, `repos`, `watch.jsonl`, `watch.jsonl.*`, `*.tmp`, plus step 4 names; `rmdir(data)` when empty; unknown entries stay and are listed (`kept <n> unknown entries in <data>`), exit 0.
6. Never opened: any path from `<data>/repos`, any `.pernix/` worktree, `.git/config`.

### Single instance (R8)

`Instance::acquire`: create `<data>/run` 0700, open `run/pernixd.lock` (create, 0600), `try_lock()`; `WouldBlock` → `InstanceRec::read` → `Held{rec}`; else hold the lock and, after `pernix_api::start` returns the boot, `Instance::publish(boot)` writes `run/pernixd.pid` = `{pid, start: proc::start(own pid), exe: proc::exe(own pid), boot}` (same functions the kill check uses, so values compare exactly). Lock held in `main` for process life; OS drops it on SIGKILL (R8.3). Second instance: exit 0, no listener, no file write except its log line.

### Logger (R9, DS9)

- `Logger::install(file)`: `create_dir_all(logs)` 0700; rotate at start when size > `LOG_MAX` = 4 MiB (`rename` → `.1`, replacing); `io::pipe()`; unix `libc::dup2(w, 2)`, Windows `SetStdHandle(STD_ERROR_HANDLE, w)` (each `#[allow(unsafe_code)]`, reason); drain thread: 8 KiB read buffer, splits lines, writes `YYYY-MM-DDTHH:MM:SS.mmmZ ` + line, tracks size, rotates past `LOG_MAX`; write error → keep draining, count dropped, report count on next successful write.
- Panic hook: open log file append, write timestamped `panic: <info>`, then default behaviour (abort).
- Without `--service`/`--log-file`: no logger (R9.3).
- P5 R5.12 unchanged: no secret is ever formatted into stderr.

### Protocol mismatch (R11)

`healthz.protocol != PROTOCOL` → `record::read`: `Some(r)` with `r.version == CLI version` and not yet restarted in this process → `InstallLock::wait(15 s)` (timeout → exit 75) → `restart` → re-`healthz` → continue the original command. Else exit 4 `pernixd <v> speaks protocol <p>, pernix <v'> speaks <p'>; run: pernix daemon install`.

### Status (R7)

One `healthz` (when reachable) + one `Manager::query` (skipped when no record). Prints:

```
pernixd   0.0.1 · protocol 2 · pid 4242 · boot 3f9a01c2d4e5f607 · ui ok
service   launchd io.github.pernix-labs.pernixd · enabled · running pid 4242
          definition <path>
binaries  <bin> · installed 0.0.1 · cli 0.0.1
data      <data> · log <data>/logs/pernixd.log · socket <data>/run/pernixd.sock
```
Down: health line replaced by `pernixd not reachable at <socket>`, last line `next: pernix daemon start` (or `install`), exit 3. Interrupted install (`*.old` present) adds `interrupted install: run pernix daemon install`.

### Exit codes (P6 R15 + 75)

| Code | Case |
|---|---|
| 0 | done, unchanged, already stopped/started, nothing to uninstall |
| 2 | bad flags, `--from` missing a binary, version probe mismatch |
| 3 | `status` with daemon down |
| 4 | protocol mismatch not repairable (R11.2) |
| 5 | manager op failed, not installed, rollback done, refusal (C2), kill not proven (DS13), `NotLive`, `FakeInLiveBuild`, `NoUserManager` |
| 12 | stop route auth refused (only via direct route calls) |
| 75 | install lock busy |

## Performance

- No change on request, tick or watch paths; P4-P7 alloc tests stay green. `Env` adds 6 `var_os` reads: zero alloc when absent (P6 alloc tests run with cleared env).
- `End::Lost` and protocol-mismatch paths read `service.json` (error paths only).
- Logger: one thread blocked in `read`, no timer; per line: no alloc (fixed buffers, `write_all`).
- Instance lock: one `try_lock` at start.

## Error Handling

| Scenario | Handling | User sees |
|---|---|---|
| Built without live managers | every manager op `NotLive` | exit 5 `built without live service managers; build with PERNIX_LIVE_SVC=1` |
| Task Scheduler refuses | Run key fallback (R2.5) | `registration: run-key (Task Scheduler refused: <reason>); no crash restart` |
| No `systemd --user` | `NoUserManager` before any change | exit 5 + `start it by hand: pernixd run` |
| Install lock busy | nothing changed | exit 75 with holder pid, command, age |
| Rollback | per step table | exit 5 `install failed at <step>: …; rolled back to <v>` |
| Crash mid-install | S1 recovery next run; `status` hint | `interrupted install: run pernix daemon install` |
| Data dir unsafe for delete | refuse before any change | exit 5 `refusing to remove <path>: <reason>` |
| Second `pernixd` | log line, exit 0 | nothing on the board changes |
| Log write fails | keep draining, count drops | `pernixd: dropped <n> log lines` on next write |
| Record corrupt | treated absent | `status`: `service not installed` |
| Kill not proven (pid reused, record missing, exe differs) | no kill | exit 5 `pernixd pid <n> not proven (<reason>); stop it by hand` |
| Windows self-delete path unsafe | skip self-delete | `left <path>; the next install removes it` |

## Tripwire (R3, C5)

1. `crates/pernix-svc/build.rs` (DS1). `pub const LIVE: bool = cfg!(pernix_live_svc);`
2. `pernix-svc/tests/tripwire.rs`:
   - `not_live`: `assert!(!LIVE)`; runs in debug, `--release`, `--all-features`, the ubuntu:24.04 container.
   - `select_refuses_without_fake`: every `Kind` with `fake = None` → `NotLive`.
   - `executor_is_only_spawner`: scans `src/**/*.rs`; `launchctl`, `schtasks`, `systemctl`, `reg.exe` literals only in `argv.rs` and `exec.rs`.
   - `workflows_never_build_live_tests`: `.github/workflows/*.yml` mention `PERNIX_LIVE_SVC` only on `cargo clippy` lines.
3. `pernix-cli/tests/svc_tripwire.rs::binary_refuses_real_managers`: real `pernix` binary, `env_clear`, scratch HOME, scratch `PATH` holding tripwire `launchctl`/`schtasks`/`systemctl`/`reg` scripts that write a marker; `daemon install|start|stop|restart|uninstall|status` → exit 5 (`status`: 3, no manager call); no marker; scratch HOME has no `Library/LaunchAgents`, `.config/systemd`.
4. CI (`build.yml`, cargo job): add `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` (compile only, never runs) so `exec.rs` cannot rot. Windows: cross-clippy of the same, local.
5. Live build + `PERNIX_SVC_FAKE` → `FakeInLiveBuild` (DS2), so a live-built test run fails closed.

## Testing Strategy

All tests: scratch HOME (`support::Scratch`), `env_clear` + `Scratch::vars`, no `CLAUDE_CONFIG_DIR`/`ORCA_*`, fake manager (`PERNIX_SVC_FAKE=<scratch>/fake`), fake orca (`--orca-cli`, scratch user data) passed through `<fake>/extra-args` with `--ui-addr 127.0.0.1:0`, every spawned `pernixd` held in a guard that kills it on drop, every wait bounded (identity 15 s, stop 10+5+5 s).

### Unit (`pernix-svc`)
- `paths`: table per OS for all three OSes on every host (pure `Base` + `Os` param), `--data-dir` follows data/logs only, `XDG_CONFIG_HOME` relative ignored, `LOCALAPPDATA` fallback, `sun_len_ok` at 103/104/108.
- `render`: goldens `tests/golden/{launchd.plist, task.xml, pernixd.service, run.txt}` with placeholder HOME `/home/user`, user `HOST\user`; escaping (space, `&`, `%`, quotes); `no_secret_in_definitions` (scratch `cli.token` value, `X-Pernix-Token`, `ORCA_`, `CLAUDE_`, `PERNIX_` other than `--service`, any 64-hex run absent); `plutil_lint` (macOS, `/usr/bin/plutil -lint <scratch file>`).
- `capture`: dirs order, dedupe, defaults dropped, no hit → `None`, same output with `ORCA_*`/`CLAUDE_*`/`PERNIX_*` set (only `PATH` is an input).
- `argv`: golden argv per op per manager.
- `record`: round trip, unknown fields kept, corrupt → `None`, mode 0600.
- `lock`: busy → `Busy`, holder death (child process killed) → free, sidecar content; `install_busy_never_stolen` (holder child alive with `install.lock.json` `startedAt` 2 h old → still `Busy`, holder lock intact); `busy_message_names_pid_command_age` (exact text); instance `Held{rec}`; `publish` writes `{pid, start, exe, boot}` 0600.
- `proc`: `own_start_and_exe_stable` (two reads of own pid equal; `exe` == canonical `current_exe`); child process start differs from own; dead pid → `Err`.
- `kill` (scratch child `/bin/sleep 30` held by the test; Windows cross-clippy only): `refused_on_reused_pid_start_time` (record pid = child, `start` + 1 → `NotProven{start-time}`, child alive), `refused_on_reused_pid_exe` (record `exe` = other path → `NotProven{exe}`, child alive), `refused_without_record`, `refused_when_lock_free`, `refused_on_boot_mismatch` (fake `Daemon` answers another boot), `kills_matching_process` (exact record → child gone).
- `selfdel` (pure, every host): `cmdline_golden` (placeholder `C:\\Users\\user\\AppData\\Local\\Pernix\\bin` → exact string above), `refuses_unsafe_path_chars` (`%`, `!`, `^`, `"`, control char → `Unsafe`), `input_is_bin_path_only` (compile-fail doc test: `BinDir` has no public constructor besides `paths::bin_dir`).
- `swap` (fake manager + fake `Daemon`, scratch bin): fresh, upgrade, no-op, `rollback_*` per step (C3), `binary_always_present` (fault at every step: after each step `pernixd` or `pernixd.old` exists and the final bin dir is byte-equal to the start on failure), interrupted-install recovery.
- `purge`: each refusal with injected `euid`, `KNOWN` only, unknown kept, bin dir names only.
- `log`: `utc` against fixed instants (epoch, leap day, 2026-11-23), rotation at `LOG_MAX`, drop counting.

### Integration (`pernix-daemon/tests`, real `pernixd` processes, CLI in process via `pernix_cli::run`)
- `stop.rs` (C1): `stop_without_token_refused` (401, exit 12, healthz still answers), `stop_wrong_token_refused`, `stop_on_ui_listener_not_found`, `stop_with_token_drains_and_commits` (item created, stop, process exit 0, lock free, commit present in scratch repo), `stop_logs_actor_line` (daemon with `--log-file`, claim-less CLI peer: log holds a line ending exactly `pernixd: stop requested by human (cli-human)`; System status and `DaemonInfo` JSON unchanged by the stop request).
- `instance.rs` (R8): second start exit 0 + log line with pid, no second socket; SIGKILL holder → next start binds; two data dirs side by side.
- `logs.rs` (R9): `--log-file` gets timestamped stderr lines; panic (env `PERNIXD_TEST_PANIC` read only under `cfg(debug_assertions)`; test `#[cfg(debug_assertions)]`, skipped in release runs) lands in file; rotation; no token in log after a session mint.
- `subsystem.rs` (R10.3): first line of `src/main.rs` is the `windows_subsystem` attribute.
- `svc_install.rs` (R4, C3, C4): fresh install via fake (fake start spawns scratch `pernixd`), identity reported, record written; upgrade replaces bytes and boot; no-op; `rollback_start_restores_running_old` (`<fake>/faults` `start-noop`); lock busy exit 75; version probe mismatch exit 2; `file_modes` (plist/unit 0644, record/xml/lock/log 0600, dirs 0700, binaries 0755).
- `svc_ops.rs` (R6, R7, Q2): `daemon_stop_disables_before_stop_request` (`pernix_cli::run(["daemon","stop"])` against a fake-started scratch daemon: fake `disable` line records the scratch daemon still answering identity, `<data>/logs/pernixd.log` then holds `stop requested`, record `enabled=false`, process exited 0; a later fake `start` without `pernix daemon start` refuses while disabled), stop persists (fake `enabled=false` after simulated relogin = fake `start` refuses while disabled), start re-enables, restart, fallback manager stop when graceful hangs (stop route ignored via `<fake>/faults`), kill through `kill_proven` when graceful and manager stop both hang (`<fake>/faults`), kill refused after the test rewrites `run/pernixd.pid` `start` (daemon stays up, exit 5); no lost write; status up/down/not installed, `--json` decodes, one fake `query` call.
- `svc_uninstall.rs` (R5, C2): full uninstall leaves no plist/unit/xml/record/lock/log/binaries in scratch; partial leftovers; `--purge`; each refusal; repo dir from `<data>/repos` untouched (byte and mtime).
- `svc_cli.rs` (R11): unreachable hint per record state; protocol mismatch with matching record → one restart then success; mismatching record → exit 4; lock busy during restart → 75.
- `system.rs` (R12): `startsAtLogin` from record; `--service` mismatch logs once; P5 `sync.rs` assertion updated from `null` to record-less `null`.

### CLI (`pernix-cli/tests`)
- `parity.rs`: new forms; `ROUTES.len() == 22`; `POST /api/daemon/stop` covered by the `daemon stop` svc row; `daemon_verbs_are_svc_forms`: every `daemon *` row has `svc = true`, and `build::plan` on each `Daemon` verb returns `internal` (no plain-route dispatch).
- `pernix-svc/src/stop.rs` unit `disable_before_request_stop`: `FakeManager` and `FakeDaemon` append to one shared event list; `stop` yields exactly `[lock, disable, record enabled=false, identity, request_stop, gone]`; with graceful hang: `… request_stop, stop, identity, kill`.
- `svc_tripwire.rs` (C5).
- `transport.rs`: unreachable line now ends with next command.

### Gate runs (R13.3)
tasks.md (later): files disjoint per task; every gate run has a hard timeout. Each gate command wrapped `perl -e 'alarm shift; exec @ARGV' <s> …` (macOS has no `timeout`): `cargo test` 1500 s, `cargo clippy` 900 s, each CI step as its job's `timeout-minutes`, container runs `timeout 1800`. In-test bounds above.

## Manual test plan (R14, C6, record-only)

Closeout copies these as `docs/test-cases/product/MT-SVC-1..11-*.md` (MT-PEER-1 format), each marked **human only, never run by an agent**. Build once: `PERNIX_LIVE_SVC=1 cargo build --release -p pernix-cli -p pernix-daemon` (`export PATH="$HOME/.cargo/bin:$PATH"`). `P=target/release/pernix`.

| Id | Steps (exact) | Expected | Undo |
|---|---|---|---|
| MT-SVC-1 install (macOS) | `$P daemon install --from target/release` | lines `binaries: installed 0.0.1 to $HOME/.local/bin`, `definition: written $HOME/Library/LaunchAgents/io.github.pernix-labs.pernixd.plist`, `registration: launchd loaded, enabled`, `daemon: running pid <n>`; `launchctl print gui/$(id -u)/io.github.pernix-labs.pernixd \| grep -E 'state =\|pid ='` → `state = running`; exactly one Background Items notice naming pernixd | `$HOME/.local/bin/pernix daemon uninstall` |
| MT-SVC-2 status | `$HOME/.local/bin/pernix daemon status` | 4 lines as Status, exit 0; `pernix system` shows `Starts at login: Yes · launchd` | none |
| MT-SVC-3 crash restart | `kill -9 $(pgrep -x pernixd)`; wait 70 s; `pernix daemon status` | new pid, exit 0; `tail -3 ~/.pernix/logs/pernixd.log` shows start lines | none |
| MT-SVC-4 upgrade, no notice | `touch crates/pernix-daemon/src/main.rs && PERNIX_LIVE_SVC=1 cargo build --release -p pernix-cli -p pernix-daemon && $P daemon install --from target/release` | `binaries: replaced`, `definition: unchanged`, new boot; no new Background Items notice; `ls $HOME/.local/bin/pernixd.old` → no such file | `pernix daemon uninstall`, then MT-SVC-1 |
| MT-SVC-5 stop persists | `pernix daemon stop`; log out, log in; `pernix daemon status` | stop: `stopped (disabled)`; after login: exit 3, `next: pernix daemon start`; `launchctl print-disabled gui/$(id -u) \| grep pernixd` → `=> disabled` | `pernix daemon start` → `running pid <n>` |
| MT-SVC-6 push under launchd | `pernix system` (pick a repo row in state `in-sync`; note its project `<P>` and repo `<R>`); `pernix item create --type one-off --title "svc push check" --project <P> --repo <R>`; wait 70 s; `pernix system` | repo row `in-sync`, last push now; no keychain or credential dialog appeared | `pernix item move <id> --to abandoned --reason "svc push check"` (item stays in history; K8) |
| MT-SVC-7 MT-PEER-1 | run `docs/test-cases/product/MT-PEER-1-human-terminal-cli.md` against the service daemon | `verdict: Outside` | none |
| MT-SVC-8 uninstall | `pernix daemon uninstall`; `ls $HOME/Library/LaunchAgents \| grep pernix`; `launchctl print gui/$(id -u)/io.github.pernix-labs.pernixd`; `ls $HOME/.local/bin/pernix*`; `ls ~/.pernix` | empty; `Could not find service`; no such file; tokens/sessions still there, no `logs`, `run`, `service.json` | MT-SVC-1 |
| MT-SVC-9 Windows PC (human-owned list) | PowerShell: `.\pernix.exe daemon install --from .`; `schtasks /Query /TN \Pernix\pernixd /V /FO LIST`; Task Manager: no console window; `taskkill /F /IM pernixd.exe`; wait 70 s; `.\pernix.exe daemon status` | task `Ready`/`Running`, triggers PT1M; no window; new pid within 60 s | `pernix daemon uninstall`; manual: `schtasks /Delete /TN \Pernix\pernixd /F` |
| MT-SVC-11 Windows uninstall self-delete | PowerShell: `& "$env:LOCALAPPDATA\Pernix\bin\pernix.exe" daemon uninstall`; wait 10 s; `Test-Path "$env:LOCALAPPDATA\Pernix\bin\pernix.exe.old"`; `Test-Path "$env:LOCALAPPDATA\Pernix\bin"` | uninstall exit 0, no console window flashes; both `Test-Path` print `False` | nothing to undo; reinstall with MT-SVC-9. If `True`: `Remove-Item "$env:LOCALAPPDATA\Pernix" -Recurse` |
| MT-SVC-10 Linux | `$P daemon install --from target/release`; `systemctl --user status pernixd` | `active (running)` | `pernix daemon uninstall`; manual: `systemctl --user disable --now pernixd; rm ~/.config/systemd/user/pernixd.service; systemctl --user daemon-reload` |

Manual undo for MT-SVC-1 if `pernix` is broken: `launchctl bootout gui/$(id -u)/io.github.pernix-labs.pernixd; rm $HOME/Library/LaunchAgents/io.github.pernix-labs.pernixd.plist $HOME/.local/bin/pernix $HOME/.local/bin/pernixd`.

## Dependencies

- `pernix-svc`: `serde`, `serde_json` (workspace); `[target.'cfg(unix)'] libc`; `[target.'cfg(windows)'] windows-sys`. P1 crate table row unchanged (L0, may spawn).
- `windows-sys` workspace features += `Win32_System_Console` (`SetStdHandle`) (pin row reason: P8 logger). Others already present.
- `pernix-daemon` `[dev-dependencies]` += `pernix-cli` (lib, DS12), `pernix-svc` already normal.
- No new crate in `Cargo.lock`.

## Protocol

`PROTOCOL` 1 → 2 (DS11). Stop route additive. `cargo xtask gen-ts` regenerates `web/src/api/DaemonInfo.ts`, adds `StartsAtLogin.ts`, `ServiceManager.ts`; P5 drift test passes.

## Amendments to merged contracts (record-only)

- P5: `DataDir::from_home` removed (DS10); `Opts.starts_at_login`; `ROUTES` 21 → 22; `PROTOCOL` 2.
- P6: `Local::Locked = 75` row in R15; `daemon` group forms; `Form.svc` field (svc-dispatched rows carry the route they reach as one step); `Env` fields; unreachable line suffix; `conn::data_dir` delegates to `pernix-svc` (equality test now against `pernix_svc::paths::data_dir`).
- R1.3 wording ("`DataDir::from_home` SHALL call"): met by deletion, single source in `pernix-svc` (DS10).
- R4.2 (DQ1 = a): stale rules reduce to OS-lock release on holder death; a live holder is never stolen, whatever its age (drops D5's 30-min rule); busy message names pid, command, age.
- R5.1 Windows wording ("delete at next run of any pernix"): delayed delete via detached `cmd.exe` built from the path-table bin dir + next install (DQ2 = a).
- R6.2 "kill a pid only after an identity check": identity = start time + exe path + boot against `run/pernixd.pid` (DS13).
- CI `build.yml`: one compile-only live clippy step.

## Risks

- **RK1** Windows behaviour (GUI exe under Task Scheduler, `SetStdHandle` + std stderr, UTF-16 XML, rename of running exe, detached delete) is cross-clippy only; MT-SVC-9 is the evidence.
- **RK2** launchd `bootstrap` error codes vary by macOS version; real impl treats "already loaded" on bootstrap as success only after `print` confirms loaded. Unverified until MT-SVC-1.
- **RK3** Background Items notice may arrive at first upgrade instead of install (orca-dashboard M5/M5r).
- **RK4** A developer `cargo build` without `PERNIX_LIVE_SVC=1` cannot install; message names the variable.
- **RK5 (known limit)** Windows uninstall self-delete (`selfdel.rs`) not executed on a real Windows machine; text-tested only; MT-SVC-11 is the evidence.
- **RK6 (open product question for the human)** DS4: any authenticated CLI actor, agents included, may stop the daemon. Only the log line records who. Waits for the human's answer; no field, history or UI until then.
- **RK7** unix kill race: if the proven pid exits and is reused between the DS13 check and `kill(2)` (microseconds), the new process gets SIGKILL. Windows has no such window (check and terminate use one handle).

## Open questions

1. [x] **Ruling DQ1 = a (foreman msg_8d17a96d6a5b): never steal a live OS lock; busy message names pid, command, age; R4.2 amended.** **DQ1. Install lock staleness (R4.2).** R4.2 cites orca-dashboard D5 stale rules (dead pid, older than 30 min, empty and older than 5 s). DS8 uses an OS lock: dead holder and empty file cannot block, but a live holder older than 30 min is never stolen (an OS lock held by a live process cannot be taken). Options: (a) OS lock, busy message names holder pid, command and age so the human can kill a hung one; (b) port D5 content lock with pid liveness checks (unsafe `kill(pid,0)` / `OpenProcess`, rename-aside races of D5 limits). Recommended: (a).
2. [x] **Ruling DQ2 = a (foreman msg_8d17a96d6a5b): command line from the path-table value only, quoted, never user input, text-tested; not executed on real Windows (RK5, MT-SVC-11).** **DQ2. Windows uninstall of the running `pernix.exe` (R5.1).** Options: (a) rename aside, then detached `cmd.exe /d /c ping -n 3 127.0.0.1 >nul & del` with `CREATE_NO_WINDOW`, next install deletes leftovers; (b) leave `pernix.exe.old` until the next install (one stale file after uninstall). Recommended: (a).

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-17-platform-skeleton` (P1 D2, D4, lint table), `docs/specs/2026-11-21-engine-api` (Daemon, shutdown, `/healthz`, System status), `docs/specs/2026-11-22-cli` (exit table, parity, `conn`), `docs/specs/2026-11-22-watch` (journal file in data dir)
- Architecture: proposal §1.8, §4 P8; research/architecture.md §3, §10, D8, R5; claude-marketplace `docs/architecture/orca-dashboard.md` §3.1-3.3; ADR 0002, 0003 (claude-marketplace)
- Manual cases: `docs/test-cases/product/MT-PEER-1-human-terminal-cli.md`
