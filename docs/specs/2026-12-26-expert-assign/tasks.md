---
status: approved
createdAt: 2026-12-26T06:05:00Z
updatedAt: 2026-12-26T10:11:08Z
approvedAt: 2026-12-26T05:53:10Z
completedAt: 2026-12-26T10:11:08Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Assign experts to an item, with suggestions

**Spec ID:** 2026-12-26-expert-assign
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) **Item:** it_6ecb454421
**Base texts:** [experts design](../2026-12-24-experts/design.md) Appendix B, screens 3 and 4, CLI list, start prompt line

## DAG shape

```
1 ──> 2 ──> 3 ─────────┐
      ├───> 4 ─────────┤
      └───> 5 ──> 6 ───┴──> 7   7 also waits for merge of it_987ccdc321
```

- Live workers <= 2 (foreman). 1, then 2, then 3 + 5, then 4 + 6, then 7 alone.
- **Merge gate:** coordinator starts 7 only when it_987ccdc321 is merged to main and main is merged into this spec's branch. 1-6 run before.

## All tasks

- Read first: requirements and design sections named in task, this section, STANDARDS block of dispatch. Code contradicts task or design: `orca orchestration ask`, never guess.
- Write only files on Files line. Compiler or failing test names another file: ask first.
- **Shared lookup stays out of 1-6:** project experts only. No global expert, no "Only on", no "Removed from this computer", no `computer` field. All of it is task 7. it_987ccdc321 owns Settings > Experts, global settings file, lookup by name: never change them.
- **One place each (foreman):** row state only in `row_state` (`crates/pernix-engine/src/item_experts.rs`), CLI name step only in `resolve_name` (`crates/pernix-cli/src/expert_assign.rs`). Task 7 changes only their insides.
- No Required switch, tag or text (it_1398ec9ec3). No Dismiss. Texts: design "Texts" and Appendix B, verbatim.
- Tests: only those task names. No sleeps, wall-clock or fixed waits.
- Never run real `orca`, `claude`, `agy`, `opencode`. Fakes, scratch HOME and scratch data dir only.
- Load: heavy commands `caffeinate -i -s timeout 1800 nice -n 15 <command>`, one at a time, `CARGO_BUILD_JOBS=4`, `--test-threads=4`. Vitest `--maxWorkers=2`, Playwright `--workers=2`, headless. No full suite here: CI runs it.
- `CARGO_TARGET_DIR` in own `mktemp -d` scratch dir. Delete scratch by literal path before `worker_done`.
- Commit on own branch, files by name, no co-author line. No push, PR, rebase, tag, CI rerun. No new dependency.
- **Rust gate**, each its own command: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; same with `--all-features`; `cargo test -p <crate> --all-features --locked <targets on Gate line> -- --test-threads=4`.
- **Web gate** in `web/`, pnpm only, store and cache in scratch: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest on named files, `pnpm run build`, `pnpm run e2e --workers=2 <named specs>`.
- Size: growth inside SLACK needs no edit in `web/scripts/size-limits.mjs`. New lazy part: add its line only when build names it. No new import in entry's static graph, no raised size, without asking with numbers.
- Agents: clearly defined tasks `claude-haiku-5-5` high. Tasks 2, 6, 7 `claude-opus-5-5` medium, reason in task (ruling pe_1566ee0ce9).

## Tasks

- [x] 1 Model, rules and store: assignment lines, fold, parts, suggestions
  - Files: crates/pernix-model/src/expert_assign.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/src/history.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-rules/src/expert_assign.rs, crates/pernix-rules/src/lib.rs, crates/pernix-rules/tests/expert_assign.rs, crates/pernix-store/src/layout.rs, crates/pernix-store/src/item_io.rs, crates/pernix-store/src/repo.rs, crates/pernix-store/src/lib.rs, crates/pernix-store/src/lines.rs, crates/pernix-store/src/text.rs, crates/pernix-store/tests/roundtrip.rs, crates/pernix-engine/src/kind.rs, crates/pernix-api/src/errors.rs, crates/pernix-cli/src/out.rs, web/src/api/ItemPart.ts, web/src/api/ItemExperts.ts, web/src/api/AssignedExpert.ts, web/src/api/SuggestedExpert.ts, web/src/api/ExpertChoice.ts, web/src/api/ExpertRowState.ts, web/src/api/ExpertAsked.ts, web/src/api/SuggestReason.ts, web/src/api/Op.ts, web/src/api/EventKind.ts, web/src/api/EventDetail.ts, web/src/api/RuleError.ts, web/src/api/index.ts, web/src/text/history.ts, web/src/text/history.test.ts, web/src/text/rules.ts, web/src/text/rules.test.ts, web/e2e/fake/fixtures.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: shared types, pure rules and own file (R1.1-R1.5, R1.7-R1.10, R4.1-R4.4). Read design D1-D3, D7-D9, D12, "Components" Backend, "Data and wire changes", "Texts".
  - Steps:
    1. Model: `ItemPart` (`whole`, `requirements`, `design`, `test-cases`, `tasks`), `ExpertAssignLine` (`assigned`, `changed`, `unassigned`, each with key, time, author, channel; name and agent unit stored beside id), POST body `assign|change|unassign`, view types behind named TS files. `ExpertRowState`: `here`, `removed-project` only. `EventKind` and `EventDetail` gain `item-experts`. Three `Op` variants, three `RuleError` variants with design texts.
    2. Rules, pure: `fold` (order time then key, one row per expert, last line wins), `check` (human or foreman, item open, expert live, not already assigned, still assigned, part on item), `parts_of`, `suggest` with D9 list as is.
    3. Store: `items/<id>/experts.jsonl` as ninth `JSONL` slot, load and append like `load_consults` and `append_consult`: lenient read, sealed item refuses. `history.jsonl` writer refuses the three new ops.
    4. History line texts in CLI and web. Regenerate TS through `write_ts`, at most 8 new files per commit.
  - Tests: rules: fold (change, unassign, two computers), parts per item type, suggest (everyday word, whole word, title first, assigned one left out). Store: append, load again, unknown line skipped. Exhaustive text tables get the new variants.
  - Acceptance: item without `experts.jsonl` loads and saves byte for byte as before.
  - Gate: Rust gate, `pernix-model`, `pernix-rules` (`--test expert_assign`), `pernix-store` (`--lib --test roundtrip --test seal`), `pernix-engine` (`--test kind`), `pernix-cli` (`--lib`). Web: typecheck, lint, vitest `src/text/history.test.ts src/text/rules.test.ts`.

- [x] 2 pernixd: item experts view, writes, history, live event, routes
  - Deps: 1
  - Files: crates/pernix-engine/src/item_experts.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/events.rs, crates/pernix-api/src/item_experts.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/routes.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-daemon/tests/item_experts.rs, crates/pernix-daemon/tests/routes.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: one view that UI, CLI and prompts read (R1.1-R1.10, R2.1-R2.3, R3.3, R3.7, R4.4-R4.6). Opus: joins four sources, idempotent writes and history merge in `core.rs`.
  - Read: design D2-D5, D7, D8, D11, D12, "Data and wire changes", "Error handling".
  - Steps:
    1. `item_experts.rs`: `row_state` (project experts), view `{assigned, suggested, choices, parts}`, asked count, last by, role and time from consultation lines. Current name for a live expert, stored name for a removed one. No instructions in any answer.
    2. `GET` and `POST /api/items/{id}/experts`, `Idempotency-Key`: same key and body gives same answer and one line. Rights checked in pernixd, refusal 403 with design text. Done or abandoned item: GET has empty `suggested`, POST refused.
    3. `item-experts` event after an append and after a sync that changed the file, UI stream only: no doorbell, no watch line.
    4. Merge assignment lines by time into shown History where `HistoryView` is built. Items without assignments: no extra allocation beyond the file check.
    5. Register routes `On::Both`, parity exemption for POST until task 4.
  - Tests: daemon `item_experts.rs`: assign, change, unassign with History; row after project expert is removed; same key twice; other agent refused; closed item refused; suggestion follows title edit.
  - Gate: Rust gate, `pernix-engine` (`--lib --test core`), `pernix-api` (`--lib`), `pernix-daemon` (`--test item_experts --test routes --test alloc`), `pernix-cli` (`--test parity`).

- [x] 3 Start lines: assignee prompt and role start
  - Deps: 2
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-engine/src/prompt.rs, crates/pernix-engine/src/item_experts.rs, crates/pernix-engine/tests/prompt.rs, crates/pernix-api/src/start.rs, crates/pernix-cli/src/start.rs, crates/pernix-cli/tests/role_start.rs, crates/pernix-cli/tests/item_start.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: starting agent knows its experts and how to ask (G3, R5.1-R5.6, R2.2). Read design D10, "Texts", "Error handling"; Appendix B "start prompt line", row "Not required".
  - Steps:
    1. One pure function in `prompt.rs`: a line per `here` expert of given part plus whole item. Name, "Ask it about", exact `pernix expert ask` command with item id. "Can't run" keeps its line.
    2. `start_prompt` takes these lines: whole-item experts, before STANDARDS. Coordinator (Spec, Task) gets pass-on line after them, Spike does not.
    3. `RoleStartPlan.experts: Vec<Box<str>>`, absent when empty. product = requirements, architect = design, qa = test-cases, teamlead = tasks. `run_role` appends them to coordinator's text.
    4. Experts can't be read: start goes on without lines, CLI warns on stderr.
  - Tests: `prompt.rs`: whole-item line, no expert keeps today's bytes, removed expert left out. `role_start.rs`: prompt file holds the line of its part and not that of another part.
  - Gate: Rust gate, `pernix-engine` (`--test prompt`), `pernix-api` (`--lib`), `pernix-cli` (`--test role_start --test item_start`).

- [x] 4 CLI: assign, change, unassign, list groups
  - Deps: 2
  - Files: crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/lib.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/expert_assign.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/parity.rs, src/pernix/skills/pernix/experts.md, pernix/skills/pernix/experts.md, pernix/agy/skills/pernix/experts.md, pernix/opencode/skills/pernix/experts.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: foreman does in CLI what person does in UI (R6.1-R6.5, R1.6, R1.7). Read design "CLI", "Texts" CLI rows, D11.
  - Steps:
    1. Three verbs as in design "CLI". `--part` default `whole`. `change` without `--to` and `--part`: usage error. `resolve_name` finds `assign` and `--to` names among project experts, `change` and `unassign` names among item's assigned rows, live one first.
    2. `list --item`: "Assigned:" with part and state, "Others:" with suggestion reason. `--json` adds `assignment` or `suggested`; removed assigned expert has its own entry. Without `--item`: output byte for byte as today.
    3. `PERNIX_EXPERT_RUN` guard refuses the three verbs. Parity exemption from task 2 goes.
    4. `experts.md` source: name the three commands for the foreman in one line, in `src/pernix`, then `node scripts/build.mjs` writes the other three copies. Another file changes: ask.
  - Tests: `expert.rs`: assign, change, unassign, list text and JSON with a removed and a suggested expert, refusal text for another agent.
  - Gate: Rust gate, `pernix-cli` (`--lib --test expert --test parity`). `node scripts/build.mjs --check`, `node --test tests/unit/pernix-skill.test.mjs tests/unit/pernix-manuals.test.mjs`.

- [x] 5 Web: Experts panel on the item
  - Deps: 2
  - Files: web/src/item/Experts.tsx, web/src/item/Experts.test.tsx, web/src/item/experts.css, web/src/item/panels.tsx, web/src/item/ItemPage.tsx, web/src/live.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/item-experts.spec.ts, web/e2e/budget.spec.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: assigned and suggested told apart at a glance (G2, R3.1-R3.8, R3.10, R1.8, R2.2, R2.4). Read design D5, D13, "Web", "Texts", P1-P4. Pictures `page-*`, `panel-*` in `docs/specs/2026-12-26-expert-assign/pictures/`, else item attachments.
  - Steps:
    1. Panel above Expert chats, desktop and phone, loaded with item's lazy parts. Reads route again on `item-experts`, `consultation`, project and item events.
    2. Assigned: solid rows with name, agent, model, part, asked text, Change and Unassign. Removed expert: state text, only Unassign. "Can't run: …" as in Settings (`web/src/system/Experts.tsx`), unknown gives no mark. Phone: buttons under text.
    3. **No "0" beside Assigned when nothing is assigned (foreman):** empty text says it. No Suggested group when none. Suggested: own heading and count, dashed frame, muted text, reason, only Assign. Contrast stays within axe limits.
    4. No expert exists: "No experts yet. Add one in Settings." with link, "Assign an expert" hidden. All assigned: button disabled with reason. Closed item: rows without buttons, no Suggested. Read-only or offline: disabled with app's existing reason. Load error: text with Retry.
    5. Unassign posts at once and reads again. Assign and Change call one open handler that task 6 fills.
    6. Fake server: both routes, able to serve load error, save refusal, closed item and no experts, so QA can take pictures of these.
  - Tests: vitest: assigned, empty without "0", removed row. Playwright: panel shows both groups, unassign, live update.
  - Gate: Web gate (vitest `src/item/Experts.test.tsx`; Playwright `item-experts.spec.ts budget.spec.ts expert-chats.spec.ts`).

- [x] 6 Web: Assign and Change dialog, then compare pictures
  - Deps: 5
  - Files: web/src/item/ExpertAssign.tsx, web/src/item/Experts.tsx, web/src/item/experts.css, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/item-experts.spec.ts, web/e2e/axe.spec.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: person picks expert and part (R1.2, R1.4, R3.5, R3.9). Opus: picture comparison needs judgement.
  - Read: design "Web", "Texts", "Error handling", P1, P2, P5; Appendix B screen 4. Pictures in `docs/specs/2026-12-26-expert-assign/pictures/`, else item attachments.
  - Steps:
    1. Dialog loaded on click: Expert `Select` with avatar, Part from route's `parts`. `Overlay` with `contentHeight` on phone and desktop. No Required switch.
    2. Suggested Assign opens it with that expert and Whole item. Change opens with current expert and part and keeps current expert in list.
    3. One `Idempotency-Key` per save attempt with same input. Refusal shows its text, input stays. "Not assigned any more": panel reads again.
    4. Compare `page-*`, `panel-assigned-*`, `panel-suggested-*`, `panel-empty-*`, `dialog-*` at each size and theme with own headless screenshots. Fix every difference except "0" beside Assigned, which must be gone. `panel-removed-*` and `panel-elsewhere-*` are task 7.
  - Tests: Playwright: suggested Assign to dialog and save, change part, refusal keeps input. Panel and dialog join `axe.spec.ts`.
  - Acceptance: `worker_done` lists each picture with result.
  - Gate: Web gate (vitest `src/item/Experts.test.tsx`; Playwright `item-experts.spec.ts axe.spec.ts`).

- [x] 7 Shared lookup: global experts, "Only on", "Removed from this computer"
  - Deps: 3, 4, 6
  - Files: crates/pernix-model/src/expert_assign.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-rules/src/expert_assign.rs, crates/pernix-rules/tests/expert_assign.rs, crates/pernix-engine/src/item_experts.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/tests/prompt.rs, crates/pernix-api/src/item_experts.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/expert_assign.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-daemon/tests/item_experts.rs, web/src/api/ExpertRowState.ts, web/src/api/AssignedExpert.ts, web/src/api/ExpertChoice.ts, web/src/item/Experts.tsx, web/src/item/Experts.test.tsx, web/src/item/ExpertAssign.tsx, web/src/item/experts.css, web/src/live.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/item-experts.spec.ts, web/scripts/size-limits.mjs, docs/architecture/experts.md
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: all shared-lookup work (R1.11, R2.2, R2.5, R2.6, R3.10). Opus: joins code of another item across backend, CLI and web.
  - Start condition: it_987ccdc321 is merged and `crates/pernix-rules/src/expert.rs` is in this branch. Missing: stop and tell coordinator.
  - Read: design D4-D6, D10, "Texts", P3, P4; design of it_987ccdc321 (`docs/specs/2026-12-26-global-experts/design.md`) D6.
  - Lookup as approved (foreman msg_2eeb0acbdb79), call it, never change it:
    - `ExpertLookup` in `wire.rs`, tag `scope`: `project` and `global` hold an `ExpertView`, `elsewhere` holds `ExpertElsewhere {name, machine, agent, lastAsked}`.
    - `pernix_rules::expert::find(name, project, global, lines, here) -> Result<Found, ExpertMiss>` (`Missing`, `Ambiguous`). `all(project, global, lines, here) -> Vec<Found>`: each name once, project, global, elsewhere. `lines` = item's consultation lines. Served by `GET /api/experts`.
    - Global expert ids are ids in the event list of `settings.json`, which keeps every event. PROTOCOL is 13 there: no raise here.
  - Steps:
    1. Assignment line of a global expert also stores computer name. `ExpertRowState` gains `removed-computer` and `only-on`, view and JSON gain `computer`.
    2. `row_state` by id, in order: project history, then this computer's global history (live = `here`, not live = `removed-computer`), else `only-on` with stored computer name. Computer name alone never decides. `find` and `all` know another computer only from consultation lines: an assigned expert never asked on this item must still get `only-on`, from the assignment line (D4, TC9 step 5).
    3. `choices` and `suggest` input: project and global experts live here, each name once, project first. `elsewhere` is not assignable.
    4. CLI `resolve_name` uses the lookup for `assign` and `--to`. List shows both new states.
    5. Web: "Only on <computer>" with Change and Unassign, "Removed from this computer" with Unassign only. Empty text only when neither project nor computer has an expert. Panel reads again when global experts change, on the event it_987ccdc321 sends.
    6. Start lines leave out `only-on` and `removed-computer`, keep a global `here` expert.
    7. Compare `panel-removed-*` and `panel-elsewhere-*` with own headless screenshots, fix differences. Update `docs/architecture/experts.md` for this whole spec.
  - Tests: daemon: assign a global expert, remove it, and a line with an unknown id and no consultation gives `only-on` with stored computer name. `prompt.rs`: `only-on` left out. `expert.rs`: list text with both states. Playwright: one case with both states.
  - Acceptance: `worker_done` lists each picture with result.
  - Gate: Rust gate, `pernix-model`, `pernix-rules` (`--test expert_assign`), `pernix-engine` (`--lib --test prompt`), `pernix-api` (`--lib`), `pernix-daemon` (`--test item_experts`), `pernix-cli` (`--test expert --test parity`). Web gate (vitest `src/item/Experts.test.tsx`; Playwright `item-experts.spec.ts axe.spec.ts`).

## Changelog

- 2026-12-26: first draft. Foreman points folded: no "0" beside Assigned, one place for `row_state` and name step, shared lookup alone in task 7 with approved shape (msg_2eeb0acbdb79, closes design Q1).
