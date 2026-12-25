---
status: pending-review
createdAt: 2026-12-25T07:05:00Z
updatedAt: 2026-12-25T07:40:00Z
approvedAt: null
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Expert agents that other agents can consult

**Spec ID:** 2026-12-24-experts
**Requirements:** [requirements.md](./requirements.md) (approved)
**Design:** [design.md](./design.md) (approved, revised 2026-12-25 on foreman rulings 1-4: stop, lost, D3 denials, Orca `Own`)
**Test cases:** [test-cases.md](./test-cases.md) (TC1-TC15)
**Item:** it_5d43fb0b0c

Scope: design split S1 (CLI core, `pernix-agent` with the claude adapter, record, guards, role text, project History lines) and S2 (item Expert chats list and session dialog) only. Nothing of it_ca183094ec, it_6ecb454421, it_1398ec9ec3, it_987ccdc321, it_4dffe2cdb3, it_0554371ed7: no Settings group, prompt box, `expert draft`, assign, Suggested, start-prompt line, Required flag, global experts, `expert copy`, other adapters.

## DAG shape

```
1 ──> 2 ──> 3 ──┐
                ├──> 5 ──> 6 ──> 7
4 ──────────────┘
1 ──> 9
1 ──> 10
8
```

- `Live workers <= 2`.
- Every task `Isolation: worktree`, merged back into the spec branch on done. One PR for the whole Spec, opened by the coordinator. Each task passes its own tests alone.
- Roots 1, 4, 8 run in parallel. After 1: 2, 9, 10 in parallel. 3 after 2. 5 after 3 and 4. Then 6, then 7.
- TC15 (real claude) is QA's by hand. No task runs it.

Owners of files:

| Files | Task |
| --- | --- |
| `crates/pernix-model/**`, `web/src/api/*.ts` | 1 |
| `crates/pernix-rules/src/project.rs`, `crates/pernix-rules/src/consult.rs`, `crates/pernix-rules/src/lib.rs`, `crates/pernix-rules/tests/project.rs`, `crates/pernix-rules/tests/consult.rs` | 2 |
| `crates/pernix-store/**`, `crates/pernix-engine/**` | 3 |
| `crates/pernix-agent/**` | 4 |
| `crates/pernix-api/**`, `crates/pernix-daemon/src/main.rs` | 5 |
| `crates/pernix-cli/**` | 6, then 7 |
| `Cargo.lock` | 4, then 5, then 6, then 7 |
| `src/pernix/**`, `pernix/**`, `crates/pernix-rules/tests/fixtures/render/*.txt` | 8 |
| `web/src/project/History.tsx`, `web/src/project/History.test.tsx` | 9 |
| `web/src/item/ExpertChats.tsx`, `web/src/item/ExpertChats.test.tsx`, `web/src/item/expert-chats.css`, `web/src/item/panels.tsx`, `web/src/item/ItemPage.tsx`, `web/e2e/fake/server.ts`, `web/e2e/fake/fixtures.ts`, `web/e2e/expert-chats.spec.ts`, `web/scripts/size-limits.mjs` | 10 |

### Deviations from design.md

Reviewer: not findings.

- **V1.** `spawn.rs` stays in `pernix-cli`. `pernix-agent` has its own spawn, size guard and `end_agent`. API use of the seam is D13, item it_ca183094ec.
- **V2.** `waited_whole_run` is true only when `ask` itself blocked to the end. `ask` keeps the runner's stdin open while it waits; EOF before the agent ends is a gap. Two `wait` processes always leave a gap, so after `running` the changed-files list is information only (as TC10 step 3 expects).
- **V3.** UI Stop has its own route `POST /api/items/{id}/consultations/{cs}/stop` (both listeners). `pernix expert stop` uses it too.
- **V4.** The pernix skill gets a short Experts section (commands, `Consulted` block, exit codes 40-42) so doc authors know the quote format D5 asks for.
- **V5.** Exit codes: `running` 40, `expert-changed-files` 41, `expert-unavailable` 42.
- **V6.** Test seams: grace from the run request (`grace_ms`, written by `ask` from `PERNIX_TEST_GRACE_MS` in debug builds only) and pernixd's lost check callable directly (`check_lost_now`). Both as test-cases.md Preconditions ask. No user-facing switch.

Naming (test-cases.md): "running line" there means the design's `runner` line plus `agent` line.

## All tasks

### Rules

- Read first: requirements and design sections the task names, the test cases the task names, this whole "All tasks" section, the STANDARDS block of your dispatch.
- Build only what the task says. Task unclear, or code contradicts task or design -> `orca orchestration ask`, never guess. Find code by symbol, line numbers in docs move.
- Write only files in your Files line. Compiler or a failing test names another file -> ask first.
- Scope S1 + S2 only. No limits, no cost or token numbers anywhere (NG8). No UI text that exposes internal switch state.
- Texts: exactly design Appendix B "After" column. Refused actions (ruling 3): list only what the permission setting refused, show nothing when empty, never say or imply that nothing was refused or that outside actions are caught.
- Tests: only those the task names (ruling: no more tests than needed), one test per named test case, steps and expectations as test-cases.md writes them. Never run the real `claude`, `codex`, `opencode`, `agy` or `orca`. Fake agent: **`fake-expert`** (task 4, `crates/pernix-agent/src/bin/fake-expert.rs`, feature `fake`), copied as `claude` (`claude.exe` on Windows) into a test temp dir first on `PATH`. Orca permission reads use `fake-orca`. Scratch HOME and scratch data dirs only. No sleeps, no wall-clock waits, no fixed timeouts in tests: block on release files, process exits and `pernix expert wait`.
- Load: at most 4 jobs (`CARGO_BUILD_JOBS=4`, `--test-threads=4`), everything heavy under `nice -n 15`, one heavy command at a time, vitest and Playwright `--workers=2`. No full workspace suite locally: targeted per-crate tests only, CI runs the rest.
- Every long command: `caffeinate -i -s timeout 1800 nice -n 15 <command>`. `pmset -g batt` per evidence job: below 30 % -> ask. Free disk below 8 GiB -> ask.
- `CARGO_TARGET_DIR` in your own `mktemp -d` scratch dir. Before a gate: `cargo clean -p <member>` for each member it builds. After cleaning `pernix-orca`: `cargo build -p pernix-orca --features fake --bin fake-orca`. After cleaning `pernix-store` or `pernix-cli`: `cargo build -p pernix-store --features fake --bins` and `cargo build -p pernix-cli --bin pernix`. After cleaning `pernix-agent`: `cargo build -p pernix-agent --features fake --bins`. A failure in code you did not touch: clean, rerun once, then report. `export PATH="$HOME/.cargo/bin:$PATH"`.
- Env: explicit `unset CLAUDE_CONFIG_DIR` and `unset ORCA_<NAME>` lines, never zsh pattern expansion. Never connect to the live Orca socket.
- Never touch `~/.pernix`, `~/.claude`, `~/.local/bin`, `~/Library/LaunchAgents`, `~/.gitconfig`, gh auth, SSH keys, human repos, `~/.cache/node/corepack`, `~/Library/Caches`. Never a real service manager (`crates/pernix-svc/tests/tripwire.rs` stays green). Never stop, restart or reconfigure the installed pernixd. `PERNIX_LIVE_SVC=1` binaries only run `--version`. Listeners on loopback ephemeral ports only. No sudo, osascript, security, sfltool, Docker, GUI, desktop or browser extension.
- Write nothing outside your worktree and scratch dir. Wrappers and PATH shims only in your scratch dir, never next to a binary or in a cache; check the target is not a symlink.
- No new dependency, tool or action without asking. Allowed: the internal path dep `pernix-agent` where a task names it, and windows-sys features in `crates/pernix-agent/Cargo.toml`. pnpm only, never npm/npx/package-lock.json.
- Committed text: no real user name, home path, private repo name or token-shaped literal. Test token shapes are built at run time from parts.
- Git: commit on your branch, plain messages, no co-author line. Add files by name. `cargo fmt --all` then `cargo fmt --all --check` before every commit that touches Rust. Generated `web/src/api/*.ts`: at most 8 new files per commit, commit normally; hook trouble -> ask. Branch behind `origin/main`: `git merge origin/main`, never rebase. No push, PR, tag, release, CI rerun.
- Quoted heredocs only (`<<'EOF'`). Scratch removal: `rm -rf <literal printed path>` in its own command, never on a variable or substitution, never chained with a commit or `worker_done`. Delete your target dirs and temp dirs before `worker_done`.
- Models (foreman): clearly defined tasks `claude:claude-haiku-5-5:high`, tasks that need judgement `claude:claude-opus-5-5:medium`. Verifiers `claude-opus-5-5`, medium, all findings in one round, run the task's gate themselves (incl. `cargo fmt --all --check`). A Haiku worker failing verification twice -> replaced by `claude-opus-5-5`, medium.
- Questions only via `orca orchestration ask`. No subagents or helper workers.

### Rust gates

Each its own command:

1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets --locked -- -D warnings`
3. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
4. `cargo test -p <crate> --all-features --locked -- --test-threads=4` for each crate in the task's Gate line.

The other CI clippy lines (`-p pernix-orca` twice, `PERNIX_LIVE_SVC=1 -p pernix-svc`) only if that crate changed: no task changes it.

### Web gates

Setup once per shell, node 22: `export pnpm_config_store_dir=<scratch>/pnpm-store`, `export pnpm_config_cache_dir=<scratch>/pnpm-cache`, `export pnpm_config_verify_deps_before_run=false`. Corepack's pnpm 12.18.0 shim is broken: run its `bin/pnpm.mjs` with node, wrapper only in scratch. `pnpm store path` prints the scratch dir. `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`, one command each: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest for the touched test files with `--maxWorkers=2`, `pnpm run build`, `pnpm run e2e:install` once, then `pnpm run e2e --workers=2 <touched specs>` (headless).

Size (`web/scripts/size-limits.mjs`, foreman ruling): growth inside SLACK needs no edit. Change a line only when the build names that part, or it shrank by more than 1 KB. Never add an import to the entry's static graph or a new entry preload path, never raise a recorded size, without asking the coordinator first with numbers. Never trim a feature for size. Put the `entry` line and changed parts' lines into `worker_done`.

### Requirements to tasks

| Task | Criteria | Test cases |
| --- | --- | --- |
| 1 | R1.1, R1.2, R8.1, R8.2 (types) | none |
| 2 | R1.4, R2.1-R2.3, R3.3, R6.6, D7 | none |
| 3 | R2.4, R8.1, R10.1, R10.3 (project scope) | none |
| 4 | R6.4, R6.5, R6.10, R9.1, R15.1, R15.3, rulings 1, 4 | none (unit and run tests) |
| 5 | R6.9, R6.10, R14.3 (route), ruling 2 | none (unit tests) |
| 6 | R1.1-R1.5, R2.3, R2.4, R3.2, R3.3, R5.2, R5.4, R10.1, R10.4, D9 | TC1 |
| 7 | R6.1-R6.10, R8.1-R8.5, R9.2-R9.6, R14.3, D3, D8, rulings 1-4 | TC2-TC11 |
| 8 | D5, HQ1 role rule, HQ3 foreman steps | none |
| 9 | R2.4, R3.1 | TC12 |
| 10 | R8.2, R11.1, R11.3, R11.4, R14.1, R14.2, R6.10 (Stop button) | TC13, TC14 |

## Tasks

- [ ] 1 Model: expert and consultation types, wire views, TS
  - Files: crates/pernix-model/src/expert.rs, crates/pernix-model/src/consult.rs, crates/pernix-model/src/id.rs, crates/pernix-model/src/project.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-model/tests/ts.rs, web/src/api/ExpertView.ts, web/src/api/ConsultSessionView.ts, web/src/api/ConsultTurnView.ts, web/src/api/ConsultFileView.ts, web/src/api/ConsultState.ts, web/src/api/ProjectEventKind.ts, web/src/api/ProjectEventView.ts, web/src/api/ProjectView.ts, web/src/api/EventKind.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: every type the other tasks share. Read design "Components and interfaces > Model", D4, D6a (4), D11, "Data and wire changes".
  - Steps:
    1. `id.rs`: id kind `ConsultK ConsultId "cs"` beside the others.
    2. `expert.rs`: `ExpertName` (1-60 chars: letters, digits, space, `.`, `-`, `_`; case-insensitive compare), `ExpertDef { name, description /* ≤ 200 chars */, persona, agent: RoleAgent, reason: Option<Box<str>> }`, `pub const EXPERT_AGENTS: [&str; 1] = ["claude"]`, `QUESTION_MAX = 1 << 20`, `ANSWER_MAX = 1 << 20`.
    3. `project.rs`: `ProjectOp::Expert { expert: Option<ProjectEventId>, def: Option<ExpertDef> }` (None = add, Some + def = edit, Some + None = remove).
    4. `consult.rs`: `ConsultLine`, one JSON object per line, variants exactly as design Model: `Started { id, turn: u8, at, by: Actor, expert: ProjectEventId, rev: ProjectEventId, name, agent: RoleAgent, q, files: [{name, bytes, sha256}], git: {head, dirty_hash}, allow_changes: bool }`, `Runner { id, turn, machine, boot, pid: u32, start: u64 }`, `Agent { id, turn, pid: u32, start: u64 }`, `Stop { id, turn, at, by: Actor }`, `Ended { id, turn, at, outcome: Answered { a, cut } | Failed { reason: Stopped | SignIn | AgentError { message } | Lost }, ms, denials: [Box<str>], changed_while_working: [Box<str>], waited_whole_run: bool, hsid: Option<{machine, id}> }`. S1 has project experts only, so `expert` is a project event id.
    5. `wire.rs`: `ProjectEventKind` gains `expert-added`, `expert-edited`, `expert-removed`; `ProjectEventView` optional `expert` (name, description, persona, agent unit, reason). `ProjectView` gains `experts: Vec<ExpertView>` (`ExpertView { id, name, description, persona, agent, model, effort, by: ActorView, at, reason }`). `EventKind` gains `consultation`. `ConsultState` = `running | stopping | answered | failed`. `ConsultSessionView { id, expert, asker: ActorView, turns }`, `ConsultTurnView { turn, at, by: ActorView, model, q, files: [ConsultFileView {name, bytes}], state, answer?, cut, endedAt?, reason?: "stopped" | "sign-in" | "agent-error" | "lost", message?, stoppedBy?: ActorView, denials, changedWhileWorking }`. No cost, token or limit field. Serde naming as neighbours.
    6. Generate TS with the repo's `write_ts` xtask. Commit the new `web/src/api/*.ts` (≤ 8 new files per commit).
  - Tests: `wire_roundtrip.rs`: one round trip of `ProjectOp::Expert` (add, edit, remove) and one per `ConsultLine` variant. `ExpertName` accept and refuse cases as a unit test in `expert.rs`.
  - Gate: Rust gates, crate `pernix-model`. `pnpm run typecheck` in `web/`.

- [ ] 2 Rules: expert fold and checks, consultation checks and turn state
  - Deps: 1
  - Files: crates/pernix-rules/src/project.rs, crates/pernix-rules/src/consult.rs, crates/pernix-rules/src/lib.rs, crates/pernix-rules/tests/project.rs, crates/pernix-rules/tests/consult.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: pure rules for experts and turns. Read design "Components and interfaces > Rules", D6a, D7, D11, "Error handling".
  - Steps:
    1. `project::fold` over `events.jsonl` + `experts.jsonl` lines: live experts, last event per entity by `(at, id)`. Two live experts with one name (two machines): both live, lookup by name returns `Ambiguous`.
    2. `project::check` for `ProjectOp::Expert`: human or foreman only (others refused, Appendix B "Only the human or the foreman can change experts. Ask the foreman."), name unique per project case-insensitive on add and rename, agent in `EXPERT_AGENTS`, description ≤ 200 chars, edit and remove need a live expert.
    3. `consult::check(line, item, lines, experts)`: item not sealed. `Started`: expert live, turn = last turn + 1, previous turn ended, question ≤ `QUESTION_MAX`. `Runner`, `Agent`, `Stop`, `Ended`: an open `Started` of that turn, at most one each of `Runner`, `Agent` and `Ended` per turn. `Stop`: by the turn's asker, the foreman or the human only. `Ended` accepted after the expert was removed.
    4. `consult::turn_state(turn lines) -> (ConsultState, reason)`, recorded lines only (D6a (4)): `Ended` -> answered or failed; open with a `Stop` line -> stopping; open -> running. Never derives lost, no process facts.
  - Tests: `tests/project.rs`: fold add/edit/remove, unique name case-insensitive, who may write. `tests/consult.rs`: line order, sealed, removed expert (new `Started` refused, `Ended` accepted), stop actor, `turn_state` table.
  - Gate: Rust gates, crate `pernix-rules`.

- [ ] 3 Store and engine: experts.jsonl, consultations.jsonl, views, history, events
  - Deps: 2
  - Files: crates/pernix-store/src/layout.rs, crates/pernix-store/src/project.rs, crates/pernix-store/src/item_io.rs, crates/pernix-store/src/lines.rs, crates/pernix-store/tests/project.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/consult.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/tests/project.rs, crates/pernix-engine/tests/consult.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: persist and serve experts and turns. Read design D4, D10, D11, "Code reuse" (project store, item journal files), "Data and wire changes", `docs/architecture/project-store.md`.
  - Steps:
    1. Store: `<login>/project/experts.jsonl` with the line shape, line-union merge, repair and fan-out of `events.jsonl`. `items/<id>/consultations.jsonl` append-only, same journal path as `notes.jsonl`. Sealed items write nothing. `events.jsonl` reading unchanged (D10).
    2. Engine project: apply `ProjectOp::Expert` through `pernix_rules::project::check`, fold into `ProjectView.experts`, history lines `expert-added|edited|removed` with `expert` filled. Lookup by name for the CLI (`Ambiguous` passes through).
    3. Engine consult (`consult.rs`): `append(item, line, actor)` through `pernix_rules::consult::check`; a `Started` without id gets a new `cs_` id and the next turn. Emits item event `consultation` to the web streams only: no `pernix watch` line, no doorbell, no item history line (a question writes four or five lines, each would wake the foreman and every watching agent). `sessions(item) -> Vec<ConsultSessionView>` via `turn_state`, oldest first. `open_turns(machine) -> Vec<OpenTurn>` (item, id, turn, `Runner`, optional `Agent`, has `Stop`) for task 5.
  - Tests: `pernix-store/tests/project.rs`: experts.jsonl round trip and line-union merge. `pernix-engine/tests/project.rs`: add, edit, remove show in view and history. `pernix-engine/tests/consult.rs`: lines persist across a core reopen and `sessions` shows each state; one `consultation` event per append on the web stream, and one assertion that a subscribed watcher gets nothing; `open_turns` lists only open turns of the given machine.
  - Gate: Rust gates, crates `pernix-store`, `pernix-engine`.

- [ ] 4 New crate pernix-agent: adapter seam, claude adapter, spawn, end_agent, process facts, fake-expert
  - Files: crates/pernix-agent/Cargo.toml, crates/pernix-agent/src/lib.rs, crates/pernix-agent/src/claude.rs, crates/pernix-agent/src/run.rs, crates/pernix-agent/src/end.rs, crates/pernix-agent/src/proc.rs, crates/pernix-agent/src/bin/fake-expert.rs, crates/pernix-agent/tests/run.rs, Cargo.lock
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: the D2 seam and everything OS-specific about running and ending an expert agent. Read design D2, D3 ("Permission mode", "Prompts", "Persona"), D6a (2) `end_agent`, D6a (4) start times and boot id, D9, "Agent adapters", Appendix A.3 claude, A.4, test-cases.md Preconditions "Fake agent".
  - Steps:
    1. Crate: deps `pernix-model`, `pernix-orca` (`Permission`), `serde`, `serde_json`, `libc` (unix), `windows-sys` (windows: workspace features plus `Win32_System_JobObjects` in this crate's Cargo.toml). Feature `fake` builds bin `fake-expert` (`required-features`), dev-dep on itself with `fake`, as `pernix-store` does.
    2. `trait ExpertAgent { fn command(&self, req: &RunReq) -> Cmd; fn parse(&self, out: &Output) -> Result<RunOut, RunErr>; fn resume(&self, hsid: &str) -> Option<Vec<OsString>>; fn permission_args(&self, p: Option<Permission>) -> Vec<&'static str>; }`, `fn adapter(name) -> Option<&'static dyn ExpertAgent>`: one per name in `EXPERT_AGENTS`.
    3. `Claude`: `claude -p --model <m> --effort <e> --output-format json --append-system-prompt-file <tmp>/persona.txt --permission-prompts none <permission args>`, prompt on stdin, cwd = asker's worktree, no `--tools`, no `--safe-mode`. Permission args as `crates/pernix-cli/src/role.rs` launch map: `None | Auto` -> `--permission-mode auto`, `Ask` -> `--permission-mode default`, `AcceptEdits` -> `--permission-mode acceptEdits`, `FullAccess` -> `--dangerously-skip-permissions`, `Own` -> no flag (ruling 4). Resume `--resume <hsid>`. Parse: exit code, `is_error`, `result`, `session_id`, `duration_ms`, `permission_denials[].tool_name` + command. `"Not logged in"` -> `SignIn`; `"No conversation found"` on stderr -> `ResumeFailed` (caller replays); other error -> `AgentError { message }`. Other keys ignored.
    4. `run.rs`: `RunReq { cwd, persona, prompt, model, effort, permission, resume, env, grace: Duration /* 10 s default */ }`. Spawn: persona file in a private temp dir, Unix: agent as leader of its own process group; Windows: agent in a Job Object with kill-on-close. Stdout capped at `ANSWER_MAX` + 1. Returns `Running { child, pid, start }`.
    5. `end.rs` `end_agent(pid, start, grace)` exactly D6a (2): Unix SIGTERM to the agent's group; if the same pid with the same start time is still there after `grace`, list its child processes first (Linux `/proc/*/stat` ppid, macOS `proc_listchildpids`), then SIGKILL the agent's group and each child's process group. Windows: `TerminateJobObject`, at once. Never signal a pid whose start time differs. Waiting for the grace polls process facts, no sleep in tests (grace 0).
    6. `proc.rs`: `start_of(pid) -> Option<u64>` (macOS `proc_pidinfo` `pbi_start_tvsec`/`pbi_start_tvusec`, Linux `/proc/<pid>/stat` field 22, Windows `GetProcessTimes` creation; leverage `crates/pernix-api/src/peer/{macos,linux,windows}.rs`, copy, do not depend on `pernix-api`), `alive(pid, start) -> bool`, `boot_id()` (macOS `kern.bootsessionuuid`, Linux `/proc/sys/kernel/random/boot_id`, Windows last boot time).
    7. `fake-expert`: persona `claude` from `argv[0]` stem. Logs per run to `calls.jsonl` beside the exe: argv, cwd, env, stdin, own pid, tool-shell pid. Mode from `fake-expert.mode` beside the exe, modes exactly test-cases.md Preconditions: `answer`, `deny`, `outside`, `signed-out`, `error`, `edit`, `block`, `stubborn`. Sessions: issues a `session_id` per run and keeps a session record file beside the exe; `--resume <id>` with no record -> exit 1, stderr "No conversation found with session ID: <id>", empty stdout. `block`/`stubborn`: start a child tool shell (itself with `FAKE_EXPERT_CHILD=1`) in its own session, then wait for the release file `fake-expert.release`; on TERM `block` ends the child and exits 143 with empty stdout and stderr, `stubborn` ignores TERM. No clock waits, no network.
  - Tests: unit: `permission_args` for the six choices; parse of success, sign-in, denials, resume failure, exit 143 with empty stdout. `tests/run.rs` with `fake-expert`: one `answer` run; Unix: `end_agent` on `block` -> exit 143, agent and tool shell gone; `end_agent` with grace 0 on `stubborn` -> agent group and tool-shell group gone; a pid with another start time gets no signal. Windows paths build and run on CI only.
  - Gate: Rust gates, crate `pernix-agent`.

- [ ] 5 API routes and pernixd lost check
  - Deps: 3, 4
  - Files: crates/pernix-api/Cargo.toml, crates/pernix-api/src/routes.rs, crates/pernix-api/src/project.rs, crates/pernix-api/src/consult.rs, crates/pernix-api/src/reap.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/errors.rs, crates/pernix-daemon/src/main.rs, Cargo.lock
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: HTTP for experts and turns, and D6a (4): pernixd is the only process that ends a left-over agent and writes `failed: lost`. Read design "Components and interfaces > API", D6a (2), D6a (4), D7, D11, "Error handling" rows "Run hangs" and "Runner dies", V3, V6.
  - Steps:
    1. `POST /api/project/commands` gains `add-expert`, `edit-expert`, `rm-expert` (human and foreman, through engine). `GET /api/project` returns `experts`.
    2. `GET /api/items/{id}/consultations` (both listeners): `sessions(item)`. Read only: never signals, never derives lost.
    3. `POST /api/items/{id}/consultations` (CLI listener, `Idempotency-Key`): one `ConsultLine` (`Started`, `Runner`, `Agent`, `Ended`); returns `{id, turn}`. The `consultation` event it causes goes to the web streams only: no watch line, no doorbell, no item history line.
    4. `POST /api/items/{id}/consultations/{cs}/stop` (both listeners, body `{turn}`): `Stop` line; the turn's asker, the foreman and the human session only.
    5. `reap.rs` behind `trait Procs { alive(pid, start), end_agent(pid, start, grace) }` (real impl `pernix-agent`): at pernixd start and every 10 s while `open_turns(this machine)` is non-empty, per open turn with a `Runner` line: another boot id -> `Ended failed: lost` at once, no signal; runner alive (pid, start, boot) -> nothing; runner gone and `Agent` alive -> `end_agent`, then `Ended failed: lost` once the agent is gone (`failed: stopped` when a `Stop` line exists); runner gone and no `Agent` line or agent gone -> that `Ended` at once. The 10 s period only paces checks; death is found by process facts. Public `check_lost_now(&App)` for tests (V6). Started where pernixd starts its other loops.
    6. Route table entries `On::Cli` / `On::Both`. Parity forms in `pernix-cli` come in task 6: do not run `pernix-cli` tests here.
  - Tests: route tests: post and get a turn, stop allowed for the asker and refused for another agent, `add-expert` refused for a non-foreman agent. `reap.rs` unit tests with a fake `Procs`, one per branch of step 5 (TC6 expectations 4-7, 9).
  - Gate: Rust gates, crates `pernix-api`, `pernix-daemon` (after the fake builds of the Rules).

- [ ] 6 CLI: expert add, edit, rm, list, show and the expert-run guard
  - Deps: 5
  - Files: crates/pernix-cli/Cargo.toml, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/http.rs, crates/pernix-cli/src/exit.rs, crates/pernix-cli/src/lib.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/parity.rs, Cargo.lock
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: define experts from the CLI (F8) and refuse board writes from inside an expert. Read design "CLI", D7, D9, D12, D14, Appendix B "CLI: `pernix expert list`", "CLI: error lines", "CLI: help lines", test-cases.md Preconditions "CLI" and TC1, TC8 step 1.
  - Steps:
    1. `pernix expert add <name> --about <text> (--persona <text> | --persona-file <path|->) [--agent claude] [--model <m>] [--effort <e>] [--reason <text>] [--project <key>]`, `edit <name> [same flags]`, `rm <name> [--reason]`, `show <name> [--json]`, `list [--item <id>] [--json]`. No `--global`, no `draft`. Default unit `claude`, `opus`, medium (D12). Help lines from Appendix B.
    2. `add` and `edit` refuse an agent without a `pernix_agent::adapter` and an agent not on `PATH` (Appendix B "Agent not installed").
    3. `list` text exactly D14 with Appendix B After texts: header, `Others:`, can't-run marker from a `PATH` check, empty text. No `Assigned:` group in this spec (no assignments yet). `show` names both on an `Ambiguous` name.
    4. `exit.rs`: `Expert::Running = 40`, `Expert::ChangedFiles = 41`, `Expert::Unavailable = 42` (used by task 7), in help text like the other command codes.
    5. Guard (D9): with `PERNIX_EXPERT_RUN` set, every write request and `expert ask` refused before any request, Appendix B texts. Read commands work. One check where the request method is known.
    6. Parity: forms for every new route of task 5 and every new clap leaf; `tests/parity.rs` green.
  - Tests: `tests/expert.rs`: TC1; TC8 step 1 for the write and read parts (the nested ask part comes in task 7). `tests/parity.rs` updated, no new parity test.
  - Gate: Rust gates, crate `pernix-cli` (`--lib --test expert --test parity`).

- [ ] 7 CLI: ask, wait, stop, log, verify and the detached runner
  - Deps: 6
  - Files: crates/pernix-cli/Cargo.toml, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/expert_run.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/lib.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/expert_ask.rs, crates/pernix-cli/tests/parity.rs, Cargo.lock
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: consult an expert end to end through `pernix-agent`. Read design Overview, D3, D5, D6, D6a, D8, D9, D11, "CLI", "Quote and verify", "Error handling", "Integration tests", Appendix B CLI sections, V2, V3, V6, test-cases.md Preconditions "CLI" and TC2-TC11. "running line" in test-cases.md = `runner` line plus `agent` line.
  - Steps:
    1. `ask <name> --item <id> [--session cs_<id>] [--file <path>]... [--allow-changes] [--wait <s>] (<question> | -)`. Checks before any record (Appendix B texts): expert live and not ambiguous, adapter known, agent on `PATH`, `PERNIX_EXPERT_RUN` unset, cwd inside a worktree of the item's repo, `--file` slip guard and token-shape guard (D8), question ≤ 1 MB, `--session` exists on this item, item not sealed.
    2. `ask` flow: read Orca permission (`pernix_orca::agent_permission`, None when unreachable) -> POST `Started` -> spawn hidden `pernix expert run-turn` detached (`setsid` / `DETACHED_PROCESS`) with stdin piped, write one request line `{item, id, turn, permission, grace_ms}` and keep stdin open while waiting (V2) -> poll GET turn each 1 s up to `--wait` (default 100) -> print the answer JSON of design "CLI" or `running` JSON plus the Appendix B stderr line, exit 40. `ask` and `wait` exit on SIGHUP, closed stdout or parent gone (checked each second); the runner goes on.
    3. Runner (`expert_run.rs`): POST `Runner` line (machine, `boot_id()`, own pid and start) before the agent starts. Env = caller env minus `ORCA_*`, `PERNIX_*`, `CLAUDECODE`, `CLAUDE_CODE_ENTRYPOINT`, `CLAUDE_CODE_SSE_PORT`, plus `PERNIX_EXPERT_RUN=cs_<id>#<n>`. Prompt: D5 frame text, item id, "Read these first: <path> (<bytes>, sha256 <hash>)" per file, "You may change files for this question" with `--allow-changes`, replayed earlier turns when not resuming. Git status v2 + sha256 of dirty and untracked files before and after -> `changed_while_working`. Spawn via `pernix-agent`, POST `Agent` line right after. Every 2 s GET turn: `Stop` line -> own stop flag, `end_agent`, `Ended failed: stopped` from that flag. Agent exit -> parse -> POST `Ended` (`waited_whole_run` = no stdin EOF before the end). `ResumeFailed` -> rerun once as replay. Resume only when the hint's machine is this one and the expert rev is unchanged.
    4. `wait cs_<id> --turn <n> [--wait <s>]`, `stop cs_<id>` (V3 route, latest open turn), `log --item <id> [--session cs_<id>] [--json]` (messages only), `verify --item <id> <file.md>` (design "Quote and verify", Appendix B verify lines, non-zero unless all verified). None of them signals a process.
    5. Exit 41 only when files changed, no `--allow-changes`, and `waited_whole_run`. Exit 42 for missing agent (no record), sign-in, stopped, agent error, lost (turn recorded as failed). Refused-action stderr line only when the list is non-empty.
    6. `grace_ms` = `PERNIX_TEST_GRACE_MS` in debug builds, else 10000 (V6). Parity: `run-turn` hidden leaf with a form or the parity test's exemption; unsure -> ask.
  - Tests: `tests/expert_ask.rs` with `fake-expert` as `claude`, one test per TC2, TC3, TC4, TC5, TC6, TC7, TC8 (steps 1 nested ask, 2-5), TC9, TC10, TC11. TC5 step 5 and TC6 step 8 are Windows CI only: `#[cfg(windows)]`. TC6 calls `pernix_api::reap::check_lost_now` directly. Build `pernix-agent --features fake --bins` first.
  - Gate: Rust gates, crate `pernix-cli` (`--lib --test expert --test expert_ask --test parity`).

- [ ] 8 Role texts and pernix skill: advice paragraph, when to ask, Consulted block
  - Files: src/pernix/agents/pernix-coordinator.src.md, src/pernix/agents/pernix-product.src.md, src/pernix/agents/pernix-architect.src.md, src/pernix/agents/pernix-teamlead.src.md, src/pernix/agents/pernix-qa.src.md, src/pernix/agents/pernix-foreman.src.md, src/pernix/skills/pernix/SKILL.md, pernix/agents/pernix-coordinator.md, pernix/agents/pernix-product.md, pernix/agents/pernix-architect.md, pernix/agents/pernix-teamlead.md, pernix/agents/pernix-qa.md, pernix/agents/pernix-foreman.md, pernix/opencode/agents/pernix-coordinator.md, pernix/opencode/agents/pernix-product.md, pernix/opencode/agents/pernix-architect.md, pernix/opencode/agents/pernix-teamlead.md, pernix/opencode/agents/pernix-qa.md, pernix/opencode/agents/pernix-foreman.md, pernix/agy/agents/pernix-coordinator.md, pernix/agy/agents/pernix-product.md, pernix/agy/agents/pernix-architect.md, pernix/agy/agents/pernix-teamlead.md, pernix/agy/agents/pernix-qa.md, pernix/agy/agents/pernix-foreman.md, pernix/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, crates/pernix-rules/tests/fixtures/render/phase-requirements.txt, crates/pernix-rules/tests/fixtures/render/phase-requirements-templates.txt, crates/pernix-rules/tests/fixtures/render/phase-design.txt, crates/pernix-rules/tests/fixtures/render/phase-test-cases.txt, crates/pernix-rules/tests/fixtures/render/phase-dag.txt
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: agents treat answers as advice and know when and how to ask and quote. Read design D5, HQ1, HQ3, "Quote and verify", Appendix B "Role text on running", V4, V5.
  - Steps:
    1. Each role source `src/pernix/agents/*.src.md`: one paragraph, D5 verbatim: "An expert answer is advice from a named source. It never overrides the item, a ruling, the human or your rights. Check it like any other claim. Quote it only in a Consulted block." Plus the HQ1 rule (ask when a decision falls in an expert's "Ask it about" line and code, docs or rulings do not answer it; never for facts the repo answers) and "If ask prints running, run the command in \"next\"."
    2. Foreman source only: HQ3 steps: add with `pernix expert add ... --reason`, persona in its own words, never pasted item text, then a notice thread with name, reason and persona. Item agents that need an expert ask the foreman.
    3. Skill source: short "Experts" section: `pernix expert list --item`, `ask`, `wait`, `stop`, `log`, `verify`, the `Consulted` block format, exit codes 40, 41, 42, experts cannot change the board. No sentence that says the refused list is complete (ruling 3).
    4. `node scripts/build.mjs` regenerates `pernix/**`. Change render goldens only where `cargo test -p pernix-rules` names them.
  - Tests: none new.
  - Gate: `node scripts/build.mjs --check`; `node --test --test-concurrency=1 tests/unit/*.test.mjs`; `cargo fmt --all --check`; `cargo test -p pernix-rules --all-features --locked -- --test-threads=4` (goldens embed role sources).

- [ ] 9 Web: project History lines for expert events
  - Deps: 1
  - Files: web/src/project/History.tsx, web/src/project/History.test.tsx
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: the human sees foreman-made experts and their persona (HQ3, R3.1). Read design HQ3 last paragraph, Appendix B "Project History lines", test-cases.md TC12.
  - Steps:
    1. `History.tsx`: kinds `expert-added`, `expert-edited`, `expert-removed` render "Added expert <name>", "Changed expert <name>", "Removed expert <name>" with actor and time, the reason when given, and the persona in a details block for added and edited, in the card's existing line look.
  - Tests: `History.test.tsx`: TC12 as one vitest (three kinds, reason, persona in details). axe of the History card is covered by the existing project axe run, no new e2e.
  - Gate: Web gates without build and e2e: typecheck, lint, vitest for `History.test.tsx`.

- [ ] 10 Web: item Expert chats list and session dialog
  - Deps: 1
  - Files: web/src/item/ExpertChats.tsx, web/src/item/ExpertChats.test.tsx, web/src/item/expert-chats.css, web/src/item/panels.tsx, web/src/item/ItemPage.tsx, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/expert-chats.spec.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: read consultations on the item, desktop and phone, and stop an open turn (S2). Read requirements R11, R14, design "Web" S2, Screens 5 and 6, Appendix B "Screen 5", V3, test-cases.md Preconditions "Web", TC13, TC14.
  - Steps:
    1. `ExpertChats.tsx` as lazy part `ExpertChats` in `panels.tsx`, mounted in `ItemPage.tsx` in the main column after the attachments panel, desktop and phone, as the other lazy `Panel`s. No new entry import.
    2. Data: `GET /api/items/{id}/consultations` (`ConsultSessionView[]`), refetch on `subscribe(fn, ["consultation"])` of `web/src/live.ts`.
    3. List "Expert chats": one row per session, whole row is the control, chevron at the end, app hover and focus look. Lines per Appendix B and TC13. No ids in rows. Empty state text. Note: the empty text shows on every item without a chat, as designed; keep it.
    4. Dialog (sheet on phone, the app's `Dialog`): title expert name, no subtitle, no Close button (X, Escape, click outside; focus back on the row). Per turn: asker header, question with "Files to read: <name> (<size>)", expert header with model, answer. "Answering…" / "Stopping…" under the expert while open. Pernix line only with something to say (files changed, refused actions, cut answer, failure texts of Appendix B). Refused line only when the list is non-empty (ruling 3). Copy id -> "Copied". Footer with Stop only while a turn is open: `POST /api/items/{id}/consultations/{cs}/stop {turn}`. No tool calls, thinking, cost or tokens.
    5. e2e fake server: the two routes, fixture item `it_x` with sessions S-a, S-b, S-c exactly as test-cases.md Preconditions "Web", and a way to stream `ended` lines as TC14 needs.
    6. Size: a new lazy part line only if the build names it, per Web gates.
  - Tests: `e2e/expert-chats.spec.ts`: TC13 and TC14, desktop and mobile projects, light and dark, axe as `axe.spec.ts` runs it. `ExpertChats.test.tsx`: one vitest for the row lines of answered, failed and running sessions only.
  - Gate: Web gates (vitest `ExpertChats.test.tsx`; Playwright `--workers=2` for `expert-chats.spec.ts`, `item.spec.ts`, `axe.spec.ts`).

## Changelog

- 2026-12-25: first draft, against design revised on foreman rulings 1-4 and test-cases.md TC1-TC15.
- 2026-12-25: foreman check: `consultation` event to web streams only, no watch line, doorbell or history line (tasks 3, 5, watcher assertion in task 3); task 10 note that the empty text shows on every item without a chat.
