---
status: pending-review
createdAt: 2026-12-26T17:30:00Z
updatedAt: 2026-12-26T19:45:00Z
approvedAt: null
---

# Design: Agents look the same everywhere in Pernix

**Spec ID:** 2026-12-26-agent-display
**Requirements:** [requirements.md](./requirements.md)

## For the human (thread text)

1. Every agent shows the same way: its logo, then the model ("Opus 5.5"), then effort as bars and a word ("▮▮▮ high").
2. One element shows an agent (E1) and one chooses agent, model and effort (E2). Same look on cards, item page, Settings, threads and forms.
3. Codex gets its real logo on a white tile. The green "C" goes.
4. Names are the same everywhere: Claude, Codex, OpenCode, Antigravity, and short model names ("GPT-5", not "gpt-5").
5. Point at a logo for its name. On the phone, the item page writes the agent's name under the model.
6. The foreman shows as "Foreman" with its agent's logo. Posts no longer pass the foreman off as a plain Claude.
7. Goes away: three copies of the role row, three ways to show effort, raw ids like "claude-opus-5-5", "codex · gpt-5", "Closed by the foreman" for agents that are not the foreman.
8. Plain text stays in long lines: history, attachments, rulings, notes, "by …" lines, notices. A logo there would crowd the line. They use the same names: "Codex · GPT-5 · term_b82e6f14-…".
9. Nothing new to choose, no new data, no command line change.

## Overview

E1 `AgentTag` (in `web/src/ui/Assignee.tsx`) replaces `Assignee`'s body, the card's `px-who` block and the three role row copies. E2 is `MatrixPickers` as it is, with R4 names in its options and E1 in its option rows. One text helper `agentModel` gives the names for text places. Codex logo joins `LOGOS`. Display only.

Read state (re-checked 2026-12-26 19:00Z): `main` `0b5aa6574` (no `web/` change since `5da35cf6b`). it_4dffe2cdb3: branch `avataraps/it_4dffe2cdb3-1` head `2e64201d7` (web unchanged since `d8d70baf6`), approved design `docs/specs/2026-12-26-expert-agents/design.md` (D10, D11, D11a). Design builds on that head: `data-locked`, `s.expertAgent`, `only` from Orca's `expert` flag.

```mermaid
graph LR
  Avatar["Avatar (tile)"] --> E1["E1 AgentTag"]
  E1 --> Show["Show places: P1 P2 P3 P5 P7 P8 P9 P12 P14 P15 P19 P20 P21 P26 P29"]
  E1 --> Opt["Select / Menu option row"]
  Opt --> E2["E2 MatrixPickers: P4 P6 P10 P21 P22"]
  Opt --> One["Agent-only selects: P11 P13"]
  Names["agentLabel + modelLabel + agentModel"] --> E1
  Names --> Text["Text places: P16-P18 P23-P25 P27 P28 P30 P31 P33-P41"]
```

## Pictures

Real renders: headless Chromium, repo fake server (`web/e2e/fake`), scratch HOME, `main` build (before) and an uncommitted prototype of this design (after). Data: names, models and terminal handles as Orca gives them (`claude-opus-5-5`, `gpt-5`, `opencode`, `agy`, an unknown `aider · deepseek-r1`, handles `term_` plus a uuid). Prototype base: it_4dffe2cdb3 head `2e64201d7`.

The 10 for the human:

| # | Picture | Shows |
|---|---|---|
| 1 | [E1 states](images/d1-e1-states.png) | E1 sm and md, every agent, foreman, human, no agent, not started, 4 liveness states, loading; light and dark |
| 2 | [E2 states](images/d2-e2-states.png) | E2 with Claude, Codex, OpenCode (locked, stacked), unlisted saved model, no agent, loading; light and dark |
| 3 | [Codex logo](images/d3-codex-logo.png) | `codex.png` beside the other logos, sm and md, light and dark |
| 4 | [K26 card and item page](images/d4-k26-card-item.png) | Logo + model on a card; the same agent in item Details and on the phone, name under the model |
| 5 | [Board](images/d5-board-before-after.png) | before / after |
| 6 | [Item overview](images/d6-item-before-after.png) | Recent history, Details, Agents panel: before / after |
| 7 | [Settings](images/d7-settings-before-after.png) | before / after |
| 8 | [Thread](images/d8-thread-before-after.png) | before / after |
| 9 | [Item edit form](images/d9-edit-before-after.png) | before / after, agent list open |
| 10 | [Phone](images/d10-phone-board-item.png) | board and item page after |

Dark (after, not posted): [board and item page](images/after-dark-board-item.png). E1, E2 and the Codex logo show dark in 1-3.

### Which picture stands for which place (R1.3)

| Picture | Places | Same element, same change |
|---|---|---|
| 1 | P1, P2, P5, P7, P8, P9, P12, P14, P15, P19, P20, P26, P29 | E1 sm or md |
| 2 | P4, P6, P10, P21, P22, P32 | E2 |
| 2, 9 | P11, P13 | Select option row with E1 tile |
| 5 | P1 | card |
| 4, 6, 10 | P2, P3, P5, P17 (Recent history), P33 | Details, Agents panel, history lines |
| 7 | P7, P8, P9, P11 | Settings rows |
| 8 | P15, P16, P38 | post head, thread lines |
| 9 | P21, P22, P32 | form pickers |
| Text table below | P16-P18, P23-P28, P30, P31, P33-P41 | R4 names in text, no element |

## Decisions

### E1 `AgentTag`

- **D1. Props.** `who: Who`, `size?: "sm" | "md"` (default `sm`), `effort?: string | null`, `state?: AgentState`, `handle?: ComponentChildren`.
  - `Who = { agent: string; model?: string | null; foreman?: boolean } | "human" | null`. `ActorView`'s agent object and `AssigneeView`'s fit as is.
  - `AgentState = LivenessState | "planned" | "loading"`. One input (R7.2): it_3288ccb3b7 adds a value, not an element.
  - Variants: size, effort shown or not, state. Nothing else (foreman rule 3). `handle` is data: md shows it when given.
- **D2. Tile.** `Avatar` with `logoFor(agent)` inside E1, so `agy` gets the Antigravity logo everywhere (R6.3). Logo agents: PNG or OpenCode mask. Others: letter tile, same size, radius and border (R6.1). Human: "You" letter tile, as today. No agent: dashed empty tile.
- **D3. Visible text (K26, R8).**
  | who | text |
  |---|---|
  | logo agent with model | `modelLabel` ("Opus 5.5", "GPT-5") |
  | logo agent without model | `agentLabel` ("OpenCode") (R8.3) |
  | agent without logo | `agentLabel · modelLabel` ("aider · deepseek-r1") |
  | foreman | "Foreman" (R2.8) |
  | human | "You" |
  | null | "No agent" (R6.2; replaces "Unassigned", "None"; human-owned items still read "You"; coordinator, decided) |
- **D4. md lines.** Line 1: visible text (D3) and effort. Line 2: `agentLabel`, only when line 1 is not already that name (logo agent without model: one line "OpenCode"); foreman keeps "Foreman" / "Claude". Line 3: the handle link, only when the caller passes `handle` (Orca handles are long `term_<uuid>`, they wrap on their own line).
  - Pass `handle`: P2 item Details Assignee (`item/Details.tsx`), P26 drop dialog (`move/dialogs.tsx`). Neither has its own Handle row.
  - No `handle`: P20 Assignments tab current assignment (`assign/AssignTab.tsx`, also the phone overview): its own Handle row below. "You hold this item" panel: human, no handle. Every sm use: no line 3.
  - The item page, Assignments tab and drop dialog write the name under the model. This is where a phone reader reads the name (R8.5).
- **D5. Name for hover and screen readers (R2.5).** `title` and `data-tip` (card tips) and a `px-sr-only` span: "Foreman, Claude, Opus 5.5, effort high, working". Visible parts are `aria-hidden`.
- **D6. Effort, one way (R2.6).** Bars (`EffortIcon`) + word ("▮▮▮ high") after the text, in every place with effort: card, Details, Agents panel, Settings rows. Bars alone fail on the phone (no hover); the word alone loses the scale. Efforts outside `LEVELS` ("minimal") show the word only. "effort medium" text (`assign/model.ts:82`) goes.
- **D7. States.** `planned`: tile at 55 % with dashed outline, grey text (card today). Liveness dot on the tile: working green, idle hollow ring, blocked amber, gone red, unknown none. Blocked is amber everywhere (cards red today, `Assignee` amber), so blocked and gone differ (coordinator, decided). `loading`: grey tile + grey bar 56 px, same height as a loaded E1 (R2.9).
- **D8. Foreman.** Its agent's logo, text "Foreman". Data: `ActorView.agent.foreman` (posts, history). `AssigneeView` carries no foreman flag: Assignee places show the agent as today (NG1).

### Codex logo

- **D9.** `web/public/agents/codex.png` = [assets/codex.png](assets/codex.png): 512×512 RGB no alpha, black mark from `at_1906db2449` drawn at 66 % of the tile on opaque white (R5.1, R5.2). `LOGOS` adds `codex`. `.px-avatar--codex` and `--agent-codex` go (R5.3). `openai-light.png` does not ship (R5.6).
- **D10. Tile edge (R5.4, R5.5).** Every logo tile gets the 1 px `--border` edge OpenCode has today (`.px-avatar--agent`, `box-sizing: border-box`). Light: white tile edge visible on card, panel, select and dialog. Dark: white tile stands out, edge barely shows. Claude and Antigravity tiles keep their look; the edge sits on their own colour.

### E2 `MatrixPickers`

- **D11. Kept:** fields, choices, defaults, refusals, notices, `only`, `asGiven`, read-only held values while Orca's list loads (R3.6), `data-locked` stacking from it_4dffe2cdb3 (R3.5).
- **D12. Names.** Agent options `agentLabel(name)`, model options `modelLabel(agent, id)`, held values the same (`matrix.ts:98`, `:108-109`, `Pickers.tsx` `one()`). Orca's `label` is no longer shown. A saved model Orca does not list shows its id as given with today's helper (R7.1).
- **D13. Option rows (R3.3, R3.4, P32).** `Select` and `Menu` draw the agent part of an option and of the field value with E1's tile (`Avatar` + `logoFor`, as today), the option label beside it. P11 foreman card: same rows, labels from `agentLabel`, Codex still disabled with its helper (NG2). P13 expert select: E1 tile + expert name, model helper via `modelLabel`.

### Text

- **D14. `agentModel(agent, model)`** in `web/src/text/labels.ts`: `agentLabel` · `modelLabel`, model left out when none or `default` ("Codex · GPT-5", "OpenCode"). All text places use it or `agentLabel` (R4.1, R4.3). Foreman: "Foreman" at the start of a line, "the foreman" inside a sentence (R4.4).
- **D15. Real actor (R4.4).** P39 "Closed by …" names the actor through `Who`, like "Abandoned by"; the foreman reads "the foreman". P27 `approverText("foreman")` reads "the foreman".

### Card

- **D16.** Card foot = E1 sm with effort and state. The missing state keeps the card's own hint ("Orca does not list Codex. Choose another agent on the item page.") as the card's tip on a wrapper span: card text, not an E1 variant. `px-who` rules stay for `IconSheet` only (F12).

## Places

| # | Uses | After | Reason when not E1/E2 |
|---|---|---|---|
| P1 | E1 sm, effort, state | Logo + "Opus 5.5" + "▮▮▯ medium", dot | |
| P2 | E1 md, state, handle | "Opus 5.5" / "Claude" / `term_3f1c9a2e-…` | |
| P3 | E1 md, effort | replaces "claude · claude-opus-5-5 · effort medium"; level ("built-in default") stays beside it | |
| P4 | E2 | | |
| P5 | E1 sm, effort | "No agent" for an entry without agent | |
| P6 | E2 | | |
| P7 | E1 sm, effort | `px-set__effort` column goes; "Default: Opus 5.5, medium" via `modelLabel` | |
| P8 | E1 sm, effort | as P7 | |
| P9 | E1 sm | marks and "Added by …" text as today | |
| P10 | E2 | fill-in texts already `agentLabel` | |
| P11 | Select, E1 tile rows | | chooses an agent only (R3.3) |
| P12 | E1 sm | suggested rows show E1 too (R2.10): their `agent` is in the data; "last by the foreman" | |
| P13 | Select, E1 tile rows | | chooses an expert, agent is its part (R3.3) |
| P14 | E1 sm | asker and expert, `logoFor` fixes `agy`; "stopped by the foreman" | |
| P15 | E1 sm | foreman posts read "Foreman"; human posts unchanged | |
| P16 | text | "Claude's turn", "New post from Codex · GPT-5", "opened by" `actorText` | sentence in a list line |
| P17 | text | "Codex · GPT-5 · term_b82e6f14-…", "Foreman · term_4375a187-…", "Assigned Claude · Opus", "Product agent: Codex · GPT-5 · high", "Assignment of Codex finished" | long lines (foreman lean) |
| P18 | text | `actorText` | long line |
| P19 | E1 sm (round reviewer), text ("Reviewed by Codex · GPT-5 · term_b82e6f14-…") | | "by" lines are sentences |
| P20 | E1 md (current, no `handle`: own Handle row), sm (table) | | |
| P21 | E2 + E1 sm (locked assignee) | | |
| P22 | E2 | | |
| P23 | text | "Assigned to Claude" | banner sentence |
| P24 | text | "Claude's terminal is gone", "start Claude · Opus" | notice sentence |
| P25 | text | "other than Claude" | sentence |
| P26 | E1 md with `handle` + text | "Claude's assignment ends …" | |
| P27 | text | "Approved by the foreman", "by Codex", empty doc names `agentLabel` | record line |
| P28 | text | `actorText` | long line |
| P29 | E1 sm, state | | |
| P30 | text | `whoText` copy follows `actorText`; "QA agent: Codex · GPT-5 · high" | long lines |
| P31 | text | "An assignee: Codex · GPT-5" | refusal sentence |
| P32 | E1 tile in option rows | | |
| P33-P38, P40 | text | `actorText` / `refText`: "by Codex · GPT-5 · term_b82e6f14-…" | key-value lines with handle link and time |
| P39 | text | "Closed by Codex · GPT-5 · term_b82e6f14-…" (real actor) | notice sentence |
| P41 | text | "Changed to Opus 5.5", "Changed to Claude" | field note |

## Code reuse

- **`Avatar`, `LOGOS`, `logoFor`** (`web/src/ui/Avatar.tsx`): E1's tile, unchanged API.
- **`Assignee`** (`web/src/ui/Assignee.tsx`): file holds E1; `Assignee` stays as a 10-line adapter `AssigneeView` → E1; it passes `handle` only when the caller gives `term`. Callers keep their code, except `AssignTab` current assignment drops `term` (D4).
- **`agentLabel`, `modelLabel`** (`web/src/text/labels.ts:176-208`): the only name functions.
- **`EffortIcon`, `LEVELS`** (`web/src/board/glyphs.tsx:70-80`): moved to `web/src/ui/EffortIcon.tsx` so `ui/` does not import `board/`; `board/glyphs.tsx` re-imports them.
- **`MatrixPickers`, `lists`** (`web/src/assign/Pickers.tsx`, `matrix.ts`): E2.
- **`Who`** (`web/src/ui/Who.tsx`): handle links in text lines, unchanged.

## Components and interfaces

Files that change (web only):

- `ui/Assignee.tsx` (E1 `AgentTag`, `whoVisible`, `whoTip`, `Assignee` adapter), `ui/atoms.css` (`px-agent*`; `px-assignee*`, `.px-avatar--codex` go; tile edge), `ui/tokens.css` (`--agent-codex` goes), `ui/Avatar.tsx` (`LOGOS` + codex), `ui/EffortIcon.tsx` (new, moved), `ui/Select.tsx`, `ui/Menu.tsx` (tile from E1's `Avatar` call), `public/agents/codex.png` (new).
- `board/Card.tsx`, `board/board.css`, `board/glyphs.tsx`.
- `assign/RoleRows.tsx`, `assign/AssignTab.tsx` (no `term`), `assign/Pickers.tsx`, `assign/matrix.ts`, `assign/model.ts` (`agentLine` goes).
- `item/Details.tsx`, `item/Experts.tsx`, `item/ExpertChats.tsx`, `item/ExpertAssign.tsx`, `item/Notice.tsx`, `item/StageCard.tsx`.
- `system/RoleDefaults.tsx`, `system/AiHelp.tsx`, `system/Experts.tsx`, `system/foreman.ts`, `system/system.css` (effort column).
- `threads/Post.tsx`, `threads/text.ts`.
- `text/labels.ts` (`agentModel`), `text/history.ts`, `text/roles.ts`, `text/pre.ts`, `text/review.ts`, `docs/model.ts`, `form/text.ts`, `form/note.ts`, `project/text.ts`, `reports/ReportsTab.tsx`, `move/dialogs.tsx`.

Size: `text/labels.ts` and `Avatar` are already on the entry (card). `EffortIcon` moves within the entry graph. No new entry import or preload path; implementation checks `web/scripts/size-limits.mjs` and asks with numbers if a line needs raising.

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

## Unit tests

Few, per ruling "do not add more tests than necessary":

- `web/src/ui/atoms.test.tsx`: `whoVisible` and `whoTip` table (logo agent, no model, unknown agent, foreman, human, null, `agy`).
- `web/src/text/labels` tests: `agentModel` ("Codex · GPT-5", "OpenCode", default model).
- Update existing text tests whose strings change (`history`, `threads/text`, `pre`, `review`, `roles`, card tips).

## Integration tests

- Existing Playwright specs that read agent text or `px-who` (`card-tips`, `board`, `item`, `assign`, `ai-help`, `experts`, `foreman`, `choose-agent`) move to E1 selectors and new strings.
- `axe.spec.ts` stays green on every changed page.

## Open questions

None.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: d4, d6, d10 and the dark board and item picture rendered; d1, d8 redone with real `term_<uuid>` handles; dark links that pointed to missing files replaced by one picture. Submitted for review.
- 2026-12-26: coordinator review: E1 md line 2 only when line 1 is not the agent name; `handle` only where the page has no Handle row (D4 lists places); Q1 ("No agent") and Q2 (blocked amber) moved to D3 and D7. Re-rendered d1, d4, d10.
