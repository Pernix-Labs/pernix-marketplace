---
status: approved
createdAt: 2026-12-19T17:53:50Z
updatedAt: 2026-12-19T17:55:49Z
approvedAt: 2026-12-19T17:55:49Z
---

# Design: New board cards (direction A, icon row)

**Spec ID:** 2026-12-19-board-cards
**Requirements:** [requirements.md](./requirements.md)

## Overview

- pernixd adds one optional field `startAgent` to each board entry. Planned part = same function the start uses. Started part = worked out from item history. No stored data changes.
- Web: `Card.tsx` gets new rows. Link still covers the card. One board-wide tooltip finds icons by pointer position under the link, so click, new tab, drag, copy and long press stay native.
- Icon sheet and tooltip code load lazily. Card icons must be in the entry: first paint needs them.
- Built as throwaway prototype on a scratch copy of `web/`: sizes, tooltip behaviour and fit below are measured there, not guessed. Rust part is not prototyped.

```mermaid
flowchart LR
  I[item own agent, model, effort] --> N
  P[project entry] --> N
  G[global entries] --> N
  N["rules: chosen + coordinator_pre"] --> S[start]
  N --> E["Core::entry"]
  H["history + assignment record"] --> D["Derived.started"] --> E
  G -- "entry valid at start time" --> E
  P -- "entry valid at start time" --> E
  E -- startAgent --> B["GET /api/board, pernix board --json"] --> C[Card]
```

## Code reuse

- **Entry order** `resolve`, `chosen` (`crates/pernix-model/src/role_agent.rs:183`, `crates/pernix-rules/src/role_agent.rs:21`): split, not copied (C1).
- **Start's agent check** `coordinator_pre`, `default_pre`, `own_pre` (`crates/pernix-rules/src/role_agent.rs:169-210`): same.
- **Lookup of project and global entry** `RoleDefaults::get` (`crates/pernix-engine/src/board.rs:38`), `project::role_agent` (`crates/pernix-engine/src/project.rs:307`): get an "until" time.
- **Derived cache** (`crates/pernix-engine/src/derived.rs:11`): computed from whole item at load and after every save.
- **Board reread** `live.ts` debounce and `px-project` window event (`web/src/client/stream.ts:53`).
- **Web parts unchanged**: `Copyable`, `Avatar`, `FlagChip`, `StatusChip`, `Link`, `Overlay` (dialog or full bottom sheet), `.px-pip*`, `.px-flag*`, `.px-skel`, `age`, label functions.
- **Speech**: `announce` in `web/src/ui/copy.ts:43`, exported. Clears first, so same text is spoken again.

## Components and interfaces

### C1. Next start's entry (`crates/pernix-rules/src/role_agent.rs`)

- `chosen(item, role, board, start)` keeps signature. Body moves to `chosen_for(project, role, start, own: Option<RoleAgent>, board)`.
- `coordinator_pre(item, board)` keeps signature. Body moves to `pre_for(project, agent, model, effort, board)`.
- New `next_coordinator(project, agent, model, effort, board) -> (RoleAgent, bool)`: `chosen_for` + `pre_for`. Bool = agent usable = result is not `Err(AgentMissing)`. `ModelMissing` stays usable (R3.9).
- Start, request, item page and card all end in same two bodies, so cannot differ (R5.2).

### C2. Started agent (`crates/pernix-engine/src/derived.rs`)

- `Derived` gains `effort: Option<Effort>` (item's own; index entry has none and is capped at 112 B, `crates/pernix-store/src/index.rs:620`) and `started: Option<Box<Started>>`.
- `Started { agent, model, at: Option<Millis>, own: Option<RoleAgent> }`, for agent assignee only:
  - `agent`, `model`: `item.actors[i]` of the assignee.
  - Record: last `assignments` entry whose `actor == i`. Workers that the Coordinator records have another actor (`crates/pernix-rules/src/assignment.rs:202`), so are skipped. No record: `at = None`, no effort.
  - `own`: one-start choice = `Op::RoleAgent { role: Coordinator, once: true }` with same idem key as that record's `Op::AssignmentStarted`. Else `own_at(item, position)`: item's agent, model, effort today, undone backwards through later `AgentModel`, `Effort` and non-once Coordinator `RoleAgent` ops (all carry `from`). Lives next to `last_change` in `crates/pernix-model/src/role_agent.rs:155`.
- Project and global part is resolved later in C3, so load order of projects and items does not matter.

### C3. Board entry (`Core::entry`, `crates/pernix-engine/src/core.rs:1883`)

| Item | `startAgent` |
| --- | --- |
| unreadable | absent |
| Draft, Planned (any assignee); other open status without assignee | `next_coordinator`: `planned`, or `missing` |
| agent assigned, any other status | `started` |
| human assigned in other status; finished without assignee | absent |

- `missing`: `agent` = unlisted name, or null when item has own model or effort but no agent. `model`, `effort` null.
- `started`: entry = `own`, else `RoleDefaults::get_at(project, Coordinator, at)`, else built-in. `get` becomes `get_at(.., Millis(u64::MAX))`. Entry's agent ≠ started agent: no effort, no model fallback. Same agent: effort = entry's; model = recorded, else entry's.
- Item of a login that is not an own login and no `own` entry: effort absent. Its global settings live on another machine, so cannot be determined (R3.3).
- `board` (human) and `board_begin` (agents, CLI) both call `entry`: every reader gets it (R5.1).
- Cost: scan of project events per entry, no allocation, same as item view today. Comment: `shortcut: linear scan, memo per project if boards get slow`.

### C4. Change reaches open board (R5.3)

| Change | Path |
| --- | --- |
| item's own entry | `ev` frame, reread. Exists |
| global | `resync` frame (`core.rs:2731`). Exists |
| project, also from fetch or merge | `project` frame (`crates/pernix-engine/src/project.rs:371`, `:544`) becomes `px-project`. Board ignores it today. `live.ts`: move debounce out of `onEvent` into `reread()`; `start()` adds `addEventListener("px-project", reread)` |
| Orca's agent list | `sync_matrix` (`core.rs:3601`) calls `log.resync()` when source becomes or stops being `Unavailable`, or the set of agent names differs. Else "No agent" would stay after the list arrives |

### C5. Card (`web/src/board/Card.tsx`)

- Rows: `article > .px-card__top (type, Copyable id, .px-card__icons) + Link (title, flags + Replaced, foot)`. Foot not rendered without agent and marks. All rows wrap.
- One function per detail gives `{ text, tip }`. Render, `data-tip` and `cardName` use same output, so shown, tooltip and spoken text cannot differ.
- Right class list: `--movable` or `--readonly` (finished, or `writable` false); `--ended` (light title, grey agent); `--tampered | --attention | --waiting-human` = first of `sortedFlags` in that set.
- Marks: Spec R D C T, Task C only, Spike none; C out if `skips` has `qa`; nothing if all remaining are Missing. Text "Waiting for approval" is card-only; `gateLabel` stays (R9.1).
- Agent: `startAgent` decides planned, started, missing. Absent + `assignee === "human"`: avatar and "You". Dot only for `started`, open, `liveness` known.
- Logo: Orca's name for Antigravity is `agy`; card passes `antigravity` to `Avatar`. `LOGOS` stays, other pages keep their letter.
- `web/src/text/labels.ts`: `agentLabel`, `modelLabel(agent, model)` with the report's five rules. `default` (written by `start_record` when no model was set, `core.rs:1305`) counts as no model.
- Spoken name order: id, type, title, priority, size, category, flags with age, agent, short model, "Effort x", "planned" or state, marks, status. Agent not repeated when model is unset.
- Seal icon, `TypeChip`, `Assignee`, `DocPips` leave the card. `DocPips` has no other user: delete with its test part. Others stay for other pages.
- Unreadable card: code and look kept.

### C6. Icons (`web/src/board/glyphs.tsx`, new)

- Paths from build sheet. Line icons, size squares, effort bars as three small components. Used by card and sheet. Colour = `currentColor`, works in forced colours.
- **Effort, 28 x 16 px**: five bars 4 px wide, gap 2 px, bottom line shared. Reached bars 6, 8, 11, 13, 16 px tall. Not reached: 2 px stub. All whole pixels: sharp at 1x.

```ts
const TALL = [6, 8, 11, 13, 16];
// level 1..5
TALL.map((h, i) => `M${6 * i} 16v-${i < level ? h : 2}h4V16z`).join("");
```

- Going up one level turns one 2 px stub into a 8, 11, 13 or 16 px bar. Sheet version: 2 px wide bars, 1 px gap.
- Compared at 1x and 2x, light and dark, with other drawings: 1 px gap, 1 px stubs, outlined empty bars, equal cells, no stubs, inverted tile for max. Rejected: outlines blur at 1x; no stubs loses the scale; tile shouts like Urgent and breaks "count the bars".
- Other effort level: word in same place, same tooltip.

### C7. Tooltips (`web/src/board/tips.ts`, new, lazy)

**Layers.** Link's `::after` covers card (`board.css:225`), copy button above it. Icons stay below, carry `data-tip`, `aria-hidden`. `attachTips(root)` is called once by `BoardPage`; one `div.px-cardtip[role=tooltip]` on `document.body`, `position: fixed`, `pointer-events: none`. No column clips it.

| Input | What happens |
| --- | --- |
| mouse move | `document.elementsFromPoint(x, y)` finds `[data-tip]` of that card under the link. Stays open while pointer is on the tooltip |
| click, middle, Ctrl/Cmd click, right-click | hit the link, as today |
| press | tooltip closes (`pointerdown`, capture). Buttons held: none opens. `drag.ts` unchanged |
| copy button | above link, unchanged |
| touch | `pointerType === "touch"` ignored. Tap and long press unchanged |
| Right, Left on focused link, no modifier | next or previous icon in DOM order. First press: first or last icon. Stops at ends. `preventDefault`, so board does not scroll |
| Enter, M, Tab | not handled here, work as today. Focus leaving closes tooltip |
| Escape | closes, focus stays |
| scroll, resize | closes if the icon moved. Compare rect: own `scrollIntoView` must not close it |
| board data changes | `refresh()`: icon gone closes, else text and place renewed |

- **Place**: above icon, 6 px gap, centred. Clamped to 8 px from window edges. No room above: below. Max width `min(280px, 100vw - 16px)`, wraps.
- **Screen reader**: link's name holds everything. Arrow keys also call `announce(tip)`. Mouse does not speak. In browse mode a screen reader keeps the arrows itself: name then covers it.
- **Hints**: `px-move-hint` "Press M to move, Left or Right arrow for the icons". New `px-icons-hint` "Press Left or Right arrow for the icons" for cards that cannot be moved.
- Class name is not `px-tip`: that is the "Copied" bubble (`web/src/ui/copy.ts:22`, `ui.css`), hidden by default. F16 holds otherwise. `showTip` there stays: fades by time, other job.
- If chunk fails to load: no tooltips, rest works, names still spoken.

### C8. Icon sheet (`web/src/board/IconSheet.tsx`, `iconsheet.css`, new, lazy)

- `IconsButton` in `FilterBar.tsx`: after Mine as `.px-fb-chip` with words; in `FilterSheet.tsx` after Filters as `.px-fb-filters` with `aria-label` (44 px tall; set `min-width: 44px`).
- Click: focus button (Safari does not), `import("./IconSheet")`, show in `Overlay size="lg"`. Overlay gives close button, Escape, focus return, full sheet at phone width. Load fails: error toast "Couldn't open the icon list. Try again."
- Local state only: no URL, filter, scroll or status change.
- Groups: Type, Category, Priority, Size, Effort, Docs as in picture 04, plus Agent (planned frame, dots). Icons at card size only: big copies in the picture were for reading the mockup. Notes: "Medium is not shown on cards", "Tiny is not shown on Tasks".

### C9. Card CSS (`web/src/board/board.css`)

- New looks are scoped under `.px-card` or `.px-iconsheet`. `atoms.css`, `ui.css`, `tokens.css` unchanged: Docs tab, Needs you and forms keep their look (R9.1, NG3).
- Fault 1: `:is(.px-card, .px-iconsheet) .px-pip--approved { color: var(--surface) }`. Report: 5.3 light, 8.1 dark.
- Fault 2: `.px-board--dim .px-card` loses `opacity`, gets inset background, dashed edge, grey avatar. Covers unreadable cards too: R8.3 names all cards. Drag is already off via `live.writable()`.
- Focus: edge, background and 3 px ring on card; link's own inner ring off. Rule stands after flag edges, so focus wins. `.px-col__cards` clips at its edge: give it `padding: 3px; margin: -3px` so ring is whole.
- Ghost: elevation 3 and control edge, as "Dragging".
- Title: line clamp removed, `overflow-wrap: anywhere`.
- Loading: skeleton = `.px-card.px-skelcard` with same three rows and `.px-skel` blocks, so padding, edge and gaps come from the card, also at phone width.

## Data and wire changes

```rust
/// BoardEntry, last field
#[serde(default, skip_serializing_if = "Option::is_none")]
pub start_agent: Option<StartAgent>,

pub struct StartAgent {
    pub state: StartAgentState, // planned | started | missing
    pub agent: Option<AgentName>,
    pub model: Option<ModelName>,
    pub effort: Option<Effort>,
}
```

- TypeScript: `startAgent?: StartAgent`. Two new generated files, `StartAgent.ts` and `StartAgentState.ts`.
- **PROTOCOL stays 9**: optional field, unknown keys are ignored. Same as earlier optional fields (`crates/pernix-model/tests/wire_roundtrip.rs:2172`).
- **Old fields unchanged**: `assignee`, `agent`, `model` keep today's values, also the pairing of F5. So Needs you, item page, "Mine", `pernix board` text stay as they are. Only the card reads `startAgent`.
- **Stored data: none.**

**Effort of a running agent: history, not a new stored value.**

| | Work out from history (chosen) | Store with the start |
| --- | --- | --- |
| Items started before this change | works: history and settings changes are already kept with time | no effort |
| Older pernixd reads the files | nothing new to read | `AssignLine` has `deny_unknown_fields` (`crates/pernix-store/src/lines.rs:1477`): whole item unreadable. Needs two releases, like `ROLE_AGENT_WRITES` |
| Weak spot | settings changed in the seconds between spawn and record; same login on two machines with different global settings | none |

Weak spot can only show a wrong effort icon, never harm data. Agent check hides it when agents differ.

## Error handling

| Case | Result |
| --- | --- |
| No usable agent | `missing`: empty dashed frame, "No agent", reason in tooltip |
| Model or effort would be refused | planned entry shown |
| Started agent ≠ entry's agent, no record, foreign login without own entry | no effort |
| Older pernixd, open tab: no `startAgent` | human shown; else foot without agent |
| Orca list unavailable | unlisted agent shown as planned, as start allows it |
| Optimistic move | card keeps old `startAgent` until reread after the save |

## Bundle size

gzip 9, measured on prototype with `web/scripts/check-size.mjs`.

| Part | Recorded | main now | Prototype | vs main | Over limit (+1024) |
| --- | --- | --- | --- | --- | --- |
| entry | 46397 | 46808 | 49121 | +2313 | yes, +2724 |
| `FormPage.tsx` | 26882 | 27833 | 28331 | +498 | yes, +1449 |
| `ItemPage.tsx` | 24872 | 25580 | 26089 | +509 | yes, +1217 |
| `move/dialogs.tsx` | 4028 | 4632 | 5097 | +465 | yes, +1069 |
| `AssignTab.tsx` | 11494 | 12112 | 12567 | +455 | yes, +1073 |
| `board/tips.ts` | new | | 1033 | | new line |
| `board/IconSheet.tsx` | new | | 1563 | | new line |

- Entry static graph: +1 module `src/board/glyphs.tsx`. Leaves: `Assignee.tsx`, `DocPips.tsx`, `TypeChip.tsx`.
- `NeedsPage.tsx` also grows (+465), inside its limit.
- These lazy parts grow only because `Assignee` is no longer in the entry and moves into a shared chunk they load.
- New preload names: `tips.js`, `IconSheet.js`, `IconSheet.css`, `Assignee.js`. New `LAZY_IMPORTS`: `BoardPage > tips`, `FilterBar > IconSheet`.
- **Foreman's decision (Q1):** limits may rise to numbers of the final real build, with the new module and the four preload names. Record in `size-limits.mjs` only what the final build measures, not the prototype numbers above. Final entry over 50145 B (49121 + 1024): ask again with numbers.

## Unit tests

- **UT1** `crates/pernix-rules/tests/role_agent.rs`: for item, project, global, built-in: `next_coordinator` = entry recorded by `RequestStart`; both "no agent" cases; model refused stays usable. R3.8, R3.9, R5.2.
- **UT2** `crates/pernix-engine/tests/board.rs`: one item started from global entry, then global entry changed: effort stays. One-start choice wins. Started agent differs: no effort. Back to Draft with old assignee: planned. Human and agent reads equal. R3.1-R3.4, R3.7, R5.1.
- **UT3** `web/src/text/labels.test.ts`: `modelLabel` table with all six examples and no model. R3.10, R3.11.
- **UT4** `web/src/board/board.test.tsx`, replaces old card cases: places, hidden Medium and Tiny, marks per type and skip, exact spoken name. R1, R2.3, R4, R6.7.

## Integration tests

Playwright against `web/e2e/fake`, headless.

- **IT1** tooltips, desktop: mouse on icons of first and last visible column, tooltip inside window; arrows, Escape, focus stays; middle click on icon opens tab; drag from icon. R6.1-R6.6.
- **IT2** icon sheet, both projects: open, Escape, focus back, filter query unchanged. R7.
- **IT3** `project` frame makes the open board show the new planned agent. R5.3.
- **IT4** fit: long title, all flags at 200, 256, 358 px and 358 px at 200 %: no overlap or cut. R1.7.
- **IT5** add board offline, light and dark, with approved marks to `axe.spec.ts` list. R8.2-R8.4.

Must change with the card, no new cases: `board.spec.ts:337-470`, `states.spec.ts:66`, `atoms.test.tsx` (`DocPips`), fixtures get `startAgent`. `drag`, `copy`, `move-*`, `swipe`, `nested` specs must pass unchanged: proof for R6.6, R6.9, R9.2.

### Screenshots for the PR

1. Scratch dir from `mktemp -d` for `CARGO_TARGET_DIR`, `HOME`, pnpm store and cache.
2. `pnpm --dir web build`, then `PERNIX_WEB=require cargo build -p pernix-daemon --example web_host` and `cargo build -p pernix-cli`.
3. Real app: `web_host` runs real API and embedded web on loopback with scratch data dir, scratch repo and fake Orca (`crates/pernix-daemon/examples/web_host.rs`). An uncommitted copy of that example seeds items through `tests/support/world.rs` (`create`, `cmd`, `to_code_review`, `to_qa`, `spike_to_done`) and sets project and global entries over HTTP.
4. `PERNIX_WEB_HOST=… PERNIX_CLI=… pnpm --dir web run e2e:daemon` signs in with a real open link. An uncommitted spec takes 1440 and 390 px, light and dark.
5. States that need a broken agent or file (gone, blocked, Tampered), all five efforts at 1x and 2x: same built web on `web/e2e/fake`. PR names which picture is from which.

## Changelog

- 2026-12-19: first version.
- 2026-12-19: Q1 ruled: size limits may rise to final build numbers. Effort bars of C6 accepted by foreman from the picture.
