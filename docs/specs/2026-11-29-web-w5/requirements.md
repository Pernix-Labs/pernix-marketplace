---
status: approved
createdAt: 2026-11-29T06:42:27Z
updatedAt: 2026-11-29T06:45:23Z
approvedAt: 2026-11-29T06:45:23Z
---

# Requirements: Web W5 (project page, DAG cap override, read fields, revoke, a11y and flake fixes)

**Spec ID:** 2026-11-29-web-w5
**Author:** architect worker, task_019204731025

## Introduction

Web slice W5. Builds screens whose daemon data merged on main `7a7174f` (#40 project-store, #41 auto-approve-default) and fixes four web defects. Web only: no Rust change.

Sources read:
- `docs/specs/2026-11-28-project-store/closeout.md` sections 4, 8, 9, 11; its `design.md` D1, D4, D5, D7, D8, D11-D13.
- `docs/specs/2026-11-28-assignee-ui/closeout.md` (W4, PR #33) sections 3, 4, 9.
- `docs/specs/2026-11-29-auto-approve-default/` `req-test.md`, `evidence-local.md`, `journal.md` (no `closeout.md` on main; these are its closeout inputs).
- `design/INDEX.md` screen 11 (frames + "Notes — Project page"), 12, 09 Override, 08, 10 notes.
- plan.md charter K1-K26, P41 rulings, Candidates.

Data on main (no new route or field needed):
- `GET /api/project?project=<key>[&retired=true]` -> `ProjectView` (`charter?`, `conflicts`, `rulings`, `context`, `repos`, `unreadable`).
- `GET /api/project/history?project=<key>[&before=<id>][&limit=<n>]` -> `ProjectEventView[]` newest first; default 50, max 200; a page also ends at 4 MiB; done at an empty page.
- `POST /api/project/commands?project=<key>` + `Idempotency-Key`, body `ProjectCommand` (`save-charter`, `add-ruling`, `retire-ruling`, `add-context`, `remove-context`) -> `ProjectWriteResult { id, held, repos, summary }`.
- Refusals: `human-only` / `actor-not-allowed` 403 (`edit-charter`, `add-ruling`, `retire-ruling`, `edit-context`); store `stale-charter` 409; `bad-request` 400 naming the field; `not-found` `project` / `ruling` / `context`; `unavailable` `project repo` when no writable member repo.
- SSE `event: project`, `data: {"project":"<key>"}` on every fold change (project-store D13).
- `POST /api/items/{id}/commands` `{ "kind": "dag", "override": { coord, reason } }` on the UI listener (project-store R7, `ui_override_grants_round`); `OVERRIDE_BY` = H, FM; Spec, In Progress, coord escalated.
- `POST /api/items/{id}/commands` `{ "kind": "revoke-merge" }`, H only; `PrState.permission` (`null` = not granted or revoked), `PrState.merged`.
- Read fields: `DaemonInfo.host?`, `OrcaView.socket?`, `OrcaView.terminalsWithItems?`, `AssignmentView.pushedAt?`.

Facts that shape the requirements:
- **F1 Project key.** Stored key = Orca project display name (`ProjectRow.name` = `RepoRow.project` = `BoardEntry.project`). `ProjectRow.key` (Orca id) is not accepted by project routes (project-store D1).
- **F2 W4 defect.** `web/src/project/ProjectPage.tsx` compares `e.project` and `r.project` with `p.key` (lines 32-34) and saves `projects: [p.key]` into the board filter ("Open on the board"), which compares `e.project`. Items, repos, counts and the board link work only when an Orca id equals its name.
- **F3 Web actor.** The UI listener resolves every session to `Actor::Human` (`crates/pernix-api/src/routes.rs`, `Who` for `Listener::Ui`). The web app has no non-human viewer. Foreman and agents reach the same routes only through the CLI listener.
- **F4 Live stream.** `web/src/client/stream.ts:53` drops every frame whose event is not `ev` or `resync`, so `event: project` frames never reach the page today. `stream.ts` is entry code.
- **F5 Entry.** 40 926 of 40 960 B (34 B left) at `7a7174f`.
- **F6 axe exclusions** (`web/e2e/axe.spec.ts:25-38`): `label-content-name-mismatch` on `/board` `px-card` (card `aria-label` omits the type chip, flag age and assignee); `color-contrast` on `/items/new` `px-select__value--empty` (placeholder ink-3, 3.9:1).
- **F7 Linux a11y.** `web/e2e/a11y.spec.ts:813` fails in `ubuntu:24.04`: `/items/<id>/docs?doc=design` at 320 px has `scrollWidth` 325 (DocHead block); passes on macOS; pre-existing on main `7a300eb` (3/3).
- **F8 Flake.** `web/e2e/drag.spec.ts:581` "entries without moves read the item once per gesture": 6 of 30 fail on main `f99a8db`, 3 of 20 on `0c3f82d`. Playwright `retries: 0`.

## Alignment with Product Vision

- K14 parity: CLI has `pernix project …`, DAG override and `revoke-merge` today; W5 gives the UI the same.
- Screen 11 notes: the project page replaces the plan.md header (charter, standing rulings, context). Every save is history; nothing is lost.
- K22 + P41: approved designs win over proposal; rulings win over designs.

## Rulings

- **RL1 (human, bundle):** "do not sacrifice functionality for a smaller bundle, aim for the smallest bundle that meets the requirements". New code goes in lazy route or gesture-loaded chunks. Entry grows only for text or wiring that must be in the entry, measured per commit. If the entry would pass 40 960 B, ask with bytes and options before it lands. Route and chunk caps may rise by the measured overrun, listed in the commit.
- **RL2 (foreman msg_86089c2a08da):** no other spec runs. W5 owns `web/` (incl. `web/e2e`), touches no `crates/`. `web/src/api` is generated, never hand-edited; any gen-ts drift is reported, not fixed. Shared `CARGO_TARGET_DIR` applies to the evidence run only.
- **RL3 (goal):** no Rust change. A screen needing a missing route or field: stop and ask; never add or fake it.
- **RL4 (goal):** UI text plain, no internal state names.
- **RL5 (goal):** human-only actions hidden or disabled for other actors and refused by the server either way, both tested. See Q1 for how F3 maps this onto the web.
- **RL6 (goal):** every new screen and state in the axe scan, light and dark, desktop and mobile.
- **RL7 (goal):** live Orca forbidden. Fakes only (`web/e2e/fake`). No call to real `orca`, `gh`, `claude`, `agy`, `opencode`, no real repo, `~/.pernix` or foreman state.
- **RL8 (human):** pnpm only; web stays on Preact; no new dependency, action or tool without asking.

## Goals

- **G1.** Project page shows and edits charter, standing rulings and context for the selected project, with history and charter conflicts, on the #40 routes.
- **G2.** Project page matches items, repos, counts and the board link by stored key (F2).
- **G3.** H overrides a DAG cap from the item page with a mandatory reason.
- **G4.** System page and Assignments show host, Orca socket, terminals holding items and push time.
- **G5.** H takes back a merge approval from the item page after Undo is gone.
- **G6.** `web/e2e/axe.spec.ts` has no `EXCLUDED` entry and stays green.
- **G7.** `a11y.spec.ts:813` passes on Linux (`ubuntu:24.04`, non-root) and macOS.
- **G8.** `drag.spec.ts:581` no longer flakes, with `retries: 0` kept.
- **G9.** Entry stays at or under 40 960 B, measured per commit.

## Non-goals

- **NG1.** Any Rust, `Cargo.*` or generated-type change. RL2, RL3.
- **NG2.** Steps checklist (08). Needs item data, commands and a store `SCHEMA` bump (project-store closeout section 4). Goal excludes it.
- **NG3.** Foreman charter proposals (11 notes). Need project threads and an accept action. Goal excludes it.
- **NG4.** Active rulings in dispatch prompts (project-store FU3). Goal excludes it.
- **NG5.** Plugin manuals and skills (project-store FU1, FU4). Goal excludes it.
- **NG6.** Stable project id (project-store FU5). Needs Rust and a store `SCHEMA` bump. W5 fixes the page only and states the rename limit (R2.4).
- **NG7.** Left out of the named closeouts, with reason:
  - System footprint footer (W4 Q8, 12): `SystemStatus` has no footprint fields on main. Needs Rust.
  - Image upload in the charter editor (design F4): no project attachment route; charter relative images resolve against a placeholder item (project-store FU7 F20). Needs Rust. The charter editor offers text only (DF4).
  - A colleague's project data (project-store SL1), clones with no shared repo (SL4), project names outside the key shape (DL1), two projects with one name (DL2): data limits of the store. Shown as stated limits where the page meets them (R1.13).
  - W4 FU4 (16 caps above measured), FU6-FU9 (structure, CSS copies, naming, open-closed), DV21 Checkbox fork, DV22 two day-time formatters: refactors with no behaviour change. Out of scope by the no-cleanup rule.
  - W4 FU10, project-store FU6-FU8 and review nits F12, F18-F20 (round 1), F7, F8 (round 2): Rust.
  - Project migrate route: CLI listener only (project-store D7).

## Requirements

### Requirement 1: Project page charter, rulings, context

**User Story:** As the human, I want the project's charter, standing rulings and context on the project page, so that I read and change them without plan.md.

#### Acceptance Criteria

1. WHEN the project page opens for project `p` THEN the web app SHALL read `GET /api/project?project=<p.name>` and show Charter, Standing rulings and Context per the 11 frames (desktop: charter and rulings left, context, repos and items right; mobile: Charter, Rulings, Context tabs with counts).
2. WHEN `ProjectView.charter` is present THEN the Charter card SHALL show the daemon's `html`, who saved it, when, and its version. IF it is absent THEN the card SHALL show the 11 Empty state and, for H while writable, the action to write the first charter.
3. WHEN H edits the charter THEN the editor SHALL be the existing Markdown editor (Write / Preview) with Cancel and Save; Save SHALL send `save-charter` with `base` = the shown `charter.rev` (or `null` when none) and one idempotency key per opening; the shown charter SHALL change only from the daemon's answer.
4. IF the save is refused `stale-charter` THEN the editor SHALL keep the human's text, say the charter changed since it was opened, and offer to load the current version beside the draft. Nothing SHALL be lost.
5. WHEN `ProjectView.conflicts` is non-empty THEN the Charter card SHALL say plainly that another version was saved elsewhere and show, per conflict, version, who, when and its text; the editor SHALL settle them per Q2 by sending `resolves`.
6. WHEN the rulings list shows THEN each active ruling SHALL show the quote verbatim, who, `given` date and time, source in plain words (added in the web app, in a thread on `<item>`, told to the foreman, imported from plan.md) and the item as a link when present, oldest first as served.
7. WHEN H adds a ruling THEN a dialog SHALL take the quote (required, verbatim) and an optional item id, and send `add-ruling` without `source`; refusals (`bad-request` `quote` / `item`) SHALL show under the field.
8. WHEN H retires a ruling THEN the web app SHALL confirm first, then send `retire-ruling`; the ruling SHALL leave the list from the daemon's answer and stay in history.
9. WHEN the context list shows THEN each entry SHALL show its path (monospace text) or link (opens in a new tab, `rel="noopener noreferrer"`) and its one-line why.
10. WHEN H adds context THEN a dialog SHALL take path or link (one of the two) and a one-line why, and send `add-context`; WHEN H removes an entry THEN the web app SHALL confirm, then send `remove-context`.
11. WHEN a write answers 200 THEN the page SHALL show `ProjectWriteResult.summary` (daemon text) and reread the view; IF `held < repos` THEN the summary SHALL show as a notice, not an error.
12. WHEN the daemon refuses a write THEN the page SHALL show the refusal in plain words: `human-only` / `actor-not-allowed` through `ruleText`, `not-found` `ruling` / `context` as "already gone", `unavailable` as "No repo of this project can take changes right now", `bad-request` under its field.
13. IF `ProjectView.repos` is 0 THEN every write control SHALL be disabled with that reason. IF `ProjectView.unreadable` is non-empty THEN the page SHALL name those repos in a plain note. IF the project name fails the key shape (`bad-request` `project`) THEN the page SHALL say this project's name can't hold project data (DL1) and still show repos and items.
14. WHEN an `event: project` frame for the shown key arrives THEN the page SHALL reread the view (and the first history page if open) without reload; frames for other keys SHALL cause no read.
15. IF the shell is not writable (offline, reconnecting, session ended) THEN the page SHALL stay readable and every write control SHALL be disabled with the existing read-only reason (11 notes "Offline").
16. WHEN the view loads THEN the page SHALL show skeleton blocks, no spinner (11 Loading); a failed read SHALL show "Can't load" with Retry for the project cards while repos and items still show.
17. WHEN the human switches project THEN only this page SHALL change (`?p=` navigation); board filters SHALL stay unchanged (11 notes).

### Requirement 2: Project history and key fix

**User Story:** As the human, I want the project's history and the right items under the right project, so that nothing changed is hidden and counts are true.

#### Acceptance Criteria

1. WHEN H opens project history THEN the web app SHALL read `GET /api/project/history?project=<key>` and list events newest first: kind in plain words, who, when; charter saves with the saved text and the previous version's text; ruling adds and retires with the quote; context adds and removes with target and why; migrated events marked as imported.
2. WHEN H asks for more history THEN the web app SHALL read the next page with `before=<last id>` and append it; WHEN a page is empty THEN the "more" control SHALL go away. Retired rulings SHALL show in history.
3. WHEN the project page lists items, repos, per-project counts in the Project select, the meta line, or saves the "Open on the board" filter THEN it SHALL compare and save `ProjectRow.name` (stored key), never `ProjectRow.key`. `?p=` SHALL keep the Orca id for navigation only.
4. The page SHALL state the rename limit in its help text and the closeout SHALL list it: after an Orca project rename, items and project data keep the old name; the page for the new name shows no items, charter, rulings or context until new ones are written there; the old name's data stays readable from the CLI (`--project <old>`) and the board filter, not from this page's selector.
5. WHEN a test fixture has `ProjectRow.key != ProjectRow.name` THEN the page SHALL show that project's items, repos and counts, and "Open on the board" SHALL show them on the board (regression for F2).

### Requirement 3: DAG cap override

**User Story:** As the human, I want to grant one more round to a DAG task that hit its rework cap, from the item page, so that I do not need the CLI.

#### Acceptance Criteria

1. WHEN a Spec item in In Progress has the `dag-cap` flag THEN the item banner SHALL offer Override to H while writable, and its body SHALL say H or the foreman decides (replaces CL20 "The foreman decides…").
2. WHEN Override is pressed THEN a gesture-loaded dialog in the 09 Override pattern SHALL open, listing the escalated coords (`DagCoordView.escalatedAt` set, not removed, document order) with title; one coord preselected when only one; a reason field required, empty or whitespace-only keeps the confirm disabled.
3. WHEN H confirms THEN the web app SHALL send `{ kind: "dag", override: { coord, reason } }` with one idempotency key per opening, and close on 200 with the banner updated from the returned view or the live event.
4. IF the daemon refuses (`dag` `not-escalated`, `busy`, `coord-removed`, `wrong-stage`, `actor-not-allowed`, `text`) THEN the dialog SHALL stay open with the refusal in plain words and the reason kept.

### Requirement 4: Read fields

**User Story:** As the human, I want host, socket, terminal count and push time shown, so that I see what the daemon knows.

#### Acceptance Criteria

1. IF `DaemonInfo.host` is present THEN the System page title SHALL read "pernixd on <host>" (12); absent -> "pernixd" (today).
2. IF `OrcaView.socket` is present THEN the Orca runtime socket row SHALL show the path (monospace, wraps at 320 px) beside whether it answers; absent -> today's text (closes W4 DV10).
3. IF `OrcaView.terminalsWithItems` is present THEN the Orca terminals row SHALL add "<n> with Pernix items" (12); absent -> count only (today).
4. IF `AssignmentView.pushedAt` is present THEN Current assignment and assignment history SHALL show "Last push <sha7> · <age>" (08); absent -> "<sha7>" only (closes W4 DV14).

### Requirement 5: Item revoke control

**User Story:** As the human, I want to take back a merge approval after Undo is gone, so that the foreman does not merge.

#### Acceptance Criteria

1. IF `pr.permission` is set, `pr.merged` is null and the item is not Done or Abandoned THEN the item page SHALL offer "Take back merge approval" to H while writable.
2. WHEN pressed THEN a gesture-loaded confirm SHALL open; WHEN confirmed THEN the web app SHALL send `revoke-merge` with one key per opening; the control SHALL go from the returned view or live event; history SHALL read "Merge permission revoked" (existing text).
3. IF the daemon refuses THEN the confirm SHALL show the refusal in plain words through `ruleText`.

### Requirement 6: Human-only actions

**User Story:** As the human, I want actions only I may take to stay mine on every path, so that agents cannot take them through the web or the daemon.

#### Acceptance Criteria

1. Human-only in W5: `save-charter` (incl. `resolves`), `retire-ruling`, `revoke-merge`. H-or-FM: `add-ruling`, `add-context`, `remove-context`, DAG override.
2. WHEN the viewer is not H THEN human-only controls SHALL be hidden or disabled. Per F3 the web viewer is always H; how this is tested is Q1.
3. WHEN any W5 write reaches the daemon from a non-human actor THEN the daemon SHALL refuse it (existing Rust tests, cited per action in the requirement-to-test table, no Rust change) and the web SHALL show a refusal it receives (`human-only` 403 from the fake) in plain words without changing state.

### Requirement 7: axe exclusions removed

**User Story:** As a screen-reader or low-vision user, I want the board cards and select placeholders to pass WCAG 2.1 A/AA, so that names match what I see and text is readable.

#### Acceptance Criteria

1. WHEN `web/e2e/axe.spec.ts` runs THEN `EXCLUDED` SHALL be empty (or removed) and every scan SHALL be green.
2. WHEN a board card renders THEN its accessible name SHALL contain its visible label text in reading order (WCAG 2.5.3) and keep the R14.1 information (title, status, flags, assignee); the board e2e tests that address cards by name SHALL pass with the new name.
3. WHEN an empty `ui/Select` value (placeholder) renders THEN its text SHALL meet 4.5:1 contrast in light and dark, on every page that uses it.

### Requirement 8: Linux 320 px docs view

**User Story:** As a phone user, I want the Docs view to fit 320 px on every OS, so that it never scrolls sideways.

#### Acceptance Criteria

1. WHEN `/items/<id>/docs?doc=design` renders at 320 px THEN `document.documentElement.scrollWidth` SHALL be at most `innerWidth` on Linux (`ubuntu:24.04`, non-root) and macOS; `a11y.spec.ts` "no horizontal scroll at 1440, 393 and 320" SHALL pass unchanged on both.
2. The fix SHALL change the DocHead layout cause (content that cannot wrap or shrink), not the test, viewport list or fonts loaded by the test.

### Requirement 9: drag flake

**User Story:** As a maintainer, I want `drag.spec.ts:581` to pass every run, so that red means a real failure.

#### Acceptance Criteria

1. The cause SHALL be named (race, timing or fake state) in the fix commit and closeout, and fixed in the test or the app at that cause.
2. WHEN the test runs 50 times (`--repeat-each=50`) on macOS and on Linux THEN 0 runs SHALL fail; the baseline on the start commit SHALL be recorded beside it.
3. `retries` SHALL stay 0; no wait SHALL be lengthened as the fix; no `test.skip`, `fixme` or `slow` SHALL be added.

### Requirement 10: Bundle

**User Story:** As the human, I want the first load to stay small, so that the board opens fast.

#### Acceptance Criteria

1. WHEN code is added THEN project cards, history, editors, dialogs (add ruling, add context, confirmations, DAG override, revoke) SHALL load in the `/project` route chunk or on gesture; read-field text SHALL live in the System or Assignments chunks.
2. WHEN a commit lands THEN its message SHALL record entry bytes before and after (`web/scripts/check-size.mjs`, gzip level 9) and every raised route or chunk cap with its measured overrun.
3. IF a change would put the entry over 40 960 B (e.g. forwarding `event: project` frames in `client/stream.ts`, F4) THEN the worker SHALL stop and ask with bytes and options before it lands; the cap SHALL NOT be raised without that ruling.
4. WHEN a new static import or preload path would join the entry graph THEN the worker SHALL ask first with numbers (standards).

### Requirement 11: Tests, axe and safety

**User Story:** As the foreman, I want every criterion tested on fakes, so that I can verify the PR without live systems.

#### Acceptance Criteria

1. WHEN e2e runs THEN Playwright (headless, desktop and mobile projects) SHALL cover every R1-R5 state on `web/e2e/fake`: charter empty, shown, editing, stale, conflict; rulings list, add, retire, refusal; context list, add, remove; history pages; no member repo; unreadable; offline; live frame; DAG override one and several coords, refusal; read fields present and absent; revoke shown, confirmed, refused, hidden after merge. Every test SHALL fail on console error or CSP violation (`e2e/test.ts`).
2. WHEN `axe.spec.ts` runs THEN it SHALL scan every new page state and dialog (charter view, editor, conflict, rulings, add ruling, retire confirm, context, add context, history, project mobile tabs, DAG override dialog, revoke confirm, System with new fields, Assignments with push time) in light and dark on desktop and mobile, green.
3. WHEN the fake serves W5 THEN `web/e2e/fake` SHALL model the three project routes (incl. paging, refusals, `event: project`), the `dag` override and `revoke-merge` commands, and the four read fields, typed from generated types only.
4. WHEN any gate runs THEN it SHALL use scratch HOME and data dirs, env without `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines), loopback ephemeral ports and a hard timeout; `web/scripts/check-pm.test.mjs` and `crates/pernix-svc/tests/tripwire.rs` SHALL stay green; `web/src/api` SHALL show no diff after `cargo xtask gen-ts` (drift reported, RL2).
5. WHEN evidence is taken THEN it SHALL include the web job on Linux (`ubuntu:24.04`, non-root) next to the macOS jobs, per the precedent method (`docs/specs/2026-11-29-auto-approve-default/evidence-local.md`).
6. The design and tasks SHALL carry a requirement-to-test table (every criterion -> test name and file, or why none) and list every deviation from requirement text.

## Non-Functional Requirements

### Code Architecture and Modularity
- Reuse `ui/*`, `pages/lazy` `loader()` / gesture load, `item/confirm` pattern, existing Markdown editor, `text/rules` `ruleText`, `client` `action` keys. No fork of a `ui/*` component.
- Project data client calls live in a lazy module, not in the entry `client/`.

### Performance
- No poll. Reads on open, on `event: project` for the shown key, on Retry and on "more history".
- History pages default size (50); no read of all pages at once.

### Security
- Charter HTML is the daemon's sanitized `html`; the web never renders `text` as HTML.
- Context links open with `rel="noopener noreferrer"`; only `http(s)` links are made clickable.
- Existing CSP holds; no inline script or style added.

### Reliability
- Every write uses one idempotency key per opening; a lost reply retried with the same key.
- A refused or failed write leaves the shown data unchanged and keeps the human's input.

### Usability
- Plain text, no internal names (no `pe_` ids, no `rev`, no kind names). Version shown as "version <n>".
- 320 px without horizontal scroll on every new state; focus moves into and back out of every dialog.

## Deviations from designs

- **DF1** 11 has no frames for history, conflicts, retire, remove, add-ruling and add-context dialogs. Design phase reuses existing dialog, list and Notice patterns.
- **DF2** 11 shows context paths with a link icon. No route serves repo files, so a path is text, not a link (R1.9).
- **DF3** No frame for the revoke control (W4 design gate Q2: "Control and a frame only"). Design phase places it beside the item's merge state.
- **DF4** Charter editor has no image upload (NG7).
- **DF5** DAG cap banner body changes from "The foreman decides whether it gets another round." (CL20) to say H or the foreman decides, since H can override (R3.1).
- **DF6** W4 DV10 and DV14 closed by R4.2 and R4.4.

## Risks

- **RK1** Live project updates need `client/stream.ts` (entry) to forward `event: project` frames (F4). With 34 B left this may pass the cap; R10.3 asks first.
- **RK2** Changing the board card's accessible name (R7.2) changes what screen readers say and may break e2e locators by name.
- **RK3** Raising placeholder contrast (R7.3) changes a design token's use on every select.
- **RK4** Linux font metrics: the R8 fix is verified only in the `ubuntu:24.04` container run.

## Open questions

1. [ ] **Q1 Human-only on the web (RL5, F3).** The UI listener makes every web session H, so the web has no non-human viewer to hide controls from. Proposed reading:
   - O1 (rec): web shows human-only controls to H, disabled when not writable; "test both" = (a) web e2e: the fake answers `human-only` 403 and the page shows the refusal and keeps state, per action; (b) server: existing Rust tests per action cited in the requirement-to-test table (`charter_human_only`, `ruling_actor_table`, `context_actor_table`, `ui_override_refusals`, `crates/pernix-rules/tests/pr.rs` `actor_table` for `revoke-merge`), no Rust change.
   - O2: also add a web-side actor model (e.g. read the session's actor) to hide controls. Needs a route or field that does not exist, so a Rust change (RL3).
2. [ ] **Q2 Settling charter conflicts (R1.5).** When conflicts exist, how does H settle them?
   - O1 (rec): the editor shows each conflicting version beside the current text; Save sends `resolves` = every conflict shown in that editor. One action, nothing lost (every version stays in history).
   - O2: per conflict, H ticks which ones this save settles; unticked stay shown.
