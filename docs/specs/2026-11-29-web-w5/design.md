---
status: approved
createdAt: 2026-11-29T06:49:34Z
updatedAt: 2026-11-29T06:53:27Z
approvedAt: 2026-11-29T06:53:27Z
---

# Design: Web W5 (project page, DAG cap override, read fields, revoke, a11y and flake fixes)

**Spec ID:** 2026-11-29-web-w5
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-29T06:45:23Z)
**Base:** main `7a7174f`. Web only. No `crates/`, `Cargo.*` or `web/src/api` change.

Binding gate rulings carried in:
- Q1 = O1. Web viewer is always H (F3). "Test both" = web e2e against a fake `human-only` 403, plus the existing Rust tests cited in the requirement-to-test table.
- Q2 = O1 with C1-C3. Foreman msg_138317c3b89a rules on C2 case B (below): web guard, no Rust.
- RK1: the first web commit measures the entry delta of the `event: project` forwarding. Bytes go to the coordinator before anything builds on it. Live update is never weakened to save bytes.

## Overview

W5 adds the following to the existing Preact app:
1. **Project page** (`/project`, lazy route). Charter, standing rulings, context and history on the #40 routes, with the F2 key fix.
2. **Item page.** Two gesture-loaded dialogs: DAG cap override and take back merge approval.
3. **System and Assignments.** Four read fields.
4. **Defect fixes.** Two axe causes, the Linux 320 px DocHead overflow and the `drag.spec.ts:581` flake.

New code sits in the `/project` route chunk or in gesture chunks. Only two changes must live in the entry: `client/stream.ts` forwarding `event: project` (RK1), and the board card's accessible name (R7.2, `board/Card.tsx` is entry code).

## Code Reuse Analysis

### Existing Components to Leverage
- **`pages/lazy` `loader()` / `lazyPage()`**: `/project` already uses `lazyPage`. Gesture chunks use `loader()` as `system/Limit.tsx` and `needs/NeedsPage.tsx` do (memoised, retry on failure).
- **`item/ConfirmDialog` `Confirm`**: retire ruling, remove context, take back merge approval. It already has the `reason` textarea, the writable gate, `RECONNECT`, focus in and out, and the error line.
- **`item/confirm.tsx` `opening()` / `ConfirmAction` / `Kind`**: extended with `dag` and `revoke`. This keeps one key per opening (DS9), the `lost` retry logic and the `Header.openAsk` / `sendAsk` flow.
- **`item/Header.tsx` `humanActions()` / `askButton()`**: adds the `dag` and `revoke` triggers.
- **`editor/MarkdownEditor`**: the charter editor (Write / Preview, `item: null`, `imageOff` set to the DF4 text). It is gesture-loaded.
- **`ui/*`**: `Overlay`, `Button`, `TextField`, `Textarea`, `Radio`, `Banner`, `EmptyState`, `Skeleton`, `Select`, `Tabs`, `MarkdownHtml`, `ErrorPage`, `toast`. No fork.
- **`text/rules` `ruleText` / `actionText`**: already has `edit-charter`, `add-ruling`, `retire-ruling`, `edit-context`, `spec-dag-override` and `revoke-merge`, so there is no new entry text for `human-only` / `actor-not-allowed`.
- **`text/history` `actorText`, `time` `ago` / `dayTimeText` / `useNow`**: who and when on every row.
- **`client/http` `call`, `client/routes` `action`, `command`**: project calls use `call`. `call` is entry code and importing it adds no entry bytes.
- **`live` `useLive` (`writable`), `onResync`**: write gating and reread on resync.
- **`system/model` `projectOf`, `plural`, `syncWord`, `orcaText`, `sections`**: read fields slot into the existing `Row` model.
- **`e2e/fake/server.ts`**: `hold`, `onCommand`, `emit`, `setSystem`, `setItem`, `requests`. It is extended with the three project routes and a `project` frame.

### Integration Points
- `GET /api/project`, `GET /api/project/history`, `POST /api/project/commands`: shapes from `web/src/api/Project*.ts` only.
- `POST /api/items/{id}/commands` `{kind:"dag",override:{coord,reason}}` and `{kind:"revoke-merge"}`: through `client/routes.command`.
- SSE `event: project`, `data: {"project":"<key>"}`: through `client/stream.ts` (D2).

## Architecture

```mermaid
graph TD
  subgraph entry
    S[client/stream.ts<br/>+ project frame] --> L[live.ts]
    C[board/Card.tsx cardName]
  end
  subgraph "route /project"
    PP[project/ProjectPage.tsx] --> UP[project/useProject.ts]
    UP --> API[project/api.ts call]
    PP --> CH[project/Charter.tsx]
    PP --> RU[project/Rulings.tsx]
    PP --> CX[project/Context.tsx]
    PP --> T[project/text.ts]
  end
  subgraph "gesture chunks"
    ED[project/CharterEditor.tsx<br/>+ editor/MarkdownEditor]
    DL[project/dialogs.tsx<br/>add ruling, add context]
    HI[project/History.tsx]
    CD[item/ConfirmDialog]
    CF[item/confirm.tsx<br/>+ dag, revoke]
  end
  S -. "window event px-project" .-> UP
  L -- onResync --> UP
  CH -- Edit --> ED
  RU -- Add --> DL
  CX -- Add --> DL
  RU -- Retire --> CD
  CX -- Remove --> CD
  PP -- History --> HI
  IH[item/Header.tsx] -- Override / Take back --> CF
  CF --> CD
```

### Design decisions

- **D1 Key (R2.3-R2.5, F2).** `ProjectPage` derives `name = p.name` once and uses it for `GET ?project=`, the items, repos and counts filters, the `Select` helper counts and `save({...EMPTY, projects:[name]})`. `Select` `value` / `?p=` keep `p.key` (navigation only). `projectLabel(p.key, system)` for the title is unchanged. Rename limit text (R2.4) goes in the help line under the selector: "Project data follows the Orca project name. After a rename, items and project data stay under the old name." The full limit goes to the closeout.
- **D2 Live frame (R1.14, RK1).** `stream.ts` parser gets one branch: `if (f.event === "project") return dispatchEvent(new MessageEvent("px-project", { data: f.data }));`. There is no new handler type, live.ts change or subscriber set, so the bytes are as few as possible. `useProject` listens with `addEventListener("px-project")`, parses `data`, and rereads only when `project === name`. It also rereads on `onResync` because frames may have been missed. **Commit 1** lands only this plus its unit test (`client/stream.test.ts`) and reports `check-size` entry before and after to the coordinator. If the entry passes 40 960 B, stop and ask (R10.3) with these fallback shapes measured:
  - O-a: a `StreamHandlers.onProject` callback plus `live.ts` delivery.
  - O-b: the D2 window event.
  - O-c: D2 with the data parse moved into the page, which is already the shape.
- **D3 Project reads (R1.1, R1.16, NFR perf).** `project/useProject.ts` returns `{ view, error, loading, reread }` and reads on mount, on `name` change, on a matching frame, on resync and on Retry. There is no poll. Overlapping reads: latest wins, the same rule as the `flow.ts` read path. A failed read shows "Can't load project data" with Retry in place of the Charter, Rulings and Context cards, while Repos and Items keep rendering from live board/system. If `bad-request` has `field: "project"`, it shows the DL1 note "This project's name can't hold project data." with no Retry, and Repos and Items still show (R1.13).
- **D4 Writes (R1.11-R1.13, R1.15, NFR reliability).** `project/api.ts` exports `send(name, cmd, key)`, which wraps `call<ProjectWriteResult>("POST", "/api/project/commands", { query:{project:name}, json:cmd, key, mutate:true })`. Each dialog or editor opening makes one `crypto.randomUUID()` key, reused by every retry of that opening (as `system/Limit.tsx` does). On 200: toast `summary`, then reread. If `held < repos`, the `summary` also shows as an info `Banner` on the page until the next write or reread with a full hold (R1.11). Refusals go through `project/text.ts` `refusal(err)`:
  - `rule` -> `ruleText(rule, {}, message)`.
  - `store` `stale-charter` -> the editor's stale state (D5).
  - `not-found` `ruling` or `context` -> "Already gone." plus a reread.
  - `unavailable` -> "No repo of this project can take changes right now."
  - `bad-request` -> `{ field, text }` for the dialog to place under its field.
  - Network -> "Couldn't save. Try again." with the input kept.
  Write controls are disabled with a `title` reason when `!writable` (existing `RECONNECT`) or when `view.repos === 0` ("No repo of this project is open on this machine.").
- **D5 Charter editor (R1.3-R1.5, Q2 O1, C1-C3).** `CharterEditor.tsx` is gesture-loaded on "Edit charter" or "Write the charter". When it opens it captures `base = view.charter?.rev ?? null` and `seen = view.conflicts.map(c=>c.rev)`, plus a key.
  - It shows each conflict above the editor in full: version, who, when and the daemon `html` (C1).
  - Save sends `save-charter { base, text, resolves: seen }`, with `resolves` omitted when empty.
  - **Guard (C2 case B, foreman O1):** while the editor is open, every `useProject` reread compares `view.conflicts` revs to `seen`. Save also runs one `GET` right before the `POST`. If the set gained a rev, Save is blocked. A warning Banner reads "Another version was saved while you were editing. Read it below, then save again." The new texts show in full, and `seen` grows to the full current set, so the next Save resolves all of them. No text says the daemon refused. If `base` no longer equals the current rev, the editor goes to the stale state (case A, the daemon's own refusal on POST).
  - **Stale (R1.4):** a `stale-charter` 409, or the guard finding a new current rev, keeps the draft and says "The charter changed since you opened it." It offers "Show current version", which reveals the current text read-only beside the draft. "Use my draft on the current version" then rebases (`base` = new current rev, `seen` = current conflicts) and gets a new key, because the content changed. Nothing is discarded.
  - The shown charter changes only from the reread after 200. Every losing text stays in history (C3; the fake asserts it).
  - Residual race (POST after the pre-save GET while a new loser arrives): accepted by the foreman. That text stays in `conflicts` and shows after the save.
- **D6 Rulings and context (R1.6-R1.10).** These are lists in the route chunk.
  - Ruling row: the quote in a `<blockquote>`, verbatim. Meta line "<who> · <dayTimeText(given)> · <source words>[ · <item link>]". Source words: `ui` "added in the web app", `thread` "in a thread on <item>" (or "in a thread" with no item), `verbal` "told to the foreman", `migrated` "imported from plan.md".
  - Context row: the path in `<code>`, or the link as `<a target=_blank rel="noopener noreferrer">` when `https(link) ?? http(link)` passes. `item/pr.https` allows https only, so `text.ts` adds `webLink()`, which allows http(s) without credentials. Any other value shows as plain text. Then the why.
  - Add ruling / Add context: `project/dialogs.tsx`, gesture-loaded with `Overlay`, `Textarea` / `TextField` and a `Radio` path-or-link choice for context. Fields are required, and server `bad-request` field errors show under the matching field.
  - Retire / Remove: `ConfirmDialog` `Confirm`, gesture-loaded with `loader()`. Titles "Retire this ruling?" / "Remove this context?". Bodies name the quote or target and say it stays in history.
- **D7 History (R2.1, R2.2).** The "History" button gesture-loads `History.tsx`, which shows inline below the cards on desktop and as a fourth tab panel on mobile. It reads the first page (default 50). "Show more" reads `before=<last id>` and appends. An empty page removes the control. Rows:
  - "Charter saved · version <n>", with a `<details>` holding the saved text (daemon `html`) and the previous version's `html` when `previous` is present.
  - "Ruling added" / "Ruling retired", with the quote.
  - "Context added" / "Context removed", with the target and why.
  - "Imported from plan.md" for `migrated`.
  A matching live frame resets to the first page only when no "more" page was loaded. Otherwise it shows "New changes. Reload history." to keep the reading position. Only the first page is ever reread (R1.14).
- **D8 Layout (R1.1, R1.2, R1.17).** Desktop has two columns, per the 11 frames: left Charter and Standing rulings, right Context, Repos and Items by status. Mobile (`useMobile()`) uses `ui/Tabs` links `?p=<key>&t=charter|rulings|context|history` with counts in the labels ("Rulings 3"). The Charter card shows `MarkdownHtml html`, "Version <n> · saved by <who> · <dayTimeText(at)>" and Edit for H. Empty state (11 Empty) shows "No charter yet" plus "Write the charter" when writable and `repos > 0`. Skeleton blocks show while loading, with no spinner. Switching project uses `navigate(..., {replace:true})` as today and leaves board filters untouched.
- **D9 DAG override (R3, DF5).**
  - `humanActions(v)` gains `dag`: true when `v.type === "spec" && v.status === "in-progress" && flags has "dag-cap" && !ro`. `Header` pushes `askButton("dag","danger","Override")`. Round-cap Override and DAG Override never both show because their stages differ.
  - `confirm.tsx` `Kind` gains `"dag"`. `opening("dag", id)` sends `{kind:"dag", override:{coord, reason: reason.trim()}}`. Its signature widens to `(reason?, coord?)`.
  - `ConfirmAction` kind `dag` renders `Confirm` with `reason` and children of one `Radio` per `dag.coords` with `escalatedAt !== null && !removed`, in document order, labelled "<coord> · <title>". The first is preselected when there is one, otherwise none. A local `coord` state gates `onConfirm` alongside the reason check, and `Confirm` already blocks a blank reason.
  - `dagText(refusal)` lives in `confirm.tsx`, not the entry: `not-escalated` "This task no longer needs an override.", `busy` "Another change is in progress until <hhmm>. Try again then.", `coord-removed` "This task was removed from the plan.", others fall to the daemon message. `wrong-stage` / `actor-not-allowed` / `text` go through `ruleText`. The dialog stays open with the reason kept.
  - The Notice body changes to "You or the foreman decide whether it gets another round." in `item/Notice.tsx` (item chunk).
- **D10 Revoke (R5, DF3).** `humanActions(v)` gains `revoke`: true when `!ro && v.pr?.permission != null && v.pr.merged === null`. Its button "Take back merge approval" (secondary) sits in the header action slot that Approve merge uses. The two are mutually exclusive: `merge-permission` clears once permission is granted. `Kind` gains `"revoke"`: `Confirm` "Take back merge approval?", body "<id> “<title>”: the foreman won't merge until you approve again." The command is `{kind:"revoke-merge"}`. Refusals go through `ruleText`. The control goes away from the `Applied.itemView` or the live event.
- **D11 Read fields (R4).**
  - `SystemPage` h1 reads `d.host ? \`pernixd on ${d.host}\` : "pernixd"`.
  - `orcaText` socket row: when `o.socket` is present, `v` = "<path> · Answering" (mono, `overflow-wrap:anywhere`). The unavailable variant reads "<path> · No answer since <hh:mm>".
  - Terminals reads `o.terminalsWithItems != null ? \`${n} · ${m} with Pernix items\` : n`.
  - `AssignTab` "Last push" reads `pushedAt ? \`${sha7} · ${ago(pushedAt, now)}\` : sha7`, in both the Current panel and the history table. This is System and Assignments chunk code only.
- **D12 Card name (R7.2, F6).** `cardName(e)` lists the visible text in reading order, then the non-visible information:
  1. id, type label, title
  2. each flag "<label> <age>", the `FlagChip` text
  3. the assignee's visible text (same source as `ui/Assignee`) and the doc pips label when shown
  4. `statusLabel`, then liveness (R14.1)
  The error card is unchanged, because its name already holds its visible text. The board and drag e2e locators that use `cardName`-built names are updated in the same commit (RK2). This is entry code and is measured per commit.
- **D13 Placeholder contrast (R7.3, RK3).** `.px-select__value--empty { color: var(--ink-2) }`. `--ink-2` is #4f5560 on light and #a4a8b1 on dark, both ≥ 4.5:1 on `--surface`. The implementer checks the ratios in both themes with axe, and no token value changes. Then `EXCLUDED` and its filter are deleted from `axe.spec.ts`.
- **D14 DocHead 320 px (R8, F7).** Likely cause: `.px-dochead__actions` is `display:flex` with no wrap, so the two action buttons with `nowrap` labels pass 320 px under the Linux fallback font (DejaVu is wider than macOS's), which accounts for the 5 px. The implementer confirms the element in `ubuntu:24.04` before the fix, with a one-off `page.evaluate` listing elements whose `getBoundingClientRect().right > innerWidth`, recorded in evidence and not committed. The fix is CSS at the found element: `flex-wrap: wrap` plus `min-width: 0` on its flex children. The test, viewports and fonts stay unchanged. If the found element is not `__actions`, the same rule applies to it and the commit names it.
- **D15 Drag flake (R9, F8).** The read path in `move/flow.ts` `readPath()` reads again on every `ev` for the item and on resync until the gesture closes. Leading hypothesis: the second gesture's `ev` for its own move (the fake emits on `setTimeout(0)`) lands before `close()`, so `itemReads` is 3, not 2. The alternative is a first-gesture read landing after the Escape. Method:
  1. Baseline `--repeat-each=50` on `7a7174f`, macOS and Linux, recording the failing actual values.
  2. Add temporary request timestamps (not committed).
  3. Fix at the cause. If the app reads its own applied move's event, that is a wasted GET and the fix goes in `flow.ts` (ignore `ev` whose `pos` matches a send this gesture made, or close the read path once a send starts). If the extra read is legitimate, the test asserts the deterministic read set (`expect.poll` on the settled count after the event is seen) instead of an exact count taken mid-flight.
  `retries: 0`, and no longer waits, `skip`, `fixme` or `slow`.

### Modular Design Principles
One concern per file under `web/src/project/`. Data calls (`api.ts`), read state (`useProject.ts`), text (`text.ts`), cards (`Charter.tsx`, `Rulings.tsx`, `Context.tsx`), gesture parts (`CharterEditor.tsx`, `dialogs.tsx`, `History.tsx`). No new shared abstraction.

## Components and Interfaces

| File | Chunk | Interface |
|---|---|---|
| `client/stream.ts` | entry | parser branch for `event: project` -> `window` `MessageEvent("px-project")` (D2) |
| `board/Card.tsx` | entry | `cardName(e)` (D12) |
| `ui/controls.css` | entry css | placeholder color (D13) |
| `project/ProjectPage.tsx` | `/project` | `ProjectPage()`; D1, D8 |
| `project/useProject.ts` | `/project` | `useProject(name): { view: ProjectView\|null; error: ProjectReadError\|null; loading: boolean; reread(): Promise<ProjectView\|null> }` |
| `project/api.ts` | `/project` | `read(name)`, `history(name, before?)`, `send(name, cmd, key)` -> `Result<…>` |
| `project/text.ts` | `/project` | `sourceText(r)`, `eventText(e)`, `refusal(fail): { field?: string; text: string }`, `webLink(s): string\|null`, `RENAME_LIMIT` |
| `project/Charter.tsx` | `/project` | `Charter({ view, writable, onEdit })` incl. conflict notice |
| `project/Rulings.tsx` / `Context.tsx` | `/project` | list plus Add / Retire / Remove triggers; load `dialogs` / `ConfirmDialog` with `loader()` |
| `project/CharterEditor.tsx` | gesture | `CharterEditor({ name, view, reread, onClose })`; D5 |
| `project/dialogs.tsx` | gesture | `AddRuling({ name, onDone, onClose })`, `AddContext(…)` |
| `project/History.tsx` | gesture | `History({ name, frame })` (`frame` counter from `useProject`) |
| `item/confirm.tsx` | gesture `Confirm` | `Kind` + `"dag" \| "revoke"`, `opening(kind, id)` -> `(reason?, coord?)`, `dagText` |
| `item/Header.tsx` | `/items/:id` | `humanActions` + `dag`, `revoke` |
| `item/Notice.tsx` | `/items/:id` | dag-cap body (DF5) |
| `system/model.ts`, `SystemPage.tsx` | `/system` | D11 |
| `assign/AssignTab.tsx` | assignments | D11 |
| `docs/docs.css` | docs chunk css | D14 |
| `move/flow.ts` or `e2e/drag.spec.ts` | board gesture or test | D15 |

## Data Models

No new wire type. Local state only:

```ts
// project/useProject.ts
type ProjectReadError = { kind: "key" } | { kind: "failed" };   // key = bad-request "project" (DL1)
// project/CharterEditor.tsx
type Open = { base: string | null; seen: string[]; key: string; draft: string;
              state: "editing" | "busy" | "new-conflict" | "stale"; current?: CharterView };
```

Fake (`e2e/fake/server.ts`), typed from `../../src/api` only:
- State `projects: Map<name, { events: ProjectEventView[]; view: ProjectView }>`, built by `setProject(name, view, events?)`.
- `GET /api/project` -> view, or `bad-request project` for a name failing `^[A-Za-z0-9._:/-]{1,64}$` (mirrors `parse_project_key`, `crates/pernix-model/src/text.rs`: 1-64 bytes, `repo_char`). No space is allowed, so the existing fixture "Beta Project" hits DL1. The fixtures keep it as the DL1 case and add key-shaped names for the main paths.
- `GET /api/project/history` pages with `before` and `limit` (default 50) and ends on an empty page.
- `POST /api/project/commands` checks the `Idempotency-Key`, `base` against the current rev (`stale-charter` 409), and `resolves` against the conflicts (`bad-request resolves`). It applies the command to the view, appends a history event (losing texts kept) and returns `ProjectWriteResult`. `onProjectCommand(fn)` overrides the reply for refusal tests (`human-only`, `not-found`, `unavailable`, `held < repos`).
- `emitProject(name)` writes `event: project\ndata: {"project":name}\n\n`. `addConflict(name, charter)` injects a sync-arrived version (case A: higher `(version, rev)` becomes current; case B: lower stays a conflict) and emits.
- Fixtures: `projectView(...)`, `charterView(...)`, a `ProjectRow` with `key != name` (R2.5), a `SystemStatus` with and without `host` / `socket` / `terminalsWithItems`, assignments with and without `pushedAt`, a Spec item in In Progress with `dag-cap` and one or two escalated coords, and items with `pr.permission` set, unset and merged.

## Error Handling

1. **Project read fails**: Retry card, repos and items still shown (R1.16).
2. **Name fails key shape**: DL1 note, no Retry, repos and items shown (R1.13).
3. **No member repo** (`repos === 0`) or **unreadable** non-empty: write controls disabled with the reason. Plain note "Couldn't read project data from: <names>." (R1.13).
4. **Write refused**: D4 mapping. Input kept, shown data unchanged (NFR reliability).
5. **Lost reply**: the same key on Retry. The daemon returns the first result (project-store D5).
6. **Stale charter / new conflict**: D5. The draft is never lost.
7. **Gesture chunk fails to load**: "Can't load this dialog" Banner with Retry (existing pattern).
8. **Offline / reconnecting / session ended**: read-only. Every write control is disabled with `RECONNECT` (R1.15). An open dialog keeps its input and disables confirm (existing `Confirm`).
9. **DAG / revoke refused**: dialog stays open, text through `dagText` / `ruleText`, reason kept (R3.4, R5.3).

## Testing Strategy

### Unit (vitest, `web/src/**.test.ts(x)`)
- `client/stream.test.ts`: a `project` frame dispatches `px-project` with data, `ev` handling is unchanged, and a malformed project frame changes nothing.
- `project/text.test.ts`: source words, event words, refusal mapping per code, `webLink` (http/https only, no credentials, `javascript:` refused).
- `project/useProject.test.ts`: reread on a matching frame only, latest-wins overlap, resync reread.
- `project/editor.test.tsx`: the C2 guard (seen-set growth blocks Save, next Save resolves the full set), stale keeps the draft, a rebase gets a new key.
- `item/confirm.test.tsx`: `dag` body, `revoke` body, `dagText` per refusal.
- `item/header-actions.test.tsx`: `humanActions` `dag` / `revoke` truth table (writable, terminal, merged, stage).
- `system/model.test.ts`: socket and terminals text with and without the fields.
- `board/board.test.tsx`: `cardName` order contains the visible text.

### E2E (Playwright, desktop and mobile, `e2e/test.ts` fails on console error or CSP)
- `e2e/project.spec.ts`: existing plus the new R1 and R2 states.
- `e2e/project-charter.spec.ts`: editor, stale, conflict, guard.
- `e2e/project-history.spec.ts`
- `e2e/dag-override.spec.ts`, `e2e/revoke.spec.ts`
- `e2e/system.spec.ts`, `e2e/assign.spec.ts`: read fields.
- `e2e/w5-lazy.spec.ts`: the `/project` route loads no editor, dialogs or history until the gesture, and the item page loads no `confirm` chunk until the gesture.
- `e2e/axe.spec.ts`: `EXCLUDED` removed, with new states below.

### axe (R11.2)
`axe.spec.ts` gains a `W5_STATES` table looped over light and dark. Desktop and mobile come from the Playwright projects. Each entry gives a setup and the dialog or section scanned: charter view, charter empty, editor, editor with conflict, new-conflict guard, rulings, add ruling, retire confirm, context, add context, remove confirm, history, mobile tabs (the rulings and context tabs, mobile project only), DAG override dialog, revoke confirm, System with host/socket/terminals, Assignments with push time.

### Linux and repeat runs (R8, R9, R11.5)
- Web job in `ubuntu:24.04`, non-root, per `docs/specs/2026-11-29-auto-approve-default/evidence-local.md`, for `pnpm test`, `pnpm build` / `check-size` and the full Playwright run. Scratch HOME, `unset CLAUDE_CONFIG_DIR` plus each `ORCA_*`, hard timeouts.
- `drag.spec.ts:581` with `--repeat-each=50`: baseline on `7a7174f` and after the fix, on macOS and Linux, 0 of 50 after.

## Requirement-to-test table

| Req | Test (file) |
|---|---|
| R1.1 | `project page reads by stored name; desktop columns; mobile tabs with counts` (`e2e/project.spec.ts`) |
| R1.2 | `charter shown with version, who, when`; `charter empty: write the first charter (H, writable)` (`e2e/project.spec.ts`) |
| R1.3 | `edit charter: Write/Preview, Save sends base and one key per opening, view changes from reread` (`e2e/project-charter.spec.ts`); `editor keeps one key across retries` (`src/project/editor.test.tsx`) |
| R1.4 | `stale save keeps draft, shows current beside it` (`e2e/project-charter.spec.ts`); `stale keeps draft; rebase gets new key` (`src/project/editor.test.tsx`) |
| R1.5, C1 | `conflicts shown in full before Save; Save resolves every shown conflict` (`e2e/project-charter.spec.ts`) |
| C2 case A | `winning version arrives while editing: Save refused stale, draft kept` (`e2e/project-charter.spec.ts`) |
| C2 case B | `losing version arrives while editing: Save blocked, new text shown, next Save resolves full set` (`e2e/project-charter.spec.ts`); `seen-set growth blocks Save` (`src/project/editor.test.tsx`) |
| C3 | `losing texts stay in history after resolve` (`e2e/project-history.spec.ts`) |
| R1.6 | `rulings: verbatim quote, who, given, source words, item link, served order` (`e2e/project.spec.ts`); `sourceText` (`src/project/text.test.ts`) |
| R1.7 | `add ruling sends add-ruling without source; quote and item errors under field` (`e2e/project.spec.ts`) |
| R1.8 | `retire ruling confirms, leaves list from answer, shows in history` (`e2e/project.spec.ts`) |
| R1.9 | `context path is text, link opens new tab noopener noreferrer, non-http link is text` (`e2e/project.spec.ts`); `webLink` (`src/project/text.test.ts`) |
| R1.10 | `add context path or link with why; remove confirms` (`e2e/project.spec.ts`) |
| R1.11 | `write shows summary and rereads; held < repos shows notice` (`e2e/project.spec.ts`) |
| R1.12 | `refusals in plain words: human-only, not-found, unavailable, bad-request` (`e2e/project.spec.ts`); `refusal` (`src/project/text.test.ts`) |
| R1.13 | `no member repo disables writes`; `unreadable repos named`; `name outside key shape: note, repos and items shown` (`e2e/project.spec.ts`) |
| R1.14 | `project frame for shown key rereads; other key no read` (`e2e/project.spec.ts`); `useProject frame filter` (`src/project/useProject.test.ts`); `project frame dispatches px-project` (`src/client/stream.test.ts`) |
| R1.15 | `offline: readable, every write control disabled` (`e2e/project.spec.ts`, existing test extended) |
| R1.16 | `11 Loading: skeleton cards, no spinner` (existing); `read fails: Can't load with Retry, repos and items shown` (`e2e/project.spec.ts`) |
| R1.17 | `Switch project: replaces the URL, keeps board filters` (existing, `e2e/project.spec.ts`) |
| R2.1 | `history lists kinds, who, when, texts, imported` (`e2e/project-history.spec.ts`); `eventText` (`src/project/text.test.ts`) |
| R2.2 | `more reads before=<last id>, empty page hides more; retired ruling in history` (`e2e/project-history.spec.ts`) |
| R2.3, R2.5 | `key != name: items, repos, counts and Open on the board use the name` (`e2e/project.spec.ts`) |
| R2.4 | `rename limit shown in help text` (`e2e/project.spec.ts`); closeout lists it |
| R3.1 | `dag-cap banner offers Override to H while writable; body says you or the foreman` (`e2e/dag-override.spec.ts`); `humanActions dag` (`src/item/header-actions.test.tsx`) |
| R3.2 | `one coord preselected; several coords none; blank reason keeps confirm disabled` (`e2e/dag-override.spec.ts`) |
| R3.3 | `confirm sends dag override with one key per opening; closes on 200` (`e2e/dag-override.spec.ts`) |
| R3.4 | `refusal keeps dialog open with reason` (`e2e/dag-override.spec.ts`); `dagText` (`src/item/confirm.test.tsx`) |
| R4.1-R4.3 | `host, socket, terminals with items present and absent` (`e2e/system.spec.ts`); `orcaText` (`src/system/model.test.ts`) |
| R4.4 | `Last push with age present and absent, current and history` (`e2e/assign.spec.ts`) |
| R5.1 | `Take back shown when permission set, hidden when merged, terminal or unset` (`e2e/revoke.spec.ts`); `humanActions revoke` (`src/item/header-actions.test.tsx`) |
| R5.2 | `confirm sends revoke-merge with one key; control goes; history reads Merge permission revoked` (`e2e/revoke.spec.ts`) |
| R5.3 | `refusal shown through ruleText` (`e2e/revoke.spec.ts`) |
| R6.1, R6.2 | Web viewer is always H (F3, Q1 O1). `controls disabled when not writable` covered per action in the R1.15, R3, R5 tests |
| R6.3 web | `human-only 403 from fake shown, state unchanged`, once per action: save-charter, retire-ruling, revoke-merge (`e2e/project-charter.spec.ts`, `e2e/project.spec.ts`, `e2e/revoke.spec.ts`). H-or-FM actions get the `actor-not-allowed` variant (`e2e/project.spec.ts`, `e2e/dag-override.spec.ts`) |
| R6.3 server | Existing, no Rust change: `charter_human_only`, `ruling_actor_table`, `context_actor_table` (`crates/pernix-rules/tests/project.rs`); `actor_table` row `RevokeMerge` H only (`crates/pernix-rules/tests/pr.rs`); `override_needs_fm_or_h_and_reason` (`crates/pernix-rules/tests/dag.rs`); `ui_override_grants_round`, `ui_override_refusals` (`crates/pernix-daemon/tests/commands.rs`). Run in the evidence job |
| R7.1 | `axe: … has no WCAG 2.1 A/AA violations` with `EXCLUDED` removed (`e2e/axe.spec.ts`) |
| R7.2 | `cardName order contains visible text` (`src/board/board.test.tsx`); axe `/board`; board and drag specs green |
| R7.3 | axe `/items/new` light and dark, plus every page with a `Select` in the PAGES list |
| R8.1, R8.2 | `no horizontal scroll at 1440, 393 and 320` unchanged (`e2e/a11y.spec.ts`), macOS and Linux jobs |
| R9.1-R9.3 | `entries without moves read the item once per gesture` (`e2e/drag.spec.ts`) `--repeat-each=50`, baseline and after, macOS and Linux; cause in commit and closeout |
| R10.1 | `w5 parts load on gesture` (`e2e/w5-lazy.spec.ts`); `check-size` groups |
| R10.2-R10.4 | `web/scripts/check-size.mjs` per commit, bytes in each commit message; RK1 report after commit 1 |
| R11.1 | All e2e above, desktop and mobile |
| R11.2 | `W5_STATES` (`e2e/axe.spec.ts`) |
| R11.3 | Fake routes exercised by every project, DAG and revoke spec; `fake.spec.ts` extended for paging and refusals |
| R11.4 | `web/scripts/check-pm.test.mjs`; `crates/pernix-svc/tests/tripwire.rs`; `cargo xtask gen-ts` then `git diff --exit-code web/src/api` (evidence job) |
| R11.5 | Linux web job in evidence (`ubuntu:24.04`, non-root) |
| R11.6 | This table; tasks.md repeats it per task |

## Deviations from requirement text

- **DV1 (R1.4).** "Offer to load the current version beside the draft" is a read-only reveal plus an explicit rebase action (D5). The draft is never replaced automatically.
- **DV2 (R1.5, C2 case B).** The daemon does not refuse a save when a losing conflict arrives after the editor opened (`crates/pernix-rules/src/project.rs` `check`, `SaveCharter`: `stale-charter` only on `base != current`). The web guard (D5) blocks Save in its place, per foreman O1 (msg_138317c3b89a). A residual race between the pre-save GET and the POST is accepted, and that text stays in `conflicts`. Rust follow-up for closeout: save-charter refuses when `resolves` != full conflict set.
- **DV3 (R1.14).** History rereads its first page on a frame only when no "more" page is loaded. Otherwise it offers "Reload history" so the reading position is kept (D7).
- **DV4 (R6.2).** Human-only controls are never hidden for a non-H viewer, because the web has none (F3, Q1 O1). The disabled state is driven by `writable` and repos only.
- **DV5 (R3.4).** Refusal kinds the requirement does not list (`restart-pending`, `plan-changed`, `lease-lost` …) show the daemon message, as `ruleText` does for unknown text.
- **DV6 (R1.9).** Links use `webLink` (http and https). `item/pr.https` stays https-only for PR links.
- **DV7 (DF3).** Take back sits in the header action slot, not inside the PR or Approvals panel.

## Commit plan and bundle (R10)

Each commit message records `check-size` entry bytes before and after, plus every raised route or chunk cap with its measured overrun. New gesture chunks get `CAPS` entries at measured + 0, and `/project` route cap rises by the measured overrun.
1. `client/stream.ts` project frame plus unit test. **Report entry delta to the coordinator and wait (RK1).**
2. Fake project routes and fixtures. No app code.
3. Project page key fix (D1) plus R2.5 test.
4. Project read, cards, live reread (D3, D6 read, D8).
5. Project writes: dialogs, confirms, editor, guard (D4-D6).
6. History (D7).
7. DAG override and revoke (D9, D10).
8. Read fields (D11).
9. Card name and placeholder; remove `EXCLUDED` (D12, D13). Entry measured. If 1 + 9 passes the cap, ask before it lands (R10.3).
10. DocHead fix (D14), with Linux evidence.
11. Drag flake fix (D15), with the baseline and after counts in the message.
12. axe `W5_STATES` and the lazy spec.

## Open questions

None open. C2 case B was ruled O1 by the foreman (msg_138317c3b89a). The RK1 bytes come after commit 1.

## Links

- Requirements: [requirements.md](./requirements.md); journal: [journal.md](./journal.md)
- Related specs: `docs/specs/2026-11-28-project-store/` (D1, D4, D5, D7, D13; closeout 4, 9, 11), `docs/specs/2026-11-28-assignee-ui/` (W4 closeout), `docs/specs/2026-11-29-auto-approve-default/` (evidence method)
- Designs: `design/INDEX.md` screens 08, 09, 11, 12
