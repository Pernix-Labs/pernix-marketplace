---
status: approved
createdAt: 2026-12-18T20:02:45Z
updatedAt: 2026-12-19T08:25:33Z
approvedAt: 2026-12-18T20:16:55Z
completedAt: 2026-12-19T08:25:33Z
---

# Tasks: Priority, size and category on items

**Spec ID:** 2026-12-18-priority-size
**Requirements:** [requirements.md](./requirements.md) (approved, R1-R10)
**Design:** [design.md](./design.md) (approved)
**Item:** it_f18cf41106

## DAG shape

```
1 ──> 2 ──> 4
 │    └───> 5
 └──> 3
```

- Live workers <= 2. Pairs that can run together share no file: 2 with 3, 3 with 4 or 5, 4 with 5.
- 1 and 2 run in the spec checkout. 3, 4 and 5 run in own child worktrees, merged back on done.
- One PR for the whole spec. No release, version bump or tag in it.

## Start condition

No task starts before all three are true:

1. it_a04f907789, it_ed724e9415 and it_0c94d99892 are merged.
2. Coordinator merged `origin/main` into this branch. Workers never merge `main`.
3. Coordinator checked on merged code: `PROTOCOL` is still 8, `OP_NAMES` still ends with `role-agent`, fingerprint tags 55, 56, 57 are free in `crates/pernix-rules/src/idem.rs`. Any of them differs -> coordinator gives the new numbers in the dispatch.

Code here and in design.md was read at `38fd16da`. Find code by symbol name. Line numbers move.

### Overlap

| Item | Shared files | What changes for this spec |
| --- | --- | --- |
| it_a04f907789 (PR #196) | `crates/pernix-engine/src/core.rs`, `crates/pernix-model/src/wire.rs`, `crates/pernix-model/tests/ts.rs`, `web/src/item/Details.tsx`, `web/src/api/index.ts` | Line places only. `web/e2e/fake/fixtures.ts` and `server.ts`, named in design.md, are written by no task here |
| it_ed724e9415 (its approved tasks.md read) | `pernix-foreman.src.md`, `skills/pernix/SKILL.src.md`, emitted copies, `tests/unit/pernix-manuals.test.mjs`, `tests/unit/pernix-skill.test.mjs`, `crates/pernix-engine/src/core.rs`, `crates/pernix-model/src/wire.rs`, `crates/pernix-model/tests/wire_roundtrip.rs`, `crates/pernix-cli/src/out.rs`, `docs/architecture/watch-doorbell.md` | Foreman cap becomes 29 200 B. Its own estimate is now about 29 190 B, not 29 030 B as design.md says |
| it_0c94d99892 (description read, no code yet) | `pernix-foreman.src.md` (Project data, Notes), `skills/pernix/SKILL.src.md` (Project, Role agents), emitted copies, `tests/unit/pernix-manuals.test.mjs`, `crates/pernix-rules/tests/fields.rs`, `crates/pernix-daemon/tests/commands.rs`, `crates/pernix-cli/tests/commands.rs`. Likely too: `crates/pernix-rules/src/fields.rs`, `src/idem.rs`, `crates/pernix-model/src/command.rs`, `crates/pernix-cli/src/build.rs`, `cli.rs`, `forms.rs` (retry form of `item start`) | See below |

it_0c94d99892 and this design:

- It sets `ROLE_AGENT_WRITES = true`. Then `not_human_set` in `fields.rs` refuses foreman's `item edit --agent/--model/--effort` on a human-set agent with `HumanWordRequired`. Same error value as priority, other fields. Task 2 changes only the error's text and leaves `not_human_set` alone.
- Priority has own check, never behind `ROLE_AGENT_WRITES`.
- Foreman's role agent line (Starting items) is not touched by task 5. `SKILL.src.md`, Role agents: it_0c94d99892 drops one line there, task 5 edits only Items and Spike.
- It adds about 210 B to foreman manual.
- It waits for it_9454732ffb (PR #195, diff read), so that one is merged too. It adds `once` to `SetRoleAgent` in `command.rs`, `idem.rs` and `fields.rs`, and uses none of tags 55 to 57.

**Byte estimate, foreman manual (agy emit, the largest):** 29 190 (after it_ed724e9415) + 210 (it_0c94d99892) + 114 (this spec, cuts included) = about 29 514 B. Over 29 200 B, under 29 600 B. Estimate only: task 5 measures after the merge.

## All tasks

### Rules

- Read first: design.md sections the task names, this section, STANDARDS block of your dispatch.
- Build only what the task says. Task unclear, or code contradicts task or design -> `orca orchestration ask`, never guess.
- Write only files in Files. Compiler or a failing test names another file -> ask first, except the one-line literal fixes the task allows.
- Verifier: claude-opus-5-5, medium. A task that fails review twice goes to claude-opus-5-5, medium.
- Fakes only. Never call real `orca` (except `orca orchestration` mail to your coordinator), `claude`, `agy`, `opencode`. Never touch installed `pernixd`, its login service, its data dir, `~/.local/bin`, `~/Library/LaunchAgents`. Never `gh auth`. Listeners on loopback only.
- Only tests the task names. None may depend on wall clock, sleep or fixed timeout. Do not change an expectation to hide a failure: each edited expectation follows from a rule in the task.
- Committed text holds no real user name, home path, private repo name or token-shaped text.
- Headless only: no desktop, browser extension or permission dialog.
- Quoted heredocs only (`<<'EOF'`). Commit on your branch, small plain messages, no co-author line. No push, PR, rebase, tag, CI rerun.
- No new dependency. No new module in web entry graph.
- Scratch: one dir from `mktemp -d`. Delete at the end with `rm -rf` on its literal printed absolute path, in its own command.
- Every long command as `caffeinate -i -s timeout 1800 <command>`. Record `pmset -g batt` per run: below 30 % -> ask. Free disk below 8 GiB -> ask.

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

In `web/`: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, `pnpm test`, `pnpm run build`, `pnpm run e2e`.

`pnpm run build` checks sizes. Growth inside `SLACK` (1 024 B per part) needs no edit. Build names a part -> ask coordinator with its numbers, never edit `web/scripts/size-limits.mjs` on your own, never trim a feature.

### Node gates

In repo root: `timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`, then `timeout 120 node scripts/build.mjs --check`.

### Before the PR (coordinator)

All five tasks merged back: run Rust, web and node gates once on the spec branch. CI adds soak, `cargo deny`, `embed` and the three operating systems.

PR text carries:

1. What each surface got: data, CLI, web app, foreman manual and skill. Order of Draft and Planned.
2. Release note (R10.6): "Upgrade `pernix` and `pernixd` together on every clone that shares the repo's `pernix` branch. Until then an older `pernixd` shows items with the new fields as unreadable."
3. Known limit, word for word (R10.1):

   > An older `pernixd` never changes an item by itself. But when the same item is edited on an older and on an upgraded clone between two syncs and the older edit is the last, the item loses its new priority, size and category. The history keeps them, and setting them again repairs it.
4. Foreman manual: bytes of the largest emit. Cap raised -> new number and why (three items add text, this spec cut four lines and a full create command first).
5. Commands run by hand on a scratch daemon with output: foreman create refused without category, human-set priority refused without `--quote`, `item list` text.
6. Unverified: no two-machine run of an older `pernixd` against new items (proof is a probe on store code of `38fd16da` in a scratch copy). No real phone. Linux and Windows only through CI. Whether a live foreman follows the new manual text.
7. Size lines changed, when the build named a part.

### Requirements to tasks

| Task | Criteria |
| --- | --- |
| 1 | 1.1, 1.2, 1.6 (data, words), 2.6 (history), 5.1, 5.2, 5.3 (CLI, JSON), 7.2, 10.1, 10.2 |
| 2 | 1.3, 1.4, 1.5, 1.7, 2.1-2.6, 3.1-3.7, 4.1-4.6, 7.1, 7.3, 10.3, 10.5 |
| 3 | 5.3 (card), 5.4, 6.1-6.6, 8.1, 8.3, 8.4 |
| 4 | 1.2, 1.6 (form), 4.5 (web), 5.3 (item page), 8.2, 8.3, 8.5-8.8 |
| 5 | 9.1-9.7, 10.1 (store.md), 10.4 |
| PR text | 10.1, 10.6 |

## Tasks

- [x] 1 Data: model, store, index, views, history, text output
  - Files: crates/pernix-model/src/status.rs, crates/pernix-model/src/item.rs, crates/pernix-model/src/history.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-store/src/frontmatter.rs, crates/pernix-store/src/item_io.rs, crates/pernix-store/src/lines.rs, crates/pernix-store/src/text.rs, crates/pernix-store/src/merge.rs, crates/pernix-store/src/index.rs, crates/pernix-store/tests/fixtures/lines.jsonl, crates/pernix-store/tests/compat.rs, crates/pernix-store/tests/format.rs, crates/pernix-store/tests/roundtrip.rs, crates/pernix-rules/src/transition.rs, crates/pernix-rules/src/table.rs, crates/pernix-rules/tests/support/mod.rs, crates/pernix-rules/tests/fields.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/kind.rs, crates/pernix-engine/src/migrate.rs, crates/pernix-engine/tests/board.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/tests/commands.rs, crates/pernix-cli/tests/replaced.rs, web/src/api/Priority.ts, web/src/api/Size.ts, web/src/api/Category.ts, web/src/api/Field.ts, web/src/api/Op.ts, web/src/api/BoardEntry.ts, web/src/api/ItemView.ts, web/src/api/index.ts, web/src/text/labels.ts, web/src/text/labels.test.ts, web/src/text/history.ts, web/src/text/history.test.ts, web/src/text/rules.ts, web/src/text/rules.test.ts, web/src/form/state.ts, web/src/form/state.test.ts, web/src/form/text.ts, web/src/form/errors.ts, web/src/form/errors.test.ts, web/src/form/page.test.tsx
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: all three values can be stored, read, merged, indexed and shown as text. No command sets them yet. Read design "Model", "History and events", "API and wire", "Data and wire changes".
  - Steps:
    1. `status.rs`, beside `ItemType`, same derives and attributes as `ItemType`: `Priority { Low, Medium, High, Urgent }`, `Size { Tiny, Small, Medium, Large }`, `Category { Feature, Bug, Nfr, Chore }`. `impl ItemType`: `pub const fn sizes(self) -> &'static [Size]`: Task `[Tiny]`, Spec `[Small, Medium, Large]`, Spike all four in order. Export all three in `lib.rs`.
    2. `item.rs` `Item`, after `effort`: `pub priority: Option<Priority>`, `pub size: Option<Size>`, `pub category: Option<Category>`. Methods: `size_resolved()` = `self.size`, else `Some(Size::Tiny)` on a Task, else `None`. `priority_human_set()` = newest history event with `Op::Priority { to, .. }` where `Some(to) == self.priority`, then its `actor == ActorRef::Human || quote.is_some()`; none -> `false`.
    3. `history.rs` `Op`, at the very end: `Priority { from: Option<Priority>, to: Priority, quote: Option<Box<str>> }`, `Size { from: Option<Size>, to: Size }`, `Category { from: Option<Category>, to: Category }`. `Event` stays <= 128 B.
    4. `error.rs` `Field`: `Priority`, `Size`, `Category` at the end, also in `ALL` (19 -> 22).
    5. `wire.rs`: `BoardEntry` and `ItemView` get `priority`, `size`, `category` as last fields, each `Option`, with `#[serde(default, skip_serializing_if = "Option::is_none")]` and `ts(optional)` like their neighbours.
    6. `text.rs`: `names!` tables for the three enums (`low`..`urgent`, `tiny`..`large`, `feature`, `bug`, `nfr`, `chore`). `Field` names `priority`, `size`, `category`. `OP_NAMES` gets `priority`, `size`, `category` at the end (59 -> 62), `op_name` 59, 60, 61.
    7. `frontmatter.rs` `KEYS`: `priority`, `size`, `category` **after `machine`**, in this order (25 -> 28). Never beside `effort`: an older `pernixd` would drop a newer item in a merge (design "Why keys go last").
    8. `item_io.rs`: writer emits each key only for `Some`, after `machine`. Reader parses them as `effort`. Nothing filled in at load, nothing written by a load.
    9. `lines.rs`: three `D` variants, written and read as `D::Effort`. `from` and `quote` are absent when `None`. Field order `from`, `to`, `quote`. Add one golden line per op to `lines.jsonl`.
    10. `merge.rs` `lww_diff`: the three `Field`s map to their keys.
    11. `index.rs` `Entry`: `priority: Option<Priority>`, `size: Option<Size>`, `category: Option<Category>`. `size` holds the resolved size: `put` uses `item.size_resolved()`, `parse` uses stored size, else `Tiny` on a Task. Unreadable entry: all `None`. Test `entry_is_at_most_112_bytes` stays as it is and green.
    12. `core.rs`: `BoardEntry` from `Entry`. `ItemView`: `item.priority`, `item.size_resolved()`, `item.category`. `kind.rs`: all three ops -> `K::Field`. `migrate.rs` item: all three `None`.
    13. `transition::create`: `priority: None, size: None, category: None` for now, task 2 sets them. Every other `Item`, `Entry`, `BoardEntry`, `ItemView` literal the compiler names gets `None`. `rules/tests/fields.rs` `edit_of`: the three fields go to the arm that returns `None`, task 2 changes it.
    14. `out.rs` `board`: after the age, two spaces, then `<priority>/<size>/<category>` with `-` for a missing value: `high/small/bug`, `-/tiny/-`. `item`: after the `agent ...` line a line `priority high  size small  category bug`, `-` for missing. Edit only expectations that pin these lines.
    15. `cargo xtask gen-ts`. `ts.rs`: the pinned tails of `Op` and `ItemView` grow by the new members at the end, the three new files join a "missing" list.
    16. Web, only what typecheck needs: `labels.ts` gets `priorityLabel` (Low, Medium, High, Urgent), `sizeLabel` (Tiny, Small, Medium, Large), `categoryLabel` (Feature, Bug, NFR, Chore) with `assertNever`, and `export const NOT_SET = "Not set"`. `labels.test.ts` covers them in its existing variant list.
    17. `history.ts`: `Priority: Medium → High: “<quote>”` (no quote -> no second colon), `Size: Small → Large`, `Category: Bug → Chore`. Missing `from` -> `Not set`. `history.test.ts`: one sample per op in its `Op` list, with the text asserted. `rules.ts` `fieldLabel`: Priority, Size, Category, and its test list.
    18. `form/state.ts`: `FieldKey`, `KEYS`, `FormValues` get `priority: Priority | ""`, `size: Size | ""`, `category: Category | ""`. `defaults`: all `""`. `fromView`: `v.priority ?? ""` and so on. `createPlan`, `diff` and the panels stay: task 4. `form/text.ts` `fieldKeyLabel`: Priority, Size, Category. `form/errors.ts` `KEYS` and the lock list of `errors.test.ts` get all three.
    19. `compat.rs`, one new test: item with all three values and one history line of each op is written, pinned as literal text (`machine`, then `priority: high`, `size: small`, `category: bug`, then `---`; three `history.jsonl` lines), loads equal, and a re-save writes nothing. Pattern: `old_effort_values_round_trip_byte_identical`.
  - Gate: Rust gates, web gates, node gates.
  - Acceptance: all gates green. `main_era_files_load` unchanged and green (old and sealed files keep bytes and seal). `git diff` of `crates/pernix-store/tests/fixtures/item-golden` and `item-sealed` is empty. Store `SCHEMA` stays 1.

- [x] 2 Commands, rules, CLI flags, PROTOCOL 9
  - Deps: 1
  - Files: crates/pernix-model/src/command.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-rules/src/fields.rs, crates/pernix-rules/src/lib.rs, crates/pernix-rules/src/transition.rs, crates/pernix-rules/src/idem.rs, crates/pernix-rules/tests/priority_size.rs, crates/pernix-rules/tests/support/mod.rs, crates/pernix-rules/tests/fields.rs, crates/pernix-rules/tests/types.rs, crates/pernix-rules/tests/pr.rs, crates/pernix-rules/tests/props.rs, crates/pernix-rules/tests/idempotency.rs, crates/pernix-rules/tests/preconditions.rs, crates/pernix-rules/tests/transitions.rs, crates/pernix-rules/tests/role_agent.rs, crates/pernix-store/tests/roundtrip.rs, crates/pernix-engine/tests/bell.rs, crates/pernix-engine/tests/ci.rs, crates/pernix-engine/tests/core.rs, crates/pernix-engine/tests/dag.rs, crates/pernix-engine/tests/limit.rs, crates/pernix-engine/tests/liveness.rs, crates/pernix-engine/tests/migrate.rs, crates/pernix-engine/tests/project.rs, crates/pernix-engine/tests/reads.rs, crates/pernix-engine/tests/settings.rs, crates/pernix-engine/tests/watch.rs, crates/pernix-engine/tests/watch_alloc.rs, crates/pernix-api/src/lib.rs, crates/pernix-cli/src/conn.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/tests/commands.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-daemon/tests/commands.rs, crates/pernix-daemon/tests/actors.rs, crates/pernix-daemon/tests/alloc.rs, crates/pernix-daemon/tests/events.rs, crates/pernix-daemon/tests/first_fetch.rs, crates/pernix-daemon/tests/perf.rs, crates/pernix-daemon/tests/settings.rs, crates/pernix-daemon/tests/soak.rs, crates/pernix-daemon/tests/support/world.rs, tests/unit/pernix-manuals.test.mjs, web/src/api/Action.ts, web/src/api/CmdTag.ts, web/src/api/CommandKind.ts, web/src/api/CreateItem.ts, web/src/api/RuleError.ts, web/src/api/index.ts, web/src/text/rules.ts, web/src/text/rules.test.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: foreman and human set and change all three values, with the refusals of the design. Read design "Commands", "CLI", "PROTOCOL and SCHEMA", "Error handling", "Unit tests".
  - Steps:
    1. `command.rs` `CreateItem`: `priority`, `size`, `category` as last fields, `Option`, attributes as `skips`. `CommandKind`: `EditType` gets `size: Option<Size>` (same attributes). At the end: `EditPriority { priority: Priority, quote: Option<Box<str>> }`, `EditSize { size: Size }`, `EditCategory { category: Category }`.
    2. `error.rs`: `Action::{EditPriority, EditSize, EditCategory}` and `RuleError::SizeNotAllowed { ty: ItemType }`, `RuleError::CategoryRequired`, each at the end of its enum. `wire.rs` `CmdTag`: same three at the end, in `ALL` and `of`, `COUNT` from the last one, test number + 3.
    3. Texts (`Display`):
       - `size of a task must be tiny: pass --size`
       - `size of a spec must be small, medium or large: pass --size`
       - `size of a spike must be tiny, small, medium or large: pass --size`
       - `the foreman names a category, feature, bug, nfr or chore: pass --category`
       - `HumanWordRequired`: `this agent` -> `this value`, rest unchanged.
    4. `transition::create`, directly after the `if !human { ... }` block on Auto Approve and Auto Merge, before `report(`. `human` = roles contain H. In this order:
       - priority, size or category given and roles have neither H nor FM -> `ActorNotAllowed` with `primary(roles)` and the action of the first given one.
       - size given and not in `cmd.ty.sizes()` -> `SizeNotAllowed`.
       - FM, not H, not a Task, no size -> `SizeNotAllowed`.
       - FM, not H, any type, no category -> `CategoryRequired`.
    5. Item built there: `priority: Some(given or Medium)`, `size: Some(Tiny)` on a Task, else given, `category` = given. Priority given -> event `Op::Priority { from: None, to, quote: None }`, as the `needs_qa` event. No event for the default, size or category. Create `--quote` never goes into `Op::Priority`.
    6. `fields.rs` `check`, none of the three calls `planning_only`:
       - `EditPriority`: `allow(by, H_FM, Action::EditPriority)`, `check_quote` when a quote is given, then not human, no quote and `item.priority_human_set()` -> `HumanWordRequired`. Same value again without quote is refused too.
       - `EditSize`: `allow(H_FM)`, then size in `item.ty.sizes()`, else `SizeNotAllowed`.
       - `EditCategory`: `allow(H_FM)` only.
       - `EditType`: today's checks, then the size rule of design "Type change" (one private function, used by `check` and `commit`).
    7. `fields.rs` `commit`: the three edits replace the value and push their op, also when the value stays. `EditType`: right after `Op::Type`, when new size differs from stored size, set it and push `Op::Size { from: stored, to }`. Runs also when the type stays the same. Priority and category untouched.
    8. `lib.rs` `check`: the three commands join the `Plan::Fields` arm.
    9. `idem.rs`: `Fingerprint` for the three enums (tags 0 to 3 in declaration order). `EditPriority` tag 55 (priority, quote), `EditSize` 56, `EditCategory` 57. `EditType`: tag 7, type, then `put_added` with size. `CreateItem`: one more `put_added` at the end for all three, present when any is given. Pinned vectors in `idempotency.rs` stay as they are.
    10. `PROTOCOL` 8 -> 9 in `crates/pernix-api/src/lib.rs` (and its test) and `crates/pernix-cli/src/conn.rs`.
    11. `cli.rs` `Create`: `--priority`, `--size`, `--category` (`value_parser = de::<...>`). `Edit`: the same three and `--quote` with `requires = "priority"`. Doc comment of each lists its values.
    12. `build.rs` `create` passes them on. `edit`: order title, description, agent/model, effort, type or size, category, priority. `--type` with or without `--size` -> one `EditType { ty, size }`. `--size` alone -> `EditSize`. `--quote` through `opt("--quote", check_quote, ...)`. Usage message and its check name the new flags. `sample` gets groups `priority`, `size`, `category`.
    13. `forms.rs`: three `g(&["item", "edit"], ...)` rows with groups `priority`, `size`, `category`.
    14. New `crates/pernix-rules/tests/priority_size.rs`, three tests exactly as design "Unit tests" lists them: size table, category, human-set (with a two-sided history whose last line lost).
    15. One new test in `build.rs`: `item edit <id> --type spec --size small` gives one command, `EditType` with size.
    16. Existing tests:
       - Literals of `CreateItem` get `priority: None, size: None, category: None`. `EditType { ty }` patterns and literals get `size`. Task or tiny Spike to Spec gets `Some(Size::Small)` (JSON `"size": "small"`, CLI `--size small`), all others `None`.
       - Expected ops after a retype gain `Op::Size` right after `Op::Type` where the stored size changes.
       - Creates by the foreman: category on every type, size on Spec and Spike. Set per call, never in shared `create_args`: other agents are refused when they pass one. Known: `preconditions.rs` `t17_clears_the_go_and_t18_stays_closed`, `transitions.rs` (Spike with deps, `fm_create_*`), `actors.rs` `late_run_coordinator_creates_as_foreman`. Others show up as `CategoryRequired` in the first run.
       - `props.rs` and `roundtrip.rs`: generator and index for the three commands.
       - `fields.rs` `edit_of`: the three fields return `None` (no status lock on an open item), with a comment saying so. Actor table gets the three commands.
    17. `crates/pernix-daemon/tests/commands.rs`: three tags in `TAGS` (length + 3), each with a happy path in the existing walk (`edit-priority` with `"quote": null`, `edit-size` `tiny` on a Task, `edit-category`). `crates/pernix-cli/tests/commands.rs`: the three flags in the existing walk.
    18. `pernix-manuals.test.mjs`: role rule of `item edit`, pattern `C::EditType \{ ty \}` -> `C::EditType \{ ty, size \}`. Nothing else there.
    19. `cargo xtask gen-ts`, pinned tails in `ts.rs` grow at the end (`Action`, `CmdTag`, `RuleError`, `CommandKind`), also in `refusal_unions_unchanged`.
    20. `web/src/text/rules.ts`: actions `change the priority`, `change the size`, `change the category`. `size-not-allowed`: `A Task is always Tiny.`, `A Spec is Small, Medium or Large.`, `A Spike is Tiny, Small, Medium or Large.` `category-required`: `The foreman names a category: Feature, Bug, NFR or Chore.` `human-word-required`: `You set this value: an agent changes it only with your words quoted.` Samples in `rules.test.ts`.
  - Gate: Rust gates, web gates, node gates.
  - Acceptance: all gates green. Each row of design "Error handling" is shown by a test or by hand on a scratch daemon with fakes, commands and output in `worker_done`. No refusal changes the item.

- [x] 3 Web: board order and card
  - Deps: 1
  - Files: web/src/board/order.ts, web/src/board/order.test.ts, web/src/board/BoardPage.tsx, web/src/board/Card.tsx, web/src/board/board.test.tsx, web/e2e/board.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: Draft and Planned show next work first, every card shows its values. Read design "Board order" and "Card".
  - Steps:
    1. `order.ts`: `PRIORITY`, `SIZE`, `rank` as in the design code block. `byKey`: `rank`, then `statusSince`, then id.
    2. `columns(entries, prev?, before = entries)`: a column keeps its slots when its ids are the same **and** each card's `rank` equals the `rank` of the same id in `before`. Update the comment above it.
    3. `BoardPage.tsx`: `slots` ref also keeps `shown` of the last render. Pass it as `before`, then store the new `shown`. Filter change still resets both.
    4. `Card.tsx`: first in `px-card__flags`, plain `<span class="px-type">` chips in this order: `categoryLabel` word alone (`Bug`), `Priority High`, `Size Small`, a `{" "}` after each. Missing value -> no chip. Row shows when card has a flag or any of the three. No colour, icon or new CSS.
    5. `cardName`: `Category Bug`, `Priority High`, `Size Small` after title, before flags. Unreadable item unchanged.
    6. `order.test.ts`, three tests: order with missing values (missing priority as Medium, missing size after Large) and today's order in another column. Priority change re-sorts Planned. `statusSince` change and category change keep slots.
    7. `board.test.tsx`: existing test `cardName order contains visible text` gets all three values on its entry. No new test.
    8. `board.spec.ts`, one test, runs on existing phone and desktop projects: one Planned card, category `nfr`, priority `medium`, size `medium`, three flags. Id, type, chips `NFR`, `Priority Medium`, `Size Medium` and all flags are visible, each box lies inside the card's box, card `scrollWidth <= clientWidth`. Build the entry in the spec file, not in `fake/fixtures.ts`.
  - Gate: web gates.
  - Acceptance: web gates green. Category is not read in `order.ts`. No server sort.

- [x] 4 Web: form and item page
  - Deps: 2
  - Files: web/src/form/state.ts, web/src/form/state.test.ts, web/src/form/text.ts, web/src/form/errors.ts, web/src/form/errors.test.ts, web/src/form/MainPanel.tsx, web/src/form/FormPage.tsx, web/src/form/page.test.tsx, web/src/form/submit.test.ts, web/src/item/Details.tsx, web/src/item/item.test.tsx, web/e2e/form-create.spec.ts, web/e2e/form-edit.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: human sets all three in the existing form and reads them on the item page. Read design "Item page" and "Form". Form values and labels exist from task 1.
  - Steps:
    1. `state.ts`: `export const SIZES: Record<ItemType, readonly Size[]>` = Task `tiny`, Spec `small medium large`, Spike all four.
    2. `state.ts` `createPlan`: add `priority` when not `""`, `category` when not `""`, `size` when not `""` and type is not `task`. Untouched form sends none.
    3. `state.ts` `diff`, at today's `edit-type` place: type changed -> one `{ kind: "edit-type", type, size }`, `size` only when not `""` and different from view. Else size not `""` and different -> `edit-size`, field `size`. After the agent/model/effort commands: `edit-category` when changed, then `edit-priority` with `quote: null` when changed. `""` is never sent.
    4. `MainPanel.tsx`, directly under Type: one `px-form__pair` with three `Select`s, each in a `<div data-field="...">`, in order Priority, Size, Category. Label `fieldKeyLabel`, placeholder `NOT_SET`, `size` as the title field (`touch` on mobile), read-only, helper and error from `field(...)`. Options hold only the values, no clear option.
       - Priority: on create `""` shows Medium. On edit `""` shows `Not set`.
       - Size: options `SIZES[v.type]`. Task: shows Tiny, read only, whatever the stored form value is. Else `""` shows `Not set`.
       - Category: `""` shows `Not set` on every type, also on create.
    5. Type radio sets type and size in one `set`: size allowed in new type stays. To Task: `tiny` on edit, `""` on create (form shows Tiny anyway, nothing is sent). Else `""`. Category and priority untouched.
    6. Helper `Choose a size.` (constant in `text.ts`) under Size when editing, `view.size` is `tiny`, chosen type is `spec` and size is `""`. `FormPage.tsx` knows `view` and passes this as a prop.
    7. `errors.ts` `fromRule`: `size-not-allowed` -> `fields.size = ruleText(e)`.
    8. `FormPage.tsx` `noteFor`: the three keys -> `changedTo(label)`, `NOT_SET` when empty.
    9. `Details.tsx`: `Kv` rows Category, Priority, Size directly after Type, on phone and wide screen, label or `Not set`. Read only.
    10. `state.test.ts`, three tests: untouched create sends none of the three. Retype Task -> Spec with a size sends one command with it. Edit of an item without values sends none when another field changes.
    11. Existing tests: add Size error to the existing rule cases of `errors.test.ts`. Edit expectations only where a step above changes them (a retype to Task now also sends `size: "tiny"` when the view has none).
  - Gate: web gates.
  - Acceptance: web gates green. Task to Spec without a size: `edit-type` is the first command, its refusal shows at Size, nothing saved. No second editor on item page, no new component or CSS.

- [x] 5 Foreman manual, pernix skill, architecture docs
  - Deps: 2
  - Files: src/pernix/agents/pernix-foreman.src.md, src/pernix/skills/pernix/SKILL.src.md, pernix/agents/pernix-foreman.md, pernix/opencode/agents/pernix-foreman.md, pernix/agy/agents/pernix-foreman.md, pernix/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, tests/unit/pernix-manuals.test.mjs, tests/unit/pernix-skill.test.mjs, docs/architecture/store.md, docs/architecture/watch-doorbell.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: foreman sets the values and starts Planned items in board order. Read design "Foreman manual and skill" and "`docs/architecture/store.md`".
  - Steps:
    1. Before any edit: `wc -c` of the three emitted foreman files and the three emitted `SKILL.md`. Report both columns, before and after.
    2. `pernix-foreman.src.md`, Board state: the bullets `Proposal awaiting the human's go` and `Human-asked work` become the three bullets of the design block (Create, Size, Priority), verbatim.
    3. Starting items: the `Start sweep:` line becomes the design block, verbatim.
    4. Reaching the human, bullet `One topic per thread`: its full Draft Task create command becomes `a Draft Task ([Board state](#board-state), Create)`. Rest of the bullet stays.
    5. Cuts, whole sentence or line: `The board holds every item, spawn and plan fact.`; the Board state bullet "`--until merge` gates only the item's own merge, not its start." (Spec sizing keeps it); `Non-item events are not recorded.`; "`autoApprove` can change with no watch line."
    6. `SKILL.src.md`, Items: create line gets, before the `--relates-to` sentence, "The foreman adds `--category <category>`, and `--size <size>` for a Spec or Spike." Then the three new bullets (Size, Category, Priority) of the design block after the `Edit:` line, verbatim. Spike: after the follow-up create command, "as the foreman with `--size` and `--category`".
    7. `node scripts/build.mjs`. Never edit `pernix/` by hand.
    8. Foreman size, largest of the three emits: <= 29 200 B -> cap stays. 29 201 to 29 600 B -> raise the foreman cap in `each manual file at most 24000 bytes` to the measured size rounded up to the next 10 B, at most 29 600, and say number and why in the comment above it (foreman msg_d300e247aa3a, it_f18cf41106). Over 29 600 B -> ask coordinator with the number. Keep all cuts in every case, add no word beyond the design texts. `SKILL.md` <= 16 384 B.
    9. `pernix-manuals.test.mjs`, pins that follow from steps 2 to 6:
       - `plan concepts mapped to board forms`: the two old create phrases -> "- Create: `pernix item create --type <type> --size <size> --category <category>`" prefix, "`--status draft` (proposal)", "`--status planned --quote "<verbatim>"`".
       - `planned needs agent, model and the human quote`: new create command and both endings.
       - `start order`: "take Planned items with no `blocked` flag", "order `priority` (urgent first, none = medium), `size` (tiny first, none last), oldest `statusSince`, unless the human named an order".
       - `item history replaces log lines`, `pending doc picked up by the start sweep`: drop the cut sentence. `until merge gates the merge, not the start`: the `has` line checks Spec sizing only, the `doesNotMatch` stays for both sections.
       - `ROLE_TABLE`: the three foreman `item create` rows become one: `['F', 'FM', 'item create --type <x> --size <x> --category <x> --title <x> --project <x> --repo <x> --description-file <x> --agent <x> --model <x>', 'new', 'draft']`. Add `['F', 'FM', 'item edit <x> --priority <x> --quote ""', '-']`.
       - `M1_SHA` of `src/pernix/skills/pernix/SKILL.src.md`: new sha256.
    10. `pernix-skill.test.mjs` `enum placeholders list their clap values`: cases for `--size <...>`, `--category <...>`, `--priority <...>` of the Items bullets against `Size`, `Category`, `Priority` in `status.rs`. Match only placeholders with `|`, `<size>` alone is a plain placeholder.
    11. `store.md`: new section `## Priority, size and category` before `## Upgrade`: three optional keys, their values, why they stand after `machine`, the three history lines, human-set rule, what a missing value means. `## Upgrade`: one new paragraph with R10.1 to R10.3, `PROTOCOL` 9, values written from the first release, and this text word for word: "An older `pernixd` never changes an item by itself. But when the same item is edited on an older and on an upgraded clone between two syncs and the older edit is the last, the item loses its new priority, size and category. The history keeps them, and setting them again repairs it." `PROTOCOL` 8 there -> 9.
    12. `watch-doorbell.md`: "`PROTOCOL` 8" -> 9, plus one line at the end of its list: "8 -> 9 by docs/specs/2026-12-18-priority-size: an older daemon ignores unknown keys of a command and would drop a given priority, size or category silently."
  - Gate: node gates.
  - Acceptance: node gates green, `build.mjs --check` clean. Coordinator skill and `src/pernix/VERSION` unchanged. `grep -rn "createdAt" src/pernix/agents/pernix-foreman.src.md` finds nothing. `worker_done` gives all byte counts, and the cap with its reason when raised.

## Changelog

- 2026-12-18: first draft.
