---
status: approved
createdAt: 2026-12-29T19:42:17Z
updatedAt: 2026-12-30T08:46:33Z
approvedAt: 2026-12-29T19:46:38Z
completedAt: 2026-12-30T08:46:33Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Notice when nobody works on an item, and show who has to act

**Spec ID:** 2026-12-29-quiet-items
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

## Shape

```
1 F18 ──> 2 docs ──> 3 rule ──> 4 engine ──┬──> 5 CLI + evidence ──> 7 manuals
                                           └──> 6 web
```

- At most 2 live workers: 5 and 6, then 7 and 6. Their files do not overlap.
- 6 runs in a child worktree. Coordinator: create it from the spec branch, not from `main`.
- One PR for the item. F18 (1) is its first commit.

## All tasks

**Read first:** your block, the named design sections and requirements. Names of new code in the design are proposals. Line numbers are of `aef9a6a56`.

**Agents:** as in each block. Verifiers: claude, `opus`, medium. Foreman, verbatim: "(b) 1 and 2 stay with Haiku high. If the verifier rejects one of them once, the rework goes to opus medium."

**Newer than the design:** "No agent" has no "i", no tooltip and no `worker` field. The approved `design.md` (C2 "No open assignment", C6 `worker`, C7 tooltip of "No agent" and its tests) and `test-cases.md` (TC9, TC10 step 5) still describe them. They stay as they are, so that no approval resets. On this point `tasks.md` wins.

- Reason: foreman's check on the real Orca. When the coordinator's terminal closes, `coordinator_handle` of the run becomes null, so Pernix can not get from the old coordinator to the run. No other way to find the worker: rare case.
- QA: TC9 keeps steps 1 and 3 without the "i". TC10 step 5 goes.
- The closeout worker writes this difference into `closeout.md`: design C2, C6, C7 and tests, TC9 and TC10 step 5.

**Rigs** (1, 5, QA). Foreman, verbatim: "(a) In the rigs the steps of the human go only through the web session route that the example host has for tests. No agent gives itself the human identity on a real check, not on a scratch daemon either. Where that route is missing, the step is blocked."

**Tests:** only those named in the block, from the design lists. Clock injected: no sleep, no wall clock, no fixed timeout. Write the test first, run it, keep the red output. A test of a new function or command can not be red by result: say so instead of showing a compile error as evidence.

**Files:** need a file outside your list? Ask the coordinator first. Exception, no question: a test or fixture that only needs the new optional field or enum arm to compile. Name it in your report.

**Rust gates.** `S` = your `mktemp -d` dir, printed. `export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR="$S/target"`. Each command under `caffeinate -i -s nice -n 15`, a hard timeout, `-j 4`, one at a time.

1. Fake binaries first:
   - `cargo build --locked -p pernix-cli --bin pernix`
   - `cargo build --locked -p pernix-orca --features fake --bin fake-orca`
   - `cargo build --locked -p pernix-store --features fake --bin fake-gh`
   - `cargo build --locked -p pernix-store --features fake --bin fake-upload-pack`
2. `cargo fmt --all --check`
3. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
4. `cargo clippy --workspace --all-targets --locked -- -D warnings`
5. `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
6. `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
7. `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
8. `cargo test --locked --all-features --no-fail-fast -p <crate>` for each crate in the block's Gate line. Scratch `HOME`, and `PATH` of only the cargo and rustc dir, `/usr/bin`, `/bin`, `/usr/sbin`, `/sbin`. With a scratch `HOME`, set `CARGO_HOME` and `RUSTUP_HOME` to the real ones.

The full workspace suite runs in CI.

**Web gates.** `pnpm_config_store_dir` and `pnpm_config_cache_dir` in `S`, `pnpm_config_verify_deps_before_run=false`. `pnpm store path` must print `S`. Under `nice -n 15`:

1. `pnpm --dir web install --frozen-lockfile`
2. `pnpm --dir web run typecheck`
3. `pnpm --dir web run lint`
4. `pnpm --dir web test --maxWorkers=2`, all tests
5. `pnpm --dir web run build`, with its size check
6. `pnpm --dir web run e2e --workers=2`, all tests, headless, after the build

**Size.** 2, 3 and 4 add short texts and types to the entry. Entry has 253 B left before the check fails. If the build of 2, 3 or 4 fails on `entry` or `ItemPage.tsx` only: report the number, change no size line. 6 sets both lines (foreman's ruling). Any other part, or a new import, preload or entry module: stop and ask.

**Generated types** under `web/src/api/`: written by the `pernix-model` ts test, committed by the task that changes the wire. At most 8 new files per commit, else ask first.

**Report** in `worker_done`: commit, files outside the list, each gate with exit code and pass count, red output before and green after, what is unverified. Home paths out of all output.

**Approved look** for every task that touches `web/`: attachments of the item, last post of the coordinator with pictures in th_66c7c94103. Read them with `pernix item download it_885cf49669 <id> -o <scratch file>`.

| Attachment | Picture |
|---|---|
| `at_28b61c8b86`, `at_2a74d41b9b` | Board, dark and light |
| `at_37cf8f9dd8` | Phone board, dark |
| `at_62811efaa9`, `at_be55b8e1c4` | Item page, dark, desktop and phone: eight states |
| `at_93db4759d1`, `at_f38f6bd961` | Card with the tooltip open, desktop and phone |

- Labels: grey outlined "Inactive for 20m" and "Waits until 15:00" with "i", filled red "Agent stopped 35m" with "i", "No agent 8h", "Waiting on foreman 42m". "Blocked 3h" and "Inactive for 20m" side by side. A working agent has no new label. No "last change" anywhere.
- The design is newer than the pictures in one point: the tooltip starts with a capital letter. "No agent" has no "i", as in the pictures.
- 2, 3 and 4 change no look: only the texts and types that the compiler asks for.

## Files shared with other open items

`it_4d170cf0e7` is In Progress (its list: its tasks.md). `it_56b7d99f8d` waits for it and has no tasks.md yet (its list: its design.md).

| Files | This item | Also in |
|---|---|---|
| `crates/pernix-engine/src/core.rs` | 1, 2, 3, 4 | `it_4d170cf0e7` |
| `crates/pernix-engine/src/lib.rs` | 4 | `it_4d170cf0e7` |
| `crates/pernix-engine/tests/consult.rs` | 1, 4 | `it_4d170cf0e7` |
| `crates/pernix-model/src/wire.rs`, `crates/pernix-model/tests/ts.rs`, `crates/pernix-model/tests/wire_roundtrip.rs` | 2, 3, 4 | `it_4d170cf0e7` |
| `crates/pernix-api/src/errors.rs` | 2, 3 | `it_4d170cf0e7` |
| `crates/pernix-api/src/routes.rs` | 2, 5 | `it_4d170cf0e7` |
| `crates/pernix-cli/src/forms.rs`, `crates/pernix-cli/tests/commands.rs`, `crates/pernix-cli/tests/parity.rs` | 2, 5 | `it_4d170cf0e7` |
| `crates/pernix-cli/src/out.rs` | 5 | `it_4d170cf0e7` |
| `crates/pernix-cli/src/cli.rs` | 2, 5 | `it_56b7d99f8d` |
| `web/src/api/index.ts` (generated) | 2, 3, 4 | `it_4d170cf0e7` |
| `web/e2e/fake/fixtures.ts`, `web/e2e/fake/server.ts` | 6 | `it_4d170cf0e7`, probably `it_56b7d99f8d` |
| `web/scripts/size-limits.mjs` | 6, lines `entry` and `ItemPage.tsx` | probably `it_56b7d99f8d`, lines of its Settings parts |
| `src/pernix/skills/pernix/SKILL.src.md` and its three generated `SKILL.md` | 7 | `it_4d170cf0e7` |

- In all three: no file for certain. Closest are the two files of the e2e fake server.
- `core.rs`: this item and `it_4d170cf0e7` only.
- Settings page parts (`web/src/system/`): the other two only.
- Item page parts: this item changes `Header.tsx`, `Notice.tsx`, `ItemPage.tsx`. `it_56b7d99f8d` changes `web/src/item/Experts.tsx`, which this item does not touch.

- **Merge order:** `it_4d170cf0e7`, this item, `it_56b7d99f8d`. If this item is ready first, it goes first: nothing here needs the other two.
- Who comes second merges `origin/main` into the branch, regenerates `web/src/api/` and `pernix/` by their commands instead of merging them by hand, and runs all gates again. No rebase, no force push.
- `it_4d170cf0e7` uses the same `Slot::machine()`. It exists on `main`: neither item adds a second one.

## Tasks

- [x] 1 F18: a second computer does not end the work of an agent it can not see
  - Files: crates/pernix-model/src/assignment.rs, crates/pernix-model/src/flag.rs, crates/pernix-store/src/lines.rs, crates/pernix-store/tests/format.rs, crates/pernix-store/tests/roundtrip.rs, crates/pernix-rules/src/assignment.rs, crates/pernix-rules/src/restart.rs, crates/pernix-rules/src/transition.rs, crates/pernix-rules/src/flags.rs, crates/pernix-rules/tests/flags.rs, crates/pernix-rules/tests/start_request.rs, crates/pernix-rules/tests/support/mod.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/liveness.rs, crates/pernix-engine/tests/consult.rs, web/src/api/AssignmentView.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: only the computer that started an agent ends its assignment for a gone terminal (R12.1, R12.2 for F1 and F8, R12.3, R12.5). Design C2a, "Record", `home`, "Not home", "Defect F18".
  - Step 1, test only: in `crates/pernix-engine/tests/consult.rs`, with the pair of engines of `two_computers` (line 1115). `mac-a` starts an agent, the item syncs to `mac-b`, whose Orca has no such terminal. Expected on `mac-b`: record open, no `AssignmentEnded`, no dead-worker line, no flag. Counter-check: a record of this computer with a gone terminal still ends. The test uses no new field, so it fails on `main` by its result: ended as `dropped` by `system`. Keep that output.
  - Step 2, by hand on unfixed code: two clones of one bare scratch repo, `git config --local pernix.machine` set to two names and the same `pernix.user` before the first start, two `pernixd` with own `--data-dir`, scratch HOME and `--orca-user-data`, each with its own fake Orca. Pattern: `two_daemons_one_remote`, `crates/pernix-daemon/tests/sync.rs:76`. Start on A, sync, show the item on B: assignment ended. Keep commands and output.
  - Step 3, fix: `AssignmentRecord.machine`, optional, left out when empty, with its store line. Filled from `Slot::machine()` (`crates/pernix-engine/src/core.rs:291`) at start, restart and dispatch. One function `home(item, here)`. Not home: record left out of `Core.open` (`core.rs:5343`), and `Observations.elsewhere` keeps `no-heartbeat` quiet (`flags.rs:214`). No name in the record, or no record: as today.
  - One more row beside the counter-check, with the fix: the same record without a computer name and with a gone terminal ends on `mac-b`, as today (R12.5). An item without any record: review, same branch of `home`.
  - A command of an agent or the human still ends the record on any computer.
  - Step 4: the steps of 2 again on the fix. B keeps the assignment open.
  - Gate: Rust gates, crates `pernix-model`, `pernix-store`, `pernix-rules`, `pernix-engine`, `pernix-daemon`. Web: typecheck, if a type under `web/src/api/` changed.
  - Evidence for the PR body, F18: hand output before and after, cause as file:line, name of the red test with its output.
  - Acceptance: both checks of step 1 green. One commit with nothing of 2 to 7 in it, green alone.

- [x] 2 Outdated docs: back to draft, or one decision
  - Deps: 1
  - Files: crates/pernix-model/src/docs.rs, crates/pernix-model/src/history.rs, crates/pernix-model/src/command.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-store/src/lines.rs, crates/pernix-store/src/text.rs, crates/pernix-store/tests/format.rs, crates/pernix-store/tests/roundtrip.rs, crates/pernix-rules/src/docs.rs, crates/pernix-rules/src/transition.rs, crates/pernix-rules/src/table.rs, crates/pernix-rules/src/lib.rs, crates/pernix-rules/src/idem.rs, crates/pernix-rules/tests/docs.rs, crates/pernix-rules/tests/support/mod.rs, crates/pernix-api/src/errors.rs, crates/pernix-api/src/routes.rs, crates/pernix-engine/src/kind.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/migrate.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/line.rs, crates/pernix-cli/tests/commands.rs, crates/pernix-cli/tests/parity.rs, web/src/api/Op.ts, web/src/api/Action.ts, web/src/api/CmdTag.ts, web/src/api/CommandKind.ts, web/src/api/RuleError.ts, web/src/api/DocState.ts, web/src/api/Outdated.ts, web/src/api/index.ts, web/src/text/history.ts, web/src/text/history.test.ts, web/src/text/rules.ts, web/src/text/rules.test.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: a doc that is out of date stops waiting for approval (R7.1 to R7.13). Design C5, "Always one line" in C3.
  - Test first, `crates/pernix-rules/tests/docs.rs`: new requirements while the design waits for approval. Red by result: the design still waits.
  - Build: `DocState.outdated`, ops `DocOutdated` and `DocDecided`, `pernix doc decide <id> <doc> --fits|--matters --reason <text>`, `RuleError::DocDecisionOpen` with the command in its text. Exactly the cases, order and limits of C5.
  - Easy to miss: `DocDecided` stands before `DocReset`. `qa_send_back` gets the arm for `DocOutdated` with `asked: false`. The human, `via verbal` and a move with the human's quote are never refused. `outdated` is cleared whenever the doc leaves approved.
  - Watch line: one line, title shortened first, command added by the CLI after the cut. The shortening of `submitted_missing` (`crates/pernix-engine/src/kind.rs:387`) becomes one function for both.
  - Rows in `docs.rs` for two requirements the design list does not name:
    - R7.11: in the `--fits` row the coordinator is replaced while the decision is open. The new one answers, and it counts. No extra row.
    - R7.12: requirements newer than the approved design, no `outdated` field, as in items from before the change. `tasks` can be submitted, and `doc decide` is refused: no open decision.
  - Tests: the `docs.rs` list of the design, a `DocOutdated` row in `clean_rule` (`kind.rs`), `doc decide` through the command route with its exit codes 2 and 10.
  - Gate: Rust gates, crates `pernix-model`, `pernix-store`, `pernix-rules`, `pernix-api`, `pernix-engine`, `pernix-cli`, `pernix-daemon`. Web gates 1 to 5.
  - Acceptance: 11:17 of R11.1 holds: design back to draft, history names the cause. An item from before this change has no open decision.

- [x] 3 The quiet rule, pure
  - Deps: 2
  - Files: crates/pernix-model/src/item.rs, crates/pernix-model/src/flag.rs, crates/pernix-model/src/history.rs, crates/pernix-model/src/command.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-store/src/lines.rs, crates/pernix-store/src/text.rs, crates/pernix-store/tests/roundtrip.rs, crates/pernix-rules/src/quiet.rs, crates/pernix-rules/src/wait.rs, crates/pernix-rules/src/flags.rs, crates/pernix-rules/src/deps.rs, crates/pernix-rules/src/transition.rs, crates/pernix-rules/src/lib.rs, crates/pernix-rules/src/idem.rs, crates/pernix-rules/tests/quiet.rs, crates/pernix-rules/tests/wait.rs, crates/pernix-rules/tests/flags.rs, crates/pernix-rules/tests/types.rs, crates/pernix-rules/tests/support/mod.rs, crates/pernix-api/src/errors.rs, crates/pernix-engine/src/kind.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/core.rs, crates/pernix-cli/src/line.rs, web/src/api/Op.ts, web/src/api/Action.ts, web/src/api/CmdTag.ts, web/src/api/CommandKind.ts, web/src/api/RuleError.ts, web/src/api/FlagReason.ts, web/src/api/Nudge.ts, web/src/api/OpenStep.ts, web/src/api/index.ts, web/src/text/history.ts, web/src/text/history.test.ts, web/src/text/rules.ts, web/src/text/rules.test.ts, web/src/text/labels.ts, web/src/text/flags.ts, web/src/text/flags.test.ts, web/src/needs/waits.ts, web/src/item/Header.tsx, web/src/item/Notice.tsx, web/src/item/flag-matrix.test.tsx
  - Agent: claude:opus:medium
  - Verify: standard
  - Purpose: one pure function says who has to act, when to wake and when red (R1, R3, R4.1, R4.2, R4.4, R4.5, R5 without the CLI, R6, R8.2 to R8.4, R9, R11). Design C1, C3 table and one-line rule, C4, C6 first two points. No clock, no I/O. The engine does not call it yet.
  - Test first: in `flags.rs`, an open question to the human hides the foreman label for a doc. Red by result.
  - Build: `judge`, `stopped_by_dependency`, `Item::newest`, open step table, `Wait` command with its refusals, ops `Nudge`, `Waits`, `WaitEnded`, reasons `agent-stopped`, `no-agent`, `asked`, `close`. `flags()` becomes a visitor and still gives one flag per kind.
  - `no-agent` has no `worker` field: see All tasks.
  - Easy to miss: `Blocked` is never read as an excuse. An early wait end gives no new wake-up. After a used wake-up red comes 15 minutes after the new stop. A foreman step counts from `raised_at`, so a timer back at zero sends no second wake-up.
  - Rows in `tests/quiet.rs` for two requirements the design list does not name:
    - R4.4: no open assignment for 5 minutes, while a recorded wait runs and CI is pending: red "No agent".
    - R12.4: in the row with lines out of time order, the line that sync appended late is a thread post from the other computer, newer than the wake-up. It allows one new wake-up. No extra row. Judging as if alone: review, every engine test in 4 runs on the home computer.
  - Tests: the lists for `tests/quiet.rs`, `tests/flags.rs`, the wait command, and rows `Nudge` and `Waits` in `clean_rule`. The four worked examples are tables of time, event, labels, messages.
  - Gate: Rust gates, crates `pernix-model`, `pernix-store`, `pernix-rules`, `pernix-api`, `pernix-engine`, `pernix-cli`, `pernix-daemon`. Web gates 1 to 5.
  - Acceptance: every row of R11.1 to R11.4 is a row of a test. No timer, message or label reaches a running Pernix yet, except R8.2 to R8.4 and `close`.

- [x] 4 Engine: who works, timers, wake-ups, fields for board and CLI
  - Deps: 3
  - Files: crates/pernix-model/src/flag.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-rules/src/quiet.rs, crates/pernix-rules/src/flags.rs, crates/pernix-rules/tests/quiet.rs, crates/pernix-engine/src/quiet.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/liveness.rs, crates/pernix-engine/src/waits.rs, crates/pernix-engine/src/watch.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/tests/quiet.rs, crates/pernix-engine/tests/consult.rs, crates/pernix-engine/tests/liveness.rs, crates/pernix-api/src/bell.rs, web/src/api/BoardEntry.ts, web/src/api/ItemView.ts, web/src/api/FlagReason.ts, web/src/api/Standing.ts, web/src/api/StandingWait.ts, web/src/api/index.ts, web/src/text/flags.ts
  - Agent: claude:opus:medium
  - Verify: standard
  - Purpose: the rule runs (R1, R2, R3.5, R3.7, R4, R5.8, R6, R9, R10.4, R10.6 fields, R12.2, R12.4 to R12.6). Design C2, C2a last point, C3 audience, C6 wire, "Error handling".
  - Checked by the foreman on the real Orca: the run loses its coordinator when his terminal closes. So no `worker` field, no change of `workers_of`, and not the design test "Coordinator's record ended, its worker works". The flag "No agent" stays.
  - Test first, with what exists: agent stops, clock 15 minutes on, coordinator's key is owed one event. Red by result: owed none. This is the red test of the standstill.
  - Build: `facts` by the table in C2, timers in memory, calls after `observe_orca`, after a command on an active item and in `bell_job(now)`. `bell_due()` returns the earlier time. No timer: no check, no wake of the loop. Audience `Only(coordinator | foreman)`. `standing` on `BoardEntry` and `ItemView`. `raisedAt` as in C6. Not home: no `judge`.
  - Rows in `crates/pernix-engine/tests/quiet.rs` for three requirements the design list does not name:
    - R2.3: coordinator stopped, a helper waits on a prompt for a person, 40 minutes: "Waiting on you", no quiet time, no line.
    - R2.5: the row "helper works while the coordinator is stopped" also has an idle foreman in its snapshot. Still nothing. No extra row.
    - R2.6: coordinator without a state from Orca. Last output 59 s ago: works. 60 s ago: quiet time starts.
  - Tests: the engine list under "Integration tests" of the design. The test of 1 gets 40 more minutes: no line, no `standing`, no red on the other computer.
  - Gate: Rust gates, crates `pernix-model`, `pernix-rules`, `pernix-engine`, `pernix-api`, `pernix-daemon`, `pernix-cli`. Web gates 1 to 5.
  - Evidence for the PR body, standstill: name of the red test, output before and after, cause as file:line (F1, F2).
  - Acceptance: one wake-up, one foreman message, none twice after a restart. An idle daemon without active items wakes no more often than before (`idle_allocs`, `bell` tests green).

- [x] 5 CLI: record a wait, print the states, evidence of the standstill
  - Deps: 4
  - Files: crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/line.rs, crates/pernix-cli/tests/commands.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-api/src/routes.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: agents record a wait and read every state in words (R5.1, R5.2, R10.2, R10.4, R10.6, R10.7, R10.9). Design C4, C6 last point.
  - Build: `pernix item wait <id> --for <foreman|text> --until <utc>`, refusals as in the table of C4. `item show` and `item list` print the words of the board and the tooltip text in one line, open decisions included: `Waits until 15:00: load test`, `Agent stopped 35m: woken at 14:00, without a result`. Local time. `--json`: the fields, unchanged.
  - Tests: `item wait` through the command route with exit codes, `--json` of `item show` and `item list`.
  - Gate: Rust gates, crates `pernix-cli`, `pernix-api`, `pernix-daemon`.
  - Evidence for the PR body, standstill, by hand: two scratch rigs side by side, one built from `aef9a6a56`, one from this branch. Each: scratch HOME, data dir, repo and fake Orca, one Spec item in Specifying, coordinator with one sign of life, then `done`. Run 35 real minutes, with short waits in the foreground. Foreman, verbatim: "Under caffeinate, and the start time and end time in the output." Unfixed: no line, no flag. Fixed: wake-up at 15, "Agent stopped" and one foreman message at 30. Show commands and output of `item show` and `watch --drain`. This is the only run in real time: all other minutes are proven by the injected clock.
  - Acceptance: CLI words equal the board's words of R10.1.

- [x] 6 Web: chips, "i" tooltip, item page
  - Deps: 4
  - Files: web/src/text/labels.ts, web/src/text/flags.ts, web/src/text/flags.test.ts, web/src/time.ts, web/src/board/Card.tsx, web/src/board/Column.tsx, web/src/board/BoardPage.tsx, web/src/board/tips.ts, web/src/board/drag.ts, web/src/board/board.css, web/src/board/board.test.tsx, web/src/ui/FlagChip.tsx, web/src/ui/atoms.css, web/src/ui/icons.ts, web/src/item/Header.tsx, web/src/item/Notice.tsx, web/src/item/ItemPage.tsx, web/src/item/item.css, web/src/item/item.test.tsx, web/src/item/flag-matrix.test.tsx, web/src/item/header-actions.test.tsx, web/scripts/size-limits.mjs, web/e2e/card-tips.spec.ts, web/e2e/fake/fixtures.ts, web/e2e/fake/server.ts
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: the board and the item page show who has to act (R10.1, R10.2, R10.4, R10.5, R10.7 to R10.10, R12.6). Design C7. Look: "Approved look" above, look at all seven pictures first.
  - Test first: rows of `standing` against chip texts in `board.test.tsx`. Red by result: the chip is not there.
  - Build: as in C7. Chips and tooltip of today, no new component. "No agent" gets no "i" and no tooltip, and no test row for `worker`: see All tasks.
  - Easy to miss: a tap on the "i" does not open the item and starts no drag. 44 px target on touch, card not taller. Item dialog over the board shows one tooltip. Escape closes the tooltip only. The name for the screen reader holds the text. No sentence repeats a label.
  - Size: set `entry` and `src/item/ItemPage.tsx` in `web/scripts/size-limits.mjs` to the final measured numbers. Add `src/item/Header.tsx > src/board/tips.ts` to `LAZY_IMPORTS`. Report old line, new line and measured size of each part that grew, for the PR body. No other line, unless the build names it: then ask.
  - Tests: the web list of the design: one table in `board.test.tsx` and `item.test.tsx`, one test in `card-tips.spec.ts`.
  - Gate: all web gates.
  - Evidence: headless screenshots of the same seven views with the e2e fake server, next to the approved ones. Name each difference. Keep them in scratch and give the coordinator the paths before you delete anything.
  - Acceptance: every row of R10.1 shows as in the pictures, dark and light, desktop and phone.

- [x] 7 Agent manuals
  - Deps: 5
  - Files: src/pernix/skills/pernix/SKILL.src.md, src/pernix/skills/pernix-coordinator/SKILL.src.md, src/pernix/agents/pernix-foreman.src.md, pernix/skills/pernix/SKILL.md, pernix/skills/pernix-coordinator/SKILL.md, pernix/agents/pernix-foreman.md, pernix/agy/skills/pernix/SKILL.md, pernix/agy/skills/pernix-coordinator/SKILL.md, pernix/agy/agents/pernix-foreman.md, pernix/opencode/skills/pernix/SKILL.md, pernix/opencode/skills/pernix-coordinator/SKILL.md, pernix/opencode/agents/pernix-foreman.md, crates/pernix-rules/tests/fixtures/render, tests/fixtures/golden, tests/unit/pernix-manuals.test.mjs, tests/unit/pernix-skill.test.mjs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: a woken agent knows what to do (R5.12, R7.3, R7.4, constraint "agent manuals"). Design C8, each bullet.
  - Edit only the sources under `src/pernix/`. Write the generated files with `node scripts/build.mjs`. If it writes other paths than listed, that is fine: name them.
  - Role sources change the render goldens of `pernix-rules`: update them in this commit, and check that the diff holds only your text.
  - Tests: no new one. Change a manual test only where it names a text you changed.
  - Gate: `node scripts/build.mjs --check`. `node --test --test-concurrency=1 tests/unit/*.test.mjs`. `cargo fmt --all --check`. `cargo test --locked --all-features --no-fail-fast` for `pernix-rules`, `pernix-engine`, `pernix-cli`, with fake binaries and `PATH` as in All tasks.
  - Acceptance: every command in the manuals runs as written against the CLI of 5 (`--help` is enough).

## Changelog

- 2026-12-29: first draft. Foreman: check early if Orca keeps the worker, in 4.
- 2026-12-29: rows named for R2.3, R2.5, R2.6, R4.4, R7.11, R7.12, R12.4, R12.5. No new test file.
- 2026-12-29: foreman: Orca does not keep the coordinator of a run, so "No agent" has no "i" and no `worker`. Rulings (a) and (b), times of the 35 minute run, F18 decided as first commit.
