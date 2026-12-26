---
status: pending-review
createdAt: 2026-12-26T17:30:00Z
updatedAt: 2026-12-26T23:00:00Z
approvedAt: null
---

# Design: Agents look the same everywhere in Pernix

**Spec ID:** 2026-12-26-agent-display
**Requirements:** [requirements.md](./requirements.md) (amended, approved `8fb8bb772`)

## For the human (round 2: what changed since your answer)

1. Effort shows as bars only, no "high" word. Point at the bars for the value; screen readers still say it.
2. The bars sit on the text line, not below it.
3. "No agent" and loading tiles are rounded squares, like the logos.
4. Terminal handles are shortened to one line, "term_3f1c9a2e…". The copy icon always shows next to them. Click the handle to open the terminal, click the icon to copy the full handle.
5. Point at a handle for the full text. Other ids (dispatch, task, worktree path) and handles typed into posts and docs stay whole.
6. Agent, Model and Effort stand side by side for every agent. An agent without models shows "None offered" in both fields and one line below: "Orca lists no models for OpenCode."
7. The role agent dialog is wider, so its three fields stand side by side too. The item edit and new item side panels keep their column.
8. Item Details "Created": "by Codex · GPT-5 · 26 Dec 19:07" on line 1, the handle on line 2.

## Overview

Three shared elements:

- E1 `AgentTag` (in `web/src/ui/Assignee.tsx`) shows an agent. It replaces `Assignee`'s body, the card's `px-who` block and the three role row copies.
- E2 `MatrixPickers` chooses agent, model and effort. It uses R4 names and E1 tiles in its option rows, and the same layout for every agent.
- E3 `TermLink` shows a terminal handle: short text, always-visible copy icon. Every `Who`, `Segs` and E1 md handle goes through it.

One text helper `agentModel` gives the names for text places. The Codex logo joins `LOGOS`. Display only.

Read state (re-checked 2026-12-26 21:00Z): `main` `c4560e7eb`. it_4dffe2cdb3: branch `avataraps/it_4dffe2cdb3-1` head `8770cfa0a` (contains `main` `c4560e7eb`; web since round 1 changed only `item/pr.ts`, `StageCard.tsx`, `item.css`), approved design `docs/specs/2026-12-26-expert-agents/design.md` (D10, D11, D11a). The design builds on that head: `data-locked`, `s.expertAgent`, `only` from Orca's `expert` flag.

```mermaid
graph LR
  Avatar["Avatar (tile)"] --> E1["E1 AgentTag"]
  E1 --> Show["Show places: P1 P2 P3 P5 P7 P8 P9 P12 P14 P15 P19 P20 P21 P26 P29"]
  E1 --> Opt["Select / Menu option row"]
  Opt --> E2["E2 MatrixPickers: P4 P6 P10 P21 P22"]
  Opt --> One["Agent-only selects: P11 P13"]
  Copyable --> E3["E3 TermLink"]
  E3 --> Who["Who: H2 H7-H24"]
  E3 --> Segs["Segs: H25"]
  E3 --> MD["E1 md line 3: H1 H5; rows H4 H6"]
  Names["agentLabel + modelLabel + agentModel"] --> E1
  Names --> Text["Text places: P16-P18 P23-P25 P27 P28 P30 P31 P33-P41"]
```

## Pictures

Real renders: headless Chromium, repo fake server (`web/e2e/fake`), scratch HOME. Before: it_4dffe2cdb3 head `8770cfa0a` as built. After: an uncommitted prototype of this design on that head. Data as Orca gives it: `claude-opus-5-5`, `gpt-5`, `opencode`, `agy`, an unknown `aider · deepseek-r1`, handles `term_` plus a uuid (41 chars).

The 10 for the human (round 2):

| # | Picture | Shows |
|---|---|---|
| 1 | [E2 side by side](images/r2-e2-side-by-side.png) | Expert form with OpenCode before and after, with Claude after, on the phone; role agent dialog with Antigravity before and after |
| 2 | [E1 states](images/r2-e1-states.png) | E1 sm and md: every agent, effort outside the bars, foreman, human, no agent, not started, 4 liveness states, loading; E3 on md line 3; light and dark |
| 3 | [E3 states](images/r2-e3-states.png) | full handle, short handle (whole), hover, keyboard focus, copied; light, dark, phone |
| 4 | [Dense list, desktop](images/r2-dense-history-desktop.png) | item History before and after, E3 and its icon on every line |
| 5 | [Dense list, phone](images/r2-dense-history-phone.png) | the same on the phone |
| 6 | [H2 in Details](images/r2-h2-details.png) | Details before and after: Assignee (H1), Agent and model bars, Created on two lines (H2) |
| 7 | [Thread](images/r2-thread.png) | post heads before and after (H6), foreman named |
| 8 | [Card and Agents panel](images/r2-card-agents.png) | card and item Agents panel before and after, bars only |
| 9 | [Settings](images/r2-settings.png) | Default agents and AI help rows before and after, effort column gone |
| 10 | [Phone](images/r2-phone-board-item.png) | board and item page after; Current assignment without a second handle |

Round 1 pictures (`d1`-`d10`, `after-dark-board-item.png`) stay in `images/` as history. They show effort words, round "No agent" tiles, full handles or stacked fields, and no longer stand for the design.

### Which picture stands for which place (R1.3)

| Picture | Places | Same element, same change |
|---|---|---|
| 1 | P4, P6, P10, P21, P22, P32 | E2 layout, locked text, helper line |
| 2 | P1, P2, P5, P7, P8, P9, P12, P14, P15, P19, P20, P26, P29 | E1 sm or md |
| 2 | P11, P13 | option row with E1 tile (same `Avatar` call) |
| 3 | H1-H25 | E3 |
| 4, 5 | P17, H9, H23 (same `HistoryList` / `Who`) | dense list |
| 6 | P2, P3, P33, H1, H2 | Details |
| 7 | P15, P16, P38, H6, H7, H8 | thread |
| 8 | P1, P5 | card, Agents panel |
| 9 | P7, P8 | Settings rows |
| 10 | P1, P20, H4 | phone |
| Text table below | P16-P18, P23-P28, P30, P31, P33-P41 | R4 names in text, no element |

## Decisions

### E1 `AgentTag`

- **D1. Props.** `who: Who`, `size?: "sm" | "md"` (default `sm`), `effort?: string | null`, `state?: AgentState`, `handle?: ComponentChildren`.
  - `Who = { agent: string; model?: string | null; foreman?: boolean } | "human" | null`. `ActorView`'s agent object and `AssigneeView`'s fit as is.
  - `AgentState = LivenessState | "planned" | "loading"`. One input (R7.2): it_3288ccb3b7 adds a value, not an element.
  - Variants: size, effort shown or not, state. Nothing else (foreman rule 3). `handle` is data: md shows it as E3 when given (R2.13).
- **D2. Tile.** `Avatar` with `logoFor(agent)` inside E1, so `agy` gets the Antigravity logo everywhere (R6.3). Logo agents: PNG or OpenCode mask. Others: letter tile, same size, radius and border (R6.1). Human: "You" letter tile, as today. No agent: dashed empty tile. Loading: grey tile. Both have the logo tile's rounded square, 5 px radius in sm and 7 px in md (R2.11).
- **D3. Visible text (K26, R8).**
  | who | text |
  |---|---|
  | logo agent with model | `modelLabel` ("Opus 5.5", "GPT-5") |
  | logo agent without model | `agentLabel` ("OpenCode") (R8.3) |
  | agent without logo | `agentLabel · modelLabel` ("aider · deepseek-r1") |
  | foreman | "Foreman" (R2.8) |
  | human | "You" |
  | null | "No agent" (R6.2; replaces "Unassigned", "None"; human-owned items still read "You"; coordinator, decided) |
- **D4. md lines.**
  - Line 1: visible text (D3) and effort.
  - Line 2: `agentLabel`, only when line 1 is not already that name (logo agent without model: one line "OpenCode"). The foreman keeps "Foreman" / "Claude".
  - Line 3: E3, only when the caller passes `handle`.
  - Pass `handle`: P2/H1 item Details Assignee (`item/Details.tsx`), P26/H5 drop dialog (`move/dialogs.tsx`). Neither has its own Handle row.
  - No `handle`: P20/H3 Assignments tab current assignment (`assign/AssignTab.tsx`, also the phone overview), because the Handle row H4 below shows it. "You hold this item" panel: human, no handle. Every sm use: no line 3.
  - The item page, Assignments tab and drop dialog write the name under the model. This is where a phone reader reads the name (R8.5).
- **D5. Name for hover and screen readers (R2.5).** `title` and `data-tip` (card tips) and a `px-sr-only` span: "Foreman, Claude, Opus 5.5, effort high, working". Line 1 and line 2 are `aria-hidden`. Line 3 (E3) stays in the accessibility tree: it is a control.
- **D6. Effort, bars only (R2.6, R2.12; replaces round 1 D6).**
  - `EffortIcon` bars after the visible text, no word, in every place with effort: card, Details, Agents panel, Settings rows.
  - The bars carry `title` and `data-tip` "Effort high" (card tips use `data-tip`, as `px-glyph--effort` today, F17). The spoken value is in D5's `px-sr-only` text.
  - An effort outside `LEVELS` ("minimal") shows its word in place of the bars.
  - The bars keep their card size, 28 × 16 px (`EffortIcon` as `px-glyph--effort` today), so they read without the word. Line 1 is `align-items: center` with `min-height: 16px`: the bars sit on the text line, centred on it, not lower (R2.12, foreman correction).
  - The E2 effort picker keeps its words. "effort medium" text (`assign/model.ts:82`) goes.
- **D7. States.**
  - `planned`: tile at 55 % with a dashed outline, grey text (card today).
  - Liveness dot on the tile: working green, idle hollow ring, blocked amber, gone red, unknown none. Blocked is amber everywhere (cards red today, `Assignee` amber), so blocked and gone differ (coordinator, decided).
  - `loading`: grey tile plus one grey bar of 56 px (md: two bars), the same height as a loaded E1 (R2.9).
- **D8. Foreman.** Its agent's logo, text "Foreman". Data: `ActorView.agent.foreman` (posts, history). `AssigneeView` carries no foreman flag: Assignee places show the agent as today (NG1).

### Codex logo

- **D9.** `web/public/agents/codex.png` = [assets/codex.png](assets/codex.png): 512×512 RGB no alpha, black mark from `at_1906db2449` drawn at 66 % of the tile on opaque white (R5.1, R5.2). `LOGOS` adds `codex`. `.px-avatar--codex` and `--agent-codex` go (R5.3). `openai-light.png` does not ship (R5.6).
- **D10. Tile edge (R5.4, R5.5).** Every logo tile gets the 1 px `--border` edge OpenCode has today (`.px-avatar--agent`, `box-sizing: border-box`). Light: the white tile's edge shows on card, panel, select and dialog. Dark: the white tile stands out and the edge barely shows. Claude and Antigravity tiles keep their look; the edge sits on their own colour.

### E2 `MatrixPickers`

- **D11. Kept:** fields, choices, defaults, refusals, notices, `only`, `asGiven`, read-only held values while Orca's list loads (R3.6), `data-locked` on locked fields.
- **D12. Names.** Agent options use `agentLabel(name)` and model options use `modelLabel(agent, id)`. Held values use the same (`matrix.ts:98`, `:108-109`, `Pickers.tsx` `one()`). Orca's `label` is no longer shown. A saved model Orca does not list shows its id as given, with today's helper (R7.1).
- **D13. Option rows (R3.3, R3.4, P32).** `Select` and `Menu` draw the agent part of an option and of the field value with E1's tile (`Avatar` + `logoFor`, as today), the option label beside it. P11 foreman card: same rows, labels from `agentLabel`, Codex still disabled with its helper (NG2). P13 expert select: E1 tile and expert name, model helper via `modelLabel`.
- **D14. Locked fields (R3.5).**
  - For an agent without models (`l.agentOnly`), Model and Effort show `NONE_OFFERED` "None offered". It is the existing text for a model without effort levels, about 85 px wide, and fits the narrowest field (≈150 px) with its lock icon.
  - One helper line below all fields: `noModels(agentLabel(agent))` "Orca lists no models for OpenCode." (R4 name).
  - It is a `p.px-pickers__helper` after the Effort field, spanning every grid column. The fields themselves get no helper.
  - `AGENT_ONLY` ("Agent only, no model/effort choice") goes.
- **D15. One layout for every agent (R3.5).**
  - Remove `.px-exp-form__picks:has([data-locked])` (`system/experts.css:101-104`). The Expert form (P10) stays three columns for every agent. On the phone it stays as today: Agent on its own row, Model and Effort in two columns.
  - Role agent dialog (P6): `.px-roles__pickers` (`assign/roles.css:53-57`) becomes the same grid as the Expert form, with the same phone rule. `Confirm` (`item/ConfirmDialog.tsx`) gets a `size?: DialogSize` prop (default `sm`). `AgentDialog` passes `md` (560 px), so three fields fit with the agent name whole. The gap above the helper line is the grid gap only, the same as in the Expert form: today each field in `.px-roles__pickers` keeps an empty 16 px `.px-field__helper` slot, so `.px-roles__pickers .px-field__helper:empty { display: none; }` removes it (foreman correction).
  - Side panels P4 (Details inline editor), P21, P22 keep their single column for every agent, with the same locked text and helper line.

### E3 `TermLink` (Requirement 10)

- **D16. Props.** `handle: string`. No variants, no size: one look everywhere. It lives in `web/src/ui/TermLink.tsx` and keeps its name and its callers (`Who`, `Segs`, `AssignTab`, `Post`, E1 md).
  - Visible text `shortHandle(handle)`: `term_` + 8 chars + "…" (13 chars + ellipsis). A handle of 13 chars or fewer shows whole, without ellipsis (R10.2).
  - Click on the text: `focusOrCopy` as today (R10.3). Accessible name "Focus terminal `<full handle>`". `title` is the full handle (R10.5).
  - Copy icon: `Copyable` with two new props, `label` ("Copy handle") and `shown` (true). `shown` adds `.px-copyable--shown`, which keeps `.px-copy` at opacity 1. Colour stays `--ink-2`, hover `--ink`. Touch keeps the 24 px rule (R10.4). Every other `Copyable` keeps hover/focus showing (F14). The icon copies the full handle.
  - `.px-copyable--shown` and the button get `white-space: nowrap`. `.px-copyable` is already `inline-flex`, so E3 never breaks inside and its icon never wraps away. A line may break before E3 (R10.6). Width is the same with or without the icon (R10.11).
  - States: rest, hover (link underline, icon `--ink`), keyboard focus (focus ring on the link or the icon), copied (icon turns to the green check for `HOLD_MS`, as today), touch (24 px icon). Short handle: whole text.
- **D17. Places (R10.7).** Every H1-H25 place gets E3 without its own code:
  - Through `Who`: H2, H7-H24.
  - Through `Segs`: H25.
  - As E1 md line 3: H1, H5.
  - Directly: H4 (Assignments tab Handle row) and H6 (post head, desktop; the phone still shows no handle).
  - H3: no handle (D4), so it is not shown twice.
  - Text before E3 keeps R4 names: "Codex · GPT-5 · `term_b82e6f14…`".
- **D18. Not E3.** H26, H31, H32 (typed markdown) stay as typed via `upgradeHandles` (R10.8). H27 stays a button (R10.9). H28-H30 dispatch and task ids and H33 the worktree path stay whole with `Copyable` / `PathLink`, hover icon (R10.12).
- **D19. H2, Details Created row.** `createdText` (`item/Details.tsx:60-67`) renders two lines in a `px-kv__by` column:
  - Line 1: "by Codex · GPT-5 · 26 Dec 19:07" (`actorText` without the handle, then the time). Date and time sit in one `white-space: nowrap` span: they never break apart. In the 186 px value column the line may break before the date, so line 1 takes at most two lines (foreman correction).
  - Line 2: E3 alone.
  - A human creator keeps one line, "by you · 26 Dec 19:07". The row stays desktop only (`!mobile`), as today.
- **D20. Phone lines (R10.6).** H8-H11, H14, H18, H19 and H22-H24 wrap before E3 on the phone, and E3 stays whole on its own line end. Picture 5 shows it for H9.

### Text

- **D21. `agentModel(agent, model)`** in `web/src/text/labels.ts`: `agentLabel` · `modelLabel`, model left out when none or `default` ("Codex · GPT-5", "OpenCode"). All text places use it or `agentLabel` (R4.1, R4.3). Foreman: "Foreman" at the start of a line, "the foreman" inside a sentence (R4.4).
- **D22. Real actor (R4.4).** P39 "Closed by …" names the actor through `Who`, like "Abandoned by". The foreman reads "the foreman". P27 `approverText("foreman")` reads "the foreman".

### Card

- **D23.** Card foot = E1 sm with effort and state. The missing state keeps the card's own hint ("Orca does not list Codex. Choose another agent on the item page.") as the card's tip on a wrapper span. It is card text, not an E1 variant. `px-who` rules stay for `IconSheet` only (F12).

## Places

| # | Uses | After | Reason when not E1/E2 |
|---|---|---|---|
| P1 | E1 sm, effort, state | Logo + "Opus 5.5" + bars, dot | |
| P2 | E1 md, state, handle (E3) | "Opus 5.5" / "Claude" / `term_3f1c9a2e…` | |
| P3 | E1 sm, effort | replaces "claude · claude-opus-5-5 · effort medium"; level ("built-in default") stays beside it | |
| P4 | E2 (column) | | |
| P5 | E1 sm, effort | "No agent" for an entry without agent | |
| P6 | E2 (3 columns, dialog `md`) | | |
| P7 | E1 sm, effort | `px-set__effort` column goes; "Default: Opus 5.5, medium" via `modelLabel` | |
| P8 | E1 sm, effort | as P7 | |
| P9 | E1 sm | marks and "Added by …" text as today | |
| P10 | E2 (3 columns) | fill-in texts already `agentLabel` | |
| P11 | Select, E1 tile rows | | chooses an agent only (R3.3) |
| P12 | E1 sm | suggested rows show E1 too (R2.10): their `agent` is in the data; "last by the foreman" | |
| P13 | Select, E1 tile rows | | chooses an expert, agent is its part (R3.3) |
| P14 | E1 sm | asker and expert, `logoFor` fixes `agy`; "stopped by the foreman" | |
| P15 | E1 sm, E3 (H6) | foreman posts read "Foreman"; human posts unchanged | |
| P16 | text + E3 (H7) | "Claude's turn", "New post from Codex · GPT-5", "opened by" `actorText` | sentence in a list line |
| P17 | text + E3 (H9) | "Codex · GPT-5 · `term_b82e6f14…`", "Foreman · `term_4375a187…`", "Assigned Claude · Opus", "Product agent: Codex · GPT-5 · high", "Assignment of Codex finished" | long lines (foreman lean) |
| P18 | text + E3 (H10, H11) | `actorText` | long line |
| P19 | E1 sm (round reviewer), text + E3 (H12-H14) | "Reviewed by Codex · GPT-5 · `term_b82e6f14…`" | "by" lines are sentences |
| P20 | E1 md (current, no `handle`: own Handle row H4 with E3), sm (table) | | |
| P21 | E2 (column) + E1 sm (locked assignee) | | |
| P22 | E2 (column) | | |
| P23 | text | "Assigned to Claude" | banner sentence |
| P24 | text | "Claude's terminal is gone", "start Claude · Opus" | notice sentence |
| P25 | text | "other than Claude" | sentence |
| P26 | E1 md with `handle` (E3, H5) + text | "Claude's assignment ends …" | |
| P27 | text | "Approved by the foreman", "by Codex", empty doc names `agentLabel` | record line |
| P28 | text + E3 (H20, H21) | `actorText` | long line |
| P29 | E1 sm, state | | |
| P30 | text + E3 (H22-H24) | `whoText` copy follows `actorText`; "QA agent: Codex · GPT-5 · high" | long lines |
| P31 | text | "An assignee: Codex · GPT-5" | refusal sentence |
| P32 | E1 tile in option rows | | |
| P33 | text + E3 (H2) | two lines, D19 | key-value line |
| P34-P38, P40 | text + E3 (H15-H17, H8, H24) | `actorText` / `refText`: "by Codex · GPT-5 · `term_b82e6f14…`" (`refText` P34: no handle) | key-value lines with time |
| P39 | text + E3 (H18, H19) | "Closed by Codex · GPT-5 · `term_b82e6f14…`" (real actor) | notice sentence |
| P41 | text | "Changed to Opus 5.5", "Changed to Claude" | field note |

## Handles

| # | Uses | Through |
|---|---|---|
| H1 | E3 | E1 md line 3 (`item/Details.tsx`) |
| H2 | E3 on line 2 | `createdText`, D19 |
| H3 | none | D4: Handle row H4 shows it |
| H4 | E3 | `TermLink` in `assign/AssignTab.tsx` |
| H5 | E3 | E1 md line 3 (`move/dialogs.tsx`) |
| H6 | E3 (desktop) | `TermLink` in `threads/Post.tsx`; phone: no handle, as today |
| H7-H24 | E3 | `Who` |
| H25 | E3 | `Segs` |
| H26, H31, H32 | as typed | `upgradeHandles` (R10.8) |
| H27 | button | no handle (R10.9) |
| H28-H30 | `Copyable` whole | ids, not handles (R10.12) |
| H33 | `PathLink` whole | path (R10.12) |

## Code reuse

- **`Avatar`, `LOGOS`, `logoFor`** (`web/src/ui/Avatar.tsx`): E1's tile, unchanged API.
- **`Assignee`** (`web/src/ui/Assignee.tsx`): the file holds E1. `Assignee` stays as a 10-line adapter `AssigneeView` → E1 and passes `handle` only when the caller gives `term`. Callers keep their code, except the `AssignTab` current assignment, which drops `term` (D4).
- **`TermLink`, `Copyable`, `Who`, `Segs`** (`web/src/ui/TermLink.tsx`, `Copyable.tsx`, `Who.tsx`): E3 is `TermLink` with `shortHandle`. `Copyable` gets `label` and `shown`. `Who` and `Segs` are unchanged.
- **`agentLabel`, `modelLabel`** (`web/src/text/labels.ts:176-208`): the only name functions.
- **`EffortIcon`, `LEVELS`** (`web/src/board/glyphs.tsx:70-80`): moved to `web/src/ui/EffortIcon.tsx` so `ui/` does not import `board/`. `board/glyphs.tsx` re-imports them.
- **`MatrixPickers`, `lists`, `NONE_OFFERED`, `noModels`** (`web/src/assign/Pickers.tsx`, `matrix.ts`): E2.

## Components and interfaces

Files that change (web only):

- `ui/Assignee.tsx` (E1 `AgentTag`, `whoVisible`, `whoTip`, `Assignee` adapter), `ui/atoms.css` (`px-agent*`; `px-assignee*` and `.px-avatar--codex` go; tile edge; square empty and loading tiles), `ui/tokens.css` (`--agent-codex` goes), `ui/Avatar.tsx` (`LOGOS` + codex), `ui/EffortIcon.tsx` (new, moved), `ui/Select.tsx`, `ui/Menu.tsx` (tile from E1's `Avatar` call), `public/agents/codex.png` (new).
- `ui/TermLink.tsx` (`shortHandle`, E3), `ui/Copyable.tsx` (`label`, `shown`), `ui/link.css` (`.px-copyable--shown`).
- `board/Card.tsx`, `board/board.css`, `board/glyphs.tsx`.
- `assign/RoleRows.tsx` (`AgentDialog` size `md`), `assign/roles.css` (grid), `assign/AssignTab.tsx` (no `term`), `assign/Pickers.tsx` (locked text, helper line), `assign/pickers.css` (`.px-pickers__helper`), `assign/matrix.ts` (`AGENT_ONLY` goes, names), `assign/model.ts` (`agentLine` goes).
- `item/ConfirmDialog.tsx` (`size` prop), `item/Details.tsx` (`createdText` two lines, agent row), `item/Experts.tsx`, `item/ExpertChats.tsx`, `item/ExpertAssign.tsx`, `item/Notice.tsx`, `item/StageCard.tsx`.
- `system/RoleDefaults.tsx`, `system/AiHelp.tsx`, `system/Experts.tsx`, `system/experts.css` (stacking rule goes), `system/foreman.ts`, `system/system.css` (effort column goes).
- `threads/Post.tsx`, `threads/text.ts`.
- `text/labels.ts` (`agentModel`), `text/history.ts`, `text/roles.ts`, `text/pre.ts`, `text/review.ts`, `docs/model.ts`, `form/text.ts`, `form/note.ts`, `project/text.ts`, `reports/ReportsTab.tsx`, `move/dialogs.tsx`.

Size: `text/labels.ts`, `Avatar`, `TermLink` and `Copyable` are already on the entry (card, `Who`). `EffortIcon` moves within the entry graph. No new entry import or preload path. The implementation checks `web/scripts/size-limits.mjs` and asks with numbers if a line needs raising.

## Data and wire changes

None. No API, CLI, store or protocol change (NG1, NG3).

## Error handling

| Case | Result |
|---|---|
| Agent id with no display name | `agentLabel` returns the id as Orca gives it (R4.2), letter tile |
| Model id `modelLabel` does not know | the id after the last `/`, as today |
| `codex.png` fails to load | `img` alt text "Codex", tile keeps its size |
| Orca's list not read yet | E2 held values read-only with names, height kept (R3.6) |
| Agent data not loaded | E1 `state="loading"` keeps size (R2.9) |
| Handle shorter than the cut | E3 shows it whole, no ellipsis (R10.2) |
| Terminal focus fails | `focusOrCopy` copies the full handle with the tooltip, as today |

## Unit tests

Few, per the ruling "do not add more tests than necessary":

- `web/src/ui/atoms.test.tsx`: `whoVisible` and `whoTip` table (logo agent, no model, unknown agent, foreman, human, null, `agy`); E1 effort renders bars with `title` "Effort high", the word for "minimal".
- `web/src/ui` link tests: `shortHandle` (41-char handle cut to 13 + "…", short handle whole); E3 copy button named "Copy handle" with `px-copyable--shown`; a plain `Copyable` keeps "Copy `<text>`" without it.
- `web/src/text/labels` tests: `agentModel` ("Codex · GPT-5", "OpenCode", default model).
- Update existing text tests whose strings change (`history`, `threads/text`, `pre`, `review`, `roles`, card tips, `AGENT_ONLY` uses).

## Integration tests

- Existing Playwright specs that read agent text, `px-who`, full handle text or `AGENT_ONLY` (`card-tips`, `board`, `item`, `assign`, `ai-help`, `experts`, `foreman`, `choose-agent`, `copy`, `threads`) move to E1/E3 selectors and new strings.
- `experts.spec.ts` "Codex is saved without a model, and its locked fields stack and fit" changes to "… stay side by side and fit": three fields on one row, helper line below, the same on the phone.
- One check that E3's copy icon is visible without hover (desktop) and that a dispatch id's icon is not.
- `axe.spec.ts` stays green on every changed page.

## Open questions

None.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: d4, d6, d10 and the dark board and item picture rendered; d1, d8 redone with real `term_<uuid>` handles; dark links that pointed to missing files replaced by one picture. Submitted for review.
- 2026-12-26: coordinator review: E1 md line 2 only when line 1 is not the agent name; `handle` only where the page has no Handle row (D4 lists places); Q1 ("No agent") and Q2 (blocked amber) moved to D3 and D7. Re-rendered d1, d4, d10.
- 2026-12-26: round 2 after the human's answer (th_7be6771deb) and the amended requirements (`8fb8bb772`). Changes:
  - Effort bars only (D6), aligned to the text, and square "No agent" and loading tiles (D2, D7).
  - E3 `TermLink` with short handle and always-visible "Copy handle" icon (D16-D20), with a Handles table.
  - E2 side by side for every agent, with "None offered" and one helper line; stacking rule removed; role dialog `md` (D14, D15).
  - H2 on two lines (D19).
  - Read state moved to `8770cfa0a`. 10 new `r2-` pictures replace the round 1 list. Thread text replaced by round 2 changes.
- 2026-12-26: foreman corrections while the human answers round 2: D6 bars at card size 28 × 16 on the text line; D19 date and time nowrap, break only before the date; D15 role dialog helper gap equal to the Expert form. Re-rendered r2-e1-states, r2-e2-side-by-side, r2-h2-details, r2-card-agents, r2-settings, r2-phone-board-item.
