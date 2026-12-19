---
status: approved
createdAt: 2026-12-19T17:58:56Z
updatedAt: 2026-12-19T22:18:35Z
approvedAt: 2026-12-19T18:08:39Z
completedAt: 2026-12-19T22:18:35Z
---

# Tasks: New board cards (direction A, icon row)

**Spec ID:** 2026-12-19-board-cards
**Requirements:** [requirements.md](./requirements.md) (approved, R1-R9)
**Design:** [design.md](./design.md) (approved)
**Item:** it_3e282aae61

## DAG shape

```
1 ──> 2 ────────────> 6
 └──> 3 ──> 4 ──────> 6
       └──> 5 ──────> 6
```

- Live workers <= 2.
- Pairs that can run together share no file: 2 with 3, 4 or 5, and 4 with 5.
- 1 is small: wire type plus generated TypeScript. After it, web work runs against the fake server while 2 builds the Rust part.
- 1 and 6 run in the spec checkout. 2, 3, 4, 5 run in own child worktrees based on the spec branch, merged back on done.
- **Generated files** `web/src/api/StartAgent.ts`, `StartAgentState.ts`, `BoardEntry.ts`, `index.ts`: only task 1 writes them, with `cargo xtask gen-ts`.
- `web/scripts/size-limits.mjs`: only task 6 writes it.
- One PR for the whole spec. No release, version bump or tag.

Code was read at `cf4d6034`. Find code by symbol name. Line numbers move.

### Deviations from design.md (coordinator, msg_661b59d03f4d)

Reviewer: not findings.

- **D1.** Design says `move-*` specs pass unchanged. `web/e2e/move-keyboard.spec.ts` expects the exact description "Press M to move", and R6.8 changes that text. Task 4 changes that one expected string, nothing else in `move-*`, `drag*`, `copy*`, `swipe`, `nested`.
- **D2.** Design puts UT2 in `crates/pernix-engine/tests/board.rs`. That file has no `Core` to start items with. UT2 goes into `crates/pernix-engine/tests/limit.rs`, which has one. Same cases.

## All tasks

### Rules

- Read first: requirements and design sections the task names, this section, STANDARDS block of your dispatch.
- Item attachments: report `board-cards-design.md`, sheet `board-cards-build-sheet.md`, pictures. Get one with `pernix item download it_3e282aae61 <name> -o <path in your scratch dir>`.
- Build only what the task says. Task unclear, or code contradicts task or design -> `orca orchestration ask`, never guess.
- Write only files in Files. Compiler or a failing test names another file -> ask first.
- Verifier: claude-opus-5-5, medium. A task that fails review twice goes to claude-opus-5-5, medium.
- Fakes only. Never call real `orca` (except `orca orchestration` mail to your coordinator), `claude`, `agy`, `opencode`. Real `pernix` only for `item download`. Never touch installed `pernixd`, its login service, its data dir, `~/.local/bin`, `~/Library/LaunchAgents`. Never `gh auth`. Listeners on loopback only.
- Only tests the task names. None may depend on wall clock, sleep or fixed timeout. Each edited expectation follows from a rule in the task, never to hide a failure.
- Committed text holds no real user name, home path, private repo name or token-shaped text.
- Headless only: no desktop, browser extension or permission dialog.
- Quoted heredocs only (`<<'EOF'`). Commit on your branch, small plain messages, no co-author line. Add files by name, never `git add -A`. No push, PR, rebase, tag, CI rerun.
- No new dependency.
- Scratch: one dir from `mktemp -d`. Delete at the end with `rm -rf` on its literal printed absolute path, in its own command.
- Every long command as `caffeinate -i -s timeout 1800 <command>`. Record `pmset -g batt` per run: below 30 % -> ask. Free disk below 8 GiB -> ask.

### Fake Orca for every run outside `cargo test`

Without an `orca` on `PATH`, `pernix` and `pernixd` run the installed Orca app (`crates/pernix-orca/src/cli.rs`, `resolve` and `app_paths`, line 292). An empty or short `PATH` does not protect. So each step that runs a built `pernix`, `pernixd` or `web_host`:

- `pernix`: fake `orca` first on `PATH`. It has no flag for it.
- `pernixd run`: always `--orca-cli <fake>` and `--orca-user-data <dir of the fake runtime>`. Without the second one it connects to the live Orca socket.
- Check before the start that the fake is the one found. Else stop and ask.

**Scratch daemon, commands that work** (tried on this code). Kit is in `docs/specs/2026-12-18-priority-size/test-cases.md` (`kit/lib`) and `docs/specs/2026-12-19-board-cards/test-cases.md` (`kit/more`).

1. `bash`, not `zsh`. Run steps 1 and 2 of "Preconditions" in this spec's `test-cases.md`: they set `X`, `W`, `K`, `NEW`, unset the `ORCA_*` names, write the kit and build its helper.
2. Build, no web needed:

   ```bash
   CARGO_TARGET_DIR=$NEW cargo build --locked -p pernix-cli --bin pernix -p pernix-daemon --bin pernixd \
     -p pernix-orca --features pernix-orca/fake --bin fake-orca
   ```

3. Start, in a subshell:

   ```bash
   export Q=$(mktemp -d $X/c.XXXX); . $K/lib; . $K/more
   w1 $NEW || exit 1
   [ "$(clean /usr/bin/which orca)" = "$M/bin/orca" ] || { echo "STOP: not the fake orca"; stop_all; exit 1; }
   ```

   `w1` makes the same check before it starts `pernixd`, and starts it with both flags. `kit/lib` alone is not safe: its `clean` has no `orca` on `PATH`. Always source `kit/more` after it, and never use `world` + `up` without `w1`.
4. `fm <args>` runs `pernix` as foreman, `ag <args>` as another agent. Never call `$NEW/debug/pernix` directly. End: `stop_all`.

**Already safe, no extra step:**

- `web_host`: `Daemon::new` links the fake into its scratch dir and fails when `fake-orca` is not built (`crates/pernix-daemon/tests/support/mod.rs:475`, `:245`). `opts` passes it as `orca_cli` with the fake runtime's dir (`:569`, `:570`), takes every dir with an `orca` off the child `PATH` (`:559`), and stops when the CLI is not under the scratch root (`:593`). A copy of the example is safe while it uses `Daemon::new` and leaves `orca_cli` alone.
- `pnpm run e2e:daemon`: `web/scripts/e2e.mjs:13` drops `ORCA_*`, `:15` sets a scratch `HOME`. It starts only `web_host` (`web/e2e-daemon/setup.ts`, `startHost`) and runs only `pernix open --no-browser` (`web/e2e-daemon/test.ts`, `openUrl`). `open` never looks for `orca`: only `item start`, `role start`, `worker` and `spec` commands do (callers of `orca_source` in `crates/pernix-cli/src`). It does not put a fake on `PATH`: a spec of yours must not run any other `pernix` command. Seed over HTTP.

### Evidence

- Repo does not hold PR pictures. Earlier PRs attach them to the Pernix item. Same here: worker collects, coordinator attaches to it_3e282aae61 and names them in the PR.
- Tasks 3 and 6: second dir from `mktemp -d` for evidence. Name its absolute path in `worker_done`. Do not delete it: coordinator does after upload. Fixture data only, no private names.
- File names: `<what>-<width>-<light|dark>-<before|after>.png`, text outputs as `.txt`.

### Rust gates

Setup, once per shell:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR=<your scratch dir>/target
unset CLAUDE_CONFIG_DIR ORCA_TERMINAL_HANDLE ORCA_PANE_KEY ORCA_WORKTREE_ID ORCA_AGENT_LAUNCH ORCA_AGENT_LAUNCH_TOKEN
```

`env | grep ORCA_` in that shell: unset the rest by name. Use another shell for `orca orchestration`.

1. `cargo clean -p <member>` for each workspace member you build, then fakes:
   - `cargo build -p pernix-orca --features fake --bin fake-orca`
   - `cargo build -p pernix-store --features fake --bins`
   - `cargo build -p pernix-cli --bin pernix`
2. `cargo fmt --all`, then `cargo fmt --all --check`
3. CI clippy lines:
   - `cargo clippy --workspace --all-targets --locked -- -D warnings`
   - `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
   - `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
   - `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
   - `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
4. `cargo test --workspace --all-features --no-fail-fast --locked`
5. `cargo test -p pernix-model -p pernix-orca --locked`

Failure in code you did not touch: clean those members, rerun once, then report.

### Web gates

Setup, once per shell, node 22.18.0:

```sh
export pnpm_config_store_dir=<your scratch dir>/pnpm-store
export pnpm_config_cache_dir=<your scratch dir>/pnpm-cache
export pnpm_config_verify_deps_before_run=false
```

Run pnpm 12.18.0 through its `bin/pnpm.mjs` (corepack shim is broken). `pnpm store path` must print your scratch dir before install. Compare `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`:

1. `pnpm install --frozen-lockfile`
2. `pnpm run typecheck`, `pnpm run lint`, `pnpm test`
3. Build, tasks 3, 4, 5: four commands, each on its own, because `pnpm run build` stops at the size check:
   - `pnpm exec vite build`
   - `node scripts/check-dist.mjs`
   - `node scripts/check-size.mjs`
   - `node scripts/compress.mjs`
4. Build, tasks 1 and 6: `pnpm run build`.
5. `pnpm run e2e:install` once, then `pnpm run e2e` (whole suite, desktop and mobile). It tests `web/dist`: build first, also after each change.

**Size check in tasks 3, 4, 5** may exit 1. Not a failed gate. Put its complete error lines and the `entry` line into `worker_done`. Only errors of the design table "Bundle size" may appear: the named parts, `src/board/glyphs.tsx`, the four preload names, the two new `import()` pairs. Any other error, or entry above 50145 B -> ask coordinator with numbers. Never edit `size-limits.mjs`, never trim a feature.

### Before the PR (coordinator)

All tasks merged back: run Rust and web gates once on the spec branch.

PR text carries:

1. What changed: card, tooltips, icon sheet, board data. Optional field `startAgent`, PROTOCOL stays 9, no stored data changes.
2. Both contrast faults: steps and output on unfixed code (task 3), cause (`web/src/ui/atoms.css`, `.px-pip--approved`; `web/src/board/board.css`, `.px-board--dim .px-card`), fix, same steps after it (task 6), test that was red before (`axe: offline board`).
3. Pictures of task 6, attached to the item. Which is from the real app, which from the fake server. Five effort levels at real size, light and dark.
4. Size lines changed, with old and new bytes and reason.
5. D1 and D2 above.
6. Unverified: no real screen reader, no real phone, Linux and Windows only through CI. Known weak spot of effort from design "Data and wire changes".

### Requirements to tasks

| Task | Criteria |
| --- | --- |
| 1 | 5.1 (shape) |
| 2 | 3.1-3.4, 3.7-3.9 (data), 5.1, 5.2, 5.3 (frames) |
| 3 | 1.1-1.8, 2.1-2.6, 3.1-3.12 (card), 4.1-4.5, 6.7, 8.1-8.4, 9.1, 9.2 |
| 4 | 6.1-6.6, 6.8, 6.9 |
| 5 | 5.3 (web), 7.1-7.4 |
| 6 | 3.13, 8.4 (measured), Constraints: pictures, bundle size |

## Tasks

- [x] 1 Wire type `StartAgent` and generated TypeScript
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-engine/src/core.rs, web/src/api/BoardEntry.ts, web/src/api/StartAgent.ts, web/src/api/StartAgentState.ts, web/src/api/index.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: fixed shape both sides build on (R5.1). Nothing fills it yet. Read design "Data and wire changes".
  - Steps:
    1. `wire.rs`, beside `BoardEntry`: `StartAgent { state: StartAgentState, agent: Option<AgentName>, model: Option<ModelName>, effort: Option<Effort> }` and `enum StartAgentState { Planned, Started, Missing }`. Same `ts` and `serde` attributes as neighbours: struct camelCase, enum kebab-case. Both `Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize`. The three options are always sent, as `null` when empty. Doc comment per state: planned = entry of next start, started = agent that really started, missing = next start has no usable agent.
    2. `BoardEntry`, last field: `pub start_agent: Option<StartAgent>` with `#[serde(default, skip_serializing_if = "Option::is_none")]` and `ts(optional)`, as `category`.
    3. Export both types from `lib.rs` the way other wire types are, if they are.
    4. `core.rs` `Core::entry`: `start_agent: None`. Task 2 fills it.
    5. `wire_roundtrip.rs`, existing `BoardEntry` literals: first gets `Some` with state `Started`, agent, model and effort set. Second gets `Some` with state `Missing` and three `None`. No new test.
    6. `cargo xtask gen-ts`. `ts.rs` `generated_types_additive`: `StartAgent.ts` and `StartAgentState.ts` join a "missing" name list.
  - Gate: Rust gates, web gates. No web source uses the field yet, so `pnpm run build` passes.
  - Acceptance: `BoardEntry.ts` ends with `startAgent?: StartAgent`. `git diff --stat web/src/api` shows four files. `PROTOCOL` stays 9.

- [x] 2 pernixd: planned and started agent on every board entry
  - Deps: 1
  - Files: crates/pernix-model/src/role_agent.rs, crates/pernix-rules/src/role_agent.rs, crates/pernix-rules/tests/role_agent.rs, crates/pernix-engine/src/derived.rs, crates/pernix-engine/src/board.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/tests/limit.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: `startAgent` holds what the next start would use, or what really started. Read requirements F5-F9, Requirement 3 and 5, design C1-C4, "Data and wire changes", "Error handling".
  - Steps:
    1. `rules/src/role_agent.rs`, split without changing behaviour:
       - Body of `chosen` -> `chosen_for(project: &ProjectKey, role, start, own: Option<RoleAgent>, board)`. `chosen` calls it with `item_entry(item, role)`.
       - Body of `coordinator_pre` -> `pre_for(project, agent, model, effort, board)`. `Some(agent)` -> `own_pre`, else `default_pre`. `coordinator_pre` calls it with the item's fields.
       - New `pub fn next_coordinator(project, agent, model, effort, board) -> (RoleAgent, bool)`: entry of `chosen_for` (role Coordinator, no one-start choice), and `!matches!(pre_for(..), Err(PreFailure::AgentMissing))`. `ModelMissing` stays usable (R3.9).
    2. `model/src/role_agent.rs`, beside `last_change`: `pub fn own_at(item: &Item, position: usize) -> Option<RoleAgent>`. Start with item's agent, model, effort of today. Walk history backwards over events with index > `position` and undo: `Op::AgentModel` -> agent and model from `from`. `Op::Effort` -> `from`. `Op::RoleAgent` with role Coordinator and not `once` -> all three from `from` (`None` clears all three). Result `None` when no agent is left.
    3. `derived.rs`: `Derived` gets `effort: Option<Effort>` (item's own) and `started: Option<Box<Started>>`. `pub struct Started { agent: AgentName, model: Option<ModelName>, at: Option<Millis>, own: Option<RoleAgent> }`, same derives as `Derived`. Filled in `derive` by one function, only for `Assignee::Agent(i)`:
       - `agent`, `model`: from `item.actors[i]`.
       - Record: last entry of `item.assignments` with `actor == i`. `at` = its `started`.
       - Position: history index of `Op::AssignmentStarted { index }` of that record. No record or no such event -> `at: None`, `own: None`.
       - `own`: `to` of an `Op::RoleAgent` with role Coordinator and `once: true` that has the same idempotency `key` as the `AssignmentStarted` event. Else `own_at(item, position)`.
    4. `project.rs` `role_agent` gets `until: Millis`: only events with `at <= until` count. `board.rs` `RoleDefaults::get_at(project, role, until)`: same rule for global entries. `get` = `get_at(.., Millis(i64::MAX))` (design writes `u64::MAX`, but `Millis` holds an `i64`). Comment at the scan: `shortcut: linear scan, memo per project if boards get slow`.
    5. `core.rs`, new `fn start_agent(&self, e: &Entry, d: Option<&Derived>) -> Option<wire::StartAgent>`, used in `entry`, with table of design C3:
       - Unreadable entry -> `None`.
       - Draft or Planned with any assignee, or other open status without assignee -> `next_coordinator` with `self.role_board()`, the index entry's project, agent and model, and `d.effort`. Usable -> `planned` with the entry. Not usable -> `missing`, model and effort `None`, `agent` = entry's agent, but `None` when item has own model or effort and no own agent.
       - Agent assigned in any other status, Done and Abandoned included -> `started` (step 6).
       - All else -> `None`.
    6. `started`: agent and model as recorded. `at` is `None` -> no effort, model as recorded. Else entry = `resolve(Coordinator, None, own, project, global)` with `get_at(project, Coordinator, at)`.
       - Login of the item is not an own login (same test as in `Core::writable`) and `own` is `None` -> no effort, model as recorded.
       - Entry's agent differs from started agent -> same.
       - Else effort = entry's effort, model = recorded, else entry's.
    7. Old fields `assignee`, `agent`, `model`, `liveness` stay as they are, also the `unknown` of F5.
    8. `sync_matrix`: before `self.matrix` is replaced, call `self.log.resync()` when exactly one of old and new source is `Unavailable`, or the lists of agent names differ. No call on any other change.
  - Tests, only these:
    1. UT1 in `rules/tests/role_agent.rs`, one test, R5.2, R3.8, R3.9. For item, project, global and built-in entry: agent and model of `next_coordinator` equal those of `Op::StartRequested` after `CommandKind::RequestStart`, whole entry equals `chosen`. Not usable: own model without agent, unlisted agent `nope`. Usable: listed agent with a model that the start refuses.
    2. UT2 in `engine/tests/limit.rs` (deviation D2), one test with its harness, R3.1-R3.4, R3.7, R5.1. Cases:
       - Global entry set with the same `Core` function as `POST /api/settings/role-agents`. Item without own agent is `planned` with that entry. Start it, advance test clock, change global entry: effort of `started` stays the old one.
       - Start with a one-start choice: its effort wins.
       - Started agent differs from entry's agent: `effort` is null.
       - Started item moved back to Draft: `planned`, old assignee still in `assignee`.
       - For each case `startAgent` of `Core::board` (human) equals that of `board_begin` / `board_load` (agent).
  - Gate: Rust gates.
  - Acceptance: gates green, all old tests unchanged and green. `git diff` shows no change to stored files, `lines.rs` or fixtures. By hand on a scratch daemon, only as "Fake Orca for every run outside `cargo test`" says: `fm item list --json` shows `startAgent`, text output of `fm item list` is the same as before. Command and output in `worker_done`.

- [x] 3 Web: new card, icons, short model names, loading and offline look
  - Deps: 1
  - Files: web/src/board/glyphs.tsx, web/src/board/Card.tsx, web/src/board/board.css, web/src/board/BoardPage.tsx, web/src/board/board.test.tsx, web/src/text/labels.ts, web/src/text/labels.test.ts, web/src/ui/DocPips.tsx, web/src/ui/atoms.test.tsx, web/e2e/fake/fixtures.ts, web/e2e/fake.spec.ts, web/e2e/board.spec.ts, web/e2e/states.spec.ts, web/e2e/axe.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: card of direction A in every state. Read requirements 1-4, 6.7, 8, 9, design C5, C6, C9, report, sheet, and look at all pictures first.
  - Steps:
    0. **Before evidence, before any product edit.** Output goes to the evidence dir.
       - Write IT5 in `axe.spec.ts`, per scheme: `axe: offline board <scheme>`. `fake.setBoard(boardOf(24))`, sign in to `/board`, wait for `.px-conn--connected`, on the phone show a status with approved marks, `fake.down(true)`, wait for `.px-board--dim`, `scan`. Build, run it on unfixed code, save its red output.
       - Axe does not see the letters of the marks, they are `::before` content. Write an uncommitted Playwright spec `contrast.spec.ts` on the same board. It prints per scheme the contrast ratio of (a) letter of `.px-card .px-pip--approved`: `color` of `::before` on the mark's `background-color`, connection ready, (b) `.px-card__id` on the card background while offline, each colour mixed over what is behind it by the opacity of the card. WCAG formula. It also takes one picture of each card. Expected about 2.2 for (a) in dark, 2.6 and 3.2 for (b).
       - Save output, pictures and the spec file itself in the evidence dir. Remove the spec from the tree before each commit.
    1. `fixtures.ts`: export `startAgentOf(e)`, used by `boardOf`. Draft, Planned, or open without assignee -> `{ state: "planned", agent: "claude", model: "opus", effort: "medium" }`. Agent assignee -> `{ state: "started", agent, model, effort: "high" }` from the assignee. Else no field. `fake.spec.ts` only if a pinned board body there changes.
    2. `glyphs.tsx`, new, imports only types. All `aria-hidden="true"`, colour `currentColor`:
       - `LineIcon({ name })`: one `Record<ItemType | Category | Priority, string>` with the paths of the sheet, word for word. 16 x 16, stroke 1.5, round caps and joins. `urgent`: filled tile (`rect` 13 x 13, `rx` 3) plus arrows with class `px-glyph__knock`, stroke width 1.6.
       - `SizeIcon({ size })`: four squares, filled in the order bottom left, bottom right, top left, top right: 1, 2, 3, 4. Filled and empty shapes as in the sheet.
       - `EffortIcon({ level })` and `export const LEVELS = ["low", "medium", "high", "xhigh", "max"]`. 28 x 16 px, code block of design C6, one `path` with `fill="currentColor"`. Not the bars of the sheet.
    3. `labels.ts`: `agentLabel(agent)`: `claude` Claude, `codex` Codex, `opencode` OpenCode, `agy` and `antigravity` Antigravity, others as written. `modelLabel(agent, model)`:
       - No model, or `default` -> `agentLabel(agent)`.
       - `m` = text after the last `/`.
       - `m` starts with `claude-`, or agent is `claude`: match `/^(?:claude-)?([a-z]+)((?:[-.]\d{1,2})*)(?:-\d{8})?$/`. Match -> word with capital first letter, then a space and the numbers joined by `.` when there are any.
       - `m` matches `/^gpt-(\d[\w.]*)((?:-[a-z]+)*)$/` -> `GPT-` + number, then each word with capital first letter.
       - Else `m` as written.
    4. `Card.tsx`, one function per detail, each gives `{ text, tip }` or nothing. Rendering, `data-tip` and `cardName` use the same output:

       | Detail | Shown when | `text` (spoken) and `tip` |
       | --- | --- | --- |
       | type | always | `Spec` |
       | priority | set and not `medium` | `Priority High` |
       | size | set, and not `tiny` on a Task | `Size Large` |
       | category | set | `Category Bug` |
       | agent | `startAgent`, or assignee is human | see step 5 |
       | effort | `startAgent.effort` set | `Effort medium` |
       | marks | see step 6 | `Design: Waiting for approval`, one per mark |

    5. Agent part `.px-who`:
       - `planned`: `.px-who--planned`, small logo in dashed frame, `modelLabel`, effort, word "planned". Spoken: agent, short model, `Effort x`, `planned`. Tip: `Claude, opus, planned`.
       - `started`: full logo, `modelLabel`, effort. Open item and `liveness` set and not `unknown`: dot `.px-who__dot--<state>`, state is spoken and last in the tip: `Claude, claude-opus-5-5, working`. Finished: no dot, no state word.
       - `missing`: empty dashed frame and "No agent". Nothing else. Spoken "No agent". Tip with `agent: null`: "No agent chosen for the next start. Choose one on the item page." Else: "Orca does not list <agent>. Choose another agent on the item page."
       - No `startAgent` and `assignee === "human"`: `Avatar` and "You", spoken and tip "You", no effort. No `startAgent` otherwise: no agent part, never `e.agent` or `e.model`.
       - Tip holds the full model name. No model or `default`: model left out of tip, and agent not spoken twice.
       - Logo: existing `Avatar`, `agy` passed as `antigravity`. `LOGOS` unchanged.
       - Effort not in `LEVELS`: its word in the same place, same tip.
    6. Marks: Spec R D C T, Task C only, Spike none. Drop C when `skips` has `qa`. Nothing when all that remain are `missing`, or `gates` is null. Markup `.px-pips` > `.px-pip.px-pip--<gate>` with `data-i`, as `DocPips` did. Card's own word for `pending-review` is "Waiting for approval", other words from `gateLabel`. `gateLabel` stays unchanged.
    7. Markup, readable card: `article` > `.px-card__top` (type icon, `Copyable` with `.px-card__id`, `.px-card__icons` with priority, size, category in this order) + `Link.px-card__link` (`.px-card__title`, `.px-card__flags`, `.px-card__foot`). Each icon sits in a `span.px-glyph` with `data-tip` and `aria-hidden="true"`. `.px-who` logo and name share one `data-tip`, effort has its own, each mark has its own. Rows without content are not rendered. Flag row: all flags by `sortedFlags` with word and age, then "Replaced".
    8. Classes on `article`: finished or not `writable` -> `px-card--readonly`, else `px-card--movable`. Finished -> also `px-card--ended`. First flag of `sortedFlags` among tampered, attention, waiting-human -> `px-card--<kind>`. `data-id`, `data-status`, key handler, link attributes and `aria-describedby` stay.
    9. `cardName` order: id, type, title, priority, size, category, flags with age, agent, short model, effort, `planned` or state, marks, status. Hidden details are not spoken. Exact example for the test: `it_0000000004, Spec, Title it_0000000004, Priority High, Size Small, Category Bug, Needs attention now, Waiting on you 40m, Codex, GPT-5.6 Luna, Effort high, working, Requirements: Approved, Design: Waiting for approval, Test cases: Missing, Tasks: Missing, Specifying`.
    10. Unreadable card: markup, name and look stay. Exports `KINDS`, `sortedFlags`, `cardName`, `MOVE_HINT_ID` stay: other pages import them. Seal icon, `TypeChip`, `Assignee`, `DocPips` leave the card. Delete `DocPips.tsx` and its test in `atoms.test.tsx`. `Assignee.tsx`, `TypeChip.tsx`, `FlagChip.tsx` unchanged.
    11. `board.css`, styles of the sheet (`.ni`, `.nc*`, `.nw*`, `.np*`, not B and C) under the class names above, each rule scoped under `.px-card`. Rules for marks, `.px-glyph` and `.px-who` use `:is(.px-card, .px-iconsheet)`: task 5 draws them too. `atoms.css`, `ui.css`, `tokens.css` unchanged. Also:
       - Title: no line clamp, `overflow-wrap: anywhere`. All rows wrap. Phone: padding 14 px and touch title font, as today.
       - Approved mark: `color: var(--surface)` (fault 1).
       - `.px-board--dim .px-card`: no `opacity`. Inset background, dashed edge, avatar `grayscale(1)` (fault 2). Unreadable cards too.
       - Focus rule after flag edges and hover: accent edge, `--accent-25` background, 3 px ring. Link's own inner ring off. `.px-col__cards { padding: 3px; margin: -3px }`.
       - Ghost: `--elevation-3`, edge `--control`. Hover shadow `--elevation-1`.
       - Dots: working filled green, idle hollow, blocked and gone red.
    12. `BoardPage.tsx` `Loading`: `div.px-card.px-skelcard` with three rows of `.px-skel` blocks: top, one title line, foot. Delete old `.px-skelcard` layout rules.
  - Tests:
    1. UT3 in `labels.test.ts`: one table for `modelLabel`, all six examples of R3.11, no model, `default`. R3.10, R3.11.
    2. UT4 in `board.test.tsx`, replaces old card cases that no longer hold: order of details in the markup; hidden Medium and Tiny on a Task, shown Tiny on a Spec; marks per type, skipped QA, all missing; planned, started, missing, human, no field; "Replaced" after flags; exact name of step 9; no seal icon. R1, R2.3, R3, R4, R6.7. Cases for copy button, movable, unreadable, memo stay.
    3. IT4 in `board.spec.ts`, replaces test "Planned card: ... fit the card": 119-character title, a file name without spaces, all six flags, unknown long model, all icons. Card width 200, 256, 358 px, and 358 px with the page at 200 % as the forced colours test does it. No part outside the card, no two parts overlap, `scrollWidth <= clientWidth`. R1.7.
    4. IT5 from step 0 now green. R8.2-R8.4.
    5. Existing: `board.spec.ts` "Loading" test counts `.px-card[data-id]` instead of `.px-card`, because the skeleton is a `.px-card` now. Liveness test: new dot class, state in the name before marks and status. "card name states each fact once" and forced colours test: new names, and count of drawn letters. `states.spec.ts` offline test: card opacity is 1. No other spec changes.
  - Gate: web gates. `drag*`, `copy*`, `move-*`, `swipe`, `nested` specs green and unchanged: proof for R9.2.
  - Acceptance: gates green, size output reported. `git diff` empty for `web/src/needs`, `web/src/docs`, `web/src/item`, `web/src/form`, `web/src/ui/*.css`. `contrast.spec.ts` run again: both at least 4.5 in light and dark, output in evidence dir. Pictures 01, 02, 03, 05, 07, 08, 09 compared, each difference named in `worker_done`. Only effort bars may differ.

- [x] 4 Web: tooltips by mouse and keyboard
  - Deps: 3
  - Files: web/src/board/tips.ts, web/src/board/BoardPage.tsx, web/src/board/Card.tsx, web/src/board/board.css, web/src/board/board.test.tsx, web/src/ui/copy.ts, web/e2e/card-tips.spec.ts, web/e2e/move-keyboard.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: every icon explains itself, link still covers the card. Read Requirement 6 and design C7: its input table is the spec. Icons already carry `data-tip` and sit under the link's `::after`.
  - Steps:
    1. `copy.ts`: export `announce`. Nothing else there.
    2. `tips.ts`, no framework: `export function attachTips(root: HTMLElement): { refresh(): void; stop(): void }`. One `div.px-cardtip` with `role="tooltip"` on `document.body`, made on first use. Only `stop` removes it, with all listeners.
       - `pointermove` on `document`: ignore `pointerType === "touch"` and pressed buttons. `document.elementsFromPoint(x, y)`: topmost `.px-card` in `root`, then first element inside that card with `data-tip`. The copy button on top, or no icon -> close. Pointer over the tooltip's own box and an icon open -> keep.
       - `pointerdown`, capture -> close.
       - `keydown` on `root`, target is a `.px-card__link`: ArrowRight or ArrowLeft without Ctrl, Meta, Alt, Shift -> next or previous `[data-tip]` of the card in DOM order. First press: first icon for Right, last for Left. Stops at both ends. `preventDefault`, show, `announce(tip)`.
       - Escape closes an open tooltip, focus stays. Enter, M and Tab are not handled.
       - `focusout` from the card -> close.
       - `scroll` (capture) and `resize`: close only when the icon's rect differs from the rect at opening, so own scrolling into view does not close it.
       - `refresh()`: icon no longer connected or without `data-tip` -> close, else renew text and place.
    3. Place: above the icon, 6 px gap, centred. Clamp to 8 px from left and right window edge. No room above -> below. Set `top` and `left` through `el.style`: CSP forbids `style` attributes in HTML.
    4. `board.css` `.px-cardtip`: `position: fixed`, `pointer-events: none`, `max-width: min(280px, 100vw - 16px)`, wraps, above cards. Colours from tokens, text at least 4.5:1 in both modes. Never the class `px-tip`: that is the "Copied" bubble.
    5. `BoardPage.tsx`: one effect on mount, `import("./tips")`, `attachTips(root.current)`, stop on unmount, also when the import ends after unmount. Import fails -> nothing, no error. `refresh()` after each render with new board data.
    6. Hints: `px-move-hint` text "Press M to move, Left or Right arrow for the icons". New hidden `px-icons-hint` "Press Left or Right arrow for the icons". `Card.tsx`: `aria-describedby` is the first for movable cards, the second for other readable cards. Unreadable card has none.
  - Tests:
    1. IT1 new `card-tips.spec.ts`, desktop, skip on mobile. R6.1-R6.6. Mouse on an icon in first and last visible column: text, box inside the window. Arrow keys: first icon, next, end; live region holds the text; Escape closes, link keeps focus. Middle click on an icon opens a new tab. Drag from an icon moves the card (`.px-card--ghost` appears) and no tooltip is open.
    2. `board.test.tsx`: case "movable" expects the second hint for a card that cannot be moved. R6.8.
    3. `move-keyboard.spec.ts`: only the string in `toHaveAccessibleDescription` (deviation D1).
  - Gate: web gates. `move-mobile`, `drag*`, `copy*`, `swipe`, `nested` specs green and unchanged: proof for R6.6, R6.9.
  - Acceptance: gates green, size output reported. `tips.ts` is loaded with `import()` only. No new Tab stop.

- [x] 5 Web: icon sheet, and board reread on project changes
  - Deps: 3
  - Files: web/src/board/IconSheet.tsx, web/src/board/iconsheet.css, web/src/board/FilterBar.tsx, web/src/board/FilterSheet.tsx, web/src/board/filterbar.css, web/src/live.ts, web/src/live.test.ts, web/e2e/icon-sheet.spec.ts, web/e2e/live.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: phones have no hover, the sheet explains the icons. An open board shows a changed project entry. Read Requirement 7, R5.3, design C4, C8, picture `04-icon-sheet-*`.
  - Steps:
    1. `IconsButton({ mobile })`, defined in and exported from `FilterSheet.tsx`: `FilterBar.tsx` imports that file already, so no import cycle.
       - Wide: after Mine, `button.px-fb-chip`, words "What the icons mean".
       - Phone: in `.px-fb-mobile__top` after Filters, `button.px-fb-filters`, only an icon, `aria-label="What the icons mean"`, `min-width: 44px` (height is 44 already). Icon: the character `?` with `aria-hidden="true"`.
       - Both `aria-haspopup="dialog"`. Click: focus the button (Safari does not), `import("./IconSheet")`, show it. Import fails: `toast("error", "Couldn't open the icon list. Try again.")` from `web/src/ui/toasts.ts`. Local state only, no URL or filter change.
    2. `IconSheet.tsx`: `Overlay size="lg" title="What the icons mean"`, content in `.px-iconsheet`. Icons from `glyphs.tsx`, marks `.px-pip`, frame and dots `.px-who*`, same classes as the card, at card size only. Groups, each a heading, a list of icon, name, meaning:

       | Group | Entries: name, meaning | Note |
       | --- | --- | --- |
       | Type | Spec, "A page: work with documents". Task, "A ticked box: one small job". Spike, "A flask: research, then a report" | |
       | Category | Feature, "A plus: something new". Bug, "A beetle: something is broken". NFR, "A gauge: speed, safety, quality". Chore, "A wrench: upkeep" | |
       | Priority | Low, "One arrow down". Medium, "Two level lines". High, "One arrow up". Urgent, "Two arrows up on a solid red tile" | "Medium is not shown on cards" |
       | Size | Tiny, Small, Medium, Large, "1 of 4 filled" to "4 of 4 filled" | "Tiny is not shown on Tasks" |
       | Effort | low, medium, high, xhigh, max, "1 of 5 bars" to "5 of 5 bars" | |
       | Docs | Missing, "Dashed, nothing written yet". Draft, "Grey, solid edge". Waiting for approval, "Yellow with a dot on the corner". Approved, "Filled green". Changes requested, "Red with a thick lower edge" | "R Requirements, D Design, C Test cases, T Tasks" |
       | Agent | Planned, "Dashed frame: not started yet". Working, "Filled green dot". Idle, "Hollow dot". Blocked or gone, "Red dot" | |

    3. `iconsheet.css`, imported by `IconSheet.tsx`: three columns on wide screens, one at 390 px, text wraps, sheet scrolls. Edit no card CSS: card rules already name `.px-iconsheet`.
    4. `live.ts`: move the debounce block of `onEvent` into `reread()`, behaviour unchanged. `start()` adds `addEventListener("px-project", reread)` once. `live.test.ts` runs in node without `addEventListener`: `vi.stubGlobal("addEventListener", () => {})` in its `beforeEach`. No test-only code in `live.ts`.
  - Tests:
    1. IT2 new `icon-sheet.spec.ts`, desktop and mobile, R7. Set a filter, open the sheet: every group heading visible after scrolling, both notes there, no sideways scroll. Escape closes, focus is on the button, URL is unchanged. Phone: button box at least 44 x 44.
    2. IT3 in `live.spec.ts`, R5.3: open board with a Planned card, `fake.setBoard` with another planned model, `fake.emitProject(<project>)`, card shows the new short name. No item event is sent.
  - Gate: web gates.
  - Acceptance: gates green, size output reported. `IconSheet.tsx` is loaded with `import()` only. Picture 04 compared in both modes at 1440 and 390 px, differences named in `worker_done`. Expected ones: no big copies, new effort bars, group Agent.

- [x] 6 Closing: real app, pictures, contrast, bundle sizes
  - Deps: 2, 4, 5
  - Files: web/scripts/size-limits.mjs, web/src/board/board.css, web/src/board/iconsheet.css
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Purpose: proof on the merged build (R3.13, R8.4, Constraints). Needs judgement: compare with pictures, name differences. Read requirements "Constraints", design "Bundle size" and "Screenshots for the PR".
  - Steps:
    1. Build merged spec branch. In the two CSS files fix only look differences against the pictures. A defect elsewhere -> ask, with the file and what is wrong.
    2. Sizes, after the last CSS fix. Run `pnpm exec vite build`, then `node scripts/check-size.mjs`. Set in `size-limits.mjs` only lines the check names, to the numbers of this build, never to prototype numbers. Add new lines for `src/board/tips.ts` and `src/board/IconSheet.tsx`, `src/board/glyphs.tsx` in `ENTRY_MODULES`, new preload names and `import()` pairs. Remove lines the check reports as gone. Foreman's decision: limits may rise to those numbers. **Entry above 50145 B -> ask coordinator first, with numbers.** Then `pnpm run build` exits 0.
    3. Real app. First read "Fake Orca for every run outside `cargo test`": `web_host` is safe as it is, keep `Daemon::new` in your copy. `PERNIX_WEB=require cargo build -p pernix-daemon --example web_host`, `cargo build -p pernix-cli --bin pernix`, fakes of Rust gates step 1. An uncommitted copy of `crates/pernix-daemon/examples/web_host.rs` seeds items through `tests/support/world.rs` (`create`, `cmd`, `to_code_review`, `to_qa`, `spike_to_done`) and sets a project and a global role agent over HTTP. Show Draft and Planned from item, project, global and built-in entry, a started, a Done, a Task with test cases, a Spike.
    4. Pictures of it: `PERNIX_WEB_HOST=<abs path> PERNIX_CLI=<abs path> pnpm run e2e:daemon <your uncommitted spec>` in `web/`. Spec runs no `pernix` command except `open` through `signIn`. 1440 and 390 px wide, light and dark: board, icon sheet, one open tooltip on wide.
    5. Same built web on `web/e2e/fake`, uncommitted spec: states that need a broken agent or file (blocked, gone, Tampered, No agent), offline, loading, focus, drag, long title with all flags. All five effort levels next to each other at card size, device scale 1 and 2, light and dark, not enlarged.
    6. Compare with all pictures of the item, both modes, both widths. Table in evidence dir: picture, same or what differs, why. Effort bars differ on purpose (R3.13).
    7. Contrast: run `contrast.spec.ts` from evidence dir of task 3 (coordinator gives the path) on this build, save as after output. Extend it, uncommitted, to title, id, agent name, "planned", each flag and its age, "Replaced", each mark, and icons, dots, card edges. States default, finished, read-only, offline, focus. Text at least 4.5, icons and marks 3. The report's rule holds: edge of a missing or draft mark uses `--ink-3`.
    8. Other pages (R9.1): pictures of Docs tab, Needs you and create form on the fake server, on this build and on a build of the commit before task 1 (`git worktree add` inside your scratch dir, removed at the end). Equal files, or name the difference.
  - Gate: Rust gates and web gates, `pnpm run build` included. `pnpm run e2e:daemon` without your spec.
  - Acceptance: gates green. `git status` clean, no uncommitted host, spec or picture left in the tree. `worker_done` gives evidence dir path, size table old and new, lowest contrast per mode for text and for icons, and which picture is from the real app and which from the fake server.

## Changelog

- 2026-12-19: first draft.
- 2026-12-19: rule "Fake Orca for every run outside `cargo test`", tasks 2 and 6 point to it. Task 2 check by hand uses `item list`, the command that prints the board.
