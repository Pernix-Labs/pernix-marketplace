---
status: approved
createdAt: 2026-12-24T16:37:06Z
updatedAt: 2026-12-24T21:30:49Z
approvedAt: 2026-12-24T21:31:59Z
completedAt: 2026-12-24T18:08:29Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Edit an item's details in place, by clicking a value

**Spec ID:** 2026-12-24-inline-details
**Requirements:** [requirements.md](./requirements.md) (approved, R1-R6)
**Design:** [design.md](./design.md) (approved)
**Item:** it_465d7d102d

## DAG shape

```
1 ──> 2 ──> 4 ──> 5
 └──> 3 ──> 4
```

- Live workers <= 2. Only 2 and 3 run at same time, they share no file.
- 1, 4, 5 run in spec checkout. 2 and 3 run in own child worktrees based on spec branch, merged back on done.
- One PR for whole spec. No release, version bump or tag.

| File | Written by |
| --- | --- |
| `web/src/item/Details.tsx` | 1, then 3, then 4 |
| `web/src/item/edit.tsx`, `web/src/item/edit.css` | 1, then 4 |
| `web/src/item/editSave.ts` | 1, then 2, then 4 |
| `web/src/item/item.test.tsx` | 1, then 3 |
| `web/src/item/approvals.test.tsx` | 3, then 4 |
| `web/scripts/size-limits.mjs` | 1, then 5 |

### Size decision (design Q1), coordinator

- Before 1 starts: merge `origin/main` in. PR #247 merged -> base has it. Still open -> 1 runs anyway, coordinator measures again after #247 is merged and merged in.
- After 1: send foreman the size report of 1, with main after #247 as base.
- 2 and 3 may start while answer is open. Nothing merges into `main` before foreman's yes.

### Deviations from design.md

Reviewer: not findings.

- **D1.** `submit` lives in `web/src/item/editSave.ts`, its test in `web/src/item/editSave.test.ts`, not in `edit.tsx`. Reason: 2 and 3 can run while `edit.tsx` stays with 4. Only `edit.tsx` imports it, so it stays in same lazy part.
- **D2.** Message place while an editor is open, see task 4. Reason: foreman, card must not jump.

Made after the plan, in `web/src/ui/`. D3, D4: see design "Popup changes". D5, D6: recorded only here.

- **D3.** `Dialog.tsx`: `useModal` moves focus on open only when nothing inside the dialog has it. Reason: phone menus lost focus to the sheet's Close button, no pick by keyboard. Allowed by: coordinator, after task 4.
- **D4.** `Menu.tsx`, `ui.css`: optional `head` line in the panel. `onScreen.ts`: `useOnScreen` keeps the popup's side while the popup itself grows. Note stands on the panel side away from the value, no option moves. Replaces the overlay box for choice editors in task 4 step 6. Reason: QA run 1 finding F1. Allowed by: foreman ruling.
- **D5.** `onScreen.ts`: `usePopup` focuses with `preventScroll`, then itself scrolls the menu list (or the popup, when it has no such list) down until the focused item is in view. Reason: focus scroll moved the dialog body while the dialog opened. Allowed by: foreman, look point N1.
- **D6.** `onScreen.ts`: `useOnScreen` keeps a popup inside the panel's sides in a dialog, inside the window elsewhere. Reason: a Details menu ran past the item dialog's right edge at 1280 and 640 px. Allowed by: foreman, look point N2. Commit 1b612289.

## All tasks

### Rules

- Read first: requirements, design, this section, STANDARDS block of your dispatch. Then code your task names.
- Build only what task says. Unclear, or code contradicts design -> `orca orchestration ask`, never guess.
- Write only files in Files. Compiler or a failing test names another file -> ask first.
- Must not touch: `crates/`, `web/src/api/`, `web/src/shell/`, `web/src/system/`, `web/src/item/Header.tsx`, `web/src/board/`, `web/src/ui/`, `web/package.json`. Superseded after the plan for `web/src/ui/Dialog.tsx`, `Menu.tsx`, `onScreen.ts`, `ui.css` and their tests `ui.test.tsx`, `onScreen.test.ts`, only for D3 to D6.
- No second copy of a rule, option list or message: import from `web/src/form/`, `web/src/assign/`, `web/src/text/`.
- Never import from `form/FormPage.tsx`, `form/MainPanel.tsx` or `form/SidePanels.tsx` in `web/src/item/`. Never import `editSave.ts` or `edit.tsx` statically from `Details.tsx`, only `import type` and `import()`.
- Colours and spacing from tokens only. No UI text that exposes internal switch state.
- Only tests the task names. None on wall clock, sleep or fixed timeout. Edit an expectation only when a rule of the task changes it.
- Browser tests: read boxes inside `expect.poll` or `toPass`. Run each new test once with `--repeat-each=20`.
- Find code by symbol name, line numbers move.
- Never call real `orca` (except `orca orchestration` mail), `claude`, `agy`, `opencode`, `pernix`. Never touch installed `pernixd`, its login service or data dir. Never `gh auth`. Loopback only. Headless only.
- Committed text: no real user name, home path, private repo name, token-shaped text.
- Quoted heredocs only (`<<'EOF'`). Small plain commits, no co-author line, add files by name. No push, PR, rebase, tag, CI rerun. Take in `origin/main` by merge only, when coordinator asks.
- Scratch: one dir from `mktemp -d`. Delete at end with `rm -rf` on its literal printed path, own command.
- Verifier: claude-opus-5-5, medium. All findings in one round.

### Web gates

Node 22.18.0. Once per shell:

```sh
export pnpm_config_store_dir=<scratch>/pnpm-store
export pnpm_config_cache_dir=<scratch>/pnpm-cache
export pnpm_config_verify_deps_before_run=false
```

pnpm 12.18.0 through its `bin/pnpm.mjs` with node (corepack shim broken), wrapper only in scratch. `pnpm store path` must print scratch. `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

Load: heavy commands as `caffeinate -i -s nice -n 15 timeout 1800 <command>`, one at a time, at most 4 jobs. `pmset -g batt` per run: below 30 % -> ask. Free disk below 8 GiB -> ask.

In `web/`, one command each:

1. `pnpm install --frozen-lockfile`
2. `pnpm run typecheck`
3. `pnpm run lint`
4. `pnpm exec vitest run --maxWorkers=2`
5. Build, tasks 1 to 4: `pnpm exec vite build`, `node scripts/check-dist.mjs`, `node scripts/check-size.mjs`, `node scripts/compress.mjs`. Task 5: `pnpm run build`.
6. `pnpm run e2e:install` once, then `pnpm run e2e <spec names of the task> --workers=2`. It tests `web/dist`: build first, also after each change. Never a build and a suite at once in one checkout.

Size check may exit 1 in tasks 1 to 4. Put its error lines, `entry` line and lines of `FormPage.tsx`, `ItemPage.tsx`, `edit.tsx` into `worker_done`. New entry module -> ask. Never raise a recorded number or add an `ENTRY_PRELOADS` name without coordinator's yes. Never trim a feature for size.

No Rust change, no local Rust suite: CI runs it.

### Before the PR (coordinator)

1. Foreman's yes on size (above).
2. Merge `origin/main` in, web gates once with whole e2e suite (`pnpm run e2e --workers=2`).
3. Attach screenshots of 5 to item before verdict.
4. PR body: what changed for human, size table before and after, D1 to D6, unverified: no real screen reader, no real phone.

### Requirements to tasks

| Task | Criteria |
| --- | --- |
| 1 | Constraints: size, reuse. First slice of 1.1, 1.3 (Priority) |
| 2 | 1.6, 2.1 (one send), 5.1-5.3 (texts), 5.5, 5.6 (stop), 5.7 |
| 3 | 1.9, 3.1-3.6, 4.1, 4.2, 6.2 (row, 44 px) |
| 4 | 1.1-1.8, 2.1-2.3, 3.5 (offline while open), 4.3-4.6, 5.1-5.8, 6.1-6.3 |
| 5 | G3, 6.1-6.4 in browser, Constraints: screenshots |

## Tasks

- [x] 1 Lazy split, form code moves, size report
  - Files: web/src/form/note.ts, web/src/form/options.ts, web/src/form/Skips.tsx, web/src/form/skips.css, web/src/form/form.css, web/src/form/FormPage.tsx, web/src/form/MainPanel.tsx, web/src/form/SidePanels.tsx, web/src/item/edit.tsx, web/src/item/edit.css, web/src/item/editSave.ts, web/src/item/Details.tsx, web/src/item/item.test.tsx, web/e2e/fake/server.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Purpose: real module graph of the feature, so entry growth is measured before the rest is built (design "Code reuse", "Lazy part", "Size", Q1).
  - Steps:
    1. Build unchanged tree first, keep `check-size.mjs` output and the entry's preload names as "before".
    2. Pure moves, Edit page looks and acts the same: `noteFor` -> `form/note.ts`. `TYPES`, `PRIORITY_OPTIONS`, `CATEGORY_OPTIONS` and size option list -> `form/options.ts`. Skips fieldset plus Reason field of `SidePanels` -> `form/Skips.tsx`, its rules (`.px-form__checks`, `.px-form__checkrow`, what else only it uses) -> `form/skips.css`. A rule others use too stays reachable for both.
    3. `item/editSave.ts`: export types `Key`, `Msg` and `submit({ field, draft, base, noted, view, keys, fresh })` with result `{ view, msg, locked }` as in design. `field` is `Key | "needsQa"`. `noted` = note for this field was already shown. Body for now: `fresh(true)`, then Edit page's `save()`. Task 2 adds the rules.
    4. `item/edit.tsx`: `Editor` with design's props, first version of all six fields: `Menu` for Type, Category, Priority, Size; `Popover` with `form/Skips` or `MatrixPickers` plus Cancel and Save; `BottomSheet` on phone. It must import everything the final part needs (options, note, errors, text, Skips, Pickers), else the measurement lies. Task 4 finishes it.
    5. `item/Details.tsx`: `part("Editor", () => import("./edit"))` as `approvals` does. Wire only Priority row: button, click opens, pick saves, `set(view)`. Fix the one row expectation in `item.test.tsx`.
    6. `e2e/fake/server.ts`: default handler stores `edit-type` (with size), `edit-priority`, `edit-size`, `edit-category`, `set-skips` through its `save`. Today they answer 200 with an unchanged item. `form-edit.spec.ts` must stay green unedited.
    7. `size-limits.mjs`: add pair `src/item/Details.tsx > src/item/edit.tsx` and a `SIZES` line for `src/item/edit.tsx`. Nothing else.
  - Gate: e2e specs `form-edit form-create form-lazy approvals item`.
  - Acceptance: existing form tests green without edits. `worker_done` holds size report: base commit, entry bytes before and after, slack left, each new `ENTRY_PRELOADS` name (js and css), new entry modules (expected none), `FormPage.tsx`, `ItemPage.tsx`, `edit.tsx` before and after. Size check failing only on new preload names is expected here.

- [x] 2 Save rules of an edited field
  - Deps: 1
  - Files: web/src/item/editSave.ts, web/src/item/editSave.test.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: `submit` follows design "Submit" flowchart exactly (R1.6, R5.1-R5.3, R5.5-R5.7). No UI.
  - Steps, in this order:
    1. Field equals `base` -> return at once, no request. Field groups: Agent = agent, model, effort. Skips = set compare, order ignored, reason alone is no change. Type = type plus size.
    2. `latest = await fresh(true)`. Null -> `SAVE_FAILED`, nothing sent.
    3. Field in `locksOf(latest)` -> `locked` = `lockedIn(latest.status, latest.outcome)`, nothing sent. Agent: any of its three keys.
    4. Field in `latest` differs from `base` and from pick, and `noted` is false -> `msg` note from `noteFor`, nothing sent. Agent: note of first changed key.
    5. `save(view.id, draft, latest, keys, base)`. Return its view.
    6. Map outcome: network or 5xx -> error `SAVE_FAILED`. Error on a key of this field -> `errors.fields` text. No field -> `errors.banner` text. `errors.locked` in this field -> `locked` with that text. Something saved and something not -> error text also holds `savedText`. Plan left without error counts as `SAVE_FAILED`.
  - Texts from `form/text.ts` and `form/errors.ts` only. Caller keeps one `Keys` per item, so a retry of the same body reuses its key. Do not make a `Keys` here.
  - Tests, one each in `editSave.test.ts`, mocking `client/routes` as `form/submit.test.ts` does: equal sends nothing; remote change stops once, then `noted` sends; other field's remote change is kept and not sent; lock stops; part of Agent and model saved gives both texts; retry after network failure reuses key.
  - Gate: no build, no e2e. Steps 1 to 4 of Web gates.
  - Acceptance: six tests green, signature of task 1 unchanged.

- [x] 3 Details rows at rest: value buttons, locks, look
  - Deps: 1
  - Files: web/src/item/Details.tsx, web/src/item/item.css, web/src/item/item.test.tsx, web/src/item/approvals.test.tsx, web/src/item/details-edit.test.tsx
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: every row shows whether it can be edited, and why not (R1.9, R3, R4.1, R4.2, D5; design "Row states", "Value button", "Lock line").
  - Steps:
    1. `fieldState(v, key)` in design's order: plain, locked, editable. Spike and Task checks before locks. It also takes learned locks (`Map` of key to reason), empty until task 4 fills it.
    2. Value button for Type, Category, Priority, Size, Agent and model, Skips. Attributes per design. Click opens task 1's `Editor` for that row, one `open` state for the card. Offline: `disabled` with `title={RECONNECT}`.
    3. Lock line once per different reason under the `<dl>`, names in row order, `aria-hidden`; each locked value holds the reason as `px-sr-only` text. QA joins it, radio stays when not locked.
    4. Phone shows Agent and model row. Repo, Branch, Created stay hidden there.
    5. Look: chevron, hover background, focus ring, wrapped text without ellipsis, 44 px high on phone. Value text stays on same left edge as plain values.
    6. Early look check: build, take headless screenshots against `web/e2e/fake` of the card at 1280 px (item page) and in 200 px column (board item dialog at 640 px window), light and dark. Judge: does card read as list of values, or as a form? Form -> chevron shows only on hover, on focus and on touch (`@media (hover: none)`), space for it stays reserved so nothing moves. Say in `worker_done` which one you chose and why, with paths of pictures. Keep pictures outside the repo and do not delete them: coordinator sends them to foreman.
  - Tests in `details-edit.test.tsx`: row state per type, lock, terminal, other login, offline; lock line groups fields by reason; Spike skips have no reason. Update markup expectations in `item.test.tsx` and QA lock case in `approvals.test.tsx`.
  - Gate: e2e specs `item approvals nav board popup`.
  - Acceptance: plain and locked values are no controls. Assignee, Project link, Repo, Branch, Created, Report, Accepted unchanged. No sideways scroll in 200 px column.

- [x] 4 Editors complete, errors, notes, focus
  - Deps: 2, 3
  - Files: web/src/item/edit.tsx, web/src/item/edit.css, web/src/item/editSave.ts, web/src/item/Details.tsx, web/src/item/approvals.test.tsx
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Purpose: all six editors and QA work end to end (R1, R2, R4.3-R4.6, R5, R6.1-R6.3; design "Lazy part", "Submit", "QA row", "Error handling").
  - Steps:
    1. Choice editors: current value checked, pick closes and saves. Type without valid size (`retype`): same menu then shows group "Choose a size.", pick sends both in one `edit-type`. `Menu` calls `onClose` after every pick: ignore that one call.
    2. Save editors: 320 px or window minus edges, Cancel and Save, stay open while busy and after a refusal, picks kept. Helpers and list notices of Agent as `Who` in `SidePanels.tsx`, starting from item's own agent. Reason shows once skip set differs. A `Select` menu inside the popover is not clipped (design "Lazy part" on `overflow`).
    3. Phone: `BottomSheet`, touch sizes.
    4. `Details`: `open`, `busy`, `msgs` per field, learned locks, one `Keys` per item, all dropped when item id changes. Clicking another value closes first editor and opens second with one click. Part does not load -> error banner with Retry as Approvals.
    5. Busy stays visible for as long as the save runs, also after the menu closed and however long it takes: visible sign at the value (not only `aria-busy`), Save button busy in save editors. Focus stays, no second send. No timer ends it.
    6. No jump (foreman): a note or error that appears while an editor is open must not move the value button, the open menu's items or any other row. Show it inside the open popup layer: above the buttons in a save editor, for a choice editor in a box that overlays instead of taking row space. After the editor closed it stands under the value in its row. `role="alert"` for error, `role="status"` for note, value button points to it with `aria-describedby`.
    7. SSE view change while open: field differs from `base` -> note, editor stays. Field locked -> close unsent, join lock line, focus on that row's `<dd tabindex="-1">` if focus was in editor. Other field changed -> nothing.
    8. Going offline while open: editor stays, picks and Save do nothing, `RECONNECT` shown.
    9. QA: `declare-qa` through `submit` with `needsQa`. Refusal shows in Radio's `helper` with `invalid`, no toast. Spike Accept keeps `approvals.save`. Update QA cases in `approvals.test.tsx`.
    10. Reopen or successful save clears old error and note of that field.
  - `editSave.ts` only if wiring shows a fault in it. Say so in `worker_done`.
  - Gate: e2e specs `item approvals nav board popup form-edit`.
  - Acceptance: checked by hand, headless, against `web/e2e/fake` on item page, in dialog at 640 px and on phone (393 px): each of six fields saved once, one refusal, one held save (`fake.hold`), one remote change. Say per case what you saw.

- [x] 5 Browser tests, screenshots, docs
  - Deps: 4
  - Files: web/e2e/details-edit.spec.ts, docs/architecture/assignee-ui.md, web/scripts/size-limits.mjs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: prove the feature in a browser and give the human pictures (G3, R4.4, R4.5, R6).
  - Steps:
    1. `details-edit.spec.ts`, only these cases. Helpers and fake use as in `approvals.spec.ts`, axe as in `axe.spec.ts`:
       - Priority by mouse, then by keyboard: saved once, focus back on value.
       - Escape in board item dialog closes editor, keeps dialog and old value.
       - Open Priority, click Category: first closes unsent, second opens.
       - Agent popover in dialog at 640 px window: `Select` menu fully visible and usable, no sideways scroll.
       - Refused edit through `fake.onCommand`: error at field, old value shown. While Priority menu is open, remote edit (`fake.setItem` plus `fake.emit`): note shows, menu stays, other rows keep their `boundingBox`.
       - Phone: Skips sheet saves with Reason.
       - axe with one menu and one save editor open, light and dark.
    2. Product fault found -> do not change product code or weaken the test, send it to coordinator with steps.
    3. Screenshots, headless, from the fake server, card at rest and with an open editor: item page 1280 px, board dialog at 1280 px and 640 px, phone 393 px, each light and dark. Outside the repo, paths in `worker_done`, do not delete them.
    4. `docs/architecture/assignee-ui.md`: one table row for in-place Details editing (`item/Details.tsx`, `item/edit.tsx`, `item/editSave.ts`, shared `form/` files).
    5. `size-limits.mjs`: set recorded size of `src/item/edit.tsx` to the final build. Other lines only as coordinator's size decision says, in its exact numbers.
  - Gate: whole e2e suite once, `pnpm run e2e --workers=2`. `pnpm run build` exits 0. Size decision still open -> build may fail on those named lines only, say so.
  - Acceptance: all cases green, also with `--repeat-each=20`. Pictures show no cut text or control.

## Changelog

- 2026-12-24: first draft.
- 2026-12-24: code review round 4: deviations D3 to D6 recorded, `web/src/ui/` rule superseded for their files, PR body lists D1 to D6. Tasks unchanged.
- 2026-12-24: code review round 5: D5 names the scroll into view `usePopup` does itself. Tasks unchanged.
