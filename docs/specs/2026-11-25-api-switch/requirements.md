---
status: approved
createdAt: 2026-11-25T04:08:52Z
updatedAt: 2026-11-25T04:14:11Z
approvedAt: 2026-11-25T04:14:11Z
---

# Requirements: API switch (merged pages use api-gaps data)

**Spec ID:** 2026-11-25-api-switch
**Author:** architect worker, task_2dee0f02f483

## Introduction

Plan P59. One PR, `web/` only, never `web/src/api` (generated). Merged pages switch to data spec api-gaps (#21, `docs/specs/2026-11-23-api-gaps`) serves, removing documented deviations whose owner is api-gaps. api-gaps NG1 names this spec: "UI switches = later web spec". Each requirement names deviation removed, its source, the seam it changes and the test proving removal.

Contracts built on: web-shell (client, router, live, `check-size.mjs`), board-ui (DS2, DS5, `move/flow.ts`, notices R4.3), item-form (DS7, R4 refusal mapping, R5.8 banner), threads-docs-ui, docs-reports-ui (`item/ConfirmDialog.tsx` `Confirm`, closeout section 1 caps), api-gaps (requirements R1-R8, R13; verification.md; amendments.md).

Data served (api-gaps verification.md, generated types on main):

| api-gaps | Served as | Seam today | Deviation removed |
|---|---|---|---|
| R1 | `SystemStatus.projects?: ProjectRow[]` (`key`, `name`) | `web/src/text/labels.ts` `projectLabel` ignores `system` | board-ui DV2 |
| R2 | `GET /api/board/search?text=` -> `SearchHits { ids, at }` | `web/src/board/filters.ts` `matchesText` id + title | board-ui DV3 |
| R3 | `PrState.checks?: Check[]`, `PrState.runUrl?`, `ItemView.prUrl?` | `web/src/item/pr.ts` `prView` one CI row, URLs `null` | board-ui DV11 |
| R4 | `ItemView.tampered?: SealPathView[]`; `GET /api/items/{id}/seal` -> `SealChanges`; `POST /api/items/{id}/seal/restore` -> `Restored` | `web/src/item/seal.ts` `sealView` no files, no actions | board-ui DV12, DV13d (restore part) |
| R5 | `LwwLoss.fields?: Field[]`, `wonOn?`, `lostOn?` in history `lww` op | `web/src/item/lww.ts` `lwwNotice` generic text | board-ui DV15 |
| R6, R7 | `BoardEntry.moves?`; `Needs.assignee?` | `web/src/move/flow.ts` `loadTargets` one item GET per gesture | board-ui D1 / DS2, DV19 |
| R8 | `ItemView.locks?: Field[]` | `web/src/form/locks.ts` `locksOf` empty set | item-form DV4 |
| R13 | `CreateItem.deps?`, `skips?`, `skipsReason?` | `web/src/form/submit.ts` `createPlan` create + follow-up commands | item-form DV7 |

threads-docs-ui and docs-reports-ui: their api-gaps-owned deviations (threads DV1 unread, DV3 thread title; docs-reports DV1-DV3, DV7) moved to api-gaps-2 and stay (NG2). threads-docs-ui RK7 / C4 closed by an api-gaps Rust test; no web change.

## Alignment with Product Vision

- K2, K9: deps and skips set at create, all or nothing.
- K4: Planned -> Specifying / In Progress shown as needing an assignee before the drop, never refused after it.
- K7: per-job CI rows, Open PR, Open run.
- K8: tampered files listed, changes shown, sealed version restored by the human.
- K16: two-machine notice names field and machine.
- K17: project filter and labels read Orca project names; text filter matches descriptions.
- K18: no item read per drag gesture; search served by daemon budgets (api-gaps amendments: 0.067 ms / 300 items).
- K22, ruling 2026-11-17 "Approved": designs 2.1 are the visual contract. Rulings > designs > proposal.

## Goals

- **G1.** Every deviation in the table above is removed from the shipped UI and named in closeout.md with the test that proves its removal.
- **G2.** Every switched seam keeps today's behaviour when its optional field is absent (`?:` in generated TS), proven by a unit test per seam.
- **G3.** `pnpm --dir web run typecheck`, `lint`, `test`, `build` (incl. `check-dist.mjs`, `check-size.mjs`) and `e2e` green; no file under `web/src/api` changed; check-pm green.
- **G4.** Entry chunk stays ≤ 40 960 B with no new static import or preload path on the entry.

## Non-goals

- **NG1.** Rust, `crates/`, generated `web/src/api/*.ts`. Spec api-gaps-2 owns them; missing or wrong type or route -> ask, never hand-edit.
- **NG2.** Data api-gaps-2 adds: thread title, unread, finding counts, round cap value, per-case QA verdicts, per-line doc marks. Deviations threads-docs-ui DV1, DV3 and docs-reports-ui DV1-DV3, DV7 stay.
- **NG3.** Assignee and Start controls (W4). board-ui DV13b stays; T4/T5 `needs.assignee` rendered as rejected (R6.4), not as a start flow.
- **NG4.** Project page (screen 11), System status page (screen 12, W4). `RepoRow.machine` is shown on no merged page, so it is not rendered (R5 machines come from `lww` history).
- **NG5.** Recording CI (`record-ci` is System-only; plan P60). PR panel renders with no checks (R3.3).
- **NG6.** `GET /api/items/{id}/path` (CLI only; no design).
- **NG7.** Accept-drift reseal (api-gaps NG5).
- **NG8.** Other board-ui / item-form deviations (DV1, DV4-DV10, DV13a-c, DV14, DV16-DV18; form DV1-DV3, DV5, DV6, DV8-DV15). Owners unchanged.

## Requirements

### Requirement 1: Project display names (board-ui DV2)

**User Story:** As the human, I want projects shown by their Orca name, so that filter, breadcrumb, details and form read like Orca.

#### Acceptance Criteria

1. WHEN `projectLabel(key, system)` runs AND `system.projects` has a row with `key` THEN it SHALL return that row's `name`.
2. IF `system` is `null`, `projects` is absent, or no row has `key` THEN `projectLabel` SHALL return `key` (today).
3. WHEN the board Project filter menu, filter chip, item breadcrumb, item Details "Project", form Where panel and form Project select render a project THEN each SHALL use `projectLabel` (no second lookup; `seams.test.ts` pins `.projects` lookups to `text/labels.ts`).
4. WHEN the Project filter is applied THEN filter state and URL SHALL keep the project key, never the name.

### Requirement 2: Board text search through the daemon (board-ui DV3)

**User Story:** As the human, I want the board text filter to match descriptions, so that I find items by what they are about.

#### Acceptance Criteria

1. WHEN the text filter holds non-empty trimmed text `t` THEN the board SHALL request `GET /api/board/search?text=<t>` and show only entries whose `id` is in `SearchHits.ids` and that pass the other active filters.
2. WHEN `t` is empty THEN no search request SHALL be sent and every entry SHALL pass the text filter.
3. WHEN the text changes while a search is in flight THEN only the response for the latest text SHALL be applied; a response that arrives after a newer query or after the filter is cleared SHALL be dropped (tested). Request rate bounded by a debounce design.md fixes.
4. WHEN the board receives a change from the live stream while `t` is non-empty THEN the search SHALL be re-run, so description edits show without retyping.
5. The text input SHALL accept at most 200 characters (daemon refuses longer, api-gaps R2.4).
6. IF the search request fails (offline, network, 5xx, 422) THEN the board SHALL filter by id and title locally (today's `matchesText`) until a later search succeeds; the fallback SHALL look the same as the search UI, with no toast and no error banner for a transient failure (connection state already shown by the shell).
7. WHILE the first search response for `t` is pending THEN the board SHALL keep showing the previous result set (no flash of all entries or of "No match").

### Requirement 3: PR panel per-job checks, Open PR, Open run (board-ui DV11)

**User Story:** As the human, I want each CI job and links to the PR and the run, so that I see what failed and open it.

#### Acceptance Criteria

1. WHEN `v.pr.checks` is non-empty THEN `prView` SHALL return one row per check in served order: name, result (`pass` -> PASS, `fail` -> FAIL, `running` -> Running), age from `at`; the PR panel SHALL render them (design 03 "PR · CI failed").
2. WHEN a check has `url` THEN its row name SHALL link to it (external link rules, NFR Security).
3. IF `v.pr.checks` is absent or empty THEN the panel SHALL render today's single "CI" row from `ci` / `ciAt` with no Open run; no other row, no error (Q3). Both states (checks present, checks absent) SHALL be tested.
4. WHEN `v.prUrl` is set THEN header SHALL show "Open PR" (design 03, desktop and mobile per design) linking to it; absent -> no "Open PR".
5. WHEN `v.pr.runUrl` is set AND the CI failed notice shows THEN the notice SHALL carry "Open run" linking to it; absent -> no action (today).
6. WHEN CI failed AND at least one check has state `fail` THEN the notice title SHALL be "CI failed on <first failing check name>" (design 03); otherwise "CI failed" (today).

### Requirement 4: Tampered item: files, Show changes, Restore (board-ui DV12, DV13d restore part)

**User Story:** As the human, I want to see which sealed files changed, what changed, and restore the sealed version, so that history stays trustworthy (K8).

#### Acceptance Criteria

1. WHEN `v.seal` is `mismatch` AND `v.tampered` is non-empty THEN the Tampered notice body SHALL be "<n> files differ from the seal: <p1>, <p2>." ("1 file differs ..." for one), paths in served order (design 03 Tampered); IF `v.tampered` is absent THEN today's body and no actions.
2. WHEN `v.tampered` is non-empty THEN the notice SHALL carry "Show changes"; activating it SHALL request `GET /api/items/{id}/seal` and show, per path: path, change (Changed / Added / Removed), the unified diff for text paths, sizes and short hashes of both sides when `text` is `null`, and a "Diff shortened" line when `truncated`. Loading and error states (error: daemon text + Retry). Layout has no frame (new deviation DN1).
3. Diff text SHALL be rendered as text nodes only, never parsed as HTML or markdown. A test SHALL show a changed file whose diff and path carry markup payloads (e.g. `<script>`, `<img onerror>`) and assert they render as literal text with no element created.
4. WHEN `v.tampered` is non-empty THEN the header SHALL show Danger "Restore sealed version" (design 03 Tampered; mobile per design 03 mobile frame). It SHALL be available whatever `v.writable` says (sealed items are terminal, so `writable` is false), and disabled while the session cannot write (`useLive().writable`).
5. WHEN "Restore sealed version" is activated THEN a `Confirm` dialog (`item/ConfirmDialog.tsx`, tone `danger`) SHALL open naming the item (id and title) and saying what is replaced (the listed files' current contents are replaced by their sealed version); nothing SHALL be sent before Confirm.
6. WHEN Confirm is pressed THEN the web SHALL send `POST /api/items/{id}/seal/restore` once, show busy until the daemon answers, and change nothing in the page before the answer (not optimistic).
7. WHEN restore succeeds THEN the dialog SHALL close, the item view SHALL reload from the daemon (notice and Restore gone once `seal` reads `match`), and a polite status SHALL say the sealed version was restored (no frame, DN2).
8. IF restore is refused (`human-only`, `unclean` with paths and next step, `not-tampered`, `seal-source-missing`, or any other) THEN the dialog SHALL stay open showing the daemon's refusal text through the existing refusal text tables (a `human-only` refusal for an agent surfaced through those tables, no new string path), and nothing on the page SHALL change: the page SHALL keep showing the tampered state. Human-only is enforced by the daemon; the web SHALL NOT decide it.
9. IF the request fails by network or offline THEN the dialog SHALL show the existing reconnect text and allow retry, and the page SHALL keep showing the tampered state; a replayed success SHALL be treated as success.
10. WHEN the show-changes view and restore dialog code load THEN they SHALL load on gesture in a lazy chunk, never on the entry or the item page's eager graph.

### Requirement 5: Two-machine notice names fields and machines (board-ui DV15)

**User Story:** As the human, I want the notice to say which field kept which machine's value, so that I know what to check.

#### Acceptance Criteria

1. WHEN the notice shows (rule unchanged: newest `lww` op newer than newest `status` op) AND that op's `fields` is non-empty AND `wonOn` is set THEN the body SHALL be "Kept the <fields> from <wonOn> at <time of wonAt>. The other value is in history." (design 03), fields as lower-case field labels joined "a", "a and b", "a, b and c".
2. WHEN `lostOn` is also set THEN the second sentence SHALL be "The other value, from <lostOn>, is in history." (names both machines; text deviation DN3).
3. IF `fields` is non-empty AND `wonOn` is `null` or absent THEN the body SHALL be "Kept the newer <fields> at <time>. The other value is in history."
4. IF `fields` is absent or empty THEN the body SHALL be today's text.
5. Machine names SHALL be rendered as text exactly as served, never as markup or a link.
6. WHEN the History row for an `lww` op renders AND `fields` is non-empty AND `wonOn` is set THEN its text SHALL be the design 03 text "<Field> kept from <wonOn>" (e.g. "Title kept from mac-studio"); IF `fields` is absent or empty, or `wonOn` is `null` or absent, THEN it SHALL be today's text ("Edited on two machines").

### Requirement 6: Board moves from BoardEntry; assignee needed (board-ui D1 / DS2, DV19)

**User Story:** As the human, I want drag targets known at pointerdown, and T4/T5 shown as needing an assignee, so that no gesture waits on a read and no drop is refused after it lands.

#### Acceptance Criteria

1. WHEN a board drag starts, Move to opens, or the mobile sheet opens for an entry with `moves` THEN targets SHALL come from `entry.moves` through `targetsOf`, with no `GET /api/items/{id}`; columns SHALL light up at drag start.
2. IF the entry has no `moves` THEN the gesture SHALL use today's per-gesture read (DS2).
3. WHEN a dialog needs the full item (Override, Failed precondition) THEN it SHALL read it when it opens, with its existing loading and error states; drop and Move to of a target needing only `BoardEntry` data SHALL send without an item read.
4. WHEN a move verdict is `allowed` with `needs.assignee` true THEN `targetsOf` SHALL return it as rejected with text "Needs an assignee. Assign it first, or ask the foreman to start it." (design 01 Drag rejected); the column SHALL show it and a drop SHALL send nothing. Same for Move to, mobile sheet and the item page header.
5. WHEN the board data changes (live stream) THEN the next gesture SHALL use the new `moves`.
6. `targetsOf` SHALL stay the only reader of `.moves` (`seams.test.ts`).

### Requirement 7: Field locks from the served list (item-form DV4)

**User Story:** As the human, I want locked fields shown before I edit, so that the form does not wait for a refusal.

#### Acceptance Criteria

1. WHEN the edit page loads AND `v.locks` is present THEN `locksOf(v)` SHALL return the `FieldKey` of each listed `Field` that has a form control; fields without a control SHALL be ignored.
2. IF `v.locks` is absent THEN `locksOf` SHALL return the empty set (today).
3. WHEN a field is in `locksOf(v)` THEN it SHALL render read-only with lock icon and item-form DS7 helper from first paint (design 07 Edit · In Progress); learned `field-locked` refusals SHALL still add to the set.
4. WHEN `v.assignee` is not none AND `locksOf(v)` is non-empty THEN the item-form R5.8 "Assigned to <agent>" Info banner with "Move to Planned" SHALL show (dormant until now).
5. WHEN a locked field's value is unchanged THEN Save SHALL send no command for it.

### Requirement 8: Create with dependencies and skips in one request (item-form DV7)

**User Story:** As the human, I want an item created with its dependencies and skips in one request, so that a create never half succeeds.

#### Acceptance Criteria

1. WHEN the create form has dependency rows and/or a skip set THEN `createPlan` SHALL send one `POST /api/items` carrying `deps` (`target`, `until`), `skips` and, when skips are non-empty, `skipsReason`; no `add-dependency` or `set-skips` command SHALL follow.
2. IF the create is refused for a dep or skip error THEN the error SHALL show at its field (item-form R4 mapping: `dependency-cycle` and other dep errors -> that dependency row; reason missing -> Reason field), banner "<n> fields need a fix" / "Nothing was created.", and the page SHALL stay on create.
3. IF the form has no deps and no skips THEN the body SHALL omit `deps`, `skips`, `skipsReason` (byte-equal to today's body).
4. WHEN a create is retried after a network failure THEN it SHALL reuse the same idempotency key and body; a replayed `Applied` SHALL be success.
5. WHEN the create succeeds THEN the web SHALL navigate as today; the "Created <id>. <n> fields need a fix." partial path SHALL no longer be reachable from create.
6. WHEN an existing item is edited THEN deps and skips SHALL still use `add-dependency` / `remove-dependency` / `set-skips` (unchanged).

### Requirement 9: Fake daemon, compatibility, seams

**User Story:** As the foreman, I want this PR to merge alone and test against the real contract, so that api-gaps-2 can land beside it.

#### Acceptance Criteria

1. WHEN e2e runs THEN `web/e2e/fake` SHALL serve `GET /api/board/search`, `GET /api/items/{id}/seal`, `POST /api/items/{id}/seal/restore` and the new optional fields with the shapes, status codes and refusal bodies the daemon uses (api-gaps design.md, verification.md tests), including restore refusals `human-only`, `unclean`, `not-tampered`.
2. WHEN fixtures omit every new optional field THEN every page SHALL behave as before this spec (existing e2e unchanged and green).
3. WHEN the client calls the three routes THEN each SHALL be one function in `web/src/client/routes.ts` (the only route table), with method, path and query encoding pinned in `web/src/client/http.test.ts`.
4. WHEN `seams.test.ts` runs THEN each switched datum SHALL live in its seam only: `.projects` -> `text/labels.ts`, search request -> `board/filters.ts` (or one board search module design.md names), `checks`/`runUrl`/`prUrl` -> `item/pr.ts`, `tampered` -> `item/seal.ts`, `wonOn`/`lostOn` -> `item/lww.ts`, `.moves` -> `move/flow.ts`, `.locks` -> `form/locks.ts`.
5. WHEN main gains regenerated types from api-gaps-2 THEN this branch SHALL merge main (when told) and stay green without hand-editing generated files.

### Requirement 10: Closeout evidence

**User Story:** As the foreman, I want a deviation-removal table, cap table and requirement-to-test table, so that I can self-approve (ruling c).

#### Acceptance Criteria

1. WHEN the spec closes THEN closeout.md SHALL list each removed deviation (board-ui DV2, DV3, DV11, DV12, DV13d restore part, DV15, D1 / DS2, DV19; item-form DV4, DV7) with the test file and test name that proves removal (table below, final names fixed in tasks.md).
2. WHEN the spec closes THEN closeout.md SHALL carry a cap table (cap, start, end, steps, final measured, ruling, reason) for every `check-size.mjs` cap touched, and every cap commit SHALL quote the human sentence (ruling a).
3. WHEN the spec closes THEN closeout.md SHALL map every criterion R1.1-R10.4 to test name and file, or say why none.
4. WHEN the spec closes THEN closeout.md SHALL list new deviations (DN1-DN3 and any later) and every deviation from requirement text. The verdict ask SHALL list DN1-DN3 for the human notice and carry the requirement-to-test table and an independent review.

Deviation -> proving test (proposed; tasks.md fixes names):

| Deviation | Req | Unit test | E2E test |
|---|---|---|---|
| board-ui DV2 | R1 | `web/src/text/labels.test.ts` "projectLabel uses the Orca project name" | `web/e2e/filters.spec.ts` "project menu and chip show Orca names" |
| board-ui DV3 | R2 | `web/src/board/filters.test.ts` "text filter uses daemon search hits" | `web/e2e/filters.spec.ts` "text filter matches description through search" |
| board-ui DV11 | R3 | `web/src/item/pr.test.ts` "per-job checks and URLs" | `web/e2e/item.spec.ts` "PR panel checks, Open PR, Open run" |
| board-ui DV12, DV13d | R4 | `web/src/item/seal.test.ts` "tampered files, actions" | `web/e2e/item.spec.ts` "tampered show changes and restore" |
| board-ui DV15 | R5 | `web/src/item/lww.test.ts` "notice names fields and machines" | `web/e2e/item.spec.ts` "two-machine notice names field and machine" |
| board-ui D1 / DS2 | R6 | `web/src/move/flow.test.ts` "targets from entry moves, no read" | `web/e2e/drag.spec.ts` "drag start sends no item read" |
| board-ui DV19 | R6.4 | `web/src/move/flow.test.ts` "needs.assignee is rejected with design text" | `web/e2e/drag.spec.ts` "planned to in progress shows needs an assignee" |
| item-form DV4 | R7 | `web/src/form/locks.test.ts` "locks from ItemView.locks" | `web/e2e/form-edit.spec.ts` "in progress edit shows locks and assigned banner" |
| item-form DV7 | R8 | `web/src/form/submit.test.ts` "create carries deps and skips in one request" | `web/e2e/form-create.spec.ts` "create with deps and skips is one request; refusal creates nothing" |

## Non-Functional Requirements

### Code Architecture and Modularity
- Each datum read in its seam only (R9.4); pages call seams, never the raw field.
- No client rule logic: locks, moves, search and restore permission come from the daemon.
- New UI (show-changes view, restore dialog wiring) in lazy chunks of the page that uses it.
- Write only in `web/` (never `web/src/api`) and this spec dir.

### Performance
- Entry ≤ 40 960 B (hard). No new static import or preload path on the entry, nor on an entry-loaded module (e.g. `item/ItemPage.tsx` eager graph), without asking the coordinator with numbers first. The first implementation task SHALL report entry and chunk sizes.
- Group and route caps may be set at measured + 128 for approved feature code or chunking overhead, quoting the human sentence in the commit; ask only for the entry cap, duplication, or eager loading of gesture-only code. Never trim a requirement for size.
- No item read per board gesture when `moves` is served (R6.1); `perf.spec.ts` drag budget re-measured and recorded.
- Search: at most one request per debounce window, latest wins (R2.3).

### Security
- External links (`prUrl`, `runUrl`, check `url`) rendered only when the value starts with `https://`; `target="_blank"` with `rel="noopener noreferrer"`.
- Diff text, paths, machine names, check names: text nodes only, never HTML.
- Restore permission enforced by the daemon (identity rule); the web never sends a role or claims human.
- No real user name, home path, hostname, private repo name or token-shaped literal in fixtures or tests (synthetic machine names such as `mac-7f3a`).

### Reliability
- Restore and create are not optimistic: page state changes only from daemon answers.
- Every optional field absent -> today's behaviour (G2).

### Usability
- Design strings used exactly where design 01, 03, 07 give them; otherwise plain one-line sentences.
- New states keyboard reachable; dialog focus and Escape as `Confirm`; axe clean in `web/e2e/a11y.spec.ts` for tampered with Show changes open, restore dialog, locked edit page.

### Test safety and tooling (binding)
- Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never the live Orca socket; never invoke real `orca`, `claude`, `agy`, `opencode`; never touch human repos, `~/.gitconfig`, gh auth, SSH keys; no push to a real remote; listeners loopback ephemeral only.
- Playwright headless only, browsers in a scratch dir inside the worktree; never a visible window, the human's browsers or profiles. No desktop or browser driving; no `sudo`, `osascript`, `security`, `sfltool`.
- pnpm only (`pnpm-lock.yaml`, `packageManager` pin; never npm/npx or `package-lock.json`; check-pm green). Web stays Preact.
- One build target dir; stop if free disk < 8 GiB; delete own temp files.
- Commits: no co-author line.

## Notes for design

- design.md SHALL name the search debounce, where search state lives (board store vs filters module) and how R2.6 fallback and R2.7 hold are tested.
- design.md SHALL state how Override and Failed dialogs get the item once the per-gesture read is gone (R6.3).
- design.md SHALL map every `Field` to `FieldKey` (or "no control") for R7.1 and every create refusal to its field for R8.2.
- design.md SHALL list each lazy chunk added or grown, its cap, and confirm entry bytes before and after.
- design.md SHALL fix the show-changes layout (DN1) on mobile and desktop.

## Resolved questions

Foreman rulings on approval (verbatim):

1. **Q1 Seam files.** "Q1: yes, this spec edits the seam files; that is what they were kept for (the 'avoid' line in the brief was copied from an older goal)."
2. **Q2 History row for `lww`.** "Q2: switch to the design 03 text, today's text as fallback when the served data lacks the machine." Folded into R5.6.
3. **Q3 PR panel without checks.** "Q3: keep today's single CI row when no checks are recorded; test both states." Folded into R3.3.
4. **Q4 R6 scope.** "Q4: R6 stays in scope."
