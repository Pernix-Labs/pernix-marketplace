---
status: approved
createdAt: 2026-12-30T15:23:33Z
updatedAt: 2026-12-31T00:00:33Z
approvedAt: 2026-12-30T15:24:49Z
completedAt: 2026-12-31T00:00:33Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: A calm top section of the item page that stays in place

**Spec ID:** 2026-12-30-calm-item-top
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

## Shape

```
1 words ──┬──> 2 rules ──────┬──> 4 chips ──> 5 actions ──┬──> 6 phone row ───┬──> 8 pictures ──> 9 final
          └──> 3 fixed top ──┘                            └──> 7 under tabs ──┘
```

- At most 2 live workers: 2 with 3, then 6 with 7. Their files do not overlap. 3 and 6 run in a child worktree, made from the spec branch, not from `main`.
- One PR for the item. No task pushes. The coordinator does.
- The checks H1 to H3 of test-cases.md are the human's, after the merge. No task waits for them.

## All tasks

**Read first:** your block, the design sections and requirements it names, and "All chips" in the item description: `pernix item show it_d8bcb6dc79 --json`, field `description`. The chip list wins over every other text. Line numbers in the design are of `f18828ce5`: search for the name if a line moved.

**Prototype:** the coordinator sends the path of the prototype. `mock/src/item`: look of chips, row, popup, `LinkTip.tsx`. `sticky/src/item`: fixed top. `out`: pictures 01 to 12. It is a prototype: use its findings, do not copy it blindly. Tasks 3 to 6 and 8 need it.

**Agents:** as in each block. Verifiers: claude, `opus`, medium. If a verifier rejects a Haiku task once, the rework goes to `opus`, medium.

**Files:** change only files of your list. Need another one? Ask the coordinator first. Exception, no question: a test or e2e file that fails only because of a text or a way to a button that your task changed. Name it in the report.

**Tests:** only those named in your block. Write the test first, run it, keep the red output. A test of a new function can not be red by its result: say so, a compile error is no evidence. No sleep, no fixed wait, no wall clock. In Playwright wait for a state, `expect.poll` for positions, `web/e2e/clock.ts` for ages.

**Gates.** Web only. No Rust gate, unless a Rust file changes: then stop and ask. Run from the root of your worktree. `S` = your `mktemp -d` dir, printed.

- `unset CLAUDE_CONFIG_DIR`, and each `ORCA_*` name by its own `unset` line, in the shell of the gates only, not where you call `orca` or `pernix`.
- `export pnpm_config_store_dir="$S/store" pnpm_config_cache_dir="$S/cache" pnpm_config_verify_deps_before_run=false`. `pnpm store path` must print `S`. `stat ~/Library/pnpm/store/v11/index.db` before and after: any change, stop and ask.
- If `pnpm` does not start: run `bin/pnpm.mjs` of Corepack's pnpm 12.18.0 with node 22. Never npm or npx.
- Put this before every command, one command at a time: `nice -n 15 perl -e 'alarm shift; exec @ARGV' 600`. 600 is the hard limit in seconds.

1. `pnpm --dir web install --frozen-lockfile`, once per worktree. Then `pnpm --dir web run e2e:install`.
2. `pnpm --dir web run typecheck`
3. `pnpm --dir web run lint`
4. `pnpm --dir web test --maxWorkers=2`
5. `pnpm --dir web run build`, includes the size check
6. `pnpm --dir web run e2e --workers=2 e2e/<file>.spec.ts …`, after the build, only the files your task touches. Headless. Full run: only task 9.

**Size.**

- Never edit `web/scripts/size-limits.mjs`. Only task 9 does, after the coordinator's word.
- Allowed by the foreman: up to +4.5 KB gzip on `src/item/ItemPage.tsx` (32235) and on `src/item/edit.tsx` (44944), when measured and named in the PR. The entry (60210) must not grow by more than 0.1 KB.
- If the build fails only on these two item lines: note the numbers, run `(cd web && node scripts/compress.mjs)`, go on with gate 6.
- Entry more than 100 B over 60210, any other part over its line, a new entry module, preload or `import()`: stop and ask with numbers. Never cut a feature for size.
- Report the measured size of entry, `ItemPage.tsx` and `edit.tsx` after your task.

**Repo rules:** scratch dirs only, never the real Pernix data dir, `~/.claude`, `orca`, `claude`. No desktop or browser extension. No new dependency. No co-author line, home path, real name or token in committed files. UI text names no internal state. Delete scratch by its literal path before `worker_done`.

**Report** in `worker_done`: commit, files outside the list, each gate with exit code and pass count, red output before and green after, sizes, what is not verified.

## Files shared with it_56b7d99f8d

That item builds in Settings at the same time. Read from its approved tasks.md.

| File | Here | There |
|---|---|---|
| `web/scripts/size-limits.mjs` | 9: `src/item/ItemPage.tsx`, `src/item/edit.tsx`, line of `HeaderSlot.tsx` | 8: `src/system/Experts.tsx`, `src/system/ExpertForm.tsx` |

- This is the only file in both lists. `web/src/text/labels.ts` (1) and `web/src/board/tips.ts` (4) are not in its list. They stay named here because Settings uses labels too.
- Same screens, other files: it changes `web/src/item/Experts.tsx`, `web/src/ui/controls.css`, `web/src/ui/tokens.css`, `web/e2e/fake/server.ts`, `web/e2e/fake/fixtures.ts`. No task here changes them: set states with `setItem` and the like in the spec file.
- `main` brings a conflict: merge `origin/main` into the branch, keep both sides, run the gates again. No rebase, no force push. In `size-limits.mjs` measure again after the merge, do not add numbers by hand.

## Tasks

- [x] 1 Words: red chip texts and one rule for capital letters
  - Files: web/src/text/labels.ts, web/src/text/labels.test.ts, web/src/docs/text.ts, web/src/annotate/text.ts, web/src/item/Overview.tsx, web/src/item/MissingNote.tsx, web/src/item/ExpertAssign.tsx, web/src/item/Header.tsx, web/src/item/Notice.tsx, web/src/board/board.test.tsx, web/src/docs/docs.test.tsx, web/src/docs/approve.test.tsx, web/src/item/item.test.tsx, web/src/item/header-actions.test.tsx, web/src/item/flag-matrix.test.tsx, web/e2e/axe.spec.ts, web/e2e/item-experts.spec.ts, web/e2e/a11y.spec.ts, web/e2e/nested.spec.ts, web/e2e/docs-lazy.spec.ts, web/e2e/copy-popup.spec.ts, web/e2e/focus-same-path.spec.ts, web/e2e/docs.spec.ts, web/e2e/docs-page.spec.ts, web/e2e/stages.spec.ts, web/e2e/confirm.spec.ts, web/e2e/assign.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: a red chip names its fault on card and item page, and all button texts follow one rule (R3, R8.1). Design C4 first paragraph and "Trap", C8, building steps 1 and 2.
  - Test first: change the expected texts in `labels.test.ts`, `board.test.tsx`, `docs.test.tsx`. Red by result.
  - Build, chips: `reasonLabel` gives the seven red texts of table 2 of the chip list: "Run failed", "Run lost", "Terminal gone", "No sign of life", "Agent not reachable", "GitHub sign-in fails", "Merge conflict". The board filter "Needs attention" keeps its name.
  - Build, trap: new `isStanding(r)` in `labels.ts`, true only for `agent-stopped` and `no-agent`. `Header.tsx` (`raised`) and `Notice.tsx` (`noticed`) use it instead of `reasonLabel(…) !== null`. Without it the second red chip never shows.
  - Build, capitals: every row of the table in C8. New helper `docName(d)` = `docLabel` in lower case, in `labels.ts`. Status names keep their capital: "Move to Planned".
  - Not part: chips "Blocked by" and "… limit reached", tooltips, layout, sentences under the title.
  - Acceptance: no "Needs attention" chip on card or item page. `grep` over `web/src` and `web/e2e` finds none of the old texts of C8 on a button, link or dialog title.

- [x] 2 Rules: what waits, which action is the main one, what each chip says
  - Deps: 1
  - Files: web/src/threads/model.ts, web/src/item/mainAction.ts, web/src/item/mainAction.test.ts, web/src/item/chips.ts, web/src/item/flag-matrix.test.tsx
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: pure functions, no look. Later tasks only draw their result (R1.3, R1.6, R2, R8.1, R8.2). Design C4 `chips.ts`, C5, "Fact table".
  - Build, `model.ts`: `asks(t)` returns the post that waits for the human, or null. Same rule as `turn_at` in `crates/pernix-rules/src/threads.rs`. Only open threads.
  - Build, `mainAction.ts`: `mainAction(v, { canMove, planned, held, offline })` returns `{ main, waiting, menu }`. Order of main, waiting list and menu groups exactly as in C5. Import `humanActions`, `startAction`, `actionsFor`, `waitsOnDeps` from `Header.tsx` and do not change their conditions.
  - Build, `chips.ts`: `topLabel`, `chipInfo`, `foremanSteps`, `draftInfo`. Texts letter by letter from the chip list. `chipInfo` is a `switch` over all reasons that ends in `assertNever`.
  - Easy to miss: waiting things come from the item, not from flags. A step of the foreman is never main. A thing that waits only in a terminal is in the list, never main. Offline: main stays, disabled. Held start: menu, with its reason. `writable: false`: tooltip without advice.
  - Tests: `mainAction.test.ts`, one table with the cases of the design's test table. In `flag-matrix.test.tsx` add to each reason and state: expected chip text, and tooltip or none, checked against these functions. A reason without a row fails. The checks of today's sentences stay until task 4.
  - Gate: 2 to 5.
  - Not part: any change of `Header.tsx`, `Notice.tsx` or CSS. Nothing on screen changes.
  - Acceptance: every action of requirements F6 is in main or menu in the table. Every row of "Flag reasons" in the requirements has a place.

- [x] 3 The top stays in place
  - Deps: 1
  - Files: web/src/item/ItemTop.tsx, web/src/item/ItemPage.tsx, web/src/item/item.css, web/src/item/lazy.css, web/src/item/Notice.tsx, web/src/threads/ThreadsTab.tsx, web/e2e/item-top.spec.ts, web/e2e/nav.spec.ts, web/e2e/threads-compose.spec.ts, web/e2e/details-edit.spec.ts
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: header and tabs are one sticky box, only the content scrolls, on page and in dialog (R4, R5.3, R6.3). Design C1 with all six rules, C6 only the order (notice and missing-experts note move under the tabs) and `scrollBy`, C7, "Checked again".
  - Test first: in `item-top.spec.ts`, upper edge of the top at rest and scrolled, page and dialog. Red by result: it scrolls away.
  - Easy to miss: `ItemTop` is a component, not a hook in `ItemPage`. No negative side margin. Own scroll correction only without `overflow-anchor`, in the notice too. On touch the top lets go while someone types, and comes back by the next click, not by blur.
  - Tests: `item-top.spec.ts`, page and dialog: edge, focus in the top, start of doc part and thread, Shift+Tab, tab change, growing top. Extend `nav.spec.ts` (Back on an item page) and `threads-compose.spec.ts` (low phone window, "Reply" free, tap sends). `details-edit.spec.ts` near line 608: only its set-up.
  - Gate: also run `annotate.spec.ts`, `docs-page.spec.ts`, `threads.spec.ts`, `popup.spec.ts` in gate 6.
  - Not part: look of the header, chips, buttons, what the notice says, the height limits of R5.1.
  - Acceptance: each point of R4.1 to R4.5 and R4.7 to R4.10 holds in page and dialog, light and dark. A tall header of today may still take much room: 5 and 6 solve that.

- [x] 4 Chips and tooltips of the top, sentences go
  - Deps: 2, 3
  - Files: web/src/ui/FlagChip.tsx, web/src/ui/atoms.css, web/src/item/LinkTip.tsx, web/src/board/tips.ts, web/src/board/board.css, web/src/item/Header.tsx, web/src/item/Notice.tsx, web/src/item/item.css, web/src/item/flag-matrix.test.tsx, web/src/item/item.test.tsx, web/src/item/header-actions.test.tsx, web/e2e/item-top.spec.ts, web/e2e/card-tips.spec.ts
  - Agent: claude:opus:medium
  - Verify: standard
  - Purpose: each fact stands once, in a chip or behind its "i" (R1.1, R1.3 to R1.6, R8, chips part of R6.1). Design C4, "Fact table", "Error handling". Look: pictures 11 and 12.
  - Test first: in `flag-matrix.test.tsx`, the rendered header has no sentence. Red by result.
  - Build: `Info` and `tail` in `FlagChip.tsx`, "i" beside the status chip of a Draft, `LinkTip` for "Blocked by", chip "Merged", tooltips from `chips.ts`, the two changes in `tips.ts`. The sentences under the title and `needLine` go. `useExpertName` moves from `Notice.tsx` to `Header.tsx`.
  - Easy to miss: chip "Blocked by" is no link, only the id in its tooltip is. Its tooltip always opens below the "i". `FlagChip.tsx` is in the entry: keep it small, measure the entry.
  - Tests: `flag-matrix.test.tsx` checks the rendered chip and tooltip instead of the functions. `item-top.spec.ts`, "Blocked by" on the page: mouse from "i" to the id with steps, Tab and Enter, tap, Escape.
  - Not part: chip row and popup of the phone, buttons, wording of the notice, chips on cards beyond the texts of 1.
  - Acceptance: every chip of the chip list shows its text, colour, order and tooltip on the item page. Cards have an "i" only on "Agent stopped" and "Waits until".

- [x] 5 One main button, "⋯" menu, layout of the header
  - Deps: 4
  - Files: web/src/item/Header.tsx, web/src/item/item.css, web/src/shell/HeaderSlot.tsx, web/src/shell/MobileHeader.tsx, web/src/shell/shell.css, web/src/item/header-actions.test.tsx, web/src/item/flag-matrix.test.tsx, web/src/item/item.test.tsx, web/e2e/item-top.spec.ts, web/e2e/item.spec.ts, web/e2e/tasks-progress.spec.ts, web/e2e/choose-agent.spec.ts, web/e2e/move-keyboard.spec.ts, web/e2e/move-mobile.spec.ts, web/e2e/item-move-lazy.spec.ts, web/e2e/form-lazy.spec.ts, web/e2e/form-guard.spec.ts, web/e2e/popup-focus.spec.ts, web/e2e/states.spec.ts, web/e2e/perf.spec.ts, web/e2e/assign.spec.ts, web/e2e/stages.spec.ts, web/e2e/confirm.spec.ts, web/e2e/revoke.spec.ts, web/e2e/dag-override.spec.ts, web/e2e/a11y.spec.ts
  - Agent: claude:opus:medium
  - Verify: standard
  - Purpose: at most one main button, all other actions in the menu, header as in picture 11 (R2, R4.10, R5.1, R5.2, R8.3). Design C2, C5, "Heights".
  - Test first: in `flag-matrix.test.tsx`, at most one primary button per state. Red by result with a thread and a design.
  - Build: draw the result of `mainAction`. Split button with the number and its list, "⋯" with `Menu`, "New follow-up" as secondary button on a Done item. Title of at most two lines that opens by press. Low windows as in C2. Project link goes. "⋯" of the phone moves into the top, `HeaderSlot.tsx` is deleted.
  - Easy to miss: list oldest first, main is the oldest thing with an action. Fade of the chip row is a gradient, no `mask-image`. "Move to…" gets the "⋯" button as anchor and focus comes back to it. Reasons of disabled entries are readable, not only `title`.
  - Tests: `header-actions.test.tsx` for buttons that moved. `item-top.spec.ts`: heights of R5.1 at 1280 × 600 and 640 × 400, page and dialog, title of 120 characters and most chips. The e2e files of the list only go through the menu now: do not weaken a check.
  - Not part: `ChipRow` and "x More". On the phone all chips still wrap after this task.
  - Acceptance: every row of TC1 in test-cases.md holds on desktop. Every action of F6 works from the page, with today's conditions and rights.

- [x] 6 Phone: one row of chips and "x More"
  - Deps: 5
  - Files: web/src/item/ChipRow.tsx, web/src/item/Header.tsx, web/src/item/item.css, web/e2e/item-top.spec.ts, web/e2e/axe.spec.ts
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: chips on a phone as the human chose (R9, R5.1 phone, R5.4, R6). Design C3 with its whole table, C2 column "Phone", "Heights". Look: pictures 09, 10 and 12.
  - Test first: at 390 px, number in "x More" = chips in the popup, no chip cut. Red by result: there is no "x More".
  - Easy to miss: the first chip is never left out. At 320 px the type icon goes, then the status. While the popup is open, an unknown width does not close it. Escape closes the tooltip, then the popup. Each chip is in the page once.
  - Tests: `item-top.spec.ts`, phone 390 and 320: the two phone rows of the design's test table, height of R5.1 at 390 × 844. `axe.spec.ts`: one state more, popup open, light and dark.
  - Not part: desktop, texts of chips, notice.
  - Acceptance: every row of the input table in C3 holds. No sideways scroll at 390 and 320 px. Touch targets of the top are 44 px.

- [x] 7 Under the tabs: notice and head of a doc
  - Deps: 5
  - Files: web/src/item/Notice.tsx, web/src/docs/DocHead.tsx, web/src/docs/docs.test.tsx, web/src/text/flags.ts, web/src/text/flags.test.ts, web/src/item/item.test.tsx, web/src/item/flag-matrix.test.tsx, web/e2e/assign.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: the notice says only what no chip says, and three facts without a chip get their place (R1.1, R1.2, R1.7, R2.1). Design C6, both tables and "Doc head", "Fact table".
  - Test first: in `item.test.tsx`, an item with only `ci-auth` shows no notice, and review limit with task limit shows two. Red by result.
  - Build, notice: the rows of "Stays" with their change. The cases under "Goes" are deleted, and `noticed` shrinks to what is left. No primary button in the notice. "New follow-up" goes here: it is in the top since 5.
  - Build, doc head: two banners of tone `info`, texts letter by letter from C6. Only on the doc they are about.
  - Delete in `flags.ts` what no code calls any more, with its test rows. `web/src/item/stages.tsx` still uses `flagReasonText("merge-refused")`.
  - Tests: extend `item.test.tsx`, `flag-matrix.test.tsx`, `docs.test.tsx`. No new file.
  - Not part: place and scroll of the notice (done in 3), `Header.tsx`, CSS.
  - Acceptance: TC3 in test-cases.md holds. Terminal links, cancel, resume and show changes still work.

- [x] 8 Pictures and heights of the real top
  - Deps: 6, 7
  - Files: docs/specs/2026-12-30-calm-item-top/closeout.md
  - Agent: claude:opus:medium
  - Verify: Check each picture against 09 to 12 and the chip list, and measure two of the heights again.
  - Purpose: the foreman sees the built top before the PR review (R5.1, R6.2, R7.6, R8, R9). The real page on the built `web/dist` and the fake server, not the mock-up.
  - Steps:
    1. Gates 1 and 5. Write a picture spec under `web/e2e/`, never committed, delete it at the end. Pictures go to scratch.
    2. Views, each light and dark: item page 1440 × 900, item dialog over the board, phone 390 × 844. Then phone with the popup of "x More" open, phone and desktop with the tooltip of "Blocked by" open, 640 × 400 page and dialog, phone 320.
    3. States: the screenshot case (thread, design, dependency), and a title of 120 characters with most chips, at rest and scrolled.
    4. Measure as R5.1 says, at rest and scrolled: phone 390 × 844, 1280 × 600 page and dialog, 640 × 400 page and dialog. Table: top, content, limit, number of the design.
    5. Same screenshot case on the old code: `git archive 24e59905b web` into scratch, build, one picture and the texts of the top. This is the "before" of the PR.
    6. Compare with pictures 09 to 12. Name each difference, also small ones.
  - `closeout.md`: heights table, differences, steps and texts before and after. No picture in the repo.
  - Report: paths of the pictures and the table. The coordinator shows them to the foreman. Keep the pictures until he says they are saved.
  - Not part: a fix. A difference goes to the coordinator, who decides.
  - Acceptance: every height is inside R5.1. Every difference has a name.

- [x] 9 Size lines, full run, text of the PR
  - Deps: 8
  - Files: web/scripts/size-limits.mjs, docs/specs/2026-12-30-calm-item-top/closeout.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: the branch is green as a whole and the PR can open. Design "Web size", "Tests".
  - Steps:
    1. Merge `origin/main` into the branch, as in "Files shared with it_56b7d99f8d".
    2. Gates 1 to 5. Send the coordinator old line, measured size and growth of entry, `ItemPage.tsx` and `edit.tsx` with `orca orchestration ask`. Wait for the answer.
    3. After the yes: set only the two item lines to the measured numbers, and drop `src/shell/HeaderSlot.tsx` from `ENTRY_MODULES`. Build again: exit 0.
    4. Full Playwright run, once: `pnpm --dir web run e2e --workers=2`, hard limit 5400 instead of 600. A failure: run that file alone once, then report both outputs. No fix without the coordinator.
    5. Draft of the PR body in `closeout.md`.
  - PR body: what was wrong. The screenshot case by hand on the old code, from 8. Cause with file:line on `24e59905b`: the sentences (`waits`) and the primary buttons (`resolving`) in `web/src/item/Header.tsx`. The change. Same steps after it. The tests that were red before. Heights. Size numbers. Not verified: H1 to H3 of test-cases.md, checked by the human after the merge on the released version.
  - Not part: push, opening the PR, any change of code.
  - Acceptance: all gates exit 0. `size-limits.mjs` differs from `main` only in the three named lines.

## Changelog

- 2026-12-30: first draft.
