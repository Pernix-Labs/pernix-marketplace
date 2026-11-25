---
status: approved
createdAt: 2026-11-25T04:20:26Z
updatedAt: 2026-11-25T04:23:55Z
approvedAt: 2026-11-25T04:23:55Z
---

# Design: API switch (merged pages use api-gaps data)

**Spec ID:** 2026-11-25-api-switch
**Requirements:** [requirements.md](./requirements.md)

## Overview

One PR, `web/` only (never `web/src/api`). Each api-gaps datum replaces its seam body; pages keep calling seams. Optional field absent -> seam returns today's value (G2). New UI (Show changes, Restore dialog) lazy, loaded on gesture. Entry gets in-place code only, no new module, no new preload path (DS13).

## Code Reuse Analysis

### Existing Components to Leverage
- **Seams** `text/labels.ts` `projectLabel`, `board/filters.ts` `matchesText`/`applyFilters`, `item/pr.ts` `prView`, `item/seal.ts` `sealView`, `item/lww.ts` `lwwNotice`, `move/flow.ts` `targetsOf`/`beginMove`, `form/locks.ts` `locksOf`, `form/state.ts` `createPlan`: bodies change, callers mostly unchanged.
- **`item/Header.tsx` ask machinery** (`openAsk`/`sendAsk`, `Ask`, lazy `confirm` part, `lost` Retry banner): Restore becomes a third `Kind` beside `merge`/`override`. No new dialog state machine.
- **`item/confirm.tsx`** `opening(kind, id)` (one key per opening, DS9), `ConfirmAction`, `DONE`/`NETWORK` text tables; **`item/ConfirmDialog.tsx` `Confirm`** (tone `danger`, busy, error, RECONNECT when unwritable).
- **`item/panels.tsx` `part` + `useGesture`**: Show changes chunk `item/changes.tsx`, same memo/Retry as other parts.
- **`ui/Overlay`** (Dialog desktop, BottomSheet mobile), **`ui/CodeBlock`** (text children only), **`ui/Skeleton`**, **`ui/Banner`**.
- **`item/Notice.tsx` `noticeFor`/`ActionLink`**: existing `Open run` external action; gains a button action for Show changes.
- **`item/StageCard.tsx` PR panel** `Check` rows: already iterates `prView(v).checks`.
- **`text/rules.ts` `ruleText`, `fieldLabel`**; **`form/errors.ts` `fieldKey`** (Field -> FieldKey, today private), `toErrors` (create refusal mapping, R4 of item-form).
- **`move/flow.ts` gesture** (`Gesture.sub`, `current`, `choose`, seed path), **`move/dialogs.tsx`** (`item?: ItemView | null`, Skeleton until item).
- **`live.ts`** `live.state` store (board), `store.ts` `store`/`useStore`.
- **`client/http.ts` `call`** (query encoding, `mutate` offline gate + `Idempotency-Key`), **`client/routes.ts` `action`**.
- **`e2e/fake/server.ts`** hook pattern (`onCommand`, `onCreate`), `fixtures.ts`.
- **`seams.test.ts` `SEAMS`** table, **`scripts/check-size.mjs` `CAPS`/`ROUTE_CAPS`**.

### Integration Points
- **Daemon routes** (api-gaps design "Routes"): `GET /api/board/search?text=` -> `SearchHits`; `GET /api/items/{id}/seal` -> `SealChanges`; `POST /api/items/{id}/seal/restore` -> `Restored` (human only; 403 `rule` `human-only` `{action: override}`; 409 `store` codes `unclean`, `not-tampered`, `seal-source-missing`, `restore-incomplete`). Search text empty/over 200 -> 422.
- **Extended reads**: `SystemStatus.projects?`, `BoardEntry.moves?`, `Needs.assignee?`, `ItemView.locks?/prUrl?/tampered?`, `PrState.checks?/runUrl?`, `LwwLoss.fields?/wonOn?/lostOn?`, `CreateItem.deps?/skips?/skipsReason?`.
- **No storage**. Filter text stays in `localStorage` `pernix.board.filters` (unchanged v1 shape).

## Architecture

Seam switch. Each requirement edits one seam (+ its test), one renderer where the seam's shape grows, fake daemon, seams scan.

```mermaid
graph TD
  subgraph entry [entry chunk: in-place code only]
    RT[client/routes.ts +boardSearch, sealChanges, restoreSeal]
    LB[text/labels.ts projectLabel]
    FL[board/filters.ts search store + applyFilters hits]
    BP[board/BoardPage.tsx]
    MF[move/flow.ts entryTargets, needItem, assignee rule]
  end
  subgraph item [item group, lazy]
    PR[item/pr.ts prView]
    SE[item/seal.ts sealView]
    LW[item/lww.ts lwwNotice, lwwLine]
    NO[item/Notice.tsx]
    HD[item/Header.tsx Restore button]
    HI[text/history.ts opText lww]
  end
  CF[item/confirm.tsx kind restore, lazy on gesture]
  CH[item/changes.tsx Show changes, lazy on gesture, NEW]
  FM[form group: locks.ts, state.ts createPlan, submit.ts, errors.ts]
  BP --> FL --> RT
  BP --> MF --> RT
  NO --> PR & SE & LW
  HI --> LW
  NO -. gesture .-> CH --> RT
  HD -. gesture .-> CF --> RT
  FM --> RT
```

### Design decisions

- **DS1 PR seam (R3).** `prView` returns `{ rows, prHref, runHref, failing }` (renamed from `checks`/`prUrl`/`runUrl` so the seam scan can pin the raw wire fields). `checks` non-empty -> one row per check, served order, `pass`->PASS, `fail`->FAIL, `running`->Running, `age = at`, `href = https(url)`; `runHref = https(pr.runUrl)`; `failing` = first `fail` name. Else today's single `CI` row, `runHref: null`, `failing: null` (R3.3). `prHref = https(v.prUrl)` either way. `https(u)` lives in `item/pr.ts`: `u` parsed with `new URL(u)`; returns `u` only when `protocol === "https:"`, `hostname !== ""`, `username === ""` and `password === ""`; a throw or any other case -> `null`. StageCard `Check` renders the name as `<a target="_blank" rel="noopener noreferrer">` when `href`; key = index (names may repeat). Notice CI-failed title = `failing ? "CI failed on " + failing : "CI failed"`, body unchanged (`redCauseText`), action `Open run` when `runHref`.
- **DS2 Seal seam (R4.1).** `sealView` -> `{ title, body, files, showChanges, restore }`: `tampered` non-empty -> body `"<n> files differ from the seal: <p1>, <p2>."` / `"1 file differs from the seal: <p>."`, `files` = paths, `showChanges: "Show changes"`, `restore: true`. Absent or empty -> today's body, no actions.
- **DS3 Show changes (R4.2, R4.3, DN1).** Notice action variant `{ label, changes: true }` renders a `Button` (secondary sm); Notice owns `useGesture(changes)` where `changes = part("Changes", () => import("./changes"))`; prefetch on pointerenter/focus like other parts. `item/changes.tsx` `ShowChanges({ id, onClose })`: `Overlay size="md"` (desktop Dialog, mobile BottomSheet), title "Changes since sealing", summary = the notice body. On mount `client.sealChanges(id)`: loading -> `Skeleton` rows; error -> `Banner` error, title = daemon text (`ruleText`/`message` path, network -> "Couldn't load the changes."), action Retry (re-requests). Loaded: per path `<h3>` path, change label (`changed` Changed, `added` Added, `removed` Removed), then `text !== null` -> `CodeBlock` with the diff string as one text child; `text === null` -> `"Sealed <size> B · <oid7>"` / `"Current <size> B · <oid7>"` lines (missing side omitted); `truncated` -> "Diff shortened". Every daemon string is a JSX text child; no `dangerouslySetInnerHTML`, no markdown (R4.3). DN1: no design frame; this layout is the record.
- **DS4 Restore (R4.4-R4.9).** `Kind = "merge" | "override" | "restore"`. `humanActions(v)` gains `restore: sealView(v)?.restore === true`, ignoring `ro`/`writable` (sealed items are terminal). Header pushes `askButton("restore", "danger", "Restore sealed version")`, `disabled={!useLive().writable}` (mobile: same action row, touch size, design 03 mobile frame). `opening("restore", id)` sends `client.restoreSeal(id, key)` (`mutate: true`, key reused by every retry of this opening; daemon ignores it on this route). `ConfirmAction` restore: title "Restore sealed version?", body `` `${named(v)}: replaces the current contents of ${n} file(s) with the sealed version: ${paths}.` `` (`named` = id + title; paths from `sealView(v).files`), confirm "Restore sealed version", busy "Restoring…", tone `danger`, no reason. Answer mapping: 200 -> `{ ok: true }` (no `Applied`; `sendAsk` already falls back to `fresh()` when there is no `itemView`); `DONE.restore = "Sealed version restored."` via existing toast + `announcement` (polite; DN2 no frame). API refusal -> dialog error: `rule` `human-only` -> `HUMAN_ONLY.restore = "Only the human may restore a sealed item."` (Q-D1 of api-gaps: `action` is `override`, so `ruleText` would say "override"); other `rule` -> `ruleText`; `store` -> daemon `message` verbatim. Network -> `NETWORK.restore = "Couldn't restore. Try again."`; offline -> Confirm's existing RECONNECT hint and disabled confirm. Replay (R4.9): the opening remembers a lost (network) attempt; a later 409 `store` `not-tampered` in the same opening is success. Nothing on the page changes before the answer; refusal or failure leaves the view (tampered notice, Restore) as it was. 401 -> shell.
- **DS5 Two-machine text (R5).** `lwwNotice(v)` keeps its show rule and reads the newest `lww` op's `LwwLoss`. `fieldsText(fs)` = `fieldLabel(f).toLowerCase()` joined `a` / `a and b` / `a, b and c`. Time = `toLocaleTimeString("en-GB", HM)` of `wonAt` (HistoryList format). Bodies: R5.1 `Kept the <fields> from <wonOn> at <hh:mm>.` + R5.2 `The other value, from <lostOn>, is in history.` or `The other value is in history.`; R5.3 `Kept the newer <fields> at <hh:mm>. The other value is in history.`; R5.4 today. `lwwLine(loss)` = `fields` non-empty and `wonOn` set -> `<Fields> kept from <wonOn>` (first letter capitalised, design 03 "Title kept from mac-studio") else `null`; `text/history.ts` `opText` lww branch = `lwwLine(op.lww) ?? "Edited on two machines"` (R5.6). `text/history.ts` already lives only in lazy groups, so importing `item/lww.ts` adds nothing to the entry.
- **DS6 Project names (R1).** `projectLabel(key, system) = system?.projects?.find((p) => p.key === key)?.name ?? key`. All six render sites already call it; filter state keeps keys.
- **DS7 Board search (R2).** State in `board/filters.ts` (no new module on the entry): `hits: Store<Hits>`, `Hits = { text: string; ids: Set<string> | null; pending: boolean }` (`ids: null` = local fallback). `searchText(text)`: `t = text.trim()`; `seq++` (drops any in-flight answer, R2.3 incl. clear); clear timer; `t === ""` -> `hits = { text: "", ids: null, pending: false }`, no request; else `hits.pending = true` (ids/text kept = previous result set, R2.7), timer `SEARCH_DEBOUNCE_MS = 250` -> `n = seq`, `client.boardSearch(t)`; answer with `n !== seq` dropped; ok -> `{ text: t, ids: new Set(ids), pending: false }`; any failure -> `{ text: t, ids: null, pending: false }` (R2.6). `applyFilters(es, f, h = null)`: text predicate = `f.text.trim() === ""` -> pass; `h?.ids` -> `h.ids.has(e.id)`; else `matchesText(e, h ? h.text : f.text)`. BoardPage: `useStore(hits)`; `useEffect(() => searchText(filters.text), [filters.text, board])` (board change = live data, R2.4; live already debounces reads). No-match `EmptyState` hidden while `pending`. Fallback renders the identical columns; no banner, no toast (R2.6). `SearchBox` `maxLength={200}` (R2.5); a longer saved text gets 422 -> local fallback. Project/repo filters stay local (search sent with `text` only, hits intersected). `form/Deps.tsx` keeps `matchesText` (dependency picker is local, not in scope).
- **DS8 Moves from BoardEntry (R6).** `targetsOf(item)` and new `entryTargets(entry)` share `fromMoves(moves, item | null)`; `.moves` read only in `move/flow.ts`. `fromMoves`: `allowed` with `needs.assignee === true` -> `{ kind: "rejected", text: NEEDS_ASSIGNEE }`, `NEEDS_ASSIGNEE = "Needs an assignee. Assign it first, or ask the foreman to start it."` (design 01); applies to board, Move to, mobile sheet, item header. `beginMove(id, from)` without seed: entry = `live.state.get().board?.entries.find(e => e.id === id)`; `entry?.moves` -> `targets = entryTargets(entry)` synchronously (columns light at drag start), `item = null`, no read; `live.state.sub` refreshes targets from the new entry while open (R6.5; entry gone or `moves` gone -> today's read path from then on). No `moves` -> today's `loadTargets` read (DS2 of board-ui, R6.2). `needItem(g): Promise<ItemView | null>` memoised per gesture: one `client.item(id)`, sets `g.item`, notifies `g.sub`; failure -> `g.failed = true`, existing text "Couldn't check where <id> can move. Nothing changed." Callers: BoardPage and MoveTo when opening `InputDialog` or `FailedDialog` (dialogs show their Skeleton until `item`; BoardPage subscribes `dialog.g.sub` to re-render, closes on `g.failed`); `choose` when `t.hold` (needs `review/qa.heldSince`). Drop / Move to with `dialogFor === "none"` sends with no item read (R6.3).
- **DS9 Locks (R7).** `locksOf(v) = new Set(v.locks?.flatMap((f) => fieldKey(f) ?? []))`; `fieldKey` exported from `form/errors.ts` (same mapping as learned `field-locked`). Map: `type project repo agent model effort title description` -> same key; `dependency` -> `deps`; `{skip}` -> `skips`; `{auto-approve}` -> `autoApprove`; `auto-merge` -> `autoMerge`; `assignee` -> none (no control, ignored). FormPage already merges `locksOf` with learned locks, renders DS7 helper, and shows the R5.8 banner when `locksOf(view).size > 0` (R7.3, R7.4). `diff` already sends only changed fields (R7.5).
- **DS10 Create in one request (R8).** `createPlan(v): CreateItem` (no `followUps`): adds `deps: v.deps.map(({ target, until }) => ({ target, until }))` when non-empty, `skips` + `skipsReason: v.reason` when skips non-empty; else keys omitted (R8.3, byte-equal). `create()` = one `client.createItem(body, keys.for(body))`; same key on retry (existing `Keys`, R8.4). Refusal -> `toErrors(fail, null, depTargets)`: new third arg routes 404 `not-found` for a dep target to that row (today create sends it to the banner); `dependency-cycle`, `unknown-dependency`, `text` reason -> existing field/row mapping (R8.2). Dead after this: `handoff` store, `followField`, FormPage `"handoff"` outcome branch and "Created <id>. …" text -> deleted (R8.5). Edit `save()`/`diff` unchanged (R8.6).
- **DS11 Routes (R9.3).** `client/routes.ts`: `boardSearch = (text: string) => call<SearchHits>("GET", "/api/board/search", { query: { text } })`; `sealChanges = (id) => call<SealChanges>("GET", `/api/items/${e(id)}/seal`)`; `restoreSeal = (id, key?) => call<Restored>("POST", `/api/items/${e(id)}/seal/restore`, { key, mutate: true })`.
- **DS12 Seams scan (R9.4).** New `SEAMS` rows: `/\bsystem\b[^\n]*\.projects\b/` -> `text/labels.ts`; `/\bboardSearch\b/` -> `board/filters.ts` (allow `client/routes.ts`: declares the route); `/\.(checks|runUrl|prUrl)\b/` -> `item/pr.ts`; `/\.tampered\b/` -> `item/seal.ts`; `/\b(wonOn|lostOn)\b/` -> `item/lww.ts` (allow `api/LwwLoss.ts`); `/\.locks\b/` -> `form/locks.ts`. Existing `.moves` row stays (`move/flow.ts`).
- **DS13 Bundle.** Entry modules touched in place: `client/routes.ts`, `text/labels.ts`, `board/filters.ts`, `board/FilterMenu.tsx`, `board/BoardPage.tsx`, `move/flow.ts`. Estimate +0.5-0.75 KiB gzip vs 790 B headroom (entry 40 170 B, closeout docs-reports-ui section 1). Task 1 builds the search and moves code first and reports entry and every touched chunk. Threshold 40 560 B (400 B headroom at spec end, foreman ruling), checked at task 1 and every later measurement. Entry > 40 560: search moves to a lazy `board/search.ts` chunk loaded on the first non-empty text (local fallback while it loads) without asking, then re-measure; still > 40 560 -> ask the coordinator with numbers. Lazy groups: `src/item/ItemPage.tsx` (Notice, Header, seams), `src/item/confirm.tsx` (restore kind), `src/item/stages.tsx` if StageCard lands there, form group (net likely smaller: follow-ups and handoff deleted), new `src/item/changes.tsx` (new `CAPS` row, else `check-size.mjs` fails on an uncapped dynamic entry). Caps at measured + 128, commit quotes ruling (a). Routes summing those groups follow.

### Modular Design Principles
- One datum, one seam module (DS12 enforces).
- New UI only in `item/changes.tsx` (new) and `item/confirm.tsx` (existing lazy).
- No client rule logic: locks, moves, search hits, restore permission are daemon data; the web maps text only.

## Components and Interfaces

### `item/pr.ts` (seam, item group)
- **Interfaces:** `prView(v: ItemView): PrView | null`.
- **Reuses:** `ciResult`, `assertNever`. Callers: `item/StageCard.tsx`, `item/Notice.tsx`, `item/Header.tsx` (field renames only).

### `item/seal.ts` (seam, item group)
- **Interfaces:** `sealView(v): SealNotice | null` (shape unchanged; values filled).

### `item/changes.tsx` (new, lazy on gesture)
- **Interfaces:** `ShowChanges({ id, onClose })`.
- **Dependencies:** `client.sealChanges`, `ui/Overlay`, `ui/CodeBlock`, `ui/Skeleton`, `ui/Banner`, `ui/Button`, `text/rules.ruleText`.

### `item/confirm.tsx` (existing lazy)
- **Interfaces:** `Kind` + `"restore"`; `opening("restore", id)`; `ConfirmAction` restore branch; `DONE`, `NETWORK`, `HUMAN_ONLY` tables.
- **Dependencies:** `client.restoreSeal`, `Confirm`, `item/seal.sealView`.

### `item/Header.tsx`, `item/Notice.tsx` (item group)
- Header: `humanActions().restore`, Restore button (disabled unwritable). Notice: CI-failed title, Show changes button + `useGesture(changes)`; seal branch passes the action.

### `item/lww.ts` (seam), `text/history.ts`
- **Interfaces:** `lwwNotice(v)`, `lwwLine(loss: LwwLoss): string | null`, `fieldsText(fs: Field[]): string`.

### `text/labels.ts`
- **Interfaces:** `projectLabel(key, system)` (body only).

### `board/filters.ts` (seam, entry)
- **Interfaces:** `hits: Store<Hits>`, `searchText(text: string): void`, `SEARCH_DEBOUNCE_MS = 250`, `applyFilters(es, f, h?)`, `matchesText` (unchanged).

### `move/flow.ts` (seam, entry)
- **Interfaces:** `targetsOf(item)`, `entryTargets(entry)`, `needItem(g)`, `NEEDS_ASSIGNEE`; `beginMove` signature unchanged.

### `form/locks.ts`, `form/state.ts`, `form/submit.ts`, `form/errors.ts`
- `locksOf(v)`; `createPlan(v): CreateItem`; `create(v, keys)`; `export fieldKey`; `toErrors(fail, field, deps?: string[])`.

### `e2e/fake/server.ts`, `e2e/fake/fixtures.ts`
- Routes `GET /api/board/search` (default: id/title/description lowercase contains; 422 for empty or > 200, body as daemon), `GET /api/items/{id}/seal` (default `fx.sealChanges(id)`), `POST /api/items/{id}/seal/restore` (default 200 `Restored`, item's `seal` -> `match`, `tampered` removed). Hooks `onSearch(text)`, `onSeal(id)`, `onRestore(id)` returning `CommandReply` (incl. `"destroy"`). Refusal fixtures: `human-only` 403 `{ kind: "rule", detail: { rule: { "human-only": { action: "override" } } } }`; `unclean` / `not-tampered` / `seal-source-missing` 409 `{ kind: "store", detail: { store: { code, item, path: null } }, message }` with api-gaps amendments texts. Fixtures gain opt-in `projects`, `moves` on entries, `locks`, `prUrl`, `tampered`, `checks`, `runUrl`, `fields/wonOn/lostOn`; default fixtures omit all (R9.2). Synthetic machines `mac-7f3a`, `linux-02c1`.

## Data Models

```ts
// item/pr.ts
type PrView = {
  rows: { name: string; result: "PASS" | "FAIL" | "Running"; age: Millis | null; href: string | null }[];
  prHref: string | null;
  runHref: string | null; // null when checks absent (R3.3)
  failing: string | null; // first check with state "fail"
};
// board/filters.ts
type Hits = { text: string; ids: Set<string> | null; pending: boolean };
// item/Notice.tsx
type NoticeAction = { label: string; href: string; external?: boolean } | { label: string; changes: true };
// item/confirm.tsx
type Kind = "merge" | "override" | "restore";
type Answer = { ok: true; applied?: Applied } | { ok: false; error: string };
```

## Error Handling

### Error Scenarios
1. **Search fails** (network, offline, 5xx, 422): local id/title match with the requested text; no banner, no toast; next text or board change retries. Stale answer dropped by `seq`.
2. **Show changes fails** (409 `seal-source-missing`, network): error banner in the overlay with daemon text or "Couldn't load the changes." + Retry.
3. **Restore refused** (403 human-only, 409 unclean/not-tampered/seal-source-missing/restore-incomplete): dialog stays, error text (DS4); page unchanged, still tampered.
4. **Restore lost** (network): "Couldn't restore. Try again."; Retry same opening; later `not-tampered` = success. Offline: RECONNECT, confirm disabled.
5. **Item read for a dialog fails** (DS8): gesture fails, existing toast text, dialog closes, nothing sent.
6. **Create refused** (dep/skip error): field/row errors, banner "<n> fields need a fix" / "Nothing was created.", page stays on create. Network: same key on retry, replay = success.
7. **Optional field absent**: seam returns today's value (G2).

## Testing Strategy

### Unit Testing (vitest, per seam: served and absent)
- `src/text/labels.test.ts` "projectLabel uses the Orca project name" (+ null system, absent projects, unknown key).
- `src/board/filters.test.ts` "text filter uses daemon search hits"; fake timers: debounce one request per window; answer after newer text dropped; answer after clear dropped; failure -> local fallback; pending keeps previous set; empty text sends nothing; board change re-runs.
- `src/item/pr.test.ts` "per-job checks and URLs" (states, order, href https only; empty host and `user:pass@` URLs -> `null`); "no checks: single CI row, no Open run" (both states, R3.3).
- `src/item/seal.test.ts` "tampered files, actions" (1 / n files, absent -> today).
- `src/item/changes.test.tsx` loading, error + Retry, text diff, binary sizes/hashes, truncated; "markup payloads in a changed file render as text" (path `<script>…`, diff `<img src=x onerror=…>` -> no element, literal text).
- `src/item/confirm.test.tsx` restore: body names item and files; one POST; human-only text; store message; network text; "lost attempt then not-tampered is success" (network failure, retry in the same opening answers 409 `not-tampered` -> success, view reloaded); refusal leaves view unchanged.
- `src/item/header-actions.test.tsx` Restore shown on tampered terminal item, disabled unwritable, absent without `tampered`.
- `src/item/lww.test.ts` "notice names fields and machines" (R5.1-R5.5, join forms, markup machine name as text); `src/text/history.test.ts` lww row design text and fallback (R5.6).
- `src/move/flow.test.ts` "targets from entry moves, no read"; "needs.assignee is rejected with design text"; no `moves` -> one read; board change refreshes targets; `needItem` once; hold awaits item.
- `src/form/locks.test.ts` "locks from ItemView.locks" (every Field, assignee ignored, absent -> empty).
- `src/form/submit.test.ts` "create carries deps and skips in one request"; no deps/skips byte-equal body; dep `not-found` -> row; retry same key.
- `src/client/http.test.ts` three routes: method, path, query encoding, key header on restore.
- `src/seams.test.ts` DS12 rows.

### Integration Testing
- `web/e2e/fake.spec.ts`: fake serves new routes with daemon shapes and refusal bodies (R9.1).
- `scripts/check-size.test.mjs`: new `src/item/changes.tsx` cap row and route sums.

### End-to-End Testing (Playwright headless, scratch browsers dir)
- `e2e/filters.spec.ts` "project menu and chip show Orca names"; "text filter matches description through search"; search failure keeps the board, no banner.
- `e2e/item.spec.ts` "PR panel checks, Open PR, Open run"; "tampered show changes and restore" (confirm text, one POST, refusals keep tampered, success clears); "two-machine notice names field and machine".
- `e2e/drag.spec.ts` "drag start sends no item read"; "planned to in progress shows needs an assignee".
- `e2e/form-edit.spec.ts` "in progress edit shows locks and assigned banner"; `e2e/form-create.spec.ts` "create with deps and skips is one request; refusal creates nothing".
- `e2e/a11y.spec.ts` axe: tampered with Show changes open, restore dialog, locked edit page.
- `e2e/perf.spec.ts` drag budget re-measured, recorded in closeout.
- Existing e2e unchanged and green with default fixtures (R9.2).

## Approval changes

Foreman ruling (verbatim): "approve design.md. One change to DS13: the entry must keep at least 400 B of headroom at the end of this spec (the next web spec needs room), not merely stay under 40 960. So if task 1 or any later measurement shows the entry above 40 560, move search to the lazy board/search.ts (local filter while it loads, as you describe) without asking; ask me with numbers only if it is still above 40 560 after that. DS4 accepted, including the fixed human-only text and 'lost attempt then not-tampered = success'; add a test for that last path. Links: also refuse a URL whose host is empty or that carries credentials (user:pass@), covered in the prView unit test."

Folded into DS13 (threshold 40 560 B), DS1 (`https(u)`), Testing (`src/item/pr.test.ts`, `src/item/confirm.test.tsx`).

## Open questions

None. Decisions taken under ruling (a): DS3 layout (DN1), DS4 refusal and network texts, DS7 debounce 250 ms, DS13 lazy-search fallback.

## Links

- Related specs: `docs/specs/2026-11-23-api-gaps` (design.md Routes, Reused refusals; amendments.md texts), `docs/specs/2026-11-22-board-ui`, `docs/specs/2026-11-23-item-form`, `docs/specs/2026-11-24-docs-reports-ui` (closeout section 1 caps), `docs/specs/2026-11-22-web-shell`.
- Designs: `design/INDEX.md`; screens 01 board (Drag rejected), 03 item detail (Tampered, PR · CI failed, Edited on two machines, mobile), 07 form (Edit · In Progress).
