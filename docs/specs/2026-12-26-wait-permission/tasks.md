---
status: approved
createdAt: 2026-12-26T21:52:38Z
updatedAt: 2026-12-27T23:23:57Z
approvedAt: 2026-12-26T21:55:20Z
completedAt: 2026-12-27T23:23:57Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Show on the board when an agent waits for your permission

**Spec ID:** 2026-12-26-wait-permission
**Requirements:** [requirements.md](./requirements.md) (approved, R1-R9)
**Design:** [design.md](./design.md) (approved, D1-D25, pictures 1-6)
**Item:** it_3288ccb3b7
**Base:** `main` `b2356393` plus the approved docs on this branch

## DAG shape

```
1, 2, 3 ──> 6 ──> 7 ──> 8 ──> 9
2 ──> 4 ──────────────> 8
2 ──> 5 ──────────────────────> 9
2 ──> 10 ──> 11        (10, 11: merge gate it_e72ec900de)
```

- 4 deps 2. 5 deps 2. 6 deps 1, 2, 3. 7 deps 6. 8 deps 4, 7. 9 deps 5, 8. 10 deps 2. 11 deps 10.
- Engine chain 6 -> 7 -> 8 is serial: each writes `crates/pernix-engine/src/core.rs`. Task 2 writes `core.rs` too and comes first.
- Live workers <= 2 (shared Mac). Pairs that run together: 1 + 2, 3 + 4, 5 + 6, 7 alone or with 10, 8 with 10 or 11, 9 alone.
- Every task `Isolation: worktree`, merged back into the spec branch on done. One PR for the whole Spec, opened by the coordinator. Each task passes its own gate alone.
- QA cases (test-cases.md) run headless on the built web app with the e2e fake server, on states task 11 prepares.

## Order against neighbour items

| Item | Shared files | Order |
| --- | --- | --- |
| it_1398ec9ec3 (required experts, waits for PR #284) | `crates/pernix-engine/src/core.rs`, `crates/pernix-engine/src/watch.rs`, `crates/pernix-model/src/history.rs`, `crates/pernix-model/src/wire.rs` | Tasks 2, 6, 7, 8 write them. This spec goes first: they run while it_1398ec9ec3 has no running task that writes the same file. If it_1398ec9ec3 has such a task running when ours is due, ours waits until that work is merged to `main`, then starts with `git merge origin/main`. Tasks 1, 3, 4, 5, 9, 10, 11 are disjoint from it_1398ec9ec3 and run beside it at any time. Whichever PR merges second merges `origin/main` (never rebase). |
| it_4dffe2cdb3 (PR #284, expert agents, in QA) | `crates/pernix-cli/src/orca_write.rs` | Task 5 adds one read there, no shared function changed. Task 5 starts with `git merge origin/main`; if #284 is merged by then, its change is in. If #284 merges later, the spec PR merges `origin/main` and keeps both sides. `expert_ask.rs`, `role.rs`, `consult.rs` are not touched here. |
| it_e72ec900de (agents look the same) | every place that shows an agent or a handle: `web/src/item/Notice.tsx`, `TermLink`, `AgentTag` | Merge gate on tasks 10 and 11 (foreman ruling O2): they start only after it_e72ec900de is merged to `main`, with `git merge origin/main` first. No dependency edge on the item. The Rust tasks run first. |

Foreman ruling O2, verbatim: "O2. No dependency edge on the item. The Rust tasks may run first, only the web task waits until it_e72ec900de is merged. Write that as a merge gate on the web task in tasks.md. If the web part would be the only thing left for more than a day, tell me, then we decide again."

## All tasks

### Rules

- Read first: the design decisions and requirements the task names, this whole "All tasks" section, the STANDARDS block of your dispatch. Find code by symbol: line numbers in docs move.
- Build only what the task says. Task unclear, or code contradicts task or design -> `orca orchestration ask`, never guess.
- Write only files on your Files line. Compiler or a failing test names another file -> ask first. A generated `web/src/api/*.ts` file not on the Files line -> ask.
- Texts exactly as requirements, design and this doc give them. No UI text that exposes internal switch state (ruling pe_8457194c34).
- Tests: only those the task names (ruling pe_1ddfadf6eb: no more tests than needed). No test that depends on wall-clock time, sleeps or fixed timeouts. Orca state from `fake-orca` and test-triggered reads, never the daemon tick.
- Pernix never answers a prompt (R7, D25): no code writes input, keys or choices to a terminal.
- Real `pernix` CLI only for this item's own board commands. Never run the real `orca`, `claude`, `codex`, `opencode`, `agy` or the installed pernixd. Scratch HOME, scratch data dir, scratch repo and the repo's fakes only. Never connect to the live Orca socket. Never stop, restart or reconfigure the installed pernixd or its login service, never write to its data dir, `~/.local/bin` or `~/Library/LaunchAgents`. Loopback ephemeral ports only. Never `gh auth`. Headless only: no desktop, browser extension or computer-use tool, no command that raises an OS permission dialog.
- Heavy commands (cargo, `pnpm build`, vitest, Playwright, clippy) each as `/usr/bin/lockf -k /private/tmp/pernix-heavy.lock nice -n 15 <command>`, under `caffeinate -i -s` and a hard `timeout`. Cargo `CARGO_BUILD_JOBS=4`, vitest `--maxWorkers=2`, Playwright `--workers=2`. `pmset -g batt` per evidence job: below 30 % -> ask. Free disk below 8 GiB -> ask.
- `CARGO_TARGET_DIR` in your own `mktemp -d` scratch dir. Before a gate: `cargo clean -p <member>` for each member it builds. After cleaning `pernix-orca`: `cargo build -p pernix-orca --features fake --bin fake-orca`. After cleaning `pernix-store` or `pernix-cli`: `cargo build -p pernix-store --features fake --bins` and `cargo build -p pernix-cli --bin pernix`. Failure in code you did not touch: clean, rerun once, then report. `export PATH="$HOME/.cargo/bin:$PATH"`.
- Env: explicit `unset CLAUDE_CONFIG_DIR` and `unset ORCA_<NAME>` lines, never zsh pattern expansion.
- Write nothing outside your worktree and scratch dir. No new dependency, tool or action without asking. pnpm only.
- Committed text: no real user name, home path, private repo name or token-shaped literal.
- Git: commit on your branch, plain messages, no co-author line. Add files by name. `cargo fmt --all` then `cargo fmt --all --check` before every commit that touches Rust. Generated `web/src/api/*.ts`: at most 8 new files per commit. No push, PR, force push, rebase, tag, release or CI rerun.
- Quoted heredocs only (`<<'EOF'`). Scratch removal: `rm -rf <literal printed path>` in its own command, never on a variable or glob, never chained with a commit or `worker_done`. Delete scratch, target and temp dirs and any extra worktree or branch before `worker_done`.
- Models (item rule, ruling pe_1566ee0ce9): clearly defined tasks `claude:claude-haiku-5-5:high`, tasks that need judgement `claude:claude-opus-5-5:medium`. Verifiers `claude-opus-5-5` medium, all findings in one round, run the task's gate themselves incl. `cargo fmt --all --check`. A Haiku worker failing verification twice is replaced by `claude-opus-5-5` medium.
- Questions only via `orca orchestration ask`. No subagents or helper workers.

### Rust gates

Each its own command, wrapped as in Rules:

1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets --locked -- -D warnings`
3. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
4. `cargo test -p <crate> --all-features --locked -- --test-threads=4` for each crate on the task's Gate line.
5. `cargo test --workspace --all-features --no-fail-fast --locked -- --test-threads=4` (item rule). A failure outside the task's crates: clean, rerun once, then name it in `worker_done`.

### Web gates

Setup once per shell, node 22: `export pnpm_config_store_dir=<scratch>/pnpm-store`, `export pnpm_config_cache_dir=<scratch>/pnpm-cache`, `export pnpm_config_verify_deps_before_run=false`. Corepack's pnpm 12.18.0 shim is broken: run its `bin/pnpm.mjs` with node, wrapper only in scratch. `pnpm store path` prints the scratch dir. `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`, one command each: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest for the task's test files `--maxWorkers=2`, `pnpm run build`.

Size (`web/scripts/size-limits.mjs`, foreman ruling): growth inside the slack needs no edit. Never add an import to the entry's static graph or a new entry preload path, never raise a recorded size, without asking the coordinator first with numbers. Never trim a feature for size. Put the `entry` line and changed parts' lines into `worker_done`.

### Requirements to tasks

| Task | Criteria |
| --- | --- |
| 1 | R1.2, R1.3, R1.5 (Orca since), R5.2, D1-D4 |
| 2 | R6.1, R6.2 (wire), R4.1 (history text), D12, D15 (`Op::StartBlocked`), D13 (abort `blocked`) |
| 3 | R1.1 (flag), R2.1, R5.4, D9 |
| 4 | R4.5 (store), D14 |
| 5 | R4.1 (coordinator start), R6.1, R6.3, D7 (role file), D12 (CLI text), D13 (CLI side), D15/D17 line texts |
| 6 | R1.1, R1.4-R1.6, R3.1-R3.3, R5.1, R5.3, R5.4, D5-D8, D11, D16 (key) |
| 7 | R8.1-R8.3, R9.1-R9.5, D16-D18 |
| 8 | R4.1-R4.5, R6.3, D13-D15 |
| 9 | R1, R3, R4, R6, R9 end to end, design "Integration tests", D6 (architecture doc) |
| 10 | R2.1-R2.5, R1.4, R7.2, D10, D19-D24 |
| 11 | e2e states for the QA cases, design "Integration tests" Playwright line |

## Tasks

- [x] 1 Orca reader: keep agentWait reason and since, map the kind
  - Files: crates/pernix-orca/src/schema.rs, crates/pernix-orca/src/snapshot.rs, crates/pernix-orca/src/lib.rs, crates/pernix-orca/tests/reader.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: the `worktree.ps` reader keeps Orca's wait reason and start time, one function maps them to a kind. Read design E1-E3, D1-D4, "Error handling" first two rows.
  - Steps:
    1. `AGENT.agentWait` (`schema.rs`, the `opt("agentWait", Ty::Any, ..)` of the `worktree.ps` agent row): an object of three optional fields `source`, `reason`, `since` (ms). `null` stays "not waiting". Any other shape stays "waiting" with no reason, as today's `V::Present`. `terminal.show` reading unchanged (D2).
    2. `snapshot::Agent` gains `wait_reason: Option<Box<str>>` and `wait_since: Option<i64>`. The kept-field hash covers both, so a new reason or `since` publishes a change.
    3. `pub fn wait_kind(source: Option<&str>, reason: Option<&str>, permission: bool) -> WaitKind` in `pernix-orca`, `WaitKind { Trust, Permission, SignIn, Other }`, exactly the D4 table: `*-trust-workspace` -> trust; `agent-approval-prompt`, `*-interactive-prompt`, source `hook`, source `title`, `programStatus.kind == "permission"` -> permission; `agent-sign-in-prompt` -> sign-in; any other code or none -> other. Exported for engine.
  - Tests: schema unit test: `agentWait` with reason and since, `null`, odd shape (string). `wait_kind` table test, one row per D4 line plus one unknown code.
  - Acceptance: reader keeps both fields; `wait_kind` total; `terminal.show` unchanged; existing drift and allowlist tests green.
  - Gate: Rust gates, crate `pernix-orca`.

- [x] 2 Types: AgentWait, ItemView.waits, BoardEntry.wait, Op::StartBlocked, abort blocked, watch details
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/src/history.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-model/tests/ts.rs, crates/pernix-store/src/text.rs, crates/pernix-store/src/lines.rs, crates/pernix-engine/src/kind.rs, crates/pernix-engine/src/core.rs, web/src/api/AgentWait.ts, web/src/api/WaitKind.ts, web/src/api/WaitRole.ts, web/src/api/StartBlockedLine.ts, web/src/api/ItemView.ts, web/src/api/BoardEntry.ts, web/src/api/Op.ts, web/src/api/StartPhase.ts, web/src/api/EventKind.ts, web/src/api/EventDetail.ts, web/src/text/history.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: every type the other tasks use, no behaviour. Read design D12, D13, D14 (line fields), D15, D17, "Data and wire changes". Shared with it_1398ec9ec3: `wire.rs`, `history.rs`, `core.rs` (section "Order against neighbour items").
  - Steps:
    1. `git merge origin/main` first.
    2. `wire.rs`: `AgentWait { role: WaitRole, name?: string, agent, model?, kind: WaitKind, since: Millis, terminal: Handle, dispatch?: DispatchId }`; `WaitRole` kebab-case `coordinator product architect teamlead qa expert worker`; `WaitKind` `trust permission sign-in other` (model's own enum; task 6 maps from `pernix_orca::WaitKind`). `ItemView.waits: Option<Vec<AgentWait>>` and `BoardEntry.wait: Option<AgentWait>`, absent when empty (`skip_serializing_if`, ts optional). `StartPhase::Abort` gains `blocked: Option<Box<str>>` (`#[serde(default)]`, absent when none). `EventKind::Wait` and `EventDetail::Wait { wait: AgentWait }` for the R9 note (not history, like `Attention`). camelCase like neighbours.
    3. `history.rs`: `StartBlockedLine { key, at, role: WaitRole, agent, dispatch?, reason, kind: WaitKind, terminal }` (D14 fields) and view-only `Op::StartBlocked { role, agent, dispatch?, reason, kind, terminal }`. Export from `lib.rs`.
    4. Exhaustive `Op` matches: `store/text.rs` op name `start-blocked`; `store/lines.rs` writer refuses it as it does `ExpertAssigned` (view only, D15); `engine/kind.rs` kind and text `<role> start failed while waiting for <kind>: <reason> (<terminal>)`; `engine/core.rs` arm next to `Op::ExpertUnassigned`, nothing else in `core.rs`.
    5. No `PROTOCOL` change (all fields additive). If the transport or drift test demands one, ask.
    6. TS via the drift test; `tests/ts.rs` additive check names the new files. `web/src/text/history.ts`: arm for `start-blocked` with the same text as `kind.rs` (kind texts: trust "trust", permission "permission", sign-in "sign-in", other "an answer").
  - Tests: `wire_roundtrip.rs`: `AgentWait` with and without optional fields, `ItemView` without `waits` serializes as before, `StartPhase::Abort` with and without `blocked`, `Op::StartBlocked`.
  - Acceptance: everything compiles, no behaviour change, JSON of existing views unchanged when nothing waits.
  - Gate: Rust gates, crates `pernix-model`, `pernix-store`, `pernix-engine` (`--lib`). Web: `pnpm run typecheck`, `pnpm run lint`, vitest `src/text/history.test.ts`.

- [x] 3 Flag: agent_waiting observation raises agent-blocked
  - Files: crates/pernix-model/src/flag.rs, crates/pernix-rules/src/flags.rs, crates/pernix-rules/tests/flags.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: one flag for every non-expert wait of the item, no new flag kind (D9, NG2). Read design D9, D10.
  - Steps:
    1. `Observations` gains `agent_waiting: Option<Millis>`: the oldest non-expert wait of the item. Doc comment one line.
    2. `flags()`: raise `WaitingHuman, AgentBlocked` at the older of `agent_waiting` and the assignee's `Liveness::BlockedOnInput` time. Neither set: no flag, as today. `ExpertWaiting` unchanged (R5.4).
    3. No change to flag colours, loudness or other reasons (D10, NG5).
  - Tests (`tests/flags.rs`): `agent_waiting` alone raises `AgentBlocked` at its time; with an older `BlockedOnInput` the older time wins; expert waiting stays `ExpertWaiting`.
  - Gate: Rust gates, crates `pernix-model`, `pernix-rules`.

- [x] 4 Store: starts.jsonl, keyed append
  - Deps: 2
  - Files: crates/pernix-store/src/item_io.rs, crates/pernix-store/src/layout.rs, crates/pernix-store/src/repo.rs, crates/pernix-store/src/lib.rs, crates/pernix-store/tests/repo.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: one stored line per start that failed while waiting, safe for an older pernixd (R4.5, D14). Precedent: `experts.jsonl` (`load_expert_assigns`, `append_expert_assign`, `Store::append_expert_assign`).
  - Steps:
    1. `layout.rs`: `ITEM_STARTS = "starts.jsonl"`. Load hash like `ITEM_EXPERTS` (lines stay out of `Item`).
    2. `item_io.rs`: `load_start_blocks(dir, buf) -> Vec<StartBlockedLine>` (lenient, a line this version cannot decode is skipped) and `append_start_block(dir, item, p, line, buf, crash)`: sealed item writes nothing (`Sealed`); a line whose `key` is already in the file writes nothing and returns no touched path.
    3. `repo.rs`: `Store::append_start_block` and `Store::start_blocks` as the experts pair; `lib.rs` re-exports.
  - Tests (`tests/repo.rs`): append twice with the same key gives one line; missing file loads empty; sealed item writes nothing.
  - Acceptance: `history.jsonl` untouched; an item without `starts.jsonl` loads as before.
  - Gate: Rust gates, crate `pernix-store`.

- [x] 5 CLI: role file line, blockedReason on abort, Waiting block, watch line texts
  - Deps: 2
  - Files: crates/pernix-cli/src/worker.rs, crates/pernix-cli/src/start.rs, crates/pernix-cli/src/orca_write.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/line.rs, crates/pernix-cli/tests/role_start.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: the CLI side of D7, D12, D13, D15, D17. Read those decisions and "Data and wire changes" CLI data dir. Shared with it_4dffe2cdb3: `orca_write.rs` (section "Order against neighbour items").
  - Steps:
    1. `git merge origin/main` first.
    2. `worker.rs` `record_role(data, h, item, role)`: file holds one line `<item id> <role>\n` instead of nothing (owner-only as today). Caller in `start.rs` passes the item and role of the `pernix role start`. Sweep and dispose keep working on file existence.
    3. `orca_write.rs`: a failed `worker-start` reply exposes `result.blockedReason` (and the other pointers the existing terminal-wait reader tries) to the caller. No change to shared functions of #284.
    4. `start.rs` (`pernix item start`): when the start fails and Orca gave a `blockedReason`, the `abort` call sends `StartPhase::Abort { blocked: Some(reason) }`. Other aborts send `None`.
    5. `out.rs` `pernix item show` text: a `Waiting` block after `Flags`, one line per `ItemView.waits` entry, oldest first: `<role or expert name> · <agent> · <model> · <kind> · since <HH:MM> · <whole handle>` (model omitted when absent). No block when absent. `--json` prints `waits` as the view has it.
    6. `line.rs`: `start-blocked` history event line `<item> start-blocked <role> <reason> <terminal>` (D15) and `wait` note line `<item> wait <role> <kind> <terminal>: the person answers in the terminal` (D17).
  - Tests: `tests/role_start.rs`: the role file holds `<item id> <role>\n` after a fake role start. `line.rs` unit test: both line texts. `out.rs`: one unit test of the `Waiting` block with one wait with and one without model.
  - Gate: Rust gates, crate `pernix-cli` (`--lib --test role_start --test worker_dispose`).

- [x] 6 Engine: waits per item, workers_of, flag and views
  - Deps: 1, 2, 3
  - Files: crates/pernix-engine/src/waits.rs, crates/pernix-engine/src/pause.rs, crates/pernix-engine/src/liveness.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/lib.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: compute which agents of each item wait, from Orca reads only, and show them on the item, board entry and flag (R1, R3, R5). Read design Overview, E5, D3, D5-D9, D11, D16 (key only), "Error handling". Shared with it_1398ec9ec3: `core.rs` (section "Order against neighbour items").
  - Steps:
    1. `git merge origin/main` first.
    2. `pause.rs`: move the run walk (runs whose `coordinator_handle` is one of the open assignment's handles via `TermIndex::handles`, worker rows not `watch::over`) into `pub(crate) fn workers_of(p, open) -> ...`, used by pause unchanged and by waits.
    3. `waits.rs` (new): `Wait { role, name, agent, model, kind, since, terminal, dispatch, key }` and `fn waits_of(item, open, workers, consults, p, first_seen, role_of) -> Vec<Wait>`, oldest first. Members exactly D5: coordinator via `liveness::resolve`, run workers via `workers_of`, experts via open consultation turns. Not shown: D6 list. Kind via `pernix_orca::wait_kind`. Since per D3 (`agentWait.since`, else `stateStartedAt` for a `permission` row, else first-seen time kept in memory). Key `wt-` plus 16 hex of `fnv(item, agent id, since)`, agent id = dispatch id or consultation id (D16).
    4. Role (D7): coordinator `coordinator`; expert `expert` plus name; run worker: read `<data>/role-starts/<terminal>` once when that worker starts to wait (no polling). Line `<item id> <role>` of this item and a known role -> that role. No file, empty file (older CLI), unreadable, another item's id or unknown role -> `worker`.
    5. `Waits` cache `HashMap<ItemId, Vec<Wait>>` refreshed in `Core::observe_orca` right after `live.update`. Items whose list changed are reflagged. Orca unavailable: `live.update` returns early, cache keeps its last state (R3.3). Worker list `partial`: run workers not in the page keep their last state. No item, history line or commit (R1.6).
    6. `obs()`: `agent_waiting` = oldest non-expert wait. Expert waits keep `expert_waiting` (R5.4).
    7. Item view `waits` and `BoardEntry.wait` (oldest) from the cache, absent when empty.
    8. Leave a clear call site for task 7 (new-question hook) and task 8 (last wait per dispatch): no watch or store code here.
  - Tests (unit, in `waits.rs`, fixed `Published`, no clock): coordinator wait; run worker with role file `architect`; run worker with an empty role file as an older `pernix role start` wrote it -> role `worker` (foreman point 4); run worker without file -> `worker`; expert; nested worker (run coordinated by a worker) not shown; handle change keeps the same `wt-` key; unknown reason -> kind `other`.
  - Acceptance: `pause` tests unchanged and green; no Orca method or tick added.
  - Gate: Rust gates, crate `pernix-engine`.

- [x] 7 Engine: one foreman watch line per new question
  - Deps: 6
  - Files: crates/pernix-engine/src/watch.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/tests/watch.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: R8, R9: the foreman hears once that an agent waits, never twice, never when answered. Read design D16-D18, "Error handling" rows on answered and missing since, `docs/architecture/watch-doorbell.md`. Shared with it_1398ec9ec3: `watch.rs`, `core.rs`.
  - Steps:
    1. `git merge origin/main` first.
    2. `events.rs`: `Audience::Foreman`. `watch.rs` `for_key`: passes only keys `foreman(k, terms)` accepts.
    3. When task 6's cache gains a wait whose `wt-` key was not in it before, Core emits a `Watch::notice` with `EventKind::Wait`, `EventDetail::Wait`, identity key = the `wt-` key, `Audience::Foreman`. Journaled per foreman key (sent once, replayed until acked). No notice when a wait ends. No thread, no reply.
    4. R9.5 (D18): at the doorbell ring and at `watch --drain` replay, a `wt-` note whose key is no longer in the `Waits` cache is marked delivered and not sent. No new timer.
  - Tests (`tests/watch.rs`): `Audience::Foreman` passes a foreman key, not an assignee key; a `wt-` note whose wait is gone is dropped at drain; the same key noticed twice owes once.
  - Gate: Rust gates, crate `pernix-engine`.

- [x] 8 Engine and API: start failed while waiting, history and watch line
  - Deps: 4, 7
  - Files: crates/pernix-engine/src/core.rs, crates/pernix-engine/src/events.rs, crates/pernix-api/src/start.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: R4: a start that failed while waiting is recorded once on the item, assignee and foreman each get one watch line. Read design D13-D15, E4, "Error handling" rows on failed dispatch and sealed item. Shared with it_1398ec9ec3: `core.rs`.
  - Steps:
    1. `git merge origin/main` first.
    2. Memory: last wait per dispatch (from task 6's cache). When a dispatch of D5 (assignment or run worker) turns `failed` (`liveness::dispatch_health`) and was seen waiting: append a `StartBlockedLine` (key `sb-` plus 16 hex of `fnv(item, dispatch)`, `reason` Orca's `dispatchStatus`, kind, role, agent, terminal) via `Store::append_start_block`. Never seen waiting (also after a pernixd restart): nothing.
    3. `Core::start_blocked(id, ...)` for the CLI abort: `pernix-api/src/start.rs` `StartPhase::Abort { blocked: Some(r), .. }` calls it after the lease release; role `coordinator`, reason `r`, kind from `pernix_orca::wait_kind(None, Some(r), false)`. Abort without `blocked` unchanged.
    4. Item view folds the lines into History as `Op::StartBlocked`, actor `system`, as `expert_history` does; a line cache like `expert_lines`. `history.jsonl` untouched.
    5. A written append emits one item event (as `self.log.item_experts`) so the normal item watch delivers it once per watcher key: assignee via its item subscription, foreman via its board subscription (R4.2). A key already in the file writes nothing and emits nothing (R4.5). Sealed item: nothing.
  - Tests: none here; task 9 proves it end to end.
  - Gate: Rust gates, crates `pernix-engine`, `pernix-api`.

- [x] 9 Daemon integration test, CLI show, architecture doc
  - Deps: 5, 8
  - Files: crates/pernix-daemon/tests/waits.rs, crates/pernix-orca/src/bin/fake-orca.rs, docs/architecture/assignee-start.md
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: prove the whole path in one test file and document it. Read design "Integration tests", D5, D6, D13-D18. Harness precedent: `crates/pernix-daemon/tests/pause.rs`, `crates/pernix-daemon/tests/item_experts.rs`.
  - Steps (fake-orca, scratch data dir, scripted snapshots, test-triggered reads, no sleeps):
    1. A waiting agent row (`agentWait` with reason `agent-approval-prompt` and `since`) of the open assignment: item `waits`, flag `waiting-human` `agent-blocked`, `BoardEntry.wait`, one foreman watch line, none to the assignee.
    2. The row answered (`agentWait: null`): `waits`, flag and `wait` gone; no line sent.
    3. Same `since` after a pernixd restart: no second foreman line.
    4. A run worker coordinated by the assignee waits, then its dispatch turns `failed`: one `start-blocked` history line; one watch line each to assignee and foreman; none again after a pernixd restart.
    5. `pernix item show` text shows the `Waiting` block, `--json` shows `waits`.
    6. `fake-orca.rs`: change only if it cannot already serve `agentWait` objects and a failed worker row from scripted JSON; then the smallest change.
    7. `docs/architecture/assignee-start.md` Liveness row: waits per item from `worktree.ps` `agentWait`, members (D5), limits (D6), role file line (D7), `starts.jsonl` (D14), R9 foreman line (D17).
  - Acceptance: `crates/pernix-daemon/tests/nospawn.rs` stays green (no Orca write, nothing answers a prompt).
  - Gate: Rust gates, crate `pernix-daemon` (`--test waits --test nospawn`), crate `pernix-orca` if `fake-orca.rs` changed.

- [x] 10 Web: item notice, Needs you line, card tip
  - Deps: 2
  - Files: web/src/item/Notice.tsx, web/src/item/Header.tsx, web/src/item/item.css, web/src/needs/NeedsPage.tsx, web/src/needs/model.ts, web/src/needs/needs.css, web/src/text/flags.ts, web/src/board/Card.tsx, web/src/item/flag-matrix.test.tsx, web/src/item/header-actions.test.tsx, web/src/needs/model.test.ts
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: R2 on the web where the item already shows waits; no new page or view. Read design D10, D19-D24, pictures 1-6 (`docs/specs/2026-12-26-wait-permission/pictures/`).
  - Merge gate: start only after it_e72ec900de is merged to `main` (foreman ruling O2). First `git merge origin/main`. Uses its `AgentTag` (E1, `size="sm"`, `state="blocked"`) and `TermLink` (E3) as built there. Either missing after the merge -> ask.
  - Steps:
    1. `Notice.tsx`: `noticed()` returns `agent-blocked` while `waits` is not empty, after seal, gone terminal and pause, before the expert wait, which joins the same list. Title "An agent waits for you" / "N agents wait for you". One row per wait, oldest first: bold `<Role or expert name> waits for <kind text>`, then `since <HH:MM> · <age>` (tabular figures, fixed line height); E1 then E3 (click focuses through `POST /api/terminal/focus`, failure copies the handle with the tooltip as `focusOrCopy`). Last line "Answer in its terminal. Pernix never answers for you." `role="status"`. Help text names D6 limits in plain words.
    2. Kind texts in `flags.ts`: trust "you to trust the folder", permission "your permission", sign-in "you to sign in", other "your answer". Role names capitalised (`Architect`).
    3. D20: when a wait comes or goes while `scrollY > 0`, a layout effect in `Notice` scrolls by the slot's height change.
    4. `Header.tsx`: the "Open assignments" button and the header's own sentence for `agent-blocked` go (D19).
    5. `NeedsPage.tsx`, `model.ts`, `needs.css`: a row whose entry has `wait` gets one line: same sentence, E1 sm, E3. Desktop: under the title in the Title cell, no new column. Phone: last line of the row meta. Row link and chip unchanged (D21).
    6. `Card.tsx` / `flags.ts`: chip tip names the oldest wait, e.g. "Architect waits for your permission". Border and chip otherwise unchanged (D22).
    7. Nothing answers, dismisses or trusts (R7.2).
  - Tests: `flag-matrix.test.tsx` and `header-actions.test.tsx`: one and two waits (rows, order, no "Open assignments"); `needs/model.test.ts`: row with `wait`.
  - Gate: Web gates, vitest the three test files.

- [x] 11 e2e fake server: wait states and specs for the QA cases
  - Deps: 10
  - Files: web/e2e/fake/fixtures.ts, web/e2e/item.spec.ts, web/e2e/needs.spec.ts, web/e2e/axe.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: QA runs its cases headless on the built web app with the e2e fake server; this task gives it the wait states and extends the existing specs (design "Integration tests"). Read design D19-D23, pictures 2-6.
  - Merge gate: as task 10 (it_e72ec900de merged; `git merge origin/main` first).
  - Steps:
    1. `fixtures.ts`: an item with one wait (Architect, `claude`, `claude-opus-5-5`, permission) and an item with two waits (Architect permission, expert "PostgreSQL DBA" on `agy` trust), handles `term_` plus a uuid, flag `waiting-human` `agent-blocked`, `BoardEntry.wait`. Names as test-cases.md Preconditions once that doc is approved; not yet approved -> ask.
    2. `item.spec.ts`: notice rows, order, last line, no "Open assignments". `needs.spec.ts`: wait line under the title. `axe.spec.ts`: item with two waits, light and dark.
  - Gate: Web gates, then `pnpm run e2e:install` once and `pnpm run e2e --workers=2 e2e/item.spec.ts e2e/needs.spec.ts e2e/axe.spec.ts` (headless).

## Open points

- **P1.** History text of `Op::StartBlocked` (task 2): design gives fields (R4.1) but no wording. This doc sets `<role> start failed while waiting for <kind>: <reason> (<terminal>)`. Coordinator may change it before approval.
- **P2.** Task 2 writes `web/src/text/history.ts` (one arm, needed for typecheck after `Op.ts` changes) before the it_e72ec900de merge gate. It shows no agent tag or handle element, so it does not collide with it_e72ec900de.

## Changelog

- 2026-12-26: first draft, 11 tasks.
