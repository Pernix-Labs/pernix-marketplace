---
status: approved
createdAt: 2026-12-26T21:32:00Z
updatedAt: 2026-12-26T21:32:00Z
approvedAt: 2026-12-26T21:33:33Z
---

# Test cases: Agents look the same everywhere in Pernix

**Spec ID:** 2026-12-26-agent-display

Inputs: [requirements.md](./requirements.md) (approved), [design.md](./design.md) (human-approved, `4665873a3`). Foreman rule: few cases, compare each built screen with the ten `r2-` pictures, one flow for handles, one for pickers. Project ruling: no more tests than necessary.

## Preconditions

- **Headless only.** Playwright from `web/` (`pnpm run e2e`, scrubbed env, `HOME` = `web/.cache/home`), Chromium headless, against the repo fake server `web/e2e/fake/server.ts` (`startFake`). Scratch data dir from `mktemp -d`. Never the installed `pernixd`, its data dir, `~/.pernix`, `~/.local/bin`, `~/Library/LaunchAgents`, the live Orca socket, or the real `orca`, `claude`, `agy`, `opencode`. `unset CLAUDE_CONFIG_DIR` and every `ORCA_*` as explicit `unset` lines. No browser extension, desktop or computer-use tools.
- **pnpm.** `pnpm_config_store_dir` and `pnpm_config_cache_dir` exported into a `mktemp -d` scratch dir, `pnpm_config_verify_deps_before_run=false`; `pnpm store path` prints the scratch dir. Web built from the branch head under test.
- **Sizes and themes.** Desktop 1440 × 900 (`desktop` project), phone 393 × 852 (`mobile` project). Light and dark via `page.emulateMedia({ colorScheme })`. Each case names which.
- **Data (seed set S)**, set through `startFake` setters (`setBoard`, `setItem`, `setSystem`, `setItemExperts`, `setGlobalExperts`, `setAiHelp`, agents matrix) in a scratch spec, not committed:
  - Agents as Orca gives them: `claude` / `claude-opus-5-5`, `codex` / `gpt-5`, `opencode` (no models), `agy` (no models), unknown `aider` / `deepseek-r1`; efforts `high`, `medium`, `minimal`.
  - Handles: `term_` + uuid (41 chars), plus one short handle `term_ab12` (≤ 13 chars).
  - Item A (Codex, `gpt-5`, high, working) created by Codex at `26 Dec 19:07`, with history lines by Codex, Claude, foreman, human, each with a handle; a thread with posts by Codex, the foreman and the human; one dispatch id `ctx_` + 12 hex and one task id on its Assignments tab.
  - Board cards, one per E1 state: Claude, Codex, Codex `minimal`, OpenCode, `agy`, aider, foreman, human, no agent, not started, working, idle, blocked, gone, loading.
- **Reference pictures** in `images/`. Where the head files differ from the approved renders, the head files (commit `5cda6e99a`) are the reference: `r2-e1-states`, `r2-e2-side-by-side`, `r2-h2-details`, `r2-card-agents`, `r2-settings`, `r2-phone-board-item`. They carry the three binding foreman corrections (th_7be6771deb):
  - C1: effort bars at card size 28 × 16 px, centred on the text line.
  - C2: date and time in one `nowrap` span ("26 Dec 19:07"), the line may break before the date only; Details Created may take three lines.
  - C3: role agent dialog has the same 12 px gap above the helper line as the Expert form.
- **Compare** = screenshot of the built screen beside the reference "after" panel: same elements, text, order, tile shape and alignment. Pixel identity not required (fixture text differs).
- **Not run as cases:** R1.1-R1.5 and R9.1-R9.4 (doc and approval gates, checked on the board), R2.10 and R8.4 (design decisions), R10.9 (H27 stays a button, checked in review), R7.2 (code structure, checked in review), R10.10 (CLI unchanged, checked in review).

## Cases

### TC1 Pickers: side by side for every agent

Covers: R3.1, R3.2, R3.3, R3.4, R3.5, R3.6, R4.1, R7.1

Reference: `r2-e2-side-by-side.png` (C3 applies).

1. Desktop, light. Settings, new Expert dialog (P10). Choose each agent in turn: Claude, Codex, OpenCode, Antigravity. Open the Agent list (P32) once.
2. Same with a saved expert whose model Orca does not list.
3. Item A, Agents panel, role agent dialog (P6) for Team lead. Choose Antigravity, then Claude. Measure the gap from the fields' bottom to the helper line here and in step 1.
4. Item A edit panel (P4), new item form (P22), item agent field (P21): choose OpenCode.
5. Delay `GET /api/agents` in the fake; open step 1 and step 3 dialogs while it loads.
6. Phone: steps 1 and 3 with OpenCode.
7. Foreman card agent select (P11) and item expert select (P13): open both lists.

Expected: matches the reference after panels. Agent, Model, Effort stay on one row in P10 and P6 for every agent; locked fields read "None offered", one helper line "Orca lists no models for OpenCode." / "… for Antigravity."; no "Agent only, no model/effort choice". Option rows and field value show E1 tile and R4 name. Same agents, models, efforts, defaults and refusals as `main`. Unlisted model shows as given. Gap above helper line equal in P6 and P10 (12 px, C3). Side panels keep one column with the same locked text and helper line. Field height unchanged while loading. Phone: same layout for every agent. P11 and P13 rows show E1 tile and R4 name, Codex still disabled with its helper in P11.

### TC2 Handles: click, copy, tooltip, phone

Covers: R10.1, R10.2, R10.3, R10.4, R10.5, R10.6, R10.8, R10.11, R10.12, R2.13

Reference: `r2-e3-states.png`.

1. Desktop, light. Item A, History. Read one handle: text, `title`, accessible name. Hover, then Tab to the link and to the icon.
2. Click the handle text. Fake records the focus request.
3. Click the copy icon. Read clipboard.
4. Item with short handle `term_ab12`.
5. Assignments tab: hover off, look at the dispatch id, task id and worktree path icons; then hover one.
6. Thread post with a handle typed in its markdown.
7. Repeat 1 and 3 in dark. Phone: tap the icon, measure its box.

Expected: matches reference. Text `term_` + 8 chars + "…", short handle whole without ellipsis. Tooltip and name give the full 41-char handle. Click opens the terminal as today (`focusOrCopy`). Icon visible without hover, `--ink-2`, name "Copy handle", copies the full handle, green check after. Width same with and without the icon. E3 never breaks inside, icon never wraps away. Dispatch, task ids and path stay whole, icon on hover/focus only. Typed handle stays full text with link and copy as today. Phone touch target 24 px.

### TC3 E1 states on built screens

Covers: R2.1, R2.2, R2.4, R2.5, R2.6, R2.7, R2.8, R2.9, R2.11, R2.12, R6.1, R6.2, R6.3, R7.1, R8.1, R8.2, R8.3

Reference: `r2-e1-states.png` (C1 applies).

1. Desktop, light. Board with seed cards (E1 sm). Item page Details Assignee for Claude, Codex, OpenCode, `agy`, aider, human, no agent (E1 md).
2. Hover each tile; read each accessible name.
3. Delay the item fetch; screenshot loading, then loaded, compare boxes.
4. Repeat 1 in dark.

Expected: each row of the reference matches its card / Details: logo agent with model shows model only ("Opus 5.5", "GPT-5"); without model shows name; aider shows "aider · deepseek-r1" on a letter tile of logo size, shape and border; `agy` shows the Antigravity logo; foreman reads "Foreman"; human "You"; no agent one dashed rounded-square tile "No agent" everywhere; not started dimmed dashed; liveness dots working green, idle ring, blocked amber, gone red. Effort bars only, 28 × 16 px, centred on the text line (C1); "minimal" as word. Tooltip and name give agent, model, effort, state. Loading tile rounded square, same size as loaded. Model text same on card and Details.

### TC4 Card, Agents panel and Settings rows

Covers: R2.2, R2.6, R2.12, R8.1, R8.2, R8.6

Reference: `r2-card-agents.png`, `r2-settings.png` (C1 applies).

1. Desktop, light. Board card of item A, hover the effort bars. Item A Agents panel.
2. Settings: Default agents rows (P7) and AI help row (P8).
3. Repeat in dark.

Expected: matches the after panels. Bars only, tooltip "Effort high", no "effort medium" text and no effort column in Settings. K26: logo plus model, name in tooltip.

### TC5 Item Details: Assignee and Created

Covers: R2.2, R2.13, R4.1, R10.7

Reference: `r2-h2-details.png` (C2 applies).

1. Desktop 1440, light. Item A Details. Then a human-created item.
2. Narrow the value column: set viewport to 1024 wide.
3. Repeat 1 in dark.

Expected: matches the after panel. Assignee E1 md: "GPT-5" / "Codex" / E3. Agent row with bars. Created: "by Codex · GPT-5 ·" then "26 Dec 19:07" never split; break only before the date; E3 alone on the last line; at most three lines (C2). Human creator: one line "by you · 26 Dec 19:07".

### TC6 Thread post heads

Covers: R2.8, R4.1, R4.4, R10.7

Reference: `r2-thread.png`.

1. Desktop, light. Item A thread. Then phone.

Expected: matches the after panel. Codex post head shows E1 sm and E3; foreman post reads "Foreman"; human post unchanged; thread list line names "Codex · GPT-5". Phone: no handle in post head.

### TC7 Dense History, desktop and phone

Covers: R2.3, R4.1, R4.3, R4.4, R10.6, R10.7, R10.13

Reference: `r2-dense-history-desktop.png`, `r2-dense-history-phone.png`.

1. Desktop, light. Item A History tab. Then phone, light.

Expected: matches the after panels. Each line "Codex · GPT-5 · `term_b82e6f14…`" style, foreman "Foreman", sentences say "the foreman", E3 with visible icon on every line. Phone: lines wrap before E3, E3 whole at line end.

### TC8 Phone board and item page

Covers: R8.5, R10.7, R2.2

Reference: `r2-phone-board-item.png` (C1 applies).

1. Phone, light. Board, then item A overview and Assignments tab.

Expected: matches the after panels. Card E1 sm with bars; item page writes the agent name under the model; Current assignment without a handle, Handle row below shows E3 once.

### TC9 Codex tile edge and agent names

Covers: R4.1, R4.2, R5.1, R5.2, R5.3, R5.4, R5.5, R5.6

1. Check `web/dist/agents/codex.png`: square 400-560 px, no alpha, mark 60-72 % of width; no `openai-light.png` in `web/dist`.
2. Desktop, light: Codex tile on card, Agents panel, select option, dialog. Then dark.
3. On every screen of TC1-TC8, collect visible text, `title`, `data-tip` and accessible names; search for `claude`, `codex`, `opencode`, `agy`, `claude-opus-5-5`, `foreman` as whole words outside handles.
4. Run existing `axe.spec.ts`.

Expected: Codex shows the black logo on a white tile, no green "C"; tile edge visible on white and light grey surfaces in light; tile readable in dark. Names read Claude, Codex, OpenCode, Antigravity; aider shown by its id; no raw id or "foreman" lower-case at line start. axe green.

## Changelog

- 2026-12-26: first draft, 9 cases.
