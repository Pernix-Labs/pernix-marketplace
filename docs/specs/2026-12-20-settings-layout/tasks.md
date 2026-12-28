---
status: approved
createdAt: 2026-12-20T12:50:34Z
updatedAt: 2026-12-28T13:18:41Z
approvedAt: 2026-12-20T20:14:23Z
completedAt: 2026-12-21T01:43:40Z
---

# Tasks: Settings page, one column with headings at the left

**Spec ID:** 2026-12-20-settings-layout
**Requirements:** [requirements.md](./requirements.md) (approved, R1-R8)
**Design:** [design.md](./design.md) (approved)
**Item:** it_16051212eb

## DAG shape

```
1 ──> 2 ──> 3 ──> 5
       └──> 4 ──> 5
```

- Live workers <= 2.
- Only 3 and 4 run at the same time. They share no file.
- 1, 2, 5 run in the spec checkout. 3 and 4 run in own child worktrees based on the spec branch, merged back on done.
- Build starts after it_41b769506c is merged into `main`.
- One PR for the whole spec. No release, version bump or tag.

Owners of files that several tasks want:

| File | Written by |
| --- | --- |
| `web/src/system/SettingsPage.tsx` | 1, then 2, then 3. Never 4 |
| `web/src/system/settings.css` | 1, then 2, then 3, then 5. Never 4 |
| `web/src/system/network.css` (D1) | 4, then 5 |
| `web/src/system/system.css`, `web/scripts/size-limits.mjs`, `docs/architecture/*` | 5 only |
| `web/e2e/settings.spec.ts` | 1, then 2, then 5 |
| `web/e2e/a11y.spec.ts` | 1, then 4 |
| `web/e2e/axe.spec.ts` | 2, then 4 |
| `web/src/system/Row.tsx`, `web/e2e/fake/server.ts` | 1 only |

Design was read at `3ba90fc2`, the branch of it_41b769506c before its merge. This plan was checked again at the merge, `9e6fafde`. Find code by symbol name. Line numbers move.

### Deviations from design.md

Reviewer: not findings.

- **D1.** Styles only the Network group uses go into new `web/src/system/network.css`, not `settings.css`. Reason: 3 and 4 can run at the same time. Same lazy part, same `.px-set` scope.

## All tasks

### Rules

- Read first: requirements and design sections the task names, this section, STANDARDS block of your dispatch.
- Item attachments `direction-B.png` (picture) and `report.md`: `pernix item download it_16051212eb <name> -o <path in your scratch dir>`. Item wins over report, requirements table "T1 to T20" wins over report texts.
- Build only what the task says. Task unclear, or code contradicts task or design -> `orca orchestration ask`, never guess.
- Write only files in Files. Compiler or a failing test names another file -> ask first.
- Must not touch, all tasks: `crates/`, `web/src/api/`, `web/src/ui/tokens.css`, look of `/system` and of the item page, foreman button (icon, name, behaviour), `web/package.json`.
- New style rules start with `.px-set`. Colours from tokens only.
- Verifier: claude-opus-5-5, medium. Runs typecheck itself, gives all findings in one round. A task that fails review twice goes to claude-opus-5-5, medium.
- Only tests the task names. None may depend on wall clock, sleep or fixed timeout. Order of answers: promises the test resolves, `fake.hold` in e2e. Each edited expectation follows from a rule in the task, never to hide a failure.
- Browser tests: no one-shot `boundingBox` or scroll read right after a click or layout change, it is flaky: read inside `expect.poll` or `toPass`. Run each new or changed test once with `--repeat-each=40` before `worker_done`: `pnpm run e2e <spec name> -g "<test name>" --repeat-each=40`.
- Unit tests here call a component as a function with mocked hooks. Their `find` helpers walk `children` only: parts now sit in props such as `control` and `actions`, so let the helper walk those too. A mocked `useRef` must keep its object between renders, else the `busy` guard of `useSave` is lost.
- Never call real `orca` (except `orca orchestration` mail to your coordinator), `claude`, `agy`, `opencode`. Real `pernix` only for `item download`. Never touch installed `pernixd`, its login service or data. Never `gh auth`. Listeners on loopback only.
- Committed text holds no real user name, home path, private repo name or token-shaped text. Example addresses: 192.0.2.10, 2001:db8::10.
- Headless only: no desktop, browser extension or permission dialog.
- Quoted heredocs only (`<<'EOF'`). Commit on your branch, small plain messages, no co-author line. Add files by name, never `git add -A`. No push, PR, rebase, tag, CI rerun.
- No new dependency.
- Scratch: one dir from `mktemp -d`. Delete at the end with `rm -rf` on its literal printed absolute path, in its own command.
- Every long command as `caffeinate -i -s timeout 1800 <command>`. Record `pmset -g batt` per run: below 30 % -> ask. Free disk below 8 GiB -> ask.

### Web gates

Setup, once per shell, node 22.18.0:

```sh
export pnpm_config_store_dir=<your scratch dir>/pnpm-store
export pnpm_config_cache_dir=<your scratch dir>/pnpm-cache
export pnpm_config_verify_deps_before_run=false
```

Run pnpm 12.18.0 through its `bin/pnpm.mjs` with node (corepack shim is broken). A wrapper script for it lives only in your scratch dir. `pnpm store path` must print your scratch dir before install. Compare `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`, each line as its own command:

1. `pnpm install --frozen-lockfile`
2. `pnpm run typecheck`
3. `pnpm run lint`
4. `pnpm test`
5. Build, tasks 1 to 4: four commands, because `pnpm run build` stops at the size check:
   - `pnpm exec vite build`
   - `node scripts/check-dist.mjs`
   - `node scripts/check-size.mjs`
   - `node scripts/compress.mjs`
6. Build, task 5: `pnpm run build`.
7. `pnpm run e2e:install` once, then `pnpm run e2e` (whole suite, desktop and mobile). While working: `pnpm run e2e <spec names>`, for example `pnpm run e2e settings limit`. It tests `web/dist`: build first, also after each change.

**Two workers on one machine.** No port clash: each test starts its own fake server on `127.0.0.1` port 0, there is no shared web server. Never set a fixed port. Shared per checkout are `web/dist`, `web/test-results` and `web/.cache`: never run two suites, or a build and a suite, in one checkout. 3 and 4 have own worktrees. While both are live run e2e with `--workers=4` (`pnpm run e2e --workers=4`). A spec you did not touch fails: run that spec alone once, report both results.

**Size check in tasks 1 to 4** may exit 1. Not a failed gate when its only errors are:

- `src/system/SystemPage.tsx`, measured up to 21000 B
- `src/system/RoleDefaults.tsx`, measured up to 16500 B
- new `import()` pair `src/system/Network.tsx > src/item/ConfirmDialog.tsx`

Above those numbers, entry over its limit (recorded + `SLACK`), new entry module, new preload name, any other error -> ask coordinator with numbers. Put error lines, `entry` line and lines of changed parts into `worker_done`. Never edit `size-limits.mjs` before task 5, never trim a feature.

No Rust changes, so no Rust gates. Run against a real pernixd (`e2e:daemon`) is the CI job `embed`.

### Before the PR (coordinator)

All tasks merged back: web gates once on the spec branch, with `pnpm run build`. PR text carries:

1. What changed for the human: layout, saving, dialog "Use default", question before Remove.
2. Pictures of task 5, attached to the item. They come from the fake server.
3. Size table of design "Size": every row, before and after, old and new recorded numbers of `SystemPage.tsx` and `RoleDefaults.tsx`.
4. D1, and whether own edge rules were left out (it_873baf3032).
5. Unverified: no real screen reader, no real phone, real pernixd only through CI.

### Requirements to tasks

| Task | Criteria |
| --- | --- |
| 1 | 1.2-1.5 (page, groups, texts T1, T2, T5), 2.1, 2.3-2.5, 3.2-3.10 (numbers), 4.1, 4.2, 4.4-4.9 (limit, cards), 7.1-7.3, 7.5-7.7 (numbers), 8.3 (field, checkbox), 8.4 |
| 2 | 1.1 (Items), 2.2, 2.3-2.5, 3.1, 3.6, 3.8-3.13 (switches), 4.1, 4.2, 4.4 (switches), 7.2, 7.5, 7.6, 8.2, 8.3 (switch) |
| 3 | 1.1 (agents), 4.1-4.3, 5.1-5.8, 7.2, 7.5, 8.5 (item page) |
| 4 | 1.1 (network), 4.1, 4.2, 4.4 (network), 6.1-6.7, 7.2-7.5 |
| 5 | 1.1, 1.2, 1.3 (against the picture), 8.1, 8.2, 8.4, 8.5, 8.6, Constraints: docs |

## Tasks

- [x] 1 Base check, page frame, rows, the two numbers
  - Files: web/src/system/Row.tsx, web/src/system/save.ts, web/src/system/settings.css, web/src/system/SettingsPage.tsx, web/src/system/NumberSetting.tsx, web/src/system/Limit.tsx, web/src/system/Limit.test.tsx, web/src/system/CardsPerColumn.tsx, web/src/system/CardsPerColumn.test.tsx, web/src/client/assign.ts, web/src/client/settings.ts, web/e2e/fake/server.ts, web/e2e/settings.spec.ts, web/e2e/limit.spec.ts, web/e2e/system.spec.ts, web/e2e/a11y.spec.ts, web/e2e/nested.spec.ts, web/e2e/board.spec.ts, web/e2e/nav.spec.ts
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Why this model: judges whether merged code still fits the docs, and builds the parts 2, 3 and 4 rest on.
  - Purpose: new page with Items and Board in final form. The other settings keep today's cards below them until their task, and keep working. Read requirements "Facts", 1 to 4, 7, 8, design "Components and interfaces" up to "Number row", "Title row and connection", "Layout", "Markup and names", "Focus", "Colours", "Error handling".
  - Steps:
    1. **Base, before any code.**
       - `git fetch origin`. `git log origin/main --grep=it_41b769506c --oneline` must show its merge, else stop and ask. Branch lacks `origin/main` (`git merge-base --is-ancestor origin/main HEAD` fails) -> `git merge origin/main`. Conflict -> stop and ask.
       - Compare the merged code with what the design was read from, the branch before the merge: `git diff 3ba90fc2 HEAD -- web/src/system web/src/assign web/src/item web/src/ui web/src/client web/src/live.ts web/src/board/Card.tsx web/src/board/glyphs.tsx web/src/text web/src/form/lazy.tsx web/scripts web/e2e docs/architecture/assignee-ui.md docs/architecture/listen-addresses.md`. Commit not there -> check each fact by symbol name.
       - Check again: F1 to F36, design tables "Code reuse", "Files", "Unit tests", "Integration tests", and that only the named classes of `system.css` lose their user.
       - Expected, no question: moved line numbers, Messages section in Needs you with its e2e and size lines, image dialog with its e2e and size line, tooltip texts in `Card.tsx`, colour of approved doc marks in `atoms.css` with its axe test, `id` in `ForemanCard.tsx`, new rows and wording in both architecture docs. Cards per column: new body type `SetCardsPerColumn` with optional `quote` (foreman only, the page never sends it), optional `history` in the answer. Auto Merge and Auto Approve bodies are unchanged. Any other difference that touches a fact, rule, text, name or file of the docs -> one `orca orchestration ask` with all of them, wait for the answer.
       - it_873baf3032 merged (`git log origin/main --grep=it_873baf3032 --oneline`)? Then compute contrast of the token that field edge, switched-off switch and unticked checkbox now use, against `--canvas` and `--surface`, light and dark. All at least 3 -> leave out own edge rules: only the `.px-field__box` and `.px-check__box` edge rule of step 6 here, and the switch-off colour in task 2. Say the result and the numbers in `worker_done`.
       - Size before: build this state with the gate commands, save the whole output of `check-size.mjs` in a second dir from `mktemp -d`. Name its path in `worker_done`, do not delete it: task 5 needs it.
    2. `Row.tsx`: `Group`, `Row`, `Line` with the props, `Group.focus` and the R7.3 guard of the design. All of it now, also what only later tasks use (`side`, `busy`, `tone`, `actions`, `focus`): 2 to 4 may not edit this file. `Row` holds the mark, the polite region and the slot under the row.
    3. `save.ts`: `useSave` exactly as design "`useSave`", steps 1 to 6, `SAVED_MS = 4000` as the only timer. Exports for 2: `Phase`, `useSave`, and one function that builds the text of `failed` from `why`, `kind` and the "still" sentence.
    4. `client/assign.ts` `limit()` -> `GET /api/limit`. `client/settings.ts` `cardsPerColumn()` -> `GET /api/settings/cards-per-column`. `fake/server.ts`: answer that second GET with the current value, refusals and drops as for its PUT.
    5. `NumberSetting`, `Limit`, `CardsPerColumn` on `Row` and `useSave`: state diagram and state table of design "Number row". Dialog, toast, "Set" button, "Change the value to save" go. Limit: `onSet` override plus fourth value of `usePoll`. Cards: override `{ n, seq: live.boardReads() }`, dropped when `boardSeq > seq`. Texts T2, T5, T17, T19, T20. Names "Save in-progress limit", "Cancel …", "Try again …", "Retry …", same for cards per column.
    6. `settings.css`: layout table, breakpoints, group, row, line, number field, mark, title row, focus outline, placeholder colour, edge rule for `.px-field__box` and `.px-check__box`, `min-height: 44px` of `.px-check` on the phone. Role rows, switch and network styles belong to later tasks.
    7. `SettingsPage.tsx`: root class `px-set`, title row with foreman button (props unchanged) and "Reconnect to save." once, no banner. `Group` Items with the limit row, `Group` Board with cards per column. Then, as direct children of the column and unchanged inside: `AutoMergeDefault`, `AutoApproveDefault`, `Roles`, `Network`. Limit loading, load error, refresh error as design "Number row".
  - Tests:
    1. `Limit.test.tsx`: first two stay, "Set limit" becomes Save. Third removed.
    2. `CardsPerColumn.test.tsx`: both "F1 case" tests and "before the board loads" stay. Case 1 extended: a board read older than the save does not bring the old value back. Refusal test without dialog. "a successful save moves focus to the heading" and "the confirm dialog counts the cards" removed.
    3. `limit.spec.ts`: range test stays with new names. "D10" becomes: typing sends nothing, Enter sends one PUT, second Enter during `fake.hold("/api/limit")` sends none, "Saved", focus in the field. "a dropped reply retries once with the same key" stays. Both refusals show in the row. "read-only" keeps the typed number and shows "Reconnect to save." once.
    4. `settings.spec.ts`: both "cards per column" tests without dialog and toast. "Retry pressed again during a slow read" looks for "Can't load the in-progress limit.". Both "F8" tests: region names of this task.
    5. `system.spec.ts`: "in-progress limit card absent without inProgress" (wait for the Cards per column field, not for a switch, so task 2 need not edit it), "F5: a Settings read failure after a good read", "R7.5: the limit card shows each read's count and limit".
    6. `a11y.spec.ts`: `/settings` view with card selector `.px-set .px-field__box`. Helpers `limitCard`, `limitTo` follow the new row. Tab test: Tab from the field reaches Cancel, then Save. Polite text "In-progress limit: Saved" once. Refusal is an alert in the row. Focus after a save is in the field. Limit parts of "chunk failure" and "focus returns to the trigger" removed: no dialog any more, the Needs you parts stay. `system/settings.css` joins the list of files with colour tokens only.
    7. `nested.spec.ts` "System log in dialog and Settings limit dialog": checks the page with a changed number, no dialog. `board.spec.ts` `setCardsElsewhere`: Save in the row, "Saved" instead of the toast. `nav.spec.ts` "F7: an unchanged limit says why Set limit is disabled" removed.
  - Gate: web gates.
  - Must not touch: `AutoMergeDefault.tsx`, `RoleDefaults.tsx`, `Network.tsx`, `system.css`, `poll.ts`, `model.ts`.
  - Acceptance: gates green. `/settings` shows Items and Board as in the picture at 1440 and 390 px, every other setting still works. `worker_done`: result of step 1 with differences, edge rule yes or no, path of the size output.

- [x] 2 The two switches
  - Deps: 1
  - Files: web/src/system/AutoMergeDefault.tsx, web/src/system/AutoMergeDefault.test.tsx, web/src/system/SettingsPage.tsx, web/src/system/settings.css, web/src/system/save.ts, web/src/ui/Toggle.tsx, web/e2e/settings.spec.ts, web/e2e/axe.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: Auto Approve and Auto Merge as rows of Items, saved at once, following changes made elsewhere. Read requirements 2, 3, 4, 7, texts T3, T4, T19, T20, design "`useSave`", "Switch row" with both tables, "Markup and names", "Colours".
  - Steps:
    1. `Toggle.tsx`: its `<button role="switch">` becomes exported `Switch`, `Toggle` renders `Switch`. Markup the same, `controls.test.tsx` unchanged and green.
    2. `AutoMergeDefault.tsx`: one switch row on `Row` and `useSave`. State `view`, `old`, `failed`, `last`, phase as in the design. Copy its `read` and `ended` rule exactly: that is R3.11 to R3.13. Exports `AutoMergeDefault`, `AutoApproveDefault` keep their names, props become `mobile` and `tick`. `explain`, `approveExplain`, `changedText`, `SET_FAILED`, `APPROVE_SET_FAILED`, `Radio`, toasts go. `OLD_DAEMON`, `APPROVE_OLD_DAEMON` stay.
    3. 404 on read or write: old-daemon text alone, no switch, no Try again. First read failed while connected: "Can't load Auto Merge." or "Can't load Auto Approve." with Retry. Later failed read: nothing.
    4. Switch: name from the row's name, description from the help text, visible On or Off `aria-hidden`. While saving a press does nothing, colours stay. "Try again" puts focus on the switch.
    5. `SettingsPage.tsx`: order in Items is limit, Auto Approve, Auto Merge, with `tick={got}`. `now` goes. Nothing else there.
    6. `settings.css`: word beside the switch, off colour (leave out when task 1 says so, coordinator tells you), disabled colour, focus outline, `.px-toggle::before` with `inset: -10px 0` on the phone.
    7. `save.ts`: edit only when a switch needs it, and say why in `worker_done`. Number tests stay unchanged.
  - Tests:
    1. `AutoMergeDefault.test.tsx`: one `test.each` over both switches replaces the two blocks: one PUT and "Saved", refusal keeps the value, 404. Lost reply, three cases: new value stored, old value stored, read fails. One test for R3.11 to R3.13: a read that began before the save answers after it and changes nothing, the next tick's read does.
    2. `settings.spec.ts`: helpers `card` and `radio` become switch helpers. Tests "card: set On", "item set to Use default", "refusal", "failure", "older daemon", "approve card": switch instead of radios, text in the row instead of toasts, "Auto Merge is still off." after a failure. "F8" tests: groups Items and Board instead of old card names.
    3. `axe.spec.ts`: "Settings Auto Merge default card" and "Settings Auto Approve default card" removed, the `/settings` page scan covers them.
  - Gate: web gates.
  - Must not touch: `Row.tsx`, `NumberSetting.tsx`, `RoleDefaults.tsx`, `Network.tsx`, `toggle.css`, network scan in `axe.spec.ts`.
  - Acceptance: gates green. No `Radio` import left in `AutoMergeDefault.tsx`. With two pages open, a switch changed on one shows on the other after its next refresh, without "Saved" and without moving focus.

- [x] 3 Default agents and their dialog
  - Deps: 2
  - Files: web/src/system/RoleDefaults.tsx, web/src/system/RoleDefaults.test.tsx, web/src/system/SettingsPage.tsx, web/src/system/settings.css, web/src/assign/RoleRows.tsx, web/src/item/ConfirmDialog.tsx, web/src/board/Card.tsx, web/e2e/role-agents.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: agents group in final form, "Clear" becomes "Use default" in the dialog. Item page looks and works as before. Read requirements 4, 5, 7, texts T6 to T9, T20, design "Agents group", "`AgentDialog`", role lines of "Layout", "Markup and names", "Focus".
  - Steps:
    1. `ConfirmDialog.tsx`: optional prop `also?: { label: string; onClick(): void }`, ghost button, first in the footer, off while busy or not connected. Nothing changes without the prop.
    2. `RoleRows.tsx`: move the dialog and the logic of `confirm` (unchanged sends, saved entry going back as a clear, `tried`) into exported `AgentDialog` in the same file, props as in the design. `RoleRows` renders `AgentDialog`. Its list, texts, classes and "Clear" stay.
    3. `Card.tsx`: `export` in front of `logoFor`. Nothing else.
    4. `SettingsPage.tsx`, frame `Agents` replaces `Roles`: loading state and failed code load as in the design. Hand `Group`, `Line` and the grey rows to `RoleDefaults` **as props**. Never import `Row.tsx` in `RoleDefaults.tsx`: that adds a preload name to the entry.
    5. `RoleDefaults.tsx`: own row list with `data-role`, columns, source, "Default: …", count of T6 and T7 (left out when 0, "1 of 5 is", else "n of 5 are"), `rowsOf` with `fallback`. "Applies to" in `side`. Reads, partial banner, no-repo sentence and success toasts as today. `save` returns `true` or the reason. Closing the dialog sets `focus` to `[data-role="…"] button`.
    6. `settings.css`: role rows at all widths, bar of an own value, long "Use default" text wraps.
  - Tests:
    1. `RoleDefaults.test.tsx`: same two tests, `save` taken from `AgentDialog` after pressing Change.
    2. `role-agents.spec.ts`: "Settings: all of Pernix, then a project …": new row texts, "Use default" instead of Clear, same three bodies sent, focus on Change after it. "a failed save that …": in the Settings part the reason is in the dialog, the item part is unchanged. "phone: the message of one save …" and "every model can be reached …": locators only. Tests whose name starts with "item:" stay byte for byte: they prove R8.5.
  - Gate: web gates.
  - Must not touch: `Row.tsx`, `save.ts`, `Network.tsx`, `network.css`, `a11y.spec.ts`, `axe.spec.ts` (its "role agent dialog" scan must pass unchanged), `item/RoleAgents.tsx`, `assign/roles.css`, `assign/Pickers.tsx`.
  - Acceptance: gates green. Pictures of the item page's Agents panel and its dialog before and after are equal. Size output shows no new entry module and no new preload name.

- [x] 4 Network access
  - Deps: 2
  - Files: web/src/system/Network.tsx, web/src/system/Network.test.tsx, web/src/system/network.css, web/e2e/listen.spec.ts, web/e2e/remote.spec.ts, web/e2e/axe.spec.ts, web/e2e/a11y.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: one row per address, add form behind a button, question before Remove. Read requirements 4, 6, 7, texts T10 to T16, T20, design "Network group" (its table is the spec), "Markup and names", "Focus", "Error handling".
  - Steps:
    1. `Network.tsx` renders its own `Group` (help text T10, by `desk`) and rows with `Row` from `Row.tsx`. Props stay `mobile` and `tick`, so `SettingsPage.tsx` needs no edit.
    2. First row T11 or T12 by `view.desk`, "Always on". While loading: two rows of grey bars without a name. Address rows: name, address with port, "Not encrypted", reason from `STATE_TEXT`, "Pair a device" only when desk and `serving`, "Remove" when desk. Attributes `data-pair`, `data-remove`, `data-add` for `Group.focus`.
    3. Pairing: logic `mint`, `expiry`, `show` unchanged. Block under its address, order: link, buttons, "Works once, for 60 seconds.", QR code.
    4. Form: state `adding`. Today's state and checks. Escape by `onKeyDown` on the form, ignored while `open.length > 0` (`ui/Dialog.tsx`) or busy. Second press of Add while busy is ignored, Add stays enabled with `aria-busy`.
    5. Remove: `Confirm` from `../item/ConfirmDialog`, loaded with `import()` on the press. Tone `danger`, "Remove 192.0.2.10?" with the real address, "Devices that use this address lose the connection.", "Remove" / "Removing…". Refusal in the dialog. Code does not load: "Couldn't open. Try again." under the address.
    6. Not desk: same rows, no button, form or pairing block, last row lock icon and T14.
    7. Read fails: line with Retry, known rows stay. 404 or no JSON: old-daemon text, no Retry.
    8. `network.css`, imported by `Network.tsx`, every rule under `.px-set`: address text, buttons, pairing block, form, lock row, phone order. Long IPv6 and link wrap.
  - Tests:
    1. `Network.test.tsx`: open the form first, Remove through `Confirm`, new texts. Tests for expiry, stale pair reply and rows leaving `serving` keep what they check. No new test.
    2. `listen.spec.ts`: all tests open the form with "Add an address". In "add from the picker": Escape with the menu open closes only the menu. In "custom LAN address": Cancel of the question sends nothing and returns focus to "Remove 192.168.1.77", Remove sends DELETE and focus goes to "Add an address". "read-only card": text T14, "Computer running Pernix", no button.
    3. `remote.spec.ts`: text T14 where "Change network access from the computer running Pernix." stands.
    4. `axe.spec.ts` "Settings Network access with entries, warning and pair panel open": open the form first.
    5. `a11y.spec.ts`: only `system/network.css` joins the list of files with colour tokens only.
  - Gate: web gates.
  - Must not touch: `SettingsPage.tsx`, `settings.css`, `Row.tsx`, `save.ts`, `ConfirmDialog.tsx`, `net.ts`, `Qr.tsx`, `system.css`. Something missing in one of them -> ask.
  - Acceptance: gates green. Same requests with the same bodies as before for add, pair and remove. New `import()` pair is the only new kind of size error.

- [x] 5 Closing: look, phone test, sizes, docs, full gate
  - Deps: 3, 4
  - Files: web/src/system/settings.css, web/src/system/network.css, web/src/system/system.css, web/scripts/size-limits.mjs, web/e2e/settings.spec.ts, docs/architecture/assignee-ui.md, docs/architecture/listen-addresses.md
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Why this model: compares with the picture and decides which difference is a fault.
  - Purpose: proof on the merged build. Read requirements 1, 8 and "Constraints", design "Layout", "Colours", "Size", `report.md` section "Rules for adding a setting later".
  - Steps:
    1. `system.css`: delete `.px-sys__card--wide`, `.px-sys__limitact`, `.px-sys__net*`, `.px-sys__pair`, each only after `grep -rn` in `web/src` and `web/e2e` shows no user. All other rules stay byte for byte.
    2. New test in `settings.spec.ts`, mobile project only, viewport 390 x 844 (R8.1, R8.2): IPv6 address 2001:db8::10, long project name chosen in "Applies to", long model id, add form and pairing block open. `document.documentElement.scrollWidth <= clientWidth`. Every control in `main` has a touch area of at least 44 x 44: box of the element, for a checkbox the box of its `.px-check` label, for a switch `elementFromPoint` 21 px above and below its centre. This is the only new test.
    3. Pictures, with an uncommitted Playwright spec on `web/e2e/fake`: 2560, 1440 and 390 px, light and dark, whole page. Values like the picture: limit 3, both switches on, 7 cards, Coordinator and QA set for all of Pernix, two addresses, one not encrypted, 390 px as another device. Also at 1440 and 390 px, dark: number changed, saving, saved, error, loading, offline, project chosen, agent dialog, form with pairing block, remove question. Names `<what>-<width>-<light|dark>.png`.
    4. Compare with `direction-B.png`: table of measures from design "Layout", measured in the browser. Known differences: texts of requirements table T1 to T20, send icon of the foreman button. Fix look faults in `settings.css` and `network.css`. A fault in a component -> ask with file and what is wrong.
    5. Contrast by the WCAG formula from computed colours, light and dark, for rows of design "Colours". Controls at least 3, text at least 4.5.
    6. Sizes after the last style change. `pnpm exec vite build`, `node scripts/check-size.mjs`. `size-limits.mjs`:
       - `LAZY_IMPORTS`: `src/system/NumberSetting.tsx > src/item/ConfirmDialog.tsx` replaced by `src/system/Network.tsx > src/item/ConfirmDialog.tsx`, in sorted place.
       - `SIZES`: only lines the check names, to the numbers of this build. Decided by the foreman: up to 21000 B for `src/system/SystemPage.tsx` and 16500 B for `src/system/RoleDefaults.tsx` without a question. Above that, or entry over its limit -> ask coordinator with numbers, wait.
       - A part that shrank by more than 1 KB: lower its line.
    7. Size table of design "Size", all five rows: recorded before, measured before (output of task 1, coordinator gives the path), measured after, recorded after.
    8. `assignee-ui.md`: row "System and Settings" rewritten for the four groups, how each kind saves and reads, files. Report's rules 1 to 6 for adding a setting, without rule 7. `listen-addresses.md`: row "Web": rows, form behind a button, Remove asks.
  - Evidence: pictures, `direction-B.png`, measure table, contrast table, size table in a second dir from `mktemp -d`. Name its absolute path in `worker_done`. Do not delete it: coordinator does after upload. Fixture data only. Delete the dir of task 1 only when the coordinator says so.
  - Gate: web gates, `pnpm run build` included, whole `pnpm run e2e`.
  - Must not touch: component files, other specs, `ENTRY_MODULES`, `ENTRY_PRELOADS`.
  - Acceptance: gates green, `pnpm run build` exits 0. `git status` clean, no uncommitted spec or picture in the tree. `worker_done`: evidence path, size table, lowest contrast per mode for text and for controls, each remaining difference to the picture with its reason.

## Changelog

- 2026-12-20: first draft.
- 2026-12-20: it_41b769506c merged as `9e6fafde`: base and expected differences of task 1 adjusted (`quote` for cards per column, no message field). Rules for flaky browser tests and the verifier added.
