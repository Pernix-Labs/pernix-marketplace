---
status: approved
createdAt: 2026-12-26T20:48:16Z
updatedAt: 2026-12-28T13:18:41Z
approvedAt: 2026-12-26T20:49:19Z
completedAt: 2026-12-27T14:18:13Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Required consultation of an expert

**Spec ID:** 2026-12-26-required-consult
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) **Item:** it_1398ec9ec3

## DAG shape

```
#284 merged ══> 1 ──> 2 ──> 3
                └───> 4
```

- Live workers <= 2. 1 alone, then 2 + 4, then 3.
- **Merge gate:** no task starts before PR #284 (it_4dffe2cdb3) is merged and coordinator has merged `origin/main` into spec branch. File names here are from main before #284: names stay, line numbers move.

## Shared files

- **With #284**, other lines, no conflict once it is merged: `crates/pernix-model/src/wire.rs`, `crates/pernix-model/src/lib.rs`, `crates/pernix-model/tests/wire_roundtrip.rs`, `crates/pernix-engine/src/core.rs`, `crates/pernix-cli/tests/expert.rs`, `web/e2e/fake/fixtures.ts`, `experts.md` skill source and its 3 copies, `docs/architecture/experts.md`.
- **Never edit**, owned by #284: `crates/pernix-cli/src/expert_ask.rs`, `crates/pernix-cli/src/role.rs`, `crates/pernix-engine/src/consult.rs`, `web/src/system/ExpertForm.tsx`.
- **it_e72ec900de** later changes every place that shows an agent, a handle or an agent picker. Here: `web/src/item/Experts.tsx`, `web/src/item/ExpertAssign.tsx`. Leave agent name, logo and picker lines as they are.

## All tasks

- Read first: requirements and design sections named in task, this section, STANDARDS block of dispatch. Code contradicts task or design: `orca orchestration ask`, never guess.
- Write only files on Files line. Compiler or failing test names another file: ask first.
- Texts: design "Texts", verbatim. Doc names in sentences: "requirements", "design", "test cases", "tasks".
- Nothing blocks or refuses a submit or approval because an expert is missing. No new flag, no checkbox, no `PROTOCOL` or `SCHEMA` raise.
- Tests: only those task names (ruling pe_1ddfadf6eb). No sleeps, wall clock or fixed waits.
- Never run real `orca`, `claude`, `codex`, `agy`, `opencode`. Fakes, scratch HOME, scratch data dir only.
- **Heavy commands** (cargo, `pnpm run build`, vitest, Playwright, clippy), one at a time, each as: `/usr/bin/lockf -k /private/tmp/pernix-heavy.lock nice -n 15 <command>`, `<command>` starting with `caffeinate -i -s timeout 1800`. `CARGO_BUILD_JOBS=4`, `--test-threads=4`, vitest `--maxWorkers=2`, Playwright `--workers=2`, headless. Waiting for the lock is normal: never delete the lock file.
- `CARGO_TARGET_DIR`, pnpm store and pnpm cache in own `mktemp -d` scratch dir. Delete scratch by literal path before `worker_done`.
- Commit on own branch, files by name, no co-author line. No push, PR, rebase, tag, CI rerun. No new dependency.
- **Rust gate**, each its own command: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; same with `--all-features`; `cargo test -p <crate> --all-features --locked <targets on Gate line> -- --test-threads=4`.
- **Web gate** in `web/`, pnpm only: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest on named files, `pnpm run build`, `pnpm run e2e --workers=2 <named specs>`.
- No full suite in a task. Coordinator runs full vitest and Playwright once before each push, with the same lock. CI runs all.
- Size: growth inside SLACK needs no edit in `web/scripts/size-limits.mjs`. No new import in entry's static graph, no raised size, without asking with numbers.
- Agents: clearly defined tasks `claude-haiku-5-5` high (ruling pe_1566ee0ce9). Task 2 `claude-opus-5-5` medium, reason in task.

## Tasks

- [x] 1 Model, rules, store: required mark, missing rule, start line, history texts
  - Files: crates/pernix-model/src/expert_assign.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/src/history.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-rules/src/expert_assign.rs, crates/pernix-rules/tests/expert_assign.rs, crates/pernix-store/src/lines.rs, crates/pernix-store/src/text.rs, crates/pernix-store/tests/roundtrip.rs, crates/pernix-engine/src/item_experts.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/kind.rs, crates/pernix-engine/src/prompt.rs, crates/pernix-engine/tests/prompt.rs, crates/pernix-cli/src/expert_assign.rs, crates/pernix-cli/src/out.rs, crates/pernix-daemon/tests/item_experts.rs, web/src/api/AssignedExpert.ts, web/src/api/MissingExperts.ts, web/src/api/MissingExpert.ts, web/src/api/ItemView.ts, web/src/api/Op.ts, web/src/api/index.ts, web/src/text/history.ts, web/src/text/history.test.ts, web/src/item/Experts.test.tsx, web/e2e/item-experts.spec.ts, web/e2e/fake/fixtures.ts, web/e2e/fake/server.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: shared types, pure rules, saved mark (R1.1-R1.3, R1.7, R1.8, R2.1-R2.3). Read design D1, D2, D4, D6, D7, D9, "Data and wire changes", "Texts".
  - Steps:
    1. `ExpertAssignLine`: `required` on `Assigned` and `Changed`, `was_required` on `Changed`, absent when false. New `ApprovedWithout {key, at, by, channel, doc, experts: [{expert, name}]}`, tag `approved-without`.
    2. `ExpertAssignPost`: optional `required` on `Assign` (absent = false) and `Change` (absent = keep). In `item_experts.rs`, `line_of` fills it: kept value and `was_required` come from the shown row, so a stood-in row keeps its mark. `same`: absent on `Change` matches any stored value.
    3. `AssignedExpert` gains `required`, `answered`. `ItemView` gains `missingExperts: [{doc, experts: [{expert, name}]}]`, absent when empty. This task sets `answered: false` and an empty list where they are built: task 2 fills both.
    4. `Op`: `ExpertAssigned` gains `required`, `ExpertChanged` gains `required` and `wasRequired`, absent when false. New `DocApprovedWithout {doc, experts}`. Writer of `history.jsonl` refuses it like the three expert ops. History texts in CLI and web.
    5. Rules: `Row.required`. `fold` keeps and clears the mark, skips `approved-without`. Pure `missing(item, assigned)`: per doc with gate `pending-review`, rows with `required`, not `answered`, part = that doc or whole item. Row state does not matter (R3.10). `check` stays as it is.
    6. `expert_lines` in `prompt.rs`: required row says "You must ask it at least once." in place of "Ask it when it can help." Other rows: same bytes.
    7. Regenerate TS through `write_ts`, at most 8 new files per commit.
  - Tests: rules: `missing` (doc part, whole item, not required, answered, asked without answer), `fold` keeps and clears the mark. `prompt.rs`: required line for part and whole item. `roundtrip.rs`: unknown line kind and unknown field in `experts.jsonl` are skipped, other lines stay. Existing wire, TS and history text tables get the new variants.
  - Acceptance: a line without the mark is written byte for byte as before. An assign or change with `required` comes back in `GET /api/items/{id}/experts` and History.
  - Gate: Rust gate, `pernix-model`, `pernix-rules` (`--test expert_assign`), `pernix-store` (`--lib --test roundtrip`), `pernix-engine` (`--lib --test prompt --test kind`), `pernix-cli` (`--lib`), `pernix-daemon` (`--test item_experts`). Web: typecheck, lint, vitest `src/text/history.test.ts src/item/Experts.test.tsx`.

- [x] 2 pernixd: missing experts in item view, approval record, watch line
  - Deps: 1
  - Files: crates/pernix-engine/src/item_experts.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/kind.rs, crates/pernix-engine/src/watch.rs, crates/pernix-engine/tests/watch.rs, crates/pernix-daemon/tests/item_experts.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: one computed answer that page, CLI and watch read, and a true record (R1.3, R3.1, R3.4, R3.6-R3.10, R4.1-R4.5). Opus: write order with crash safety, and two watch paths in `core.rs` and `watch.rs`.
  - Read: design D3-D8, "Data and wire changes", "Error handling".
  - Steps:
    1. `answered`: an `ended` line with outcome `answered` for a turn of that expert. Take the turn match out of `asked` and share it: any part, any asker (Q1).
    2. Item view fills `missingExperts` through `missing`. Read consultations only if a doc waits and a required row applies to it. Unreadable `experts.jsonl` or `consultations.jsonl`: empty list, item opens, approval works.
    3. Approval: in the same core call, before the item is saved, append `approved-without` with the approval's key, actor, channel and time if an expert is missing. Holds for human, foreman and Auto Approve. Append fails: refuse with the store error, nothing approved. Retry with same key: no second record.
    4. History: show a record only if the item has an approval event of that doc with that key. Event id: next free group of the key.
    5. Watch line of `doc-submitted`: "Design submitted; no answer yet from required expert PostgreSQL DBA". Several names joined as in the note. Live (`Core::append`) and replay (`arm_slice`) get names from the core. Replay: latest submit of a waiting doc only, state at read time. On this line shorten the title first, so names stay inside `SUMMARY_MAX`.
    6. Every other summary and every item without a required row: same bytes, no new allocation in the alloc tests.
  - Tests: daemon `item_experts.rs`, one flow: assign required, submit, `missingExperts` in answer and in item view, approve, field gone and record in History, unassign, record stays. Mark by another agent refused. Answered question: field gone. `watch.rs`: replayed submit line names the expert.
  - Gate: Rust gate, `pernix-engine` (`--lib --test core --test kind --test watch --test watch_alloc`), `pernix-daemon` (`--test item_experts --test alloc --test watch_alloc --test watch_stream`).

- [x] 3 CLI: --required, list, submit and show, manual and architecture lines
  - Deps: 2
  - Files: crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/expert_assign.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/commands.rs, src/pernix/skills/pernix/experts.md, pernix/skills/pernix/experts.md, pernix/agy/skills/pernix/experts.md, pernix/opencode/skills/pernix/experts.md, docs/architecture/experts.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: foreman and coordinator do and read in CLI what the person does in UI (R1.6, R3.5, R3.7). Read design "CLI", "Texts", D2, D6.
  - Steps:
    1. `--required <yes|no>` on `assign` and `change`, parsed as `--qa`. Not given: leave `required` out of the body. `change` needs `--to`, `--part` or `--required`, usage error names all three.
    2. `expert list --item`: "(design, architect, required)". `--json`: `assignment.required`.
    3. `doc submit`: exit 0 and today's output, then one line per missing expert from `Applied.item_view`, no second request. `--json` output unchanged beyond the new field.
    4. `item show`: same names in text, `missingExperts` in `--json`.
    5. `src/pernix/skills/pernix/experts.md`: name `--required` in the foreman's assign line, then `node scripts/build.mjs` writes the 3 copies. Another file changes: ask.
    6. `docs/architecture/experts.md`: own lines only: required mark, computed missing experts, `approved-without` record, watch line.
  - Tests: `expert.rs`: assign with the mark, clear it with `change --required no`, list text and JSON. `commands.rs`: submit prints the missing line and exits 0.
  - Gate: Rust gate, `pernix-cli` (`--lib --test expert --test commands --test parity`). `node scripts/build.mjs --check`, `node --test tests/unit/pernix-skill.test.mjs tests/unit/pernix-manuals.test.mjs`.

- [x] 4 Web: Required switch, tag, note on page and in approve dialog
  - Deps: 1
  - Files: web/src/item/Experts.tsx, web/src/item/ExpertAssign.tsx, web/src/item/experts.css, web/src/item/MissingNote.tsx, web/src/item/ItemPage.tsx, web/src/docs/DocHead.tsx, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/item-experts.spec.ts, web/e2e/axe.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: person sets the mark and sees what is missing before approval (R1.1, R1.2, R1.4, R1.5, R3.1-R3.4, R3.8, R3.9, R4.1, R4.4). Read design D3, D5, D10, "Web", "Texts", P1-P6 in `docs/specs/2026-12-26-required-consult/pictures/`.
  - Steps:
    1. Dialog: `Switch` "Required" under Part, with label and help text tied to it. Help follows the chosen part; an item whose `parts` is only `whole` has no docs. Assign: off. Change: row's value. Always send `required`. The "nothing changed" check counts the switch.
    2. Panel row: tag "Required" after the part.
    3. `MissingNote.tsx`: `Banner` tone `warning` from `view.missingExperts`, one note per doc, text for one and for more experts. Nothing when empty.
    4. `ItemPage.tsx`: note under `Notice`, above `Tabs`, desktop and phone. Doc's own approval flag stays.
    5. `DocHead.tsx`: same note for the doc being approved, as child of `Confirm`, above its buttons. No extra click.
    6. No new reread code: `useItem.ts` already rereads on `consultation` and `item-experts`. Fake server: keep `required` on assign and change, serve `missingExperts`.
    7. Compare P1-P6 with own headless screenshots, light and dark, desktop and phone. Fix differences. Also take the not rendered ones: two missing experts, help for whole item and for an item without docs, phone dialogs.
  - Tests: extend `item-experts.spec.ts`: set the switch and see the tag, note on page and in dialog, note leaves after an answer. Note, tag and switch join the existing cases in `axe.spec.ts`.
  - Acceptance: `worker_done` lists each picture with result and names the screenshot files.
  - Gate: Web gate (vitest `src/item/Experts.test.tsx src/docs/approve.test.tsx`; Playwright `item-experts.spec.ts axe.spec.ts budget.spec.ts`).

## Changelog

- 2026-12-26: first draft.
