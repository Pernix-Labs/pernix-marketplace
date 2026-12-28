---
status: approved
createdAt: 2026-12-26T22:40:00Z
updatedAt: 2026-12-28T13:18:41Z
approvedAt: 2026-12-26T21:36:58Z
completedAt: 2026-12-27T21:51:00Z
---

# Tasks: Agents look the same everywhere in Pernix

**Spec ID:** 2026-12-26-agent-display
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) (human-approved, `4665873a3`) **Test cases:** [test-cases.md](./test-cases.md) (approved, `186b01328`) **Item:** it_e72ec900de
**Reference pictures:** `images/r2-*.png` at commit `5cda6e99a` (they carry the three corrections below).

## DAG shape

```
roots: 1, 3
1 -> 2, 6, 7, 14*        3 -> 4, 5*, 11, 13, 14*
2 -> 5*, 10, 11, 12      7 -> 8, 9
5* -> 10, 12, 13         8 -> 10        10 -> 13
4, 5, 6, 9, 10, 11, 12, 13, 14 -> 15
```

`*` = starts only after it_1398ec9ec3 merged (shared files). Exact edges: each task's `Deps` line.

- **Start:** no implementer before the foreman says so. Order: #284 (it_4dffe2cdb3) merges first. Then the item branch takes `origin/main` and tasks start.
- **Live workers <= 2.** Proposed pairs (disjoint files): 1 + 3, 2 + 4, 6 + 7, 8 + 9, then 11 alone. After it_1398ec9ec3 merged: 5 + 14, 10 + 12, then 13, then 15.
- **Beside it_1398ec9ec3** (no shared file): 1, 2, 3, 4, 6, 7, 8, 9, 11. **Not beside it:** 5 and 14 (shared files below), and 10, 12, 13, 15 (they need 5).

### Files shared with other items

- **it_4dffe2cdb3 (#284):** `web/src/assign/Pickers.tsx`, `web/src/assign/matrix.ts`, `web/src/assign/matrix.test.ts`, `web/src/system/experts.css`, `web/src/system/foreman.test.tsx` (task 7), `web/src/item/ExpertChats.tsx`, `web/src/item/ExpertChats.test.tsx` (task 14). #284 merges first: tasks build on its code (`data-locked`, `s.expertAgent`, `only`).
- **it_1398ec9ec3 (required experts):** `web/src/text/history.ts`, `web/src/text/history.test.ts` (task 5), `web/src/item/Experts.tsx`, `web/src/item/ExpertAssign.tsx`, `web/src/item/Experts.test.tsx`, `web/e2e/item-experts.spec.ts` (task 14). Not touched here: `web/src/item/ItemPage.tsx`, `web/src/docs/DocHead.tsx` (they render through `HistoryList` and `recordText`, which change in tasks 3 and 5), `web/e2e/fake/fixtures.ts`, `web/e2e/fake/server.ts`, `web/e2e/axe.spec.ts`.
- **it_3288ccb3b7 (agent waits for permission, being specified, no design yet):** it adds a value to E1's `AgentState` (R7.2). Expected shared: `web/src/ui/Assignee.tsx`, `web/src/ui/atoms.css`, `web/src/ui/atoms.test.tsx` (task 1), `web/src/board/Card.tsx`, `web/src/board/board.css`, `web/src/board/board.test.tsx` (task 6), `web/src/item/Notice.tsx` (task 13), `web/src/text/history.ts` (task 5). Whichever merges second takes the other's code.
- **#282, #283 (on `main` `b235639`):** #282 changed `web/src/board/Card.tsx` (task 6) and `web/src/board/IconSheet.tsx`, `web/src/form/MainPanel.tsx` (not touched here). #283 changed `web/src/shell/*`, `web/src/pause/lazy.ts` (not touched here).

## All tasks

- Read first: this section, your task block, the design sections it names, the STANDARDS block of your dispatch. Code contradicts task or design: `orca orchestration ask`, never guess.
- Base: item branch after it took `origin/main` with #284 merged. Real paths win over design paths: Settings effort column CSS is `web/src/system/settings.css` (design says `system.css`).
- Write only files on your Files line. A test or check outside it fails: ask first. Display only: no API, CLI, store, Rust or `web/src/api/*.ts` change. No fake fixture change.
- **Corrections, binding (thread th_7be6771deb, told to the human before he approved):**
  - **C1 (D6):** effort bars keep today's card size, 28 x 16 px (`EffortIcon` as is), centred on the text line. Not 21 x 12, not baseline.
  - **C2 (D19):** date and time never break apart: "26 Dec 19:07" in one `white-space: nowrap` span. The line may break before the date. Three lines in Details Created are fine.
  - **C3 (D15):** the role agent dialog has the same 12 px (`var(--space-3)`) gap above the helper line as the Expert form.
- Names: `agentLabel`, `modelLabel`, `agentModel` (`web/src/text/labels.ts`) only. "the foreman" inside a sentence, "Foreman" at line start (D21).
- Tests: only those your task names (ruling "do not add more tests than nessesary"). Update existing tests whose strings or selectors change. No sleeps, wall-clock or fixed waits.
- **Web gate**, in `web/`, each command alone behind `/usr/bin/lockf -k /private/tmp/pernix-heavy.lock nice -n 15 <command>` and a hard timeout. pnpm only, store and cache in a `mktemp -d` scratch dir, `pnpm_config_verify_deps_before_run=false` (STANDARDS for the corepack shim):
  1. `pnpm install --frozen-lockfile`
  2. `pnpm run typecheck`
  3. `pnpm run lint`
  4. `pnpm exec vitest run --maxWorkers=2 <test files on your Files line>`
  5. `pnpm run build` (size check runs in it)
  6. `pnpm run e2e --workers=2 <specs on your Files line>`, headless
- No cargo: no task touches Rust.
- Size: growth inside slack of `web/scripts/size-limits.mjs` needs no question and no edit. Never a new entry import, preload path or raised size without asking the coordinator with numbers.
- Commit on own branch, files by name, no co-author line. No push, PR, rebase, tag, CI rerun. Delete scratch by literal path before `worker_done`.
- Agents: every task `claude:claude-haiku-5-5:high` (item description, ruling: clearly defined tasks on Haiku high).

## Tasks

- [x] 1 E1 `AgentTag`, Codex logo, `EffortIcon` in `ui/`
  - Files: web/public/agents/codex.png, web/src/ui/Avatar.tsx, web/src/ui/EffortIcon.tsx, web/src/board/glyphs.tsx, web/src/ui/Assignee.tsx, web/src/ui/atoms.css, web/src/ui/tokens.css, web/src/ui/atoms.test.tsx, web/src/move/move.test.tsx, web/src/item/item.test.tsx, web/e2e/a11y.spec.ts, web/e2e/assign.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: shared element that shows an agent, and the Codex logo (R2.1, R2.4-R2.6, R2.9, R2.11, R2.12, R5, R6, R7.2, R8). Read design D1-D10, "Code reuse".
  - Steps:
    1. Copy `docs/specs/2026-12-26-agent-display/assets/codex.png` byte for byte to `web/public/agents/codex.png`. `LOGOS` in `ui/Avatar.tsx` adds `codex`. Remove the `codex` branch of the letter tile, `.px-avatar--codex` (`atoms.css`) and `--agent-codex` (`tokens.css`).
    2. Every logo tile gets the 1 px `--border` edge OpenCode has (`.px-avatar--agent`, `box-sizing: border-box`) (D10).
    3. Move `EffortIcon` and `LEVELS` from `board/glyphs.tsx` to new `ui/EffortIcon.tsx`, unchanged (28 x 16). `board/glyphs.tsx` imports and re-exports them, so its callers keep their imports.
    4. In `ui/Assignee.tsx` add `AgentTag` with props of D1: `who: Who`, `size?: "sm" | "md"` (default `sm`), `effort?: string | null`, `state?: AgentState`, `handle?: ComponentChildren`. `Who = { agent: string; model?: string | null; foreman?: boolean } | "human" | null`. `AgentState = LivenessState | "planned" | "loading"`.
    5. Export `whoVisible(who)` (D3 table: logo agent with model → `modelLabel`; logo agent without model → `agentLabel`; no logo → `agentLabel · modelLabel`; foreman → "Foreman"; human → "You"; null → "No agent") and `whoTip(who, effort, state)` (D5: "Foreman, Claude, Opus 5.5, effort high, working"). Tile: `Avatar` with `logoFor(agent)` (D2).
    6. Render per D4 (md line 2 `agentLabel` only when line 1 is not that name; line 3 = `handle` when given), D5 (`title`, `data-tip`, `px-sr-only` text; lines 1-2 `aria-hidden`), D6 with **C1** (bars after the text, `title` and `data-tip` "Effort high", word for an effort outside `LEVELS`; bars 28 x 16, centred on the text line), D7 (planned, liveness dot with blocked amber, loading grey tile and grey bar(s) at loaded height). "No agent" dashed and loading tiles: rounded square, 5 px radius sm, 7 px md (D2, R2.11).
    7. Classes `px-agent*` in `atoms.css`; `px-assignee*` rules go.
    8. `Assignee` stays a ~10-line adapter `AssigneeView` → `AgentTag` (`"none"` → null, `full` → md, `live` → state). It passes `handle={term(h)}` only when the caller gives `term`. Callers unchanged.
    9. Update tests that read `px-assignee` classes, "Unassigned" from `Assignee` or the green Codex tile.
  - Tests: `ui/atoms.test.tsx`: `whoVisible` and `whoTip` table (logo agent, no model, unknown agent, foreman, human, null, `agy`); effort renders bars with `title` "Effort high"; "minimal" renders the word.
  - Acceptance: TC3 and TC9 parts that need only E1 hold in the test render; `codex.png` identical to the asset (`cmp`).
  - Gate: web gate; vitest `src/ui/atoms.test.tsx src/move/move.test.tsx src/item/item.test.tsx`; e2e `a11y assign`.

- [x] 2 E3 `TermLink`: short handle, always-visible "Copy handle" icon
  - Deps: 1
  - Files: web/src/ui/TermLink.tsx, web/src/ui/Copyable.tsx, web/src/ui/link.css, web/src/ui/TermLink.test.tsx, web/src/ui/Copyable.test.tsx, web/src/ui/Who.test.tsx, web/src/ui/controls.test.tsx, web/src/threads/threads.test.tsx, web/src/item/item.test.tsx, web/e2e/term-links.spec.ts, web/e2e/copy.spec.ts, web/e2e/stages.spec.ts, web/e2e/reports.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: one handle element for H1-H25 (Requirement 10). Read design D16-D18.
  - Steps:
    1. `TermLink.tsx`: export `shortHandle(h)`: `h.length <= 13 ? h : h.slice(0, 13) + "…"` (`term_` + 8 chars + "…"). Button text `shortHandle(handle)`, `title` full handle, accessible name stays `label(handle)` "Focus terminal `<full handle>`". Click stays `focusOrCopy`.
    2. `Copyable.tsx`: new optional props `label?: string` (default `Copy ${text}`) and `shown?: boolean`. `shown` adds class `px-copyable--shown`. `TermLink` passes `label="Copy handle"` and `shown`. Icon copies the full handle.
    3. `link.css`: `.px-copyable--shown .px-copy` opacity 1, colour `--ink-2`, hover `--ink`; `.px-copyable--shown` and its link button `white-space: nowrap`. Touch 24 px rule unchanged. Every other `Copyable` keeps hover/focus showing.
    4. `Who`, `Segs` unchanged. `upgradeHandles` (markdown) unchanged (H26, R10.8). Dispatch and task ids, `PathLink` unchanged (R10.12).
    5. Update tests that query the copy button "Copy `<handle>`" (now "Copy handle") or read the full visible handle of a long `term_` handle.
  - Tests: `ui/TermLink.test.tsx`: `shortHandle` (41-char handle → 13 chars + "…"; short handle whole); E3 copy button named "Copy handle" inside `px-copyable--shown`. `ui/Copyable.test.tsx`: plain `Copyable` keeps "Copy `<text>`" without `px-copyable--shown`. `e2e/term-links.spec.ts`: one check that E3's copy icon is visible without hover on desktop and a dispatch id's icon is not.
  - Acceptance: TC2 holds for `Who`-rendered lines in the fake server.
  - Gate: web gate; vitest `src/ui/TermLink.test.tsx src/ui/Copyable.test.tsx src/ui/Who.test.tsx src/ui/controls.test.tsx src/threads/threads.test.tsx src/item/item.test.tsx`; e2e `term-links copy stages reports`.

- [x] 3 `agentModel` and R4 names in short texts
  - Files: web/src/text/labels.ts, web/src/text/labels.test.ts, web/src/text/roles.ts, web/src/text/pre.ts, web/src/text/pre.test.ts, web/src/text/rules.test.ts, web/src/text/review.ts, web/src/text/review.test.ts, web/src/docs/model.ts, web/src/docs/model.test.ts, web/src/docs/docs.test.tsx, web/e2e/docs.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: one naming in text (R4.1-R4.4). Read design D21, D22, Places P17 (ops), P27, P31.
  - Steps:
    1. `labels.ts`: `agentModel(agent, model)` = `agentLabel(agent)` + " · " + `modelLabel(agent, model)`; model left out when null, empty or `default` ("Codex · GPT-5", "OpenCode").
    2. `roles.ts` `roleAgentText`: "Codex · GPT-5 · high" via `agentModel` (effort word kept in this history text).
    3. `pre.ts` (P31): "An assignee: Codex · GPT-5".
    4. `review.ts` `approverText("foreman")` → "the foreman" (P27 "Approved by the foreman"). `docs/model.ts` (P27): agent names via `agentLabel` ("by Codex"; empty-doc text names `agentLabel(view.agent)`); foreman "the foreman".
    5. Update tests whose strings change.
  - Tests: `text/labels.test.ts`: `agentModel` ("Codex · GPT-5", "OpenCode", default model left out).
  - Acceptance: no lower-case agent id or raw model id left in these files' output strings.
  - Gate: web gate; vitest `src/text/labels.test.ts src/text/pre.test.ts src/text/rules.test.ts src/text/review.test.ts src/docs/model.test.ts src/docs/docs.test.tsx`; e2e `docs`.

- [x] 4 R4 names in form notes and project texts
  - Deps: 3
  - Files: web/src/form/text.ts, web/src/form/note.ts, web/src/form/page.test.tsx, web/src/project/text.ts, web/src/project/text.test.ts, web/e2e/form-edit.spec.ts, web/e2e/project.spec.ts, web/e2e/project-charter.spec.ts, web/e2e/project-history.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: R4 names in P23, P30, P40, P41 (R4.1, R4.3). Read design D21, Places P23, P30, P40, P41.
  - Steps:
    1. `form/text.ts` (P23): "Assigned to Claude" via `agentLabel`. `form/note.ts` (P41): "Changed to Opus 5.5" via `modelLabel`, "Changed to Claude" via `agentLabel`; effort keeps `effortLabel`.
    2. `project/text.ts` `whoText`: agent `agentModel(agent, model) · handle`; foreman "Foreman · handle" (follows task 5's `actorText`). "QA agent: Codex · GPT-5 · high" via `agentModel`.
    3. Update tests whose strings change.
  - Tests: existing only.
  - Gate: web gate; vitest `src/form/page.test.tsx src/project/text.test.ts`; e2e `form-edit project project-charter project-history`.

- [x] 5 Actor text in history: R4 names
  - Deps: 2, 3
  - Files: web/src/text/history.ts, web/src/text/history.test.ts, web/src/ui/Who.test.tsx, web/src/item/stages.test.tsx, web/src/reports/reports.test.tsx, web/e2e/stages.spec.ts, web/e2e/reports.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: actor lines in P16-P19, P28, P33-P40 and History ops (R2.3, R4.1, R4.3, R4.4). Read design D21, Places P17.
  - Shared: `text/history.ts`, `history.test.ts` with it_1398ec9ec3 and it_3288ccb3b7. Start only after it_1398ec9ec3 merged and the item branch took `origin/main`.
  - Steps:
    1. `actorText`: agent `agentModel(agent, model) · handle`; foreman "Foreman · handle". `who()` (used by `refText`, ops): `agentModel`, no handle; foreman "the foreman".
    2. Ops: "Assigned Claude · Opus", "Agent and model: Codex · GPT-5", "Assignment of Codex finished" (`agentLabel`), "Design approved by the foreman". "Unassigned" op text unchanged.
    3. Export `actorName(a)` = `actorText` without the handle, for task 10's Created row.
    4. Update tests whose strings change.
  - Tests: existing only.
  - Acceptance: TC7 text parts.
  - Gate: web gate; vitest `src/text/history.test.ts src/ui/Who.test.tsx src/item/stages.test.tsx src/reports/reports.test.tsx`; e2e `stages reports`.

- [x] 6 Card foot uses E1
  - Deps: 1
  - Files: web/src/board/Card.tsx, web/src/board/board.css, web/src/board/board.test.tsx, web/e2e/card-tips.spec.ts, web/e2e/board.spec.ts, web/e2e/live.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: P1 with E1 sm (R2.2, R8.6). Read design D23, D6, D7.
  - Note: #282 changed `Card.tsx` (priority and size icons, it_1fecbd6608): keep them as they are on `main`. Do not touch `IconSheet.tsx`, `iconsheet.css`; `px-who` rules stay for `IconSheet`.
  - Steps:
    1. Card foot (`Card.tsx:113-140`, `:335-358`) renders `<AgentTag size="sm" effort={…} state={…} />` (planned, liveness). **C1**: bars 28 x 16, centred on the text line.
    2. Missing state: the card's own hint, now "Orca does not list Codex. Choose another agent on the item page." (`agentLabel`), as `data-tip` on a wrapper span. "No agent chosen…" hint unchanged.
    3. Card-only `px-who` rules in `board.css` that the foot no longer uses go. Update selectors and tips in tests.
  - Tests: existing only.
  - Acceptance: TC4 card part, TC8 board part.
  - Gate: web gate; vitest `src/board/board.test.tsx`; e2e `card-tips board live`.

- [x] 7 E2 fields: names, locked text, helper line, option tiles
  - Deps: 1
  - Files: web/src/assign/Pickers.tsx, web/src/assign/matrix.ts, web/src/assign/matrix.test.ts, web/src/assign/pickers.css, web/src/system/experts.css, web/src/ui/Select.tsx, web/src/ui/Menu.tsx, web/src/system/foreman.ts, web/src/system/foreman.test.tsx, web/e2e/pickers.spec.ts, web/e2e/experts.spec.ts, web/e2e/choose-agent.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: one chooser, same layout for every agent (R3.1-R3.6, R7.1). Read design D11-D15.
  - Steps:
    1. `matrix.ts`: agent options `agentLabel(name)`, model options `modelLabel(agent, id)`, also held values (`:98`, `:108-109`). An unlisted saved model shows its id as given. `AGENT_ONLY` goes.
    2. `Pickers.tsx`: for `l.agentOnly`, Model and Effort show `NONE_OFFERED` "None offered", `data-locked` kept; fields carry no helper. One `<p class="px-pickers__helper">` after the Effort field: `noModels(agentLabel(agent))` "Orca lists no models for OpenCode.". `one()` uses the same names.
    3. `pickers.css`: `.px-pickers__helper` spans every grid column (`grid-column: 1 / -1`), helper text style; gap above it is the grid's `var(--space-3)` (12 px).
    4. `system/experts.css`: remove `.px-exp-form__picks:has([data-locked])`. Phone rule stays.
    5. `ui/Select.tsx`, `ui/Menu.tsx`: option and value tile `Avatar` with `agent={logoFor(x)}` (D13). `system/foreman.ts` labels via `agentLabel`; Codex stays disabled with its helper (NG2).
    6. `experts.spec.ts` test "Codex is saved without a model, and its locked fields stack and fit" becomes "… stay side by side and fit": three fields on one row, helper line below, same on the phone.
  - Tests: as step 6; update others whose strings change (`AGENT_ONLY`, Orca labels).
  - Acceptance: TC1 for P10, P21, P22, P4.
  - Gate: web gate; vitest `src/assign/matrix.test.ts src/system/foreman.test.tsx`; e2e `pickers experts choose-agent`.

- [x] 8 Role rows and role agent dialog
  - Deps: 1, 7
  - Files: web/src/assign/RoleRows.tsx, web/src/assign/roles.css, web/src/item/ConfirmDialog.tsx, web/e2e/role-agents.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: P5 rows with E1, P6 dialog side by side (R2.2, R3.5). Read design D15, D6, Places P5, P6.
  - Steps:
    1. Item Agents panel rows (`RoleRows.tsx:171-187`): `<AgentTag size="sm" effort={…} />`, "No agent" for an entry without agent; level line unchanged.
    2. `ConfirmDialog.tsx`: `size?: DialogSize` prop, default `sm`, passed to `Dialog`. `AgentDialog` passes `md` (560 px).
    3. `roles.css` `.px-roles__pickers`: grid `repeat(3, minmax(0, 1fr))`, `gap: var(--space-3)`, `align-items: start`, helper spans all columns; phone (< 640 px) two columns, Agent field full row. Same as `.px-exp-form__picks`. **C3**: 12 px (`var(--space-3)`) gap above the helper line, as the Expert form.
  - Tests: update `role-agents.spec.ts` selectors and strings.
  - Acceptance: TC1 for P6, TC4 Agents panel part.
  - Gate: web gate; e2e `role-agents`.

- [x] 9 Settings rows and Experts list use E1
  - Deps: 1, 7
  - Files: web/src/system/RoleDefaults.tsx, web/src/system/AiHelp.tsx, web/src/system/settings.css, web/src/system/Experts.tsx, web/src/system/RoleDefaults.test.tsx, web/src/system/AiHelp.test.tsx, web/src/system/Experts.test.tsx, web/e2e/ai-help.spec.ts, web/e2e/settings.spec.ts, web/e2e/experts.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: P7, P8, P9 with E1 sm (R2.2, R2.6). Read design D6, Places P7-P9.
  - Steps:
    1. `RoleDefaults.tsx:177-204`, `AiHelp.tsx:88-139`: row agent = `<AgentTag size="sm" effort={…} />`; `px-set__effort` column and its word go (`settings.css`). "Default: Opus 5.5, medium" via `modelLabel` (`shortOf`).
    2. `Experts.tsx:38-47`, `:66-79`: `<AgentTag size="sm" />` beside the expert name; marks and "Added by …" texts unchanged.
  - Tests: update existing strings and selectors.
  - Acceptance: TC4 Settings part.
  - Gate: web gate; vitest `src/system/RoleDefaults.test.tsx src/system/AiHelp.test.tsx src/system/Experts.test.tsx`; e2e `ai-help settings experts`.

- [x] 10 Item Details: Assignee, Agent and model, Created
  - Deps: 1, 2, 5, 8
  - Files: web/src/item/Details.tsx, web/src/assign/model.ts, web/src/assign/model.test.ts, web/src/item/agentText.test.ts, web/src/item/item.test.tsx, web/e2e/item.spec.ts, web/e2e/role-agents.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: P2, P3, P33, H1, H2 (R2.2, R2.13, R10.7). Read design D4, D19, Places P2, P3, P33.
  - Steps:
    1. P2/H1: `Assignee full` with `term={(h) => <TermLink handle={h} />}` → md, line 3 E3.
    2. P3: `<AgentTag size="sm" effort={…} />` in place of "claude · claude-opus-5-5 · effort medium"; level ("built-in default") stays beside it. `agentLine` (`assign/model.ts:82-85`) goes.
    3. P33/H2 `createdText` (`Details.tsx:60-67`), with **C2**: a `px-kv__by` column. Line 1: "by " + `actorName(a)` (task 5) + " · " + `<span style nowrap>26 Dec 19:07</span>`; the line may break before the date span, never inside it. Line 2: `<TermLink>` alone. Human creator: one line "by you · " + date span. Row stays desktop only (`!mobile`). Three lines are fine.
  - Tests: update existing strings (`agentText.test.ts`, `item.test.tsx`, `model.test.ts`, specs).
  - Acceptance: TC5.
  - Gate: web gate; vitest `src/assign/model.test.ts src/item/agentText.test.ts src/item/item.test.tsx`; e2e `item role-agents`.

- [x] 11 Thread post heads and thread texts
  - Deps: 1, 2, 3
  - Files: web/src/threads/Post.tsx, web/src/threads/text.ts, web/src/threads/threads.test.tsx, web/e2e/threads.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: P15, P16, H6 (R2.8, R4.1, R10.7). Read design D8, D17, Places P15, P16.
  - Steps:
    1. `Post.tsx:72-98`: agent author = `<AgentTag size="sm" who={…} />` with `foreman` from `ActorView.agent.foreman` ("Foreman"); desktop then `<TermLink handle={…} />`; phone no handle, as today. Human posts unchanged.
    2. `threads/text.ts`: `authorText` via `agentModel`; "Claude's turn" (`agentLabel`); "New post from Codex · GPT-5".
  - Tests: update existing strings.
  - Acceptance: TC6.
  - Gate: web gate; vitest `src/threads/threads.test.tsx`; e2e `threads`.

- [x] 12 Assignments tab, drop dialog, Reports actor
  - Deps: 1, 2, 5
  - Files: web/src/assign/AssignTab.tsx, web/src/move/dialogs.tsx, web/src/reports/ReportsTab.tsx, web/src/move/move.test.tsx, web/src/reports/reports.test.tsx, web/e2e/assign.spec.ts, web/e2e/reports.spec.ts, web/e2e/needs.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: P19, P20, P26, P29, H3-H5 (R2.2, R2.13, R10.7). Read design D4, D17, Places P19, P20, P26, P29.
  - Steps:
    1. `AssignTab.tsx`: current assignment `Assignee full` without `term` (H3: no handle, D4); Handle row H4 keeps `<TermLink>` (now E3). Dispatch, Task, Worktree rows unchanged (R10.12).
    2. `move/dialogs.tsx:178-181`: `Assignee full` with `term` → E3 on line 3 (H5); text "Claude's assignment ends …" via `agentLabel`.
    3. `ReportsTab.tsx:37-38` `Actor`: E1 sm through `Assignee`, no own name code. `NeedsPage` (P29) needs no change: check only.
  - Tests: update existing strings and selectors.
  - Acceptance: TC3 on Assignments, Reports, Needs you; TC8 item phone part.
  - Gate: web gate; vitest `src/move/move.test.tsx src/reports/reports.test.tsx`; e2e `assign reports needs`.

- [x] 13 Notices, Next stage text, real actor in "Closed by"
  - Deps: 3, 5, 10
  - Files: web/src/item/Notice.tsx, web/src/item/StageCard.tsx, web/src/item/flag-matrix.test.tsx, web/src/item/item.test.tsx, web/e2e/item.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: P24, P25, P39, H18, H19 (R4.1, R4.4). Read design D22, Places P24, P25, P39.
  - Steps:
    1. `Notice.tsx:72-76`, `:165`: "Claude's terminal is gone", "Waiting for the foreman to start Claude · Opus." (`agentLabel`, `agentModel`).
    2. `Notice.tsx:205-215`: "Closed by" names the real actor through `Who` with `actorText`, like "Abandoned by"; the foreman reads "the foreman". Pause texts unchanged (F12).
    3. `StageCard.tsx:20`: "Code Review by an agent other than Claude." (`agentLabel`).
  - Tests: update existing strings.
  - Gate: web gate; vitest `src/item/flag-matrix.test.tsx src/item/item.test.tsx`; e2e `item`.

- [x] 14 Experts panel, assign dialog, expert chats use E1
  - Deps: 1, 3
  - Files: web/src/item/Experts.tsx, web/src/item/ExpertAssign.tsx, web/src/item/ExpertChats.tsx, web/src/item/Experts.test.tsx, web/src/item/ExpertChats.test.tsx, web/e2e/item-experts.spec.ts, web/e2e/expert-chats.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: P12, P13, P14 (R2.2, R2.10, R3.3, R6.3). Read design D13, Places P12-P14.
  - Shared: `Experts.tsx`, `ExpertAssign.tsx`, `Experts.test.tsx`, `item-experts.spec.ts` with it_1398ec9ec3; `ExpertChats.tsx`, `ExpertChats.test.tsx` with #284. Start only after it_1398ec9ec3 merged and the item branch took `origin/main`.
  - Steps:
    1. `Experts.tsx`: assigned and suggested rows `<AgentTag size="sm" />` (suggested rows: their `agent` is in the data, R2.10); "last by the foreman".
    2. `ExpertAssign.tsx:105-110`: option rows E1 tile (`logoFor`) and expert name, model helper via `modelLabel`.
    3. `ExpertChats.tsx`: asker and expert `AgentTag size="sm"` (`logoFor` fixes `agy`); "stopped by the foreman"; "`<Agent>` ended without an answer" keeps `agentLabel`.
  - Tests: update existing strings and selectors.
  - Acceptance: TC3 on Experts panel and chats.
  - Gate: web gate; vitest `src/item/Experts.test.tsx src/item/ExpertChats.test.tsx`; e2e `item-experts expert-chats`.

- [x] 15 Closeout: full check, design Changelog
  - Deps: 4, 5, 6, 9, 10, 11, 12, 13, 14
  - Files: docs/specs/2026-12-26-agent-display/design.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: whole item green; design records the three corrections.
  - Steps:
    1. Add one Changelog line to `design.md`: "2026-12-26: corrections told to the human before approval (th_7be6771deb): effort bars keep the card size 28 x 16 px, centred on the text line (D6); date and time never break apart, the line may break before the date (D19); role agent dialog 12 px gap above the helper line as the Expert form (D15). Pictures: `images/r2-*.png` at `5cda6e99a`."
    2. `grep -rnE "AGENT_ONLY|px-assignee|px-avatar--codex|agent-codex|agentLine|assigneeName" web/src` prints nothing. `grep -rn "openai-light" web/public` prints nothing.
    3. Run the full web gate: vitest all (`pnpm exec vitest run --maxWorkers=2`), build, `pnpm run e2e --workers=2` all specs, `axe.spec.ts` included. Report failures by name; fix none outside this file: ask.
  - Acceptance: every TC1-TC9 step that a headless check can show holds; `worker_done` lists each spec run and its result.
  - Gate: as step 3.

## Changelog

- 2026-12-26: first draft.
