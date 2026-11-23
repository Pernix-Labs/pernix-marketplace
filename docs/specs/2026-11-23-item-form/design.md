---
status: approved
createdAt: 2026-11-23T07:35:23Z
updatedAt: 2026-11-23T14:00:00Z
approvedAt: 2026-11-23T07:50:00Z
---

# Design: Item form (create and edit item)

**Spec ID:** 2026-11-23-item-form
**Requirements:** [requirements.md](./requirements.md)

## Overview

Two routes, one lazy page. `/items/new` and `/items/:id/edit` take `FormRoute` (entry stub, `form/lazy.tsx`), which loads `form/FormPage.tsx` by `import()` with the item page's skeleton and error pattern (board-ui DS18) and prefetches on intent (DS19 pattern, no idle prefetch). `FormPage` holds one `FormValues` object; create sends one `POST /api/items` then follow-up commands (Q3); edit diffs `FormValues` against the latest `ItemView` and sends one command at a time until the diff is empty or a command is refused (D5). Every error shown comes from a daemon response mapped to a field by `form/errors.ts`; text through `text/` tables and form-only `form/text.ts`. Seams for API gaps: `form/locks.ts` (Q2), `form/agents.ts` (Q1). No new dependency, no new route, no generated-type edit.

## Rulings recorded at requirements approval (foreman, 2026-11-23)

- **Q1 -> O1.** Agent and Model are text inputs with suggestions from values already on the board snapshot; no client list or matrix; daemon refusal under the field; seam `form/agents.ts` for P11 (DS6).
- **Q2 -> O1.** `locksOf(view)` returns no locks today; `field-locked` refusal shown under the field (DS7). Foreman adds locks on `ItemView` to Rust api-gaps.
- **Q3 -> O1.** Create = `POST /api/items` + `add-dependency`/`set-skips`; partial result stated plainly on the edit page, never a silent drop (DS4). Foreman adds deps/skips on `CreateItem` to api-gaps as a candidate.
- **Q4 -> O1.** Skip Reason field, recorded as deviation DV5.
- **Q5 -> O1.** Auto Approve / Auto Merge in scope (create and edit).
- **Q6 -> O1.** Done banner "New follow-up" -> `/items/new?from=<id>`; `relatesTo: [id]`, project + repo prefilled, caption "Follow-up of <id>".
- **NG1, D4** are deviations deferred to W3/W4 (DV1, DV2).
- **R6 partial save:** page names which fields saved and which did not; Retry sends only the unsaved ones (DS5).
- **Budget:** per-chunk gzip estimates with method below (Budgets). Total over 57 344 B -> asked; answered by the Budget amendment below.

## Budget amendment (foreman ruling O3, 2026-11-23; first item of the PR verdict ask, disclosed to the human)

Amendments after the O3 ruling (record-only, listed in the PR verdict ask):

1. **2026-11-23, static imports counted truthfully (ruling msg_424573ab9337).** Correction to board-ui DS16/DS19: `item/Header.tsx` statically imported `move/MoveTo` and `move/dialogs`, so the merged board PR's "move dialogs load on demand" was untrue on the item page (cold `/items/:id` 53 684 B). They now load by `import()` on gesture with prefetch (b41f3ba).
2. **2026-11-23, Move to group cap 5 073 B (ruling msg_956b5084d316)** = truthful 4 561 + 512. The old 3 023 came from the miscount 2 511.
3. **2026-11-23, form group cap 16 384 B and form routes `/items/new`, `/items/:id/edit` 57 344 B (ruling msg_98729be347a1).** Estimate miss: design 11 250-11 850 B vs measured 15 512 B at the ruling. Last raise in this spec. The `check-size.mjs` edit is pending the human's decision (a worker permission check refused it; foreman thread), so the size step is red on the old caps until then.
4. **2026-11-23, entry chunk grouping (task 7).** `web/vite.config.ts` `codeSplitting` group keeps entry-reachable modules in the entry chunk (without it entry 41 318 B).

Asked (msg_c739df4b28c6): total 57 344 B cannot hold (estimate 63 800-64 600 B; lean variant ~62 100 B still over and drops approved requirements). Ruling O3 with conditions, replacing board-ui B1's total cap:

1. **Entry chunk <= 40 960 B gzip stays the hard cap** (every first load pays it).
2. **Every lazy chunk group has its own cap**, enforced by `check-size.mjs`: form <= 12 288 B (JS + CSS); item page = measured + 1 024 = 9 630 B; Move to UI = measured + 512 = 3 023 B; transition dialogs = measured + 512 = 2 668 B. A dynamic entry without a cap fails the check.
3. **Per route**: entry + the lazy group(s) the route needs before it is usable <= 53 248 B; the check prints each route's sum and fails over it.
4. **Total** stays printed (check output, verdict ask), not capped.
5. No trimming of approved requirements.

Measured bases (main e2d325a, `check-size.mjs`): `ItemPage` 7 474 + 1 132 = 8 606 B; `MoveTo` 1 734 + 777 = 2 511 B; `dialogs` 2 156 B. Method and estimates: Budgets section. Implemented by DS18.

## Conditions recorded at design approval (foreman, 2026-11-23; record-only)

- **C1 Null-project repos (DV11; foreman ruling, replaces the earlier repo-id choice).** Merged API facts: `CreateItem.project` is any `ProjectKey` (1-64 chars, `pernix-model` `text.rs`); `pernix-engine` `core.rs` `Core::create` resolves only `cmd.repo`; `pernix-rules` `transition.rs` `create` never checks project; CLI `item create` takes `--project` free. The API gives no project for a repo whose `RepoRow.project` is null, and a client-invented key would land in stored item files and cannot be cleanly undone, so the form never sends one. Repos with `project: null` are listed under "No project", disabled, with helper "This repo has no project yet. Add it to a project in Orca." (`form/text.ts`); the only client logic is reading `RepoRow.project === null`. Every repo null: the create page shows that state with the same text instead of an empty select (DS19). Deviation DV11: null-project repos are listed disabled with the helper pointing the user to Orca (human ruling msg_154d4cebf643); no longer waiting on API.
- **C2 Preview sanitised path (DS11).** Preview HTML goes only through the item page's path: daemon renderer (`/api/render` and `descriptionHtml` both use `pernix-api` `markdown.rs` `render` with `Mode { lines: false, .. }`, sanitiser tests `markdown.rs` cover `<script>`, `onerror`, `javascript:`), inserted by one shared component `ui/MarkdownHtml.tsx` that `item/Overview.tsx` also uses. E2e proves a script and event-handler payload inert in Preview.
- **C3 Retry never repeats a command.** Two-step create and per-field save each get a test: network failure mid-sequence, then Retry sends no command twice (same `Keys`) and the banner names exactly the unsaved fields.

## Code Reuse Analysis

### Existing Components to Leverage
- **`item/lazy.tsx`** (entry): `ItemSkeleton` (loading markup, `aria-busy`, sr-only `h1`), `ItemLoadError` (gains `title` prop, default "Can't load this item"); `loadItem`/`prefetchItem` memo pattern copied, not shared (two 10-line functions; a factory would touch tested item code for ~60 B).
- **`item/useItem.ts`**: `useItem(id)` for the edit page (read, event re-read 300 ms debounced, `onResync`, `fresh()`, `set()`). Rollup moves it into a chunk shared by item page and form.
- **`client/routes.ts`**: `createItem(b, key)`, `command(id, b, key)`, `render(b)`, `item(id)`. No new route.
- **`client/http.ts`**: `Result`/`Fail`; offline gate sends nothing; 401 -> shell session ended.
- **`live.ts`**: `useLive()` (`writable`, `system`, `conn`), `useBoard()` (dependency picker, agent/model suggestions, dependency titles, follow-up prefill).
- **`router.ts`**: `navigate`, `Link`, `useRoute`; gains a leave guard (DS8).
- **`board/filters.ts`**: `load()` for project/repo prefill (R3.4).
- **`move/flow.ts`**: `beginMove(id, status, { item, onApplied })` + `move/MoveTo.tsx` and `dialogs.tsx` via the item page's existing lazy import for "Move to Planned" in the Assigned banner (R5.8, only when `locksOf` reports locks; dormant today).
- **`text/rules.ts`**: `ruleText`, `preText`, `preFailureText`, `textFieldLabel`, `fieldLabel` (banner and fallback text); **`text/labels.ts`**: `typeLabel`, `docLabel`, `stageLabel`, `effortLabel`, `statusLabel`, `projectLabel`, `repoLabel` (DV2 seam unchanged).
- **`ui/*`**: `TextField`, `Textarea`, `FieldShell`, `helpAttrs` (today in the lazy dialogs chunk; becomes shared), `Checkbox`, `Button`, `IconButton`, `Icon`, `Avatar`/`LOGOS`, `Assignee`, `StatusChip`, `Breadcrumb`, `Banner`, `Menu`, `Popover`, `BottomSheet`, `Overlay`, `Dialog`, `EmptyState`, `ErrorPage`, `Skeleton`, `media.useMobile`, `toasts.toast`, tokens.
- **`shell/Shell.tsx`**: header variant `form` already titled "New item" / "Edit item" for these routes (mobile top bar with back).
- **`e2e/fake/server.ts`, `fixtures.ts`, `test.ts`, `scripts/check-size.mjs`, `e2e.mjs`**: extended, not replaced.
- **Design sources**: `design/screens/board/build/screens.py` (`FORMS`, `form()`, strings verbatim), `notes.py` 07; `design/build/sheets_b.py`/`sheets_c.py` (02.2 Input, 02.3 Select/Multi-select, 02.4 Radio/Checkbox/Toggle, 06.4 Markdown editor, 07.*, 08.1); `design/screens/item/build/p3_detail.py` (Edit action).

### Integration Points
- **engine-api**: `POST /api/items` (`CreateItem`) -> `Applied` (`item`, `itemView`); `POST /api/items/{id}/commands` (`edit-title`, `edit-description`, `edit-agent-model`, `edit-effort`, `edit-type`, `add-dependency`, `remove-dependency`, `set-skips`, `set-auto-approve`, `set-auto-merge`) -> `Applied` | `Error`; `POST /api/render` -> `Rendered`.
- **model-rules**: T1/T2 preconditions (`title-valid`, `description-set`, `agent-set`, `model-set`); `FieldLocked`, `DependencyCycle`, `SpecOnly`, `HumanOnly`, `TextError`.
- **P51 watch (parallel)** may regenerate `web/src/api/*.ts`; new variants fail `tsc` in `text/` and `form/errors.ts` switches (intended).
- **api-gaps (P53, later)**: `locks` on `ItemView` -> `form/locks.ts`; deps/skips on `CreateItem` -> `form/submit.ts` `createPlan`; matrix (P11) -> `form/agents.ts`.

## Architecture

```mermaid
graph TD
  Routes[routes.ts item-new, item-edit] --> Stub[form/lazy.tsx FormRoute: ItemSkeleton / ItemLoadError]
  Stub -. "import()" .-> Page[form/FormPage.tsx]
  Intent[TopBar, MobileHeader, BoardPage empty, item Header Edit, Notice follow-up] -- pointerenter / focus --> Pre[form/lazy.tsx prefetchForm]
  Page --> State[form/state.ts FormValues, fromView, defaults, diff, merge]
  Page --> Panels[MainPanel, MarkdownEditor, SidePanels, Deps]
  Panels --> Sel[ui/Select, ui/Radio, ui/Toggle]
  Panels --> Seams[form/agents.ts, form/locks.ts]
  Page --> Submit[form/submit.ts create, save loop, keys]
  Submit --> Client[client.createItem, client.command]
  Submit --> Err[form/errors.ts refusal -> FieldErrors]
  Err --> Text[text/rules.ts, form/text.ts]
  Page --> Guard[form/guard.ts beforeunload + router leave guard + Discard dialog]
  Guard --> Router[router.ts setLeaveGuard]
  Page --> Item[item/useItem.ts edit read + live]
  MarkdownEditor --> Render[client.render]
```

### Save loop (edit)

```mermaid
sequenceDiagram
  participant U as User
  participant P as FormPage
  participant S as submit.ts
  participant A as API
  U->>P: Save changes
  P->>S: save(values, view)
  loop until plan empty or stop
    S->>S: plan = diff(values, view) (D5 order); cmd = plan[0]
    S->>A: POST commands cmd, key = keys.for(cmd)
    alt 200 Applied
      S->>S: keys.done(cmd); saved += field(cmd); view = itemView ?? GET item
    else rule refusal
      S-->>P: stop: errors[field(cmd)], saved, unsaved = fields(plan)
    else network / offline / 5xx
      S-->>P: stop: failure, saved, unsaved; key kept for Retry
    end
  end
  S-->>P: done -> navigate /items/<id> (replace), no prompt
```

### Design decisions

- **DS1 Lazy route and prefetch (R1).** `form/lazy.tsx` (entry): `loadForm()` memoised `import("./FormPage")`, memo cleared on rejection; `prefetchForm()` once per session, errors swallowed; `FormRoute({ params })` renders `ItemSkeleton` with `id` = "New item" or "Edit <id>" while loading, `ItemLoadError title="Can't load this page"` + Retry on rejection, then `FormPage`. Intent triggers (module-level handlers, no re-render): TopBar New item, MobileHeader New, BoardPage empty "New item" (`onPointerEnter`, `onFocus`); item `Header` Edit and `Notice` "New follow-up" (same). No idle prefetch: B8 unchanged. `routes.ts`: `item-new` and `item-edit` page -> `FormRoute`, `loads: true`.
- **DS2 One state object.** `FormValues = { type, title, description, project, repo, agent, model, effort, deps: {target, until}[], skips: Stage[], reason, autoApprove: DocKind[], autoMerge, relatesTo: string[] }`. Create defaults: One-Off, empty text, project/repo from `filters.load()` when exactly one (R3.4) or from the `from` item's board entry (Q6), `autoApprove` [requirements, design, tasks] (shown when Spec), `autoMerge` false. Edit: `fromView(view)`. Dirty = `!equal(values, baseline)`; baseline = defaults (create) or `fromView(latest view)` (edit).
- **DS3 No client validation (D2).** Create/Save send whatever the fields hold, trimmed only where the daemon trims nothing (none). Empty Agent/Model/Effort -> `null`. Title helper "Up to 120 characters." is static copy; no `maxlength`.
- **DS4 Create (R4, Q3).** `createPlan(values)` -> `CreateItem` (`status: "planned"`, `autoApprove: type === "spec" ? values.autoApprove : null`, `autoMerge: type === "spec" && values.autoMerge`, `relatesTo`, `quote: null`) + follow-ups: `add-dependency` per row, `set-skips {skips, reason}` when skips non-empty. Create refused -> errors on fields, banner "<n> fields need a fix" / "Nothing was created." Create 200 -> follow-ups sequentially on `Applied.item`. All follow-ups 200 -> `navigate("/items/<id>", {replace: true})`. A follow-up refused or failed -> `handoff.set({ id, values, errors, saved, unsaved })` (module store in the form chunk) and `navigate("/items/<id>/edit", {replace: true})`; the edit page reads the handoff for that id once, starts with the user's values (unsaved deps/skips present, so dirty), the errors under their fields, and banner Warning "Created <id>. Not saved: Dependencies, Stages." with body naming what failed and Save as the retry. Never a silent drop.
- **DS5 Save loop (R6, ruling).** Plan recomputed after every 200 from `Applied.itemView` (GET via `fresh()` when null), so a type change's daemon side effects (Auto Approve reset) are diffed against truth. Order: `edit-type`, `edit-title`, `edit-description`, `edit-agent-model`, `edit-effort`, `remove-dependency`*, `add-dependency`*, `set-skips`, `set-auto-approve` (Spec only), `set-auto-merge` (Spec only). Gate point change = remove + add. Stop at first non-200. Result `{ saved: FieldKey[], unsaved: FieldKey[], errors, failure? }`: banner names both lists ("Saved: Title, Description. Not saved: Agent." or "Nothing was saved."). Saved fields become baseline (latest view); Retry = Save, which diffs again, so only unsaved fields are sent.
- **DS6 Agent and model (Q1).** `form/agents.ts` (seam): `agentSuggestions(board): string[]`, `modelSuggestions(board, agent): string[]` = distinct non-null `agent`/`model` of board entries (models of entries with that agent), sorted. Rendered as `TextField` + native `<datalist>` (accessible, no custom listbox). `Avatar` logo left of Agent when `LOGOS.has(value)` (K26), else none. Errors from `bad-request {field: "agent"|"model"}` or `text {shape/too-long, field: agent-name|model-name}` under the field. P11 swaps only this file.
- **DS7 Locks (Q2).** `form/locks.ts` (seam): `locksOf(view: ItemView): Set<FieldKey>` returns empty today. Page lock set = `locksOf(view)` ∪ fields refused with `field-locked` since load (`learned`, cleared on reload). Locked field: read-only, lock icon, helper `fieldLabel`-based "Locked in <Status>." (from the refusal's `status`). Assigned banner (R5.8) renders only when `locksOf` returns a lock and `assignee` is not none: dormant until api-gaps. Project/Repo always read-only on edit (D3); Done/Abandoned all read-only (R5.6); `writable` false read-only (R5.7).
- **DS8 Leave guard (R10).** `router.ts` gains `setLeaveGuard(g: ((to: string) => boolean) | null)`. `navigate(to, {force})` calls `g(to)` unless `force`; false -> no navigation. `popstate` with a guard returning false -> `history.pushState` back to the current url (from the `url` store) and the guard's dialog opens with the popped target. `form/guard.ts` `useLeaveGuard(dirty)`: registers the guard while dirty, adds `beforeunload` (`preventDefault`) while dirty, opens Discard dialog (`Overlay`: Dialog >= 640, Sheet < 640; "Discard changes?", "Your changes to this item are not saved.", "Keep editing" autofocus, Danger "Discard"); Discard -> `navigate(target, {force: true})`. Shell `Link`s and the mobile back go through `navigate`, so one hook covers them. Success paths clear the guard before navigating.
- **DS9 Error mapping (R4, R6, R12).** `form/errors.ts` `toErrors(fail, ctx): { fields: Partial<Record<FieldKey, string>>; deps: Record<string, string>; banner: string | null }`. `rule.preconditions`: each `failed` `Pre` -> field (`title-valid` -> title, `description-set` -> description, `agent-set` -> agent, `model-set` -> model; others -> banner via `preText`). `rule.text` -> `TextField` -> field (`title`, `reason`, `agent-name`, `model-name`; else banner). `bad-request {field}` -> field when it names a form key, else banner `Error.message`. `rule.field-locked {field, status}` -> that `Field`'s key (`skip`/`auto-approve` -> stages/approvals), adds to `learned`. `rule.dependency-cycle {path}` -> dep row `path[1]`: "<path[1]> already waits on this item. That would be a cycle." `rule.unknown-dependency` -> that dep row "No item <id> on this board." `rule.unknown-item` never reaches the client: the daemon sends 404 `not-found {id}`, which `toErrors` maps to the dependency row on a deps command, else to the banner ("No item <id> on this board."). Any other rule -> banner `ruleText(e)`. Network/offline/5xx -> banner "Couldn't create the item. Nothing was created." / "Couldn't save." 401 -> shell. Field text never branches on the field's value: it comes only from the response. `rule.text` -> `ruleText(e)` (existing `text/rules.ts` branch: `TextError` kind with `min`/`max` from the response, e.g. "Title allows at most 120 characters."). Failed `Pre` (no cause given) -> one fixed sentence per `Pre`, true for every cause: `title-valid` -> "A title is required. Up to 120 characters." (07 string + its helper, covers empty, whitespace-only and too long; DV13), `description-set` -> "A description is required.", `agent-set` -> "Choose an agent.", `model-set` -> "Choose a model." `bad-request` -> its `reason` when present, else `Error.message`. Banner count = keys in `fields` + `deps`; "1 field needs a fix" / "<n> fields need a fix". Focus moves to banner (R13.2); banner lists errored fields as buttons that focus them.
- **DS10 Live while editing (R7).** `useItem` delivers new views. `merge(values, baseline, view)`: fields equal to baseline take the view's value; fields the user changed keep the user's value, and if the view's value differs from baseline the field shows "Changed to <value> since you opened it." (text fields: "Changed since you opened it." with no value echo for description). Baseline := `fromView(view)`. Status Done/Abandoned -> read-only state, guard removed.
- **DS11 Markdown editor (R8).** `form/MarkdownEditor.tsx`: segmented Write/Preview (buttons with `aria-pressed`, not route tabs), toolbar `IconButton`s (desktop: heading, bold, italic, link, code, bulleted, task, numbered; mobile: bold, bulleted, link) calling `wrap(textarea, before, after)` / `prefix(lines, mark)` on `selectionStart/End`, then restore selection and focus. `Ctrl/Cmd+B`, `Ctrl/Cmd+I` map to bold/italic. Preview: `render({ markdown, item })` on open, re-sent 400 ms after a text change while open, single flight; HTML only via `ui/MarkdownHtml.tsx` (`<div class="px-md" dangerouslySetInnerHTML>` of a daemon-rendered string; the single place either page inserts markdown HTML, `item/Overview.tsx` switched to it; C2). Defence in depth: daemon sanitiser + CSP `default-src 'self'` (no inline script or handler runs) + `innerHTML` never executes `<script>`. Paste/drop of files: `preventDefault` on `dataTransfer.files.length > 0`, text unchanged (NG1).
- **DS12 Dependencies (R9).** Rows: `Item cite` link (`/items/<id>`), title from board entry (id only when absent), `IconButton` More -> `Menu` "Remove dependency"; Gate point `Select` (`Until`), helper per D6, "Blocked: " prefix when `view.flags` has a `blocked` flag whose reason names that target. Add dependency: `Popover` (desktop) / `BottomSheet` (mobile) with `TextField` filter and a `listbox` of board entries (id mono, title, `StatusChip`), excluding self and listed targets; Enter/click adds `{target, until: "start"}` and focuses its Gate point. Empty: "No items to add"; filter miss: "No items match".
- **DS13 Selects.** New `ui/Select.tsx`: button showing value (optional leading avatar), `Menu` (desktop, anchored) or `BottomSheet` with `Menu` rows (mobile); `multiple` variant renders removable tokens and checkable rows (Auto Approve). Read-only variant shows lock icon. Used for Project, Repo, Effort, Gate point, Auto Approve. New `ui/Radio.tsx` (radio group, arrow keys native) and `ui/Toggle.tsx` (`role="switch"`). Atoms only imported by the form, so they ship in the form chunk.
- **DS14 Layout.** Desktop: header row (breadcrumb, `h1`, status chip on edit, Cancel + Primary), banner slot, two columns (main fill, side 620 px) per `form()`. < 640 px: one column, panels stacked, Where/Who pairs side by side per 07 Mobile, sticky footer (Primary + Cancel, `--surface`, top border). `Create Spec · Dark` from tokens only.
- **DS15 Follow-up (Q6).** `Notice` Done action href `/items/new?from=<id>`. `FormPage` reads `from` from `useRoute().url`, accepts it only when it matches `PARAM.id`; board entry for it supplies project + repo; `relatesTo: [from]`; caption under Title "Follow-up of <id>" (link). Unknown `from` (not on board): caption still shows, `relatesTo` sent, daemon 404 `not-found {id}` -> banner "No item <id> on this board." (DS9).
- **DS16 Edit entry (R2.2).** `item/Header.tsx` `actionsFor` gains `"edit"` when status not terminal and `v.writable`; Secondary "Edit" (`Link` styled as button, desktop row and mobile actions under title) -> `/items/<id>/edit`. Replaces board-ui DV13c.
- **DS18 Size check per chunk group and route (budget amendment).** `vite.config.ts` sets `build.manifest: true`. `check-size.mjs` reads `dist/.vite/manifest.json`, then deletes `dist/.vite/` so embedded `dist/` (P10) is unchanged; `check-dist.mjs` scans html/css/svg only, unaffected. Group of a dynamic entry (`isDynamicEntry`, keyed by its `src` path) = its file + its `css` + every non-entry chunk in its transitive `imports` and their `css`; a shared chunk counts in each group that imports it (what a cold load of that group fetches). `CAPS = { "src/form/FormPage.tsx": 12288, "src/item/ItemPage.tsx": 9630, "src/move/MoveTo.tsx": 3023, "src/move/dialogs.tsx": 2668 }`; `ROUTES = { "/board": [], "/items/:id": ["src/item/ItemPage.tsx"], "/items/new": ["src/form/FormPage.tsx"], "/items/:id/edit": ["src/form/FormPage.tsx"] }` (Move to and dialogs load on gesture, after the route is usable); route cap `ROUTE_BUDGET = 53248` (entry is counted once). Output: per-file lines as today, then one line per group (`<bytes>  group <src> (cap <n>)`), one per route (`<bytes>  route <path> (cap 53248)`), entry (cap 40960), total (printed, no cap). Exit 1, naming each: entry over, a group over its cap, a dynamic entry with no cap, a non-entry chunk in no group, a route over 53 248 B, missing manifest, `index.html` without module script. `TOTAL_BUDGET` removed. Amends board-ui DS16 ("`vite.config.ts` stays unchanged", total capped).
- **DS19 Repos without a project (C1).** Where panel: Project select lists distinct non-null `RepoRow.project`; Repo lists that project's repos. When any repo has `project: null`, both selects end with a group "No project" whose rows (one per such repo, `repoLabel`) are disabled (`aria-disabled`, not choosable) with helper "This repo has no project yet. Add it to a project in Orca.". No project key is ever derived or sent for them. Prefill (R3.4) never selects a disabled repo. Every repo `project: null`: Where shows, instead of empty selects, the read-only list of those repos under "No project" with the same helper text; Create stays enabled (D2) and its refusal for the empty Project/Repo shows under those fields like any refusal. Single place reading the null: `form/state.ts` `projectOptions`/`repoOptions` (api-gaps seam).
- **DS17 Text.** Form-only strings in `form/text.ts` (form chunk): field labels and helpers (07 verbatim), gate helpers (D6), lock helpers, banners, dialog, preview states, follow-up caption. Exhaustive switches over `Until`, `Stage`, `DocKind`, `FieldKey` end in `assertNever`. Nothing added to `text/rules.ts` or `labels.ts` (entry chunk).

## Components and Interfaces

### Files

| Path | Chunk | Purpose |
|---|---|---|
| `web/src/form/lazy.tsx` | entry | DS1 `loadForm`, `prefetchForm`, `FormRoute` |
| `web/src/routes.ts` | entry | `item-new`, `item-edit` -> `FormRoute`, `loads: true` |
| `web/src/router.ts` | entry | DS8 `setLeaveGuard`, `navigate(to, {replace, force})`, popstate restore |
| `web/src/item/lazy.tsx` | entry | `ItemLoadError` `title` prop |
| `web/src/shell/TopBar.tsx`, `MobileHeader.tsx`, `board/BoardPage.tsx` | entry | `onPointerEnter`/`onFocus` -> `prefetchForm` |
| `web/src/item/Header.tsx`, `Notice.tsx` | item | DS16 Edit; DS15 follow-up href; prefetch handlers |
| `web/src/form/FormPage.tsx` | form | route page: mode, load states, header, banner, layout, footer |
| `web/src/form/state.ts` | form | DS2 `FormValues`, `defaults`, `fromView`, `equal`, `diff` (DS5 order), `merge` (DS10), `FieldKey` |
| `web/src/form/submit.ts` | form | DS4 `create`, DS5 `save`, `Keys`, `handoff` store |
| `web/src/form/errors.ts` | form | DS9 `toErrors` |
| `web/src/form/text.ts` | form | DS17 |
| `web/src/form/agents.ts` | form | DS6 seam (P11) |
| `web/src/form/locks.ts` | form | DS7 seam (api-gaps) |
| `web/src/form/guard.ts` | form | DS8 `useLeaveGuard`, Discard dialog |
| `web/src/form/MainPanel.tsx`, `MarkdownEditor.tsx`, `SidePanels.tsx`, `Deps.tsx` | form | 07 panels (DS11, DS12) |
| `web/src/form/form.css` | form | layout, editor, deps, footer |
| `web/src/ui/Select.tsx`, `Radio.tsx`, `Toggle.tsx`, `controls.css` | form | DS13 atoms (02.3, 02.4) |
| `web/src/ui/MarkdownHtml.tsx`; `web/src/item/Overview.tsx` | shared / item | C2 one insertion path for daemon HTML |
| `web/vite.config.ts` | build | DS18 `build.manifest: true` |
| `web/scripts/check-size.mjs`, `check-size.test.mjs` | build | DS18 groups, caps, routes, total printed |
| `web/e2e/fake/server.ts`, `fixtures.ts` | test | `onCreate(fn)`, `onRender(fn)`; fixtures `createRefused(pre[])`, `itemFor(status, opts)` |
| `web/e2e/form*.spec.ts`, `perf.spec.ts`, `budget.spec.ts` | test | below |

### Key interfaces

```ts
// form/state.ts
export type FieldKey = "type" | "title" | "description" | "project" | "repo" | "agent" | "model"
  | "effort" | "deps" | "skips" | "reason" | "autoApprove" | "autoMerge";
export type Dep = { target: string; until: Until };
export type FormValues = { type: ItemType; title: string; description: string; project: string; repo: string;
  agent: string; model: string; effort: Effort | ""; deps: Dep[]; skips: Stage[]; reason: string;
  autoApprove: DocKind[]; autoMerge: boolean; relatesTo: string[] };
export function defaults(f: Filters, from: BoardEntry | null, fromId: string | null): FormValues;
export function fromView(v: ItemView): FormValues;
export function equal(a: FormValues, b: FormValues): boolean;
export function diff(v: FormValues, view: ItemView): { cmd: CommandKind; field: FieldKey }[]; // DS5 order
export function merge(values: FormValues, baseline: FormValues, view: ItemView): { values: FormValues; changed: FieldKey[] };

// form/submit.ts
export type Outcome = { saved: FieldKey[]; unsaved: FieldKey[]; errors: FormErrors | null; failure: "network" | null };
export class Keys { for(cmd: unknown): string; done(cmd: unknown): void } // key per JSON body; dropped on 200
export function create(v: FormValues, keys: Keys): Promise<{ id: string | null; outcome: Outcome }>;
export function save(id: string, v: FormValues, view: ItemView, keys: Keys): Promise<{ view: ItemView; outcome: Outcome }>;
export const handoff: Store<{ id: string; values: FormValues; outcome: Outcome } | null>;

// form/errors.ts
export type FormErrors = { fields: Partial<Record<FieldKey, string>>; deps: Record<string, string>; banner: string | null };
export function toErrors(fail: Fail, field: FieldKey | null): FormErrors; // field = command's field on edit

// form/agents.ts (P11 seam) / form/locks.ts (api-gaps seam)
export function agentSuggestions(b: Board | null): string[];
export function modelSuggestions(b: Board | null, agent: string): string[];
export function locksOf(v: ItemView): Set<FieldKey>; // today: new Set()

// form/lazy.tsx (entry)
export function loadForm(): Promise<typeof import("./FormPage")>;
export function prefetchForm(): void;
export function FormRoute(p: { params: Params }): JSX.Element;

// router.ts
export function setLeaveGuard(g: ((to: string) => boolean) | null): void;
export function navigate(to: string, opts?: { replace?: boolean; force?: boolean }): void;
```

`Keys` reason: one idempotency key per command body until it succeeds, so a network Retry replays safely; a 200 drops the key so a later identical edit (A -> B -> A) is a new command, not a replay.

## Data Models

No new wire model. Local: `FormValues`, `FieldKey`, `FormErrors`, `Outcome`, `handoff` (module store, cleared when read), `Keys` (page lifetime), `learned` lock set (page lifetime). `Route` unchanged (`loads` exists).

## Budgets (K18, B1)

### Measured now (main e2d325a, scratch copy, `pnpm run build`, `check-size.mjs`, gzip level 9)

| File | Marker | Bytes |
|---|---|---|
| `index-*.js` | entry | 32 448 |
| `index-*.css` | entry | 7 745 |
| `theme-boot.js` | entry | 218 |
| `ItemPage-*.js` / `.css` | lazy | 7 474 / 1 132 |
| `MoveTo-*.js` / `.css` | lazy | 1 734 / 777 |
| `dialogs-*.js` | lazy | 2 156 |
| **entry / total** | | **40 411 / 53 684** |

### Method

Source-to-gzip ratio from the same build's sourcemaps (`sourcesContent` length per chunk, own modules only): `ItemPage` 39 987 chars -> 7 474 B (0.187), `dialogs` 9 752 -> 2 156 (0.221), `MoveTo` 8 072 -> 1 734 (0.215), entry 168 791 -> 32 448 (0.192). CSS: `ItemPage.css` 4 086 -> 1 132 (0.277), `MoveTo.css` 2 486 -> 777 (0.313). Estimates below = planned source chars per module (sized against the closest shipped module) x 0.19-0.20 (JS), x 0.28 (CSS). Shared modules already shipped (`TextField`, `Textarea`, `useItem`, `Breadcrumb`, `StatusChip`) are not counted again; Rollup moves them into shared chunks (+~150 B wrapper/import cost).

### Estimate (DS18 accounting: a shared chunk counts in every group that imports it)

| Part | Source chars | Gzip estimate | Cap |
|---|---|---|---|
| Entry delta: `form/lazy.tsx` (~1 100), router guard (~500), `routes.ts` (~150), prefetch handlers x3 (~250), `ItemLoadError` title (~80) | ~2 100 | +300 to +450 B -> entry 40 711-40 861 | 40 960 |
| Form own JS: FormPage 6 500, state 4 500, submit 4 000, errors 3 000, text 2 500, MainPanel 1 500, MarkdownEditor 4 500, SidePanels 6 000, Deps 5 000, guard 1 800, seams 700, Select 3 000, Radio + Toggle 1 200 | ~44 200 | 8 300-8 900 B | |
| Form own CSS: `form.css` ~3 300, `controls.css` ~1 200 | ~4 500 | ~1 250 B | |
| Form shared chunks: `TextField` + `Textarea` (2 498, from dialogs), `useItem` + `Breadcrumb` + `StatusChip` (5 006, from item page), chunk wrappers | ~7 500 | ~1 700 B | |
| Item group: measured 8 606 + Header Edit, Notice href, prefetch (~700 chars) + wrappers | | ~8 840 B | 9 630 |
| Move to group: unchanged | | 2 511 B | 3 023 |
| Dialogs group: measured 2 156 + wrapper (TextField/Textarea now shared) | | ~2 240 B | 2 668 |
| Route `/items/new`, `/items/:id/edit`: entry + form group | | 51 960-52 710 B (margin 540-1 290) | 53 248 |
| Route `/items/:id`: entry + item group | | ~49 700 B | 53 248 |
| Route `/board`: entry | | 40 711-40 861 B | 53 248 |
| Total (every file once, printed, no cap) | | 63 800-64 600 B | none |

### Measured at merge

| Part | Measured (B) | Cap (B) |
|---|---|---|
| Entry | 40 761 | 40 960 |
| Form group | 15 754 | 16 384 (ruled, msg_98729be347a1) |
| Item group | 9 234 | 9 630 |
| Move to group | 4 837 | 5 073 |
| Dialogs group | 2 325 | 2 668 |
| Route `/board` | 40 761 | 53 248 |
| Route `/items/:id` | 49 995 | 53 248 |
| Route `/items/new`, `/items/:id/edit` | 56 515 | 57 344 (ruled, msg_98729be347a1) |
| B10 warm form click -> paint | median ~31 ms | 100 ms local |
| B11 edit navigation -> filled form | ~30 ms | 100 ms local |

The form group estimate was 11 250-11 850 B (Budget amendment item 3).

The old 57 344 B total could not hold any form meeting R1-R14 (lean variant ~62 100 B); ruling O3 replaced it (Budget amendment).

Entry fallback, no new ask: if the measured entry passes 40 960 B, the router guard shrinks to a one-line `router.ts` setter with the logic in `form/guard.ts` (-~100 B), then the `ItemLoadError` title prop drops (form error reads "Can't load this item", -~20 B); still over -> ask. Form group or route over its cap -> stop and ask (no further split: a new lazy chunk needs its own cap). Never raise a cap.

| Id | Budget | Local target | CI assert | Test |
|---|---|---|---|---|
| B1 | `check-size.mjs` (DS18): entry; each lazy group; each route; total printed | entry <= 40 960; form <= 12 288, item <= 9 630, Move to <= 3 023, dialogs <= 2 668; route <= 53 248 | same | build |
| B8 | Idle on `/board`, `/items/:id` 120 s | 0 `/api/*`; 1 item-chunk fetch; 0 form-chunk fetch | same | `budget.spec.ts` extended |
| B10 | Warm form chunk (prefetched by hover on New item): click -> form `h1` painted (`pernix:form-click` -> `pernix:form-paint`) | <= 100 ms | <= 600 ms | `perf.spec.ts` |
| B11 | Edit page, warm chunk: navigation -> filled form painted incl. item read | <= 100 ms | <= 600 ms | `perf.spec.ts` |

## Error Handling

| Scenario | Handling | User impact |
|---|---|---|
| Form chunk fails to load | `ItemLoadError` "Can't load this page", memo cleared (DS1) | Retry fetches again |
| Form prefetch fails | swallowed, memo cleared | none; navigation shows DS1 states |
| Edit item read 404 / `not-found` | page state (board-ui DV14) | "Item not found", Go to board |
| Edit item read other failure | page state | "Can't load this item" + Retry |
| Create refused `preconditions` / `text` / `bad-request` | DS9 field errors | fields red, banner "<n> fields need a fix" / "Nothing was created.", focus to banner |
| Create refused other rule | banner `ruleText` | "Nothing was created." |
| Create network / offline / 5xx | banner, key kept | "Couldn't create the item. Nothing was created." + Retry (replay-safe) |
| Create 200, follow-up refused or failed | DS4 handoff -> edit page | Warning "Created <id>. Not saved: …", values kept, Save retries only those |
| Save command refused | DS5 stop, DS9 field error | banner "Saved: … Not saved: …"; Retry sends only unsaved |
| Save network / offline / 5xx | stop, key kept | "Couldn't save. Saved: … Not saved: …" + Retry |
| `field-locked` | field joins `learned` locks | field read-only, "Locked in <Status>." |
| `dependency-cycle` | dep row error | "<id> already waits on this item. That would be a cycle." |
| 401 | shell session ended | values kept in memory |
| `writable` false | Create/Save disabled, hint "Reconnect to save." | values kept |
| Item becomes Done/Abandoned while editing | read-only state, guard removed | Sealed banner, no Save |
| Remote change to a field the user changed | DS10 note under field | user value kept; Save overwrites (LWW) |
| Preview render fails | editor state | "Couldn't render the preview." + Retry |
| `system` null / no repos | skeleton selects / R11.3 text | Create still allowed; daemon decides |
| Unknown future variant | `assertNever` fallback text | plain text, no crash |

## Testing Strategy

### Unit Testing (Vitest, node env)
- `form/state.test.ts`: `defaults` (filters with 0/1/2 projects and repos, follow-up from entry, unknown `from`, null-project repos never prefilled); "No project" rows disabled, never selected by prefill, `createPlan` never derives a project (C1); `fromView` round trip; `diff` order and contents per field (incl. gate change = remove + add, Spec-only commands omitted on One-Off, empty text -> null); `merge` (untouched follows, touched kept + `changed`).
- `form/submit.test.ts` (fake client; C3): two-step create, network failure on the 2nd follow-up command, Retry -> fake receives each command body once with one key per body (the create and 1st follow-up never resent), outcome `unsaved` = exactly the failed and later fields; per-field save, network failure on the 2nd of 3 commands, Retry -> 1st not resent, 2nd resent with its original key, 3rd sent once, outcome `unsaved` exact. Also: create success -> follow-ups -> id; create refused -> errors, no follow-up; follow-up refused -> handoff with saved/unsaved; save stops at first refusal; plan recomputed from `itemView` and from `fresh()` when null; Retry after network reuses key and sends only unsaved; `Keys` A -> B -> A issues a new key.
- `form/errors.test.ts`: every T1/T2 `Pre` -> field; every form `TextField` -> field; `bad-request` field mapping and fallback; `field-locked` for each `Field` variant; `dependency-cycle` row; other `RuleError` -> banner; count wording 1 / n; literal variant arrays `satisfies readonly X[]`.
- `form/agents.test.ts`, `form/locks.test.ts`: today's outputs; `seams.test.ts` extended: no `.agent`/`.model` suggestion logic and no lock derivation outside these files.
- `router.test.ts`: guard blocks `navigate`, `force` bypasses, popstate restore, guard cleared; `item-new`/`item-edit` pages are `FormRoute`; `routes.ts` has no static import of `form/FormPage`.
- `form/editor.test.ts`: `wrap`/`prefix` on selections (empty, multi-line, at edges).
- `item/item.test.tsx`: Edit action per status and `writable`; follow-up href.
- `scripts/check-size.test.mjs` (fixture `dist/` + manifest): group sums incl. shared chunk counted in both groups and CSS; each failure names its cause (entry over, group over cap, uncapped dynamic entry, orphan chunk, route over 53 248 B, missing manifest, no module script); total printed with no cap and never fails; `dist/.vite/` removed after a run.

### End-to-End Testing (Playwright, headless Chromium, `scripts/e2e.mjs`, both projects unless noted)
Every test fails on console error or CSP violation (W1 fixture).
- `form-create.spec.ts`: C1 system where every repo has `project: null` -> Where shows the disabled "No project" state with "This repo has no project yet. Add it to a project in Orca." and no empty select; no request carries an invented project; a mixed system lists null-project repos disabled under "No project"; C2 fake `onRender` returns `<script>window.__px=1</script><img src=x onerror="window.__px=2">` -> Preview shows, `window.__px` stays undefined, the expected CSP violation is the only one allowed in this test; C3 two-step create with the fake dropping the socket on the 2nd follow-up, Retry -> fake request log has no body twice (by idempotency key and body), banner names exactly the unsaved fields; Create One-Off, Create Spec, Create Spec · Dark, Description · preview (fake `onRender`), Validation errors (fake `onCreate` -> `preconditions` failing `title-valid` + `model-set`: Title shows "A title is required. Up to 120 characters." for an empty and a whitespace-only title alike, Model "Choose a model."; then `rule.text` `too-long {field: title, max: 120}` -> "Title allows at most 120 characters." from the response numbers), prefill from filter, follow-up from Done banner, success -> item page, follow-up command refused -> edit page with handoff banner, network failure + Retry single create (fake counts by key), offline disabled, keyboard-only create (desktop).
- `form-edit.spec.ts`: C3 save of title + agent + effort with the socket dropped on `edit-agent-model`, Retry -> request log: `edit-title` once, `edit-agent-model` twice with one key, `edit-effort` once; banner first "Saved: Title. Not saved: Agent and model, Effort." then none; Edit · Planned, Edit · In Progress (today: editable, then `field-locked` refusal shows lock), Done read-only, other-login read-only, not found, load error + Retry, partial save banner + Retry sends only unsaved (fake records bodies), gate change remove + add, live change merge note, item turns Done while editing.
- `form-guard.spec.ts`: dirty Cancel / link / back -> dialog; Keep editing keeps values; Discard leaves; clean leave no dialog; `beforeunload` registered only while dirty (`page.on("dialog")` on reload).
- `form-lazy.spec.ts`: held chunk shows skeleton; aborted chunk shows "Can't load this page", Retry renders; hover/focus on New item and Edit start exactly one chunk fetch; no form-chunk fetch on idle board (B8).
- `a11y.spec.ts` extended: labels, `aria-invalid`, `aria-describedby`, banner focus and field links, radio arrows, switch, Escape focus return; no horizontal scroll at 1440/393/320.
- `perf.spec.ts`: B10, B11.

### CI
Web job steps unchanged (`pnpm install --frozen-lockfile`, `typecheck`, `lint`, `test`, `build`, `e2e:install`, `e2e`). Evidence: local Mac run of every step + Linux container per coordinator goal, recorded in journal.

## Dependencies

No new runtime or dev dependency (`preact` only at runtime). pnpm only; `check-pm.test.mjs` stays green. No asset added (agent logos already in `web/public/agents/`).

## Deviations from designs

### Settled by rulings
- **DV1** Description without images: no image button, paste, drop or strip; helper "Markdown."; states "Description · image pasted, uploading" and "Description · upload failed" not built (NG1; owner W3).
- **DV2** Create has no Assignee picker; Edit shows assignee read-only (D4; owner W4).
- **DV3** Agent and Model are text inputs with board suggestions, not matrix Selects; no "opencode has no model opus-5.5" pair check (Q1; owner P11).
- **DV4** Field locks shown only after a `field-locked` refusal; Edit · In Progress up-front locks and "Assigned to" banner dormant (Q2; owner api-gaps).
- **DV5** Stages gains a "Reason" field shown when the skip set differs from the saved one (Q4).
- **DV6** Follow-up caption "Follow-up of <id>" under Title (Q6).
- **DV7** Create with dependencies/skips is two steps; a follow-up failure lands on the edit page with a Warning banner, so "Nothing was created." holds only for the create request (Q3; owner api-gaps).

### Waiting on API
- **DV11** Repos with `project: null` listed disabled under "No project" with "This repo has no project yet. Add it to a project in Orca."; no item can be created in them from the UI; the helper points the user to Orca to add the repo to a project (C1, DS19). 07 has no such group. Human ruling msg_154d4cebf643: handled in Orca, not the dashboard; no longer waiting on API.

### Settled here (no frame)
- **DV8** Dependency picker layout (Popover / BottomSheet with filter and item rows): 07 shows only "Add dependency".
- **DV9** Discard changes dialog, partial-save banner, form loading skeleton (item skeleton reused), "Can't load this page", read-only (Done / other login) states.
- **DV10** Gate point helper wording per D6 (resolves when target Done), not 07 "until it is implemented".
- **DV12** Edit page validation banner shown on refusal of a single field command (07 draws it on create only).
- **DV13** Title precondition error reads "A title is required. Up to 120 characters." (07: "A title is required."): `title-valid` gives no cause, so the sentence must hold for empty, whitespace-only and too long.
- **DV14** The numbered-list toolbar button reuses the `list` icon: the design has no numbered-list icon.
- **DV15** Design 06.4's eighth toolbar button is quote; approved R8.1 lists numbered list; shipped numbered list. Foreman to rule in the verdict ask.

## Shipped names vs design (record, 2026-11-23)

- `submit.ts` exports `SubmitOutcome` (api-guard forbids the generated name `Outcome`).
- `FormErrors` carries `locked`.
- Leave guard lives in `form/guard.tsx`.
- `form/icons.ts` holds the form-chunk toolbar icons (drift-tested).
- `createPlan` returns `{body, followUps}`.
- The fake gained `mutations()`.
- Per-component CSS: `editor.css`, `deps.css`, `form.css`.
- The create handoff carries `Keys` (C3).
- `item/useItem.ts` seeds once after Save (R6.3).
- `ui/Menu.tsx` gained disabled, helper and checkable rows (+25 B entry).
- `shell/Shell.tsx` mobile title "Edit <id>".

## Risks

- **RK1** Form group 11 250-11 850 B vs 12 288 B cap (margin 440-1 040 B) and route 51 960-52 710 B vs 53 248 B: estimates, not measurements. `check-size.mjs` prints both on every build; over -> stop and ask.
- **RK2** Entry delta 300-450 B vs 549 B headroom. Fallback stated in Budgets; ask only if it still fails.
- **RK3** P51 regenerates `web/src/api` mid-flight -> `tsc` fails in `form/errors.ts`/`text/`; extend tables, rebase; never edit types.
- **RK4** popstate restore via `pushState` adds one history entry per blocked back; acceptable (one per blocked attempt), tested.
- **RK5** Failed dynamic `import()` cached by the browser module map (board-ui RK6): `form-lazy.spec.ts` abort-then-Retry detects it; fallback `location.reload()`.
- **RK6** Save is not atomic (D5): a crash between commands leaves part saved; the next load shows the true item, and history records each change.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-22-board-ui/` (DS2, DS8, DS9, DS10, DS16, DS18, DS19, DV13c, DV14), `docs/specs/2026-11-22-web-shell/`, `docs/specs/2026-11-21-engine-api/`, `docs/specs/2026-11-17-model-rules/` (T1/T2, R2.3, R6, R7)
- Designs: `design/INDEX.md` 07, 03; `design/screens/board/build/screens.py` (`FORMS`, `form()`), `notes.py`; `design/build/sheets_b.py`, `sheets_c.py`
- Research: claude-marketplace `.orca-spec-foreman/pernix/proposal.md` §1.3, §3 item 7
