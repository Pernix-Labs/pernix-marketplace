---
status: approved
createdAt: 2026-11-23T07:29:22Z
updatedAt: 2026-11-23T07:32:22Z
approvedAt: 2026-11-23T07:32:22Z
---

# Requirements: Item form (create and edit item)

**Spec ID:** 2026-11-23-item-form
**Author:** architect worker, task_91049f961d39

## Introduction

Plan P52. One PR under `web/` only, on top of merged web shell (W1, #13) and board UI (W2, #15). Replaces W1 placeholders `/items/new` ("New item") and `/items/:id/edit` ("Edit item") with design 07 create and edit pages. Form loads behind `import()`. Fields, validation messages and refusals come from the daemon. Every state, desktop + mobile, light + dark, keyboard + screen reader.

Contracts built on: web-shell `design.md` (`live.ts`, `client/routes.ts` incl. `createItem`, `command`, `render`, `action`, `ui/*`, router, fake server), board-ui `design.md` (lazy route DS18, prefetch DS19, `text/*` tables DS8, `move/flow.ts` `beginMove`, `useItem` DS10, toasts DS12, `LiveState.system` DS9, `projectLabel`/`repoLabel` seams, `check-size.mjs` DS16), engine-api (`POST /api/items` -> `Applied`, `POST /api/items/{id}/commands`, `POST /api/render`, `Error`/`ErrorDetail`), model-rules (T1/T2 create rows, R2.3 lock table, R6 skips, R7 dependencies), generated `web/src/api/*.ts` (read-only).

Design inputs: `design/INDEX.md` 07 Create and edit item (9 states x Desktop/Mobile), notes PNG, source `design/screens/board/build/screens.py` `FORMS`/`form()`; components 02.2, 02.3, 02.4, 06.4 Markdown editor, 07.*, 08.*; 03 Item detail header actions (`p3_detail.py`, "Edit").

## Alignment with Product Vision

- K2: every item field the API can set at create or edit.
- K8: Done/Abandoned read-only; Edit hidden.
- K9, K11: type One-Off/Spec; Auto Approve set + Auto Merge on Spec items (Q5).
- K14: UI uses existing routes and commands only; no write path CLI lacks.
- K18: lazy chunk, entry chunk unchanged beyond route stub, budgets enforced.
- K23: description is markdown; preview rendered by daemon, never in client.
- K26: agent logo in Agent picker and assignee; inputs vertically centred (design 2.1).
- Ruling 2026-11-17 "Approved": designs 2.1 are visual contract. Rulings > designs > proposal.

## Goals

- **G1.** `/items/new` renders design 07 Create One-Off and Create Spec; Create sends one `POST /api/items` and lands on the new item.
- **G2.** `/items/:id/edit` renders design 07 Edit states from `GET /api/items/{id}`; Save sends one command per changed field and lands on the item.
- **G3.** Every field error, banner count and refusal text comes from daemon responses through `text/` tables; no client rule logic.
- **G4.** Entry points wired: top bar New item, mobile header New, board Empty "New item", Done banner "New follow-up", item header Edit.
- **G5.** Loading, empty, error, read-only, offline and unsaved-changes states, desktop + mobile, keyboard + screen reader, light + dark.
- **G6.** Form behind `import()` from the start: entry chunk grows only by the route stub (<= 40 960 B gzip), total <= 57 344 B gzip (B1).
- **G7.** Web CI job steps pass locally (pnpm); every 07 state in Playwright (headless, scratch browsers), desktop + mobile.

## Non-goals

- **NG1.** Description images: image button, paste, drop, upload strip, states "Description · image pasted, uploading" and "Description · upload failed". Attachments are W3; upload route needs an item id.
- **NG2.** Assignee picker, start, start request (08). W4; no API command assigns without start (R12).
- **NG3.** Threads, attachments list, spec doc tabs, doc approvals, reports, annotation (04, 05, 06, 14). W3.
- **NG4.** Project page (11), system status (12). W4.
- **NG5.** Rust, `crates/`, `Cargo.*`, cargo jobs, hand edits to `web/src/api/*.ts` (P51 watch may regenerate them). Missing or wrong route/type -> open question, never a workaround.
- **NG6.** Client re-implementation of rules: lock table, title length, required fields, cycle check, agent/model matrix, skip permissions. Daemon owns them.
- **NG7.** P11 agent matrix. Not built.
- **NG8.** board-ui waiting-on-API deviations DV2, DV3, DV11, DV12, DV15, D1, DV19. Rust spec api-gaps (P53) fixes them; this spec reuses their seams (`projectLabel`, `repoLabel`) unchanged.
- **NG9.** Raising any bundle budget.

## Decisions settled here

- **D1. Human creates in Planned.** UI sends `status: "planned"` (T2), per 07 notes "Items you create go to Planned". No status picker (design has none). T2 preconditions (title, description, agent, model) come back as a `preconditions` refusal.
- **D2. No client validation.** Create/Save never blocked by client checks. Errors appear only after a daemon response ("after the first Create", 07 notes). Static helper text ("Up to 120 characters.") stays as design copy.
- **D3. Project and repo fixed after create.** Edit shows them read-only with lock icon and "Fixed after create.": no command edits them (API fact, not a rule).
- **D4. Assignee.** Create omits the Assignee picker (NG2). Edit shows current `assignee` read-only (`Assignee` atom). Deviation from 07 Create frames.
- **D5. Save = per-field commands.** API has no batch edit. Save sends, in fixed order, only commands for fields that differ from the loaded item: `edit-type`, `edit-title`, `edit-description`, `edit-agent-model`, `edit-effort`, `remove-dependency`/`add-dependency`, `set-skips`, `set-auto-approve`, `set-auto-merge`. Changing a gate point = `remove-dependency` + `add-dependency`. Stop at first refusal.
- **D6. Gate point wording follows model-rules R7.3** (edge resolves when target is Done; gate point picks which of this item's moves waits), not 07 notes text (foreman candidate "Design note fix"). Helper per gate: start -> "Start waits until <id> is Done.", implement -> "In Progress waits until <id> is Done.", merge -> "Merge waits until <id> is Done."
- **D7. Repo list from `LiveState.system`** (`repos[]`, DS9, no new request). Project options = distinct non-null `RepoRow.project`; Repo options narrowed by chosen project; labels via `projectLabel`/`repoLabel`. A repo with `project: null` is not offered (no project key to send); recorded as deviation.

## Requirements

### Requirement 1: Lazy route, loading and prefetch

**User Story:** As the human, I want the form to open fast without slowing the board, so that board budgets hold.

#### Acceptance Criteria

1. WHEN the app builds THEN the form page and every module only it imports (incl. its CSS) SHALL be in a chunk loaded by `import()`; the entry chunk SHALL gain only the route stub (loader, skeleton, load error).
2. WHEN `/items/new` or `/items/:id/edit` opens AND the form chunk is not loaded THEN the page SHALL show the form loading skeleton (`aria-busy`, visually hidden `h1` "New item" / "Edit <id>").
3. IF the form chunk fails to load THEN the page SHALL show "Can't load this page" with Retry; Retry SHALL fetch the chunk again (memo cleared on rejection, as DS18).
4. WHEN pointer enters or focus lands on any New item, New follow-up or Edit control THEN the form chunk SHALL start loading, at most once per session; a failed prefetch SHALL be swallowed.
5. WHILE no such intent occurs THEN the app SHALL NOT fetch the form chunk (idle budget B8 unchanged: 0 `/api/*` requests, 1 item-chunk fetch per session).

### Requirement 2: Entry points

**User Story:** As the human, I want create and edit reachable where the designs put them, so that I never type a URL.

#### Acceptance Criteria

1. WHEN top bar New item (desktop), mobile header New, board Empty state "New item" or Done banner "New follow-up" is activated THEN the app SHALL navigate to `/items/new` (follow-up per Q6).
2. WHEN item page renders an item whose status is not Done/Abandoned AND `view.writable` is true THEN the header SHALL show Secondary "Edit" beside the existing actions (design 03); mobile SHALL show "Edit" in the actions under the title. Replaces board-ui DV13c.
3. IF item status is Done or Abandoned THEN Edit SHALL be hidden.
4. WHEN Edit is activated THEN the app SHALL navigate to `/items/<id>/edit`.

### Requirement 3: Create page layout (07 Create One-Off, Create Spec)

**User Story:** As the human, I want to describe new work in one form, so that the foreman can start it.

#### Acceptance Criteria

1. WHEN `/items/new` renders on desktop THEN it SHALL show breadcrumb Board > project > "New item", `h1` "New item", Cancel + Primary "Create item", main panel (Type, Title, Description) and side panels Where, Who works on it, Dependencies, Stages, and Approvals when type is Spec, per design 07.
2. WHEN viewport < 640 px THEN page SHALL be one column under mobile top bar "New item" with back, panels stacked per 07 Mobile, sticky footer Primary "Create item" + Secondary "Cancel" full width; selects and menus SHALL open as bottom sheets.
3. WHEN page opens THEN Type SHALL be One-Off; helper "Spec items get Requirements, Design and Tasks to approve."
4. WHEN page opens AND board filter (`board/filters.ts` `load()`) has exactly one project THEN Project SHALL be prefilled with it; WHEN it also has exactly one repo of that project THEN Repo SHALL be prefilled; else the select SHALL show its placeholder.
5. WHEN Type is Spec THEN Approvals panel SHALL show, meta "Only you change these", Auto Approve multi-select initially Requirements, Design, Tasks with helper "Requirements, Design and Tasks: the foreman approves after reading.", Auto Merge toggle initially off with design helper per value (Q5).
6. WHEN Type is One-Off THEN Approvals panel SHALL be hidden and Create SHALL send `autoApprove: null`, `autoMerge: false`.
7. WHEN Stages renders THEN it SHALL show checkboxes Skip Code Review, Skip QA, Skip PR and helper "Report-only items skip all three and go from In Progress to Done." (create-time sending per Q3, reason per Q4).
8. WHEN Agent, Model, Effort render THEN they SHALL follow Q1; Effort options SHALL be the `Effort` enum (low, medium, high) plus empty.

### Requirement 4: Create submit

**User Story:** As the human, I want Create to either make the item or tell me exactly what to fix, so that I never guess.

#### Acceptance Criteria

1. WHEN Create is activated AND shell `writable` is true THEN the page SHALL send one `POST /api/items` (`CreateItem`, `status: "planned"`, `relatesTo` per Q6, `quote: null`) with one idempotency key per Create action, reused by every retry of that action.
2. WHILE the request is in flight THEN Create SHALL show busy state, SHALL NOT send again, and fields SHALL be read-only until the response.
3. WHEN the response is 200 `Applied` THEN the app SHALL navigate to `/items/<Applied.item>` (replace history entry) with no unsaved-changes prompt, after Q3 follow-up commands.
4. IF the response is `rule` `preconditions` THEN each failed `Pre` SHALL show its error under its field (title-valid -> Title, description-set -> Description, agent-set -> Agent, model-set -> Model), field `aria-invalid`, and banner Error "<n> fields need a fix" / "Nothing was created." with n = fields in error.
5. IF the response is `rule` `text` OR `bad-request` with a `field` THEN the named field SHALL show the error text; an error naming no form field SHALL show in the banner.
6. IF the response is any other `rule` THEN the banner SHALL show the `text/rules.ts` text (fallback `Error.message`) and "Nothing was created."
7. IF the request fails by network, offline gate or 5xx THEN banner SHALL show "Couldn't create the item. Nothing was created." with Retry (same idempotency key); a replayed `Applied` (`replayed: true`) SHALL be treated as success.
8. IF the response is 401 THEN shell session-ended flow SHALL run; form values SHALL stay in memory.
9. WHEN errors show AND the user edits an errored field THEN that field's error SHALL stay until the next Create (errors reflect the last daemon response only).

### Requirement 5: Edit page layout (07 Edit · Planned, Edit · In Progress)

**User Story:** As the human, I want to change an item's fields in the same form, so that edits look like create.

#### Acceptance Criteria

1. WHEN `/items/:id/edit` opens THEN it SHALL read `GET /api/items/{id}` (`useItem`); while loading it SHALL show the form skeleton; 404/`not-found` SHALL show "Item not found" (board-ui DV14 state); other failure SHALL show "Can't load this item" + Retry.
2. WHEN the item loads THEN page SHALL show breadcrumb Board > project > id, `h1` "Edit <id>", status chip, Cancel + Primary "Save changes", every field filled from `ItemView`; mobile header "Edit <id>", id + status chip row, sticky footer "Save changes" + "Cancel".
3. WHEN the item loads THEN Project and Repo SHALL render read-only with lock and "Fixed after create." (D3); Assignee read-only (D4).
4. WHEN dependencies render THEN each row SHALL show item cite (id), target title from board snapshot (id only when absent), row menu (…) with "Remove dependency", and Gate point select with D6 helper; prefix "Blocked: " when `view.flags` has `blocked` naming that target.
5. WHEN field lock state is shown THEN it SHALL follow Q2; locked fields SHALL render read-only with lock icon and the design helper ("Locked while assigned.", "Locked once the item is assigned.", "All three docs are approved, so the set is locked.").
6. IF status is Done or Abandoned (direct URL) THEN every field SHALL render read-only, Save SHALL be absent, and a Sealed banner SHALL say "This item is read-only." with link "Open <id>".
7. IF `view.writable` is false (other login's board) THEN fields SHALL be read-only and Save absent, with Info banner "This item is on another login's board. It can't be edited here."
8. WHEN `view.assignee` is not none AND Q2 shows locks THEN Info banner "Assigned to <agent>" / "Agent, model, effort and type are locked while it is assigned. Move it back to Planned to change them." SHALL show with Secondary "Move to Planned", which SHALL run the existing move flow (`beginMove(id, status, { item: view, onApplied })`), never a new rule.

### Requirement 6: Save

**User Story:** As the human, I want Save to apply my changes and say clearly which did not apply, so that nothing is half-done silently.

#### Acceptance Criteria

1. WHEN Save is activated THEN the page SHALL send commands only for fields that differ from the loaded item, in D5 order, sequentially, each with its own idempotency key fixed for that Save action and reused on Retry.
2. IF no field differs THEN Save SHALL navigate to `/items/<id>` without sending.
3. WHEN every command returns 200 THEN the app SHALL navigate to `/items/<id>` (item page seeded with the last `Applied.itemView` when non-null) with no prompt.
4. IF a command is refused THEN later commands SHALL NOT be sent; the refused field SHALL show the error (R4.4-R4.6 mapping, `field-locked` -> that field, `dependency-cycle` -> that dependency row "<id> already waits on this item. That would be a cycle." from `path`); applied fields SHALL become the new baseline; banner SHALL say "<n> fields need a fix" and name what was saved ("Title and description were saved." or "Nothing was saved.").
5. IF a command fails by network, offline or 5xx THEN banner SHALL say "Couldn't save. <saved part>" with Retry resuming from the failed command with the same keys.
6. WHILE Save is in flight THEN Save SHALL show busy, fields read-only.

### Requirement 7: Live changes while editing

**User Story:** As the human, I want to see when someone else changes the item I edit, so that I do not overwrite their work by accident.

#### Acceptance Criteria

1. WHEN an event for the edited item arrives (DS10) THEN fields the user has not changed SHALL take the new values.
2. IF a field the user has changed also changed remotely THEN the page SHALL keep the user's value and show under that field "Changed to <value> since you opened it." (Save still overwrites: last writer wins, as the daemon does).
3. IF the item becomes Done or Abandoned while editing THEN the page SHALL switch to the R5.6 read-only state, keeping no Save.
4. IF the item's status changes THEN the status chip and lock display SHALL update (Q2).

### Requirement 8: Description editor (06.4 without images)

**User Story:** As the human, I want to write markdown with a toolbar and preview it, so that the description renders as the agents will read it.

#### Acceptance Criteria

1. WHEN the editor renders THEN it SHALL show Write/Preview segmented tabs, toolbar (heading, bold, italic, link, code, bulleted list, task list, numbered list; mobile: bold, list, link per 07 Mobile) and a textarea; helper "Markdown." (NG1 drops the image sentence).
2. WHEN a toolbar button is activated THEN it SHALL insert or wrap the selection with the markdown syntax and keep focus and selection in the textarea.
3. WHEN Preview is selected THEN the editor SHALL send `POST /api/render` (`item` = id on edit, null on create) and insert only the returned `html` as HTML; while loading it SHALL show a skeleton; on failure "Couldn't render the preview." with Retry; empty description SHALL show "Nothing to preview."
4. WHEN an image is pasted or dropped THEN the editor SHALL NOT upload it and SHALL keep the text unchanged (NG1).

### Requirement 9: Dependencies picker

**User Story:** As the human, I want to pick a dependency from the board, so that I do not copy ids by hand.

#### Acceptance Criteria

1. WHEN "Add dependency" is activated THEN a picker (Popover on desktop, BottomSheet on mobile) SHALL list board snapshot entries (`useBoard()`) as id + title + status chip, with a filter field matching id and title, excluding this item and items already listed (data, not rules).
2. WHEN an entry is chosen THEN a new row SHALL appear with gate point "until start" (API default `Until`), focus on its Gate point select.
3. WHEN the board snapshot is empty or the filter matches nothing THEN the picker SHALL show "No items to add" / "No items match".
4. WHEN Gate point renders THEN options SHALL be until start, until implement, until merge (`Until` enum) with D6 helper.
5. WHEN "Remove dependency" is chosen THEN the row SHALL leave the form (sent on Save as `remove-dependency`).

### Requirement 10: Unsaved changes

**User Story:** As the human, I want a warning before I lose typed work, so that a stray click costs nothing.

#### Acceptance Criteria

1. WHEN any field differs from the baseline (create: initial values; edit: loaded item) THEN the form SHALL be dirty.
2. IF the form is dirty AND the user activates Cancel, an in-app link, the breadcrumb, mobile back or browser back THEN a confirm dialog (Dialog >= 640 px, BottomSheet < 640 px) SHALL ask "Discard changes?" / "Your changes to this item are not saved." with "Keep editing" (default focus) and Danger "Discard"; Discard SHALL proceed, Keep editing SHALL stay with values intact.
3. IF the form is dirty AND the tab closes or reloads THEN the browser's native `beforeunload` prompt SHALL show.
4. IF the form is not dirty THEN Cancel SHALL go back (create: previous page, else `/board`; edit: `/items/<id>`) without prompt.
5. WHEN Create or Save succeeds THEN no prompt SHALL show.

### Requirement 11: Connection and read-only states

**User Story:** As the human, I want the form to keep my input when the daemon drops, so that I retry instead of retyping.

#### Acceptance Criteria

1. WHILE shell `writable` is false (offline, reconnecting, session ended) THEN Create/Save SHALL be disabled with tooltip/hint "Reconnect to save.", fields SHALL stay editable, values SHALL be kept.
2. WHEN `writable` returns true THEN Create/Save SHALL enable; nothing SHALL send automatically.
3. WHILE `LiveState.system` is null (not yet read) THEN Project and Repo SHALL show skeleton selects; IF `system.repos` is empty THEN Where SHALL show "No repos on this board. Add a repo in Orca first." and Create SHALL stay enabled (daemon refuses).

### Requirement 12: Text tables

**User Story:** As a developer, I want every API value's English in one place, so that new API variants fail the build, not the page.

#### Acceptance Criteria

1. WHEN a `Pre`, `PreFailure`, `TextError`/`TextField`, `Field`, `Until`, `Stage`, `DocKind`, `Effort` or `ItemType` value is shown THEN its text SHALL come from a `text/` exhaustive `switch` ending in `assertNever`.
2. WHEN design strings exist THEN they SHALL be used exactly ("A title is required.", "3 fields need a fix", "Nothing was created.", gate and lock helpers); else plain one-line sentences.
3. WHEN text used only by the form is added THEN it SHALL live in the form chunk, not the entry chunk.

### Requirement 13: Accessibility

**User Story:** As a keyboard or screen-reader user, I want the full form usable without a mouse, so that I can create and edit items.

#### Acceptance Criteria

1. WHEN any control renders THEN it SHALL have a visible label tied to it; helper and error text SHALL be linked by `aria-describedby`; errored fields SHALL have `aria-invalid="true"`.
2. WHEN Create/Save fails with field errors THEN focus SHALL move to the banner (`role="alert"`) and the banner SHALL list each errored field as a link that focuses it.
3. WHEN Type renders THEN it SHALL be a radio group with arrow-key selection; Skip boxes native checkboxes; Auto Merge `role="switch"`; Auto Approve a multi-select menu with checkable items and removable tokens.
4. WHEN a picker, menu or sheet closes (Escape, choose, outside click) THEN focus SHALL return to its trigger.
5. WHEN a field is read-only for lock or seal THEN it SHALL expose `aria-readonly` and its lock reason as description; the lock icon SHALL have no separate tab stop.
6. WHEN Enter is pressed in a single-line field THEN the form SHALL NOT submit (avoids accidental create); Create/Save activates by button only.
7. WHEN the page renders at 1440, 393 and 320 px THEN there SHALL be no horizontal page scroll; light and dark themes SHALL match 07 and "Create Spec · Dark".

### Requirement 14: Budgets and tests

**User Story:** As the human, I want the form's cost measured, so that K18 holds as the app grows.

#### Acceptance Criteria

1. WHEN `pnpm run build` runs THEN `check-size.mjs` SHALL report entry <= 40 960 B gzip and total <= 57 344 B gzip; it SHALL mark the form chunk `lazy`.
2. WHEN the form chunk is warm (prefetched by R1.4) AND New item is clicked on the board THEN the form `h1` SHALL paint within a budget design.md fixes (pattern B9), asserted in `perf.spec.ts`.
3. WHEN tests run THEN unit tests (Vitest) SHALL cover: refusal -> field mapping for every `Pre` of T1/T2, `TextField`, `Field`; Save diff and command order; partial save; unsaved-changes guard; prefill; toolbar edits.
4. WHEN e2e runs THEN Playwright (headless, both projects) SHALL cover every 07 state this spec owns (Create One-Off, Description · preview, Create Spec, Validation errors, Edit · Planned, Edit · In Progress, Create Spec · Dark), lazy loading + chunk error + Retry, prefetch on intent, offline, read-only, not found, unsaved-changes dialog, keyboard-only create; every test fails on console error or CSP violation.
5. WHEN the PR is ready THEN every web CI job step SHALL pass locally (pnpm), recorded in journal.

## Non-Functional Requirements

### Code Architecture and Modularity
- Form under `web/src/form/` (page, editor, pickers, save plan) in the lazy chunk; route stub beside it in the entry (`form/lazy.tsx`, DS18 pattern). Reuse `ui/*` atoms, `Assignee`, `StatusChip`, `Banner`, `Overlay`, `Menu`, `Popover`, `BottomSheet`, `toasts`, `move/flow.ts`; extend, never fork.
- All API access through `client/routes.ts`; `import type` from `../api` only.
- One CSS file per component, `px-` prefix, tokens only.
- No new runtime dependency (markdown editing is textarea + string ops; rendering is daemon's).

### Performance
- Entry chunk headroom is 549 B (40 411 of 40 960). Total headroom is 3 660 B (53 684 of 57 344); the W2 item page chunk alone was ~7 170 B. Risk: the form chunk may not fit the total. Design gives a per-chunk byte estimate; if total cannot hold, coordinator asks with numbers before design is pending-review. Never raise a budget.
- No polling; no request on idle; one `POST /api/render` per Preview open or text change while Preview shows (debounced).

### Security
- Only daemon-rendered `html` from `/api/render` and `descriptionHtml` inserted as HTML; every other string as text. CSP `default-src 'self'` holds.
- Every write carries an idempotency key; writes gated by shell `writable`.

### Reliability
- A refused or failed Create leaves nothing behind (single request). A partial Save always states what was saved.
- Unknown future enum variants from regenerated types fail `tsc`, not runtime.

### Usability
- Designs followed exactly; every settled gap recorded in design.md as a one-line deviation (NG1 images, D4 assignee, D6 gate wording, D7 null-project repos, Q-answers).

### Standing rules (copied into every task in tasks.md)
- Write only under `web/` and this spec dir. No Rust. Never hand-edit `web/src/api/*.ts`.
- pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green. Preact stays.
- Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`; never connect to live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
- Playwright headless only, browsers in scratch dir inside worktree; no visible window; never human's installed browsers or profiles; never drive human's desktop or browser; no command that can raise an OS auth/permission dialog (sudo, osascript, security, sfltool).
- Never touch human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push to a real remote.
- Disk: one build target dir; stop if free space < 8 GiB; delete own temp files when done; never touch another project's or worker's files.
- No real user name, home path, private repo name or token-shaped literal in committed files. Commits without co-author lines.

## Open questions

1. [ ] **Q1 Agent and model fields (P11 matrix not built).** API accepts any `agent` string 1-24 chars and `model` 1-32 chars of the `AgentName`/`ModelName` shape, or null; no matrix, no pair check (07 "opencode has no model opus-5.5" cannot happen today). T2 needs both set. Options: (O1) Agent and Model as text inputs with suggestions from agent/model values already on the board snapshot; logo beside Agent when the value has one (claude, opencode, antigravity); daemon shape errors under the field; P11 later swaps one seam file. (O2) Agent Select from a client list (claude, opencode, antigravity, codex) + free-text Model: a client-side matrix P11 must replace and that may disagree with Orca. (O3) Hide Agent/Model until P11: create must go to Draft (T1), contradicting "Items you create go to Planned". **Recommended: O1.**
2. [ ] **Q2 Field locks before Save.** `ItemView` carries no lock state; the lock table (R2.3) lives only in Rust. Design 07 Edit · In Progress shows locks and the "Assigned to" banner up front. Options: (O1) seam `form/locks.ts` `locksOf(view)` returns no locks today; every field of a non-terminal item is editable; a `field-locked` refusal shows under the field and that field then renders locked until reload; banner and lock helpers wait for the API (deviation, waiting on API). (O2) Client derives locks from status/assignee: re-implements R2.3 (goal forbids). (O3) Add `locks: Field[]` to `ItemView` in api-gaps (P53), then O1's seam returns it. **Recommended: O1 now + O3 added to P53 scope.**
3. [ ] **Q3 Dependencies and skips at create.** `CreateItem` has no `deps` or `skips` fields (only `relatesTo`). Options: (O1) Create = `POST /api/items`, then `add-dependency` per row and `set-skips`; on a refusal after the create, land on the new item's edit page with the failed fields in error and banner "Created <id>. <n> fields need a fix." (07 "Nothing was created." then true only for the create request). (O2) Create page hides Dependencies and Stages; set them on the edit page after create (deviation). (O3) Add `deps` and `skips` to `CreateItem` in api-gaps (P53); until then O2. **Recommended: O1** (design delivered with today's routes; O3 to P53 backlog).
4. [ ] **Q4 Skip reason.** `set-skips` requires a non-empty `reason` (R6.1); design 07 has no reason field. Options: (O1) Stages shows a "Reason" text field when the skip set differs from the saved one (deviation, one field). (O2) UI sends a fixed text such as "Set in the item form" (a reason the human did not give). (O3) api-gaps makes reason optional for H. **Recommended: O1.**
5. [ ] **Q5 Auto Approve and Auto Merge in scope?** Goal excludes "approvals (W3)"; board-ui DV9 deferred the read-only Approvals panel on item detail to W3. `CreateItem` carries `autoApprove`/`autoMerge` and commands `set-auto-approve`/`set-auto-merge` exist. Reading: "approvals" = doc approvals (approve-doc, request changes); the two settings are 07 form fields. Options: (O1) in: Approvals panel on create and edit per 07. (O2) out: create sends defaults (`null`, `false`), edit omits the panel; W3 adds it. **Recommended: O1.**
6. [ ] **Q6 "New follow-up" link.** Design 03 Done banner links to `/items/new`; K8 says follow-ups are new linked items; `CreateItem.relatesTo` exists; 07 shows no follow-up UI. Options: (O1) Done banner links `/items/new?from=<id>`; form prefills project + repo from that item, sends `relatesTo: [id]`, shows caption "Follow-up of <id>" under the title (deviation, one line). (O2) Plain `/items/new`, `relatesTo: []`. **Recommended: O1.**
