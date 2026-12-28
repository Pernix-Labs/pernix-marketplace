---
status: approved
createdAt: 2026-12-25T10:00:03Z
updatedAt: 2026-12-28T13:18:41Z
approvedAt: 2026-12-25T10:04:02Z
completedAt: 2026-12-25T14:44:46Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Pause agents per project, with a reason

**Spec ID:** 2026-12-25-pause-agents
**Requirements:** [requirements.md](./requirements.md) (approved 2026-12-25T09:44:10Z)
**Design:** [design.md](./design.md) (approved, C1-C11, O2 counting)
**UX:** `design/screens/pause/exports/*.png`, `design/screens/pause/ux-notes.md` (human-approved)
**Item:** it_5e6c8e4d04

## DAG shape

```
1 ──> 2 ──> 3 ──────┐
│     └───> 4 ──> 5 ──> 6 ──> 7 ──> 8      5 deps 3, 4. 8 deps 3, 7
│                       └───> 9            late, beside 7
│
10 ─┐
1 ──> 11 ──> 12 ──> 13 ──> 14      12 deps 1, 10, 11
```

- Live workers <= 2. Pairs that run together: 1 + 10, 2 + 11, 3 + 4, 5 + 12, 6 + 13, 7 + 9, 8 + 14.
- Rust chain 2 -> 4 -> 5 -> 6 -> 7 is serial: every one writes `crates/pernix-engine/src/core.rs`.
- Every task `Isolation: worktree`, merged back into the spec branch on done. One PR for the whole Spec, opened by the coordinator. Each task passes its own gate alone.
- Code starts only after this tasks.md is approved.
- QA cases (test-cases.md) run headless on the built web app with the e2e fake server, on states task 14 prepares.
- Real-Orca checks (test-cases.md post-release checks: M1 at a permission prompt, M2, M3) are post-release checks, as in it_5d43fb0b0c: a second pernixd cannot run beside the installed one (store lock). No task runs them.

## Merge of origin/main (it_1b0f50922e, it_5d43fb0b0c)

- Those items change `crates/pernix-model/src/wire.rs`, flags, the skills and role texts at the same time as this Spec.
- Tasks 1, 7 and 9 start with `git merge origin/main` (never rebase). Conflict in a file outside the task's Files line, or one you cannot resolve with both sides kept -> ask.
- Flag change (7) and manual texts (9) come last on purpose.

## All tasks

### Rules

- Read first: the design sections and requirements the task names, this whole "All tasks" section, the STANDARDS block of your dispatch.
- Build only what the task says. Task unclear, or code contradicts task or design -> `orca orchestration ask`, never guess. Find code by symbol: line numbers in docs move.
- Write only files on your Files line. Compiler or a failing test names another file -> ask first.
- Texts exactly as requirements and design. No UI text that exposes internal switch state (ruling pe_8457194c34).
- Tests: only those the task names (ruling pe_1ddfadf6eb: no more tests than needed).
- No sleeps, no wall-clock waits, no fixed timeouts in tests. Orca state from `fake-orca` and test-triggered reads (`read_now` or a direct step call), never the daemon tick.
- Never run the real `orca`, `claude`, `codex`, `opencode` or `agy`. Scratch HOME, scratch data dirs only. Never connect to the live Orca socket. Never stop, restart or reconfigure the installed pernixd. Loopback ephemeral ports only.
- Load: `CARGO_BUILD_JOBS=4`, `--test-threads=4`, heavy commands under `nice -n 15`, one heavy command at a time, vitest `--maxWorkers=2`. No full workspace test locally: targeted per-crate tests, CI runs the rest.
- Every long command: `caffeinate -i -s timeout 1800 nice -n 15 <command>`. `pmset -g batt` per evidence job: below 30 % -> ask. Free disk below 8 GiB -> ask.
- `CARGO_TARGET_DIR` in your own `mktemp -d` scratch dir. Before a gate: `cargo clean -p <member>` for each member it builds. After cleaning `pernix-orca`: `cargo build -p pernix-orca --features fake --bin fake-orca`. After cleaning `pernix-store` or `pernix-cli`: `cargo build -p pernix-store --features fake --bins` and `cargo build -p pernix-cli --bin pernix`. Failure in code you did not touch: clean, rerun once, then report. `export PATH="$HOME/.cargo/bin:$PATH"`.
- Env: explicit `unset CLAUDE_CONFIG_DIR` and `unset ORCA_<NAME>` lines, never zsh pattern expansion.
- Write nothing outside your worktree and scratch dir. No new dependency, tool or action without asking. pnpm only.
- Committed text: no real user name, home path, private repo name or token-shaped literal.
- Git: commit on your branch, plain messages, no co-author line. Add files by name. `cargo fmt --all` then `cargo fmt --all --check` before every commit that touches Rust. Generated `web/src/api/*.ts`: at most 8 new files per commit. No push, PR, tag, release, CI rerun.
- Quoted heredocs only (`<<'EOF'`). Scratch removal: `rm -rf <literal printed path>` in its own command, never on a variable, never chained with a commit or `worker_done`. Delete target and temp dirs before `worker_done`.
- Models (foreman): clearly defined tasks `claude:claude-haiku-5-5:high`, others `claude:claude-opus-5-5:medium`. Verifiers `claude-opus-5-5` medium, all findings in one round, run the task's gate themselves incl. `cargo fmt --all --check`. Haiku worker failing verification twice -> replaced by `claude-opus-5-5` medium.
- Questions only via `orca orchestration ask`. No subagents or helper workers.

### Rust gates

Each its own command:

1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets --locked -- -D warnings`
3. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
4. `cargo test -p <crate> --all-features --locked -- --test-threads=4` for each crate on the task's Gate line.

### Web gates

Setup once per shell, node 22: `export pnpm_config_store_dir=<scratch>/pnpm-store`, `export pnpm_config_cache_dir=<scratch>/pnpm-cache`, `export pnpm_config_verify_deps_before_run=false`. Corepack's pnpm 12.18.0 shim is broken: run its `bin/pnpm.mjs` with node, wrapper only in scratch. `pnpm store path` prints the scratch dir. `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`, one command each: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest for the task's test files `--maxWorkers=2`, `pnpm run build`.

Size (`web/scripts/size-limits.mjs`, foreman ruling): growth inside the slack needs no edit. Never add an import to the entry's static graph or a new entry preload path, never raise a recorded size, without asking the coordinator first with numbers. Never trim a feature for size. Put the `entry` line and changed parts' lines into `worker_done`.

### Manual gates

`node --test --test-concurrency=1 tests/unit/pernix-skill.test.mjs tests/unit/pernix-manuals.test.mjs`, then `node scripts/build.mjs --check`.

### Requirements to tasks

| Task | Criteria |
| --- | --- |
| 1 | R1.10 (limit), R2.2, R2.4, R7.5 (wire), R8.1, C1, C7 types |
| 2 | R2.1, R2.3, R4.1-R4.3, R4.7, R5.6, R7.1-R7.4, R7.6, R1.6 and R6.2 data (`Board.pauses`), C2, C3 |
| 3 | R7.1-R7.5, C7 routes, C8 |
| 4 | R3.1-R3.3, R4.5, R5.3, R5.4, C5 |
| 5 | R3.2, R3.7, C6 |
| 6 | R9.1-R9.5, R9.9 (data), C9 |
| 7 | R6.1, R6.3, C4 |
| 8 | R3.1, R3.7, R4.1, R5.3, design "Integration tests" |
| 9 | R3.4, R3.5, R3.6, R4.4 (foreman), R4.6, R5.4, C11 |
| 10 | R1.1 icons, R6.5, R9.7, C10 icons, `IconButton busy`, `Banner iconAction` |
| 11 | R6.2, R6.6-R6.8, R9.3-R9.6, C10 texts |
| 12 | R1.1-R1.10, R5.1, R5.2, R9.7, R9.8, C10 top bar and dialogs |
| 13 | R6.2, R6.4, R6.5, R6.7, R6.8, R9.6, R9.9, C10 banner and item notice |
| 14 | e2e fake server states for the QA cases (R1, R5, R6, R9.3-R9.8) |

## Tasks

- [x] 1 Types: pause record, wire, refusals, PROTOCOL 11
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/text.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-model/tests/ts.rs, crates/pernix-engine/src/settings.rs, crates/pernix-engine/tests/settings.rs, crates/pernix-api/src/lib.rs, crates/pernix-cli/src/conn.rs, crates/pernix-cli/tests/transport.rs, web/src/api/PauseView.ts, web/src/api/AgentSeen.ts, web/src/api/PauseRequest.ts, web/src/api/ResumeRequest.ts, web/src/api/Pauses.ts, web/src/api/PauseEvent.ts, web/src/api/Board.ts, web/src/api/ProjectView.ts, web/src/api/WatchLine.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: every type the other tasks use, no behaviour. Read design C1, C7, "Data and wire changes", "Error handling". Precedent: commit 9e6fafde task 1 (foreman messages, protocol 10).
  - Steps:
    1. `git merge origin/main` first (section "Merge of origin/main").
    2. `settings.rs`: `ProjectPauseChange { project, paused: bool, reason: Option<String>, at: Millis, by: Actor, quote: Option<String> }`, `Settings.pauses` under key `projectPauses`, parsed with `list(..)` like `roleAgents` (unreadable entry dropped with the daemon log line), saved only when non-empty. `fn paused(&self)`: last change per project where `paused: true`.
    3. `wire.rs`: `PauseRequest { projects, reason?, quote? }`, `ResumeRequest { projects, quote? }`, `Pauses` (answer: list of `PauseView`), `PauseView { project, name, reason?, by: "human" | "foreman", at }`, `AgentSeen { project?, who: "agent" | "worker" | "foreman" | "other", title?, state: "working" | "waiting" | "unseen" }`, `PauseEvent` (frame data for C5 lines: project, name, paused, reason?, by, at), `WatchLine::Pause { pause: PauseEvent }`, `Board.pauses?`, `Board.restart?` (absent when empty), `ProjectView.pause?`. camelCase like neighbours.
    4. `error.rs`: `RuleError::ProjectPaused { project, reason }` with Display `Agents are paused in <project>: <reason>. Resume the project first.` (no reason: no `: <reason>`), `AlreadyPaused { project }`, `NotPaused { project }`, `Action::PauseAgents`. Codes and texts in `text.rs` where the other refusals have theirs.
    5. `PROTOCOL` 10 -> 11 in `crates/pernix-api/src/lib.rs` and `crates/pernix-cli/src/conn.rs`; `transport.rs` numbers follow.
    6. TS via the drift test; `tests/ts.rs` additive check names the new files. A generated file not on the Files line -> ask.
  - Tests: `wire_roundtrip.rs`: `PauseView`, `AgentSeen`, `WatchLine::Pause`, `Board` with and without pauses. `tests/settings.rs`: `projectPauses` round trip, unreadable entry dropped, other keys kept.
  - Acceptance: everything compiles, no behaviour change, protocol 11.
  - Gate: Rust gates, crates `pernix-model`, `pernix-engine`, `pernix-api`, `pernix-cli` (`--test transport`). Web: `pnpm run typecheck`, `pnpm run lint`.

- [x] 2 Engine: pause, resume, start refusal, board pauses
  - Deps: 1
  - Files: crates/pernix-engine/src/pause.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/tests/pause.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: store and refuse (R2, R4, R5.6, R7). Read design C2, C3, "Code reuse" settings change list, "pernixd restarts between storing the pause and ringing" (write first), "Error handling".
  - Steps:
    1. `Core::pause(req, actor)` and `Core::resume(req, actor)` as design C2 order: actor (human; foreman needs quote else `HumanWordRequired`; other agent `HumanOnly { action: Action::PauseAgents }`) -> `check_quote` -> reason `check_body`, trimmed blank -> `None` -> every project known to Orca (`snap.projects`, else not-found) -> none already paused / all paused -> one append per project, one `save_settings` -> `log.resync()`. All or nothing. Copy `Core::set_role_agent_global`. Resume has no stopping check. Leave a clear spot for task 4's watch call (no watch code here).
    2. `Core::project_pause(project) -> Option<&ProjectPauseChange>`.
    3. `start_may_spawn` and `role_start_check`: `refuse_paused(&item)?` first, before any terminal check. Nothing written, no lease. `--human` and `start_request` paths untouched (R4.3, R4.4). Merge path untouched (R4.6).
    4. Board: `Board.pauses` from `Settings::paused` (name from Orca project row), absent when none. `ProjectView.pause` for the project view.
  - Tests (`tests/pause.rs`, scratch core, fake Orca snapshot): actor matrix (human ok, foreman with and without quote, coordinator refused, nothing changed); all-or-nothing when one project already paused; resume of a not-paused project refused; blank reason -> none; pause still there after a core reopen; `pernix item start` path refused with exact text with and without reason, item and assignment unchanged; `--human` start not refused.
  - Gate: Rust gates, crate `pernix-engine`.

- [x] 3 API routes, CLI pause and resume, project show
  - Deps: 2
  - Files: crates/pernix-api/src/routes.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/project.rs, crates/pernix-cli/tests/project.rs, crates/pernix-cli/tests/parity.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: R7 on the CLI and the routes the web calls. Read design C7, C8, "Error handling", R7.
  - Steps:
    1. Routes `POST /api/pauses` (`PauseRequest`) and `POST /api/pauses/resume` (`ResumeRequest`), both listeners (`On::Both`), answer `Pauses`, calling `Core::pause` / `Core::resume`. Refusals map as the error table (exit 10, 16, `bad-request` for an oversize reason).
    2. CLI `pernix project pause --project <key>... [--reason <text>] [--quote <verbatim>]` and `pernix project resume --project <key>... [--quote <verbatim>]`, `--project` repeats. Refusals print the daemon text.
    3. `pernix project show` text and `--json`: paused state, reason, actor ("you" / "the foreman"), time (R7.5). No line when not paused.
    4. Parity: forms for both routes and both clap leaves; touch `tests/parity.rs` only if it lists forms by hand.
  - Tests (`tests/project.rs`, scratch pernixd): foreman pause with quote of two projects, `project show --json` has both pauses, resume one, a second pause of a paused project exits 10, foreman without `--quote` exits 10 `HumanWordRequired`.
  - Gate: Rust gates, crates `pernix-api`, `pernix-cli` (`--test project --test parity`).

- [x] 4 Pause and resume watch lines on the doorbell
  - Deps: 2
  - Files: crates/pernix-engine/src/watch.rs, crates/pernix-engine/src/core.rs, crates/pernix-api/src/watch.rs, crates/pernix-cli/src/line.rs, crates/pernix-engine/tests/watch.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: agents hear pause and resume through the existing doorbell, also after a daemon crash between store and ring (R3.1-R3.3, R5.3, R5.4). Read design C5, "Code reuse" foreman message events, "pernixd restarts between storing the pause and ringing", "Coordinator in the middle of a wait", `docs/architecture/watch-doorbell.md` "Message events".
  - Steps:
    1. `Watch.pauses` beside `Watch.messages`: identity `EventIdent { item: NO_ITEM, key: "pz<i>", group: 0 }`, `i` = index in `projectPauses`; frame `event: pause`. Live set = last change of each project; a pause line drops on resume.
    2. Audience `Watch.pause_audience: HashMap<ProjectKey, Vec<Handle>>`, set by Core whenever `open` or pauses change: foreman keys (`foreman(k, terms)`) plus keys holding an open assignment handle of the project. Resume line owed only to keys that have the pause line delivered.
    3. `Watch::pause(ev)` from `Core::pause` / `Core::resume` after the save; `owe_pauses(now)` on every `Watch::orca` next to `owe_messages`; drain replays undelivered lines of the key in `at` order with messages. `set_pauses` at Core start from settings, like `set_messages`. No new journal op.
    4. `line::pause` in the CLI, fixed texts from design C5 (pause with and without reason, resume), data from the frame.
  - Tests: `tests/watch.rs`: pause owed to foreman and assignee keys only, not to another project's assignee; resume only to keys with the pause delivered; `set_pauses` + Orca change owes after a simulated restart; a delivered key is not owed again. `line.rs` unit test: both texts and the no-reason form.
  - Gate: Rust gates, crates `pernix-engine`, `pernix-api`, `pernix-cli` (`--lib`).

- [x] 5 Stderr line for agents of a paused project
  - Deps: 3, 4
  - Files: crates/pernix-api/src/routes.rs, crates/pernix-engine/src/core.rs, crates/pernix-cli/src/http.rs, crates/pernix-cli/src/run.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: an agent that missed the bell hears of the pause at its next `pernix` command (R3.2, R3.7). Read design C6.
  - Steps:
    1. `App.paused_lines: Mutex<Arc<HashMap<Handle, Box<str>>>>`: first handle of each open assignee in a paused project -> `Agents are paused in <project>: <reason>. Wait for resume.` (no reason: no `: <reason>`). Core rebuilds it with the task 4 audience, on pause, resume and `open` change.
    2. Layer on the CLI listener only: header `Pernix-Paused: <line>` when the caller's first handle (`TermIndex::first`) is in the map. Empty map: no lookup.
    3. CLI: `http::parse_head` keeps the header; first one seen into a process static; `run` writes it once to stderr before exit. Exit code unchanged.
  - Tests: none here; task 8 proves it end to end.
  - Gate: Rust gates, crates `pernix-api`, `pernix-engine`, `pernix-cli` (`--lib --test transport`).

- [x] 6 Restart view: who is still stopping
  - Deps: 5
  - Files: crates/pernix-engine/src/pause.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/watch.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: `Board.restart` from Orca rows, method O2, no clock (R9.1-R9.5, R9.9 data). Read design C9 whole, "Counting method", "Coordinator in the middle of a wait", Limits.
  - Steps:
    1. `pause::seen(p: &Published, open, titles, project_of, paused, clear: &ForemanClear, bells: &HashMap<Handle, LineBell>) -> Vec<AgentSeen>`, pure. State table, Blocked rule, agents of paused project P (assignees, their run workers via `snap.runs` / `snap.workers` not in `SETTLED`, foreman while `ForemanClear[P]` false) and every other agent (`project: None`, `who: Other` for unmatched `snap.agents` rows) exactly as C9. Orca unreachable: open assignees and foreman `Unseen`.
    2. `Watch::pause_bells()` -> `LineBell` (`Owed` / `Rung` / none) per audience key from `Bell.sent_at`, `Bell.out`, `Bell.sends`, failing, `NotFound`, `mailbox_with`, as C9 "Line bell". `Woke` set in `pause.rs`, memory only.
    3. `ForemanClear` in engine memory: true at the first snapshot after the pause where the pause line is delivered to every foreman key and no foreman agent row works.
    4. Run `seen` on every Orca publish while any project is paused (next to `LiveTracker::update`), on pause/resume, after `fold_bell`, after a drain ack. Result differs -> `log.resync()`. No project paused: not called, `Board.restart` absent.
  - Tests: one table test of `seen` in `pause.rs` over a fake `Published`, the cases listed in design "Unit tests" `pause.rs seen` (assignee working / idle / blocked / gone / no agent row, unreachable but working, run worker working and settled, other project's assignee, unmatched row, foreman before and after `ForemanClear`, Orca unavailable; line bell `Owed`, `Rung`, `Rung` then working then idle, delivered, no mailbox / failing / both sends used).
  - Gate: Rust gates, crate `pernix-engine`.

- [x] 7 Paused flag on items with an open agent assignment
  - Deps: 6
  - Files: crates/pernix-engine/src/core.rs, crates/pernix-engine/tests/pause.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: R6.1, R6.3. Read design C4.
  - Steps:
    1. `git merge origin/main` first (section "Merge of origin/main"): `Core::flags` may have changed there.
    2. In `Core::flags`, next to `agent-unreachable`: item has an open agent assignment (`self.open`) and its project is paused -> insert `Flag { kind: Paused, reason: Paused, raised_at: change.at }`. Added, never replaces; `FlagSet` keeps the oldest, so an older assignment pause wins.
    3. No change in `crates/pernix-rules/src/flags.rs` or `crates/pernix-model/src/flag.rs`.
  - Tests (`tests/pause.rs`): flag only on the item with an open agent assignment, not on another item of the project; gone after resume; an older assignment pause keeps its `raised_at`.
  - Gate: Rust gates, crate `pernix-engine`.

- [x] 8 Daemon integration test with fake-orca
  - Deps: 3, 7
  - Files: crates/pernix-daemon/tests/pause.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: prove the whole path in one test file. Read design "Integration tests", C5, C6. Harness precedent: `crates/pernix-daemon/tests/messages.rs`.
  - Steps (fake-orca, scratch data dir, a foreman and one coordinator with an open assignment):
    1. Human pauses the project: foreman and coordinator mailboxes rung once each; drain prints the pause line.
    2. `pernix item start` on an item of the project: exit 10 with the R4.1 text.
    3. Coordinator's `pernix` call shows the `Agents are paused` stderr line, exit code of the command unchanged.
    4. Daemon restarted between `POST /api/pauses` and the Orca change: ring still sent.
    5. Resume: resume line drained, start allowed again.
  - Acceptance: `crates/pernix-daemon/tests/nospawn.rs` stays green (no new Orca write).
  - Gate: Rust gates, crate `pernix-daemon` (`--test pause --test nospawn`).

- [x] 9 Manuals: coordinator and foreman on pause and resume
  - Deps: 6
  - Files: src/pernix/skills/pernix-coordinator/SKILL.src.md, src/pernix/skills/pernix-coordinator/pause.md, src/pernix/agents/pernix-foreman.src.md, pernix/skills/pernix-coordinator/SKILL.md, pernix/skills/pernix-coordinator/pause.md, pernix/opencode/skills/pernix-coordinator/SKILL.md, pernix/opencode/skills/pernix-coordinator/pause.md, pernix/agy/skills/pernix-coordinator/SKILL.md, pernix/agy/skills/pernix-coordinator/pause.md, pernix/agents/pernix-foreman.md, pernix/opencode/agents/pernix-foreman.md, pernix/agy/agents/pernix-foreman.md
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: R3.4-R3.6, R4.4, R4.6, R5.4. Read design C11, "Coordinator in the middle of a wait", R3, R5.
  - Steps:
    1. `git merge origin/main` first (section "Merge of origin/main"). Then read the current sizes.
    2. Coordinator: new reference file `pause.md` (cap 24000 B) with the C11 coordinator rules: on a `pause` line `orca orchestration send` it verbatim to each running worker, start no worker, no `pernix role start`, no review or QA, handle arriving `worker_done` (read, `pernix worker dispose`) without dispatching next, answer threads and the human, end the turn; on `resume` send the line to each paused worker and go on; an `Agents are paused` stderr line means the same as the `pause` line. `SKILL.src.md` names `pause.md` in one line (test "reference files named from the skill body"). Emitted `SKILL.md` is near its 25100 B cap: cut repeated words to fit.
    3. Foreman `pernix-foreman.src.md`: `pernix project pause --project <key>... [--reason <text>] --quote "<verbatim>"` and `pernix project resume --project <key>... --quote "<verbatim>"` on the human's word; on a `pause` line start, dispatch, advance nothing for items of P, start sweep skips P, other projects as usual, Done and closeout for P wait; on `resume` run the start sweep; the stderr line rule. Largest emit (agy) is near the 31482 B cap: cut repeated words to fit.
    4. Do not touch `src/pernix/skills/pernix/SKILL.src.md` (16384 B cap, full) or role texts under `src/pernix/agents/` other than the foreman.
    5. `node scripts/build.mjs` emits; a file written outside the Files line -> ask.
  - Over a cap after cutting: stop and ask the coordinator with the byte numbers. Never raise a cap in `tests/unit/pernix-manuals.test.mjs` without that answer.
  - Gate: Manual gates.

- [x] 10 Web parts: pause and play icons, busy icon button, banner icon action
  - Files: web/src/ui/icons.ts, web/src/ui/IconButton.tsx, web/src/ui/ui.css, web/src/ui/controls.css, web/src/ui/Banner.tsx, web/src/item/edit.css, web/src/ui/controls.test.tsx
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: shared parts for tasks 12 and 13 (R1.1 icons, R6.5, R9.7). Read design C10 Icons, `IconButton busy`, Banner; `design/screens/pause/ux-notes.md` "Safe to restart" and "Paused state".
  - Steps:
    1. Icons `pause`, `play` in `icons.ts`, paths from `design/screens/pause/render/mock.tsx` (16 grid, 1.5 stroke).
    2. `IconButton busy?: boolean`: no native `disabled`; `aria-disabled="true"`, `aria-busy="true"`, click and Enter/Space do nothing; icon replaced by `<span class="px-edit__spin" aria-hidden="true">`. Disabled look: add `.px-iconbtn[aria-disabled="true"]` to the `.px-iconbtn:disabled` rules in `ui.css`, hover excluded too.
    3. Move `.px-edit__spin` (and its keyframes) from `web/src/item/edit.css` to `web/src/ui/controls.css`, class name unchanged. Ring draws in the button's text colour at icon size; check at least 3:1 contrast light and dark per ux-notes. Reduced motion: global rule in `base.css` stops it, no new rule.
    4. `Banner` prop `iconAction`: icon-only action at the right at every size, touch size on a phone, text wraps beside it.
  - Tests (`controls.test.tsx`): busy `IconButton` is focusable, has `aria-disabled` and `aria-busy`, keeps its name, click does nothing.
  - Gate: Web gates, vitest `src/ui/controls.test.tsx`.

- [x] 11 Web texts for pause banners and the restart sentence
  - Deps: 1
  - Files: web/src/text/pause.ts, web/src/text/pause.test.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: every pause text in one module (R6.2, R6.4, R6.6-R6.8, R9.3-R9.8). Read design C10 "Status sentence" and "Texts", requirements R6, R9.
  - Steps:
    1. Names joined "a and b" / "a, b and c". Actor "you" (human) / "the foreman". Age via `web/src/time.ts`.
    2. Board banner: title "Agents paused in <projects>", body "Reason: <reason> · paused by <actor> <age> ago", no reason "Paused by <actor> <age> ago", one line per project when reasons or actors differ (R6.8).
    3. Item banner: title "Agents paused in <project>", body as above plus " The agent on this item waits until you resume." exactly as R6.4, R6.7.
    4. `restartSentence(restart, scope)`: first that applies of the five C10 sentences, n = 1 forms, <who> per C10 ("The agent on <title>", "A worker on <title>", "The foreman", "An agent in Orca").
    5. Dialog helpers: "Paused · <reason>", "Paused", "Paused · <reason> · <n> agents are still stopping" (n = 1 form). Busy Resume name "Resume agents, <n> agents are still stopping" (n = 1 "1 agent is still stopping"). Row count "<n> agents working" / "No agents working".
  - Tests (`pause.test.ts`): one table over banner texts (R6.2, R6.7, R6.8) and one over `restartSentence` priority (R9.3-R9.6, n = 1 forms).
  - Gate: Web gates, vitest `src/text/pause.test.ts`.

- [x] 12 Web: Pause control in the top bar, Pause and Resume dialogs
  - Deps: 1, 10, 11
  - Files: web/src/pause/PauseDialog.tsx, web/src/pause/ResumeDialog.tsx, web/src/pause/lazy.ts, web/src/pause/pause.css, web/src/pause/pause.test.tsx, web/src/client/pause.ts, web/src/shell/TopBar.tsx, web/src/shell/MobileHeader.tsx
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: R1, R5.1, R5.2, R9.7, R9.8. Read design C10 Top bar and Dialogs; screens `design/screens/pause/exports/*.png` and `ux-notes.md` are binding; `design/screens/pause/render/mock.tsx` is layout reference only.
  - Steps:
    1. `client/pause.ts`: `POST /api/pauses`, `POST /api/pauses/resume`, beside other clients in `web/src/client/`.
    2. Top bar: Secondary Md icon button between `Connection` and New item; phone header Ghost Touch icon button beside +. `pause` "Pause agents"; every project in `board.pauses` -> `play` "Resume agents", busy (task 10 `busy`) when every paused project has a `working` entry in `board.restart`, name from task 11.
    3. Dialogs loaded lazily on first open like `openMessage` in `web/src/form/lazy.ts`: no new static import in the entry graph. `Overlay` on desktop, `BottomSheet` on phone.
    4. Pause dialog: R1.3-R1.10. Rows from `system.projects`, count = board entries with `liveness` set, preselect R1.5, paused rows disabled with helper, Reason field, chips "Orca Restart" and "Machine Restart" in group "Suggested reasons" (filter-bar chip `px-fb-chip`), confirm text, `bad-request` error under Reason.
    5. Resume dialog: one dialog for all paused projects (R5.1), all chosen except rows with `working` entries (disabled, not chosen, helper from task 11), helper "Paused projects you leave out stay paused.", confirm "Resume <n> project(s)". Export an opener task 13 uses.
  - Tests (`pause.test.tsx`): Resume dialog with one stopping and one stopped project: stopping row disabled and not chosen, confirm reads "Resume 1 project".
  - Gate: Web gates, vitest `src/pause/pause.test.tsx src/shell/shell.test.tsx`.

- [x] 13 Web: board banner and item page banner
  - Deps: 12
  - Files: web/src/board/PausedBanner.tsx, web/src/board/BoardPage.tsx, web/src/board/board.css, web/src/item/Notice.tsx, web/src/item/item.test.tsx
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: R6.2, R6.4, R6.5, R9.6, R9.9. Read design C10 Banner, Status sentence, Live; screens as task 12.
  - Steps:
    1. `PausedBanner` above the columns while `board.pauses` is set: warning `Banner` with task 11 texts, status sentence after the body (scope: all paused projects), `play` icon action "Resume agents" via `iconAction` opening task 12's Resume dialog, busy as R9.7 when no paused project has fully stopped.
    2. Item page: `noticeFor` returns the project banner when the item's project is in `board.pauses`, before the `paused` branch, so one notice only (R6.4). Scope of the sentence: the item's project.
    3. Live: values come with each board load after `resync`; no polling, no timer.
  - Tests (`item.test.tsx`): item of a paused project with an assignment pause shows the project banner only.
  - Gate: Web gates, vitest `src/item/item.test.tsx src/board/board.test.tsx`.

- [x] 14 e2e fake server: pause states for the QA cases
  - Deps: 13
  - Files: web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/pause.spec.ts
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: QA runs its cases headless on the built web app with the e2e fake server (`web/e2e/fake/server.ts`, `startFake`); this task gives it every state those cases need. Read design C7 wire, C10; requirements R1, R5, R6, R9; screens `design/screens/pause/exports/*.png`.
  - Steps:
    1. Fake routes `POST /api/pauses` and `POST /api/pauses/resume`: update `board.pauses` like the daemon (all or nothing, refusals as design "Error handling"), answer `Pauses`.
    2. Fixtures in `fixtures.ts`, names exactly as test-cases.md Preconditions "Screens": `system.projects` `alpha`, `beta`, `gamma`; items `A1` (Spec in `alpha`, open agent assignment, `liveness` working, flag `attention` `terminal-gone`, assignment pause older than the project pause), `A2` (Task in `alpha`, no assignment, `start_request`, flag `waiting-foreman` `start-requested`), `B1` (Task in `beta`, open agent assignment), `G1` (Task in `gamma`, open agent assignment). Pauses: `alpha` reason "Orca Restart" by human 14:00, `beta` no reason by foreman 14:05 (clock `web/e2e/clock.ts`, 2026-12-25 14:10 local).
    3. Restart states exported as `restartStates`: `S2` two `working` entries for `alpha` (coordinator and worker of `A1`), `S1` one `working` for `alpha`, `SW` `A1` worker `waiting`, `SU` one `unseen` `who: other`, `SO` `G1` agent `working` with no `project`, `SS` empty.
    4. `Fake` methods `setPauses(pauses)` and `setRestart(state)`: change `Board.pauses` / `Board.restart` and push the same stream signal the daemon sends after `log.resync()`, so the open page updates without a reload (R9.9). Read how the web reloads the board on a stream event first; no such signal in the fake -> ask.
    5. `pause.spec.ts`: one test that opens the board on `alpha` + `beta` paused and steps `S2` -> `S1` -> `SW` -> `SU` -> `SO` -> `SS` without reload, asserting each banner sentence (task 11 texts) and the busy then enabled Resume button; one test for the item page of `A1` (project banner only, other flags shown). No screenshot assertions, no timing waits.
  - Gate: Web gates, then `pnpm run e2e:install` once and `pnpm run e2e --workers=2 e2e/pause.spec.ts` (headless).

## Changelog

- 2026-12-25: first draft.
- 2026-12-25: task 14 added, e2e fake server states for the QA cases, names from test-cases.md Preconditions (foreman, test-cases split).
- 2026-12-25: task 9 deps 6, so manual texts run late beside 7 (coordinator objection).
