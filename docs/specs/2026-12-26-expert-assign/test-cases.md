---
status: approved
createdAt: 2026-12-26T05:51:11Z
updatedAt: 2026-12-26T05:51:11Z
approvedAt: 2026-12-26T05:52:10Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Assign experts to an item, with suggestions

**Spec ID:** 2026-12-26-expert-assign

Scope: what a person, foreman or starting agent sees, on built code with fakes. Left to unit and integration tests (design), not here: fold of two computers after a sync (R1.10), undecodable line skipped, full everyday word list, parts of every item type, axe runs.

**[LOOKUP]** = needs it_987ccdc321 merged and last task of this item built: TC8 and TC9 steps 4-6. All others use project experts and can run before.

## Preconditions

- Fakes and scratch dirs only. Never real `claude`, `orca`, or installed pernixd. `HOME` scratch. `CLAUDE_CONFIG_DIR` and every `ORCA_*` unset, except the fake values rig C sets. No sleeps: wait on a visible state.
- Headless Playwright. Formats: desktop 1440x900 light, same dark, phone 393x852 light. "All formats" = these three. Look at every capture.
- Texts "as approved" = [experts design](../2026-12-24-experts/design.md) Appendix B screens 3, 4, list, start line "Not required", plus "Texts" of [design](./design.md).
- **Attach** = runner attaches the picture to it_6ecb454421 (`pernix item attach`), in all formats, under the name given.

**Rig S (screens):** `web/dist` on e2e fake server `web/e2e/fake`, clock `web/e2e/clock.ts` as in the pictures. Item `it_c4a7000001` with its Expert chats. Answers the fake doesn't offer: Playwright route.

**Rig D (web and CLI on real pernixd):** `web_host` example (`crates/pernix-daemon/examples/web_host.rs`), fresh per case, ends itself after 15 min. Sign in with built `pernix --data-dir <data> open --no-browser`. `pernix` = built CLI with that `--data-dir`, counts as human. `F/claude` first on pernixd's `PATH`: script that answers `auth status --json` from file `auth`, default signed in. `<P>` = its project.

**Rig C (claims, starts, restart):** throwaway test file in a scratch worktree, never committed, on helpers of `crates/pernix-cli/tests/common` and rig of `crates/pernix-cli/tests/role_start.rs`: foreman, Coordinator and worker claims, fake Orca that logs the start text. Prints every output into the QA report.

**Data, rigs D and C:**

- Experts in `<P>`: "PostgreSQL DBA" (about "Indexes and query plans."), "Mongo DBA" (about "MongoDB document models."), "Cache expert" (about "What to cache and for how long.").
- Spec `I`: title "Speed up the board cache", description "Move the history to MongoDB with the team."

## Cases

### TC1 Built screens match approved pictures

Covers: R3.1-R3.4, R3.9

Rig S. Bring built screen to state and format of each of the 24 pictures in [pictures](./pictures/), compare side by side.

| Pictures | State |
| --- | --- |
| `page-*` | Whole item page |
| `panel-assigned-*`, `panel-suggested-*`, `panel-empty-*` | Panel |
| `panel-removed-*`, `panel-elsewhere-*` | Row states, answered by the fake |
| `dialog-assign-*` | Opened from a suggested row |
| `dialog-change-*` | Change on "PostgreSQL DBA" |

Expected: layout, texts, order, sizes, colours match. Report names every difference. Only allowed one: `panel-empty-*` shows "Assigned 0", build shows "Assigned" without a number (foreman, msg_1c3212cec606). Nothing clipped or overlapping.

### TC2 States without an approved picture

Covers: R1.8, R3.6, R3.8-R3.10

Rig S, all formats. **Attach** steps 1-4.

1. Experts read fails. Open item. `qa-load-error-*`. Let it work again, Retry.
2. Assign dialog, pick expert and a part, server refuses with "expert removed". Assign. `qa-save-refused-*`. Pick another expert, Assign.
3. Done item with one assigned expert and one that matches its title. `qa-closed-item-*`.
4. No expert in project or on this computer. `qa-no-experts-yet-*`. Click the link.
5. Every expert assigned. Hover and keyboard-focus "Assign an expert".
6. Server down, then read-only item: hover and keyboard-focus every button of the panel.

Expected: 1 "Can't load the experts." with Retry, then rows. 2 refusal text in the dialog, expert and part as picked, second try saves. 3 row without buttons, no "Suggested", no "Assign an expert". 4 text of this design, no "Assign an expert", link opens Settings. 5 disabled with this design's reason. 6 all disabled, app's existing reason shown. Every picture: readable, nothing clipped or overlapping.

### TC3 Assign, change and unassign in the web app

Covers: R1.1-R1.5, R1.9, R3.3-R3.6, R3.9, R4.4, R4.5

Rig D, item `I`. Desktop, repeat steps 1-3 on phone with a fresh rig.

1. Open `I`. "Assign an expert": open both lists. Pick "PostgreSQL DBA", Design. Assign.
2. "Mongo DBA" under Suggested: Assign. Look at both fields. Assign. Open "Assign an expert" again, open Expert list, Cancel.
3. "PostgreSQL DBA": Change, only part to Whole item, Save. Change, only expert to "Cache expert", Save.
4. "Mongo DBA": Unassign.
5. Open History.

Expected: 1 Expert list holds three names, Part list the five parts, new row "Design · Architect", "Not asked yet". 2 expert and Whole item filled in, nothing assigned before Assign. "Mongo DBA" moves from Suggested to Assigned, is not in the Expert list any more. 3 first only part changes, then only expert. One row throughout, "Cache expert" gone from Suggested. 4 row gone, "Mongo DBA" back under Suggested. 5 five lines with approved wording, each with who and when.

### TC4 Suggestions follow the item

Covers: R3.5-R3.7, R4.1-R4.3, R4.5

Rig D, item `I` open in the browser the whole time. No reload.

1. Read Suggested.
2. By CLI: `expert add "Office helper" --project <P>` with about "Works with the team and for the board.", then `expert edit "Office helper"` to about "Works with you and for you."
3. By CLI: title to "Speed up the board", description to "Move the history."
4. By CLI: description to "Caching and MongoDBs."

Expected: 1 "Cache expert" with "The title mentions cache.", "Mongo DBA" with "The description mentions MongoDB.", not "PostgreSQL DBA". 2 "Office helper" appears with reason "The title mentions board.", then goes: "with", "for" never count. 3 no Suggested group. 4 still none. Nothing gets assigned in any step.

### TC5 CLI has the same choices as the web app

Covers: R1.1-R1.5, R1.7, R3.7, R4.4, R6.1, R6.2, R6.4, R6.5

Rig D, item `I` open in the browser. No reload.

1. `pernix expert assign "PostgreSQL DBA" --item I --part design`. `pernix expert assign "Mongo DBA" --item I`.
2. `pernix expert list --item I`, then `--json`. `pernix expert list --project <P>`.
3. `pernix expert change "Mongo DBA" --item I --to "Cache expert" --part tasks`. `pernix expert unassign "PostgreSQL DBA" --item I`.
4. Refusals: assign "Cache expert" again, assign "Nobody", unassign "PostgreSQL DBA" again, `change "Cache expert"` with neither `--to` nor `--part`.
5. Task with QA declared no, and a Spike: `assign "Cache expert"` with `--part design`, then without `--part`. Open "Assign an expert" on both, look at Part list.

Expected: 1, 3 approved done line, open panel follows each command. 2 "Assigned:" with parts, "Others:" with "Cache expert (suggested: the title mentions cache)", no wording that tells to ask it. JSON: `assignment` with part, by, at, state, and `suggested` with word and in. Without `--item`: as today, no groups. 4 each refused with its own reason, exit not 0, nothing changed. 5 `--part design` refused, then Whole item works. Part list: Whole item only.

### TC6 Who may assign, closed item, restart, older pernixd

Covers: R1.6, R1.8-R1.10

Rig C, item `I`.

1. Foreman: `assign`, `change`, `unassign`, then `assign "PostgreSQL DBA" --part design` again.
2. Coordinator of `I`, then a worker: the three commands each.
3. Foreman assigns on a second item, then abandons it. All three commands there. `expert list --item` of it.
4. Restart pernixd. `expert list --item I --json`, `item show I --json`.
5. Rig C at commit `3ce28a9ed` (before this item): stop its pernixd, put `experts.jsonl` of `I` into the folder of an item there, start. `item show`, edit its title, `item show`.

Expected: 1 works, History names the foreman. 2 all six refused, text sends to the foreman, nothing changed. 3 refused as closed, row still listed. 4 same as before the restart. 5 item reads and edits as normal, not corrupt, `experts.jsonl` still there byte for byte.

### TC7 Start prompts name the right experts

Covers: R2.1, R2.2, R5.1-R5.6

Rig C, Spec `I`, start text read from the fake Orca log.

1. No expert assigned: start Coordinator, then `pernix role start` for qa. Keep both texts. Compare with the same starts at commit `3ce28a9ed`.
2. Fresh rig. Assign "PostgreSQL DBA" to Design, "Mongo DBA" to Whole item. Start Coordinator, then product, architect, qa, teamlead with a brief that names no expert.
3. Rename "PostgreSQL DBA" to "Postgres expert" and change its about line. Remove "Mongo DBA" from the project. Start architect again. `expert list --item I`.
4. Read what Orca got after the start for the agents of step 2.

Expected: 1 same text apart from ids and paths. 2 Coordinator: only "Mongo DBA" line, whole item wording, then pass-on line. Architect: both lines. Product, qa, teamlead: only "Mongo DBA". Each line as approved: name, about, `pernix expert ask` with id of `I`. Brief text complete in every start. 3 new name and new about, no "Mongo DBA", list shows it as removed. 4 nothing sent about the changes.

### TC8 [LOOKUP] Global expert on an item

Covers: R1.11, R3.10, R4.1, R5.1, R6.1

Needs it_987ccdc321. Rig D, step 4 rig C. Add global experts "Release helper" (about "Release notes and board text.") and "Cache expert" (same name as the project's).

1. Open `I`. Read Suggested. "Assign an expert", open Expert list.
2. Assign "Release helper" in the web app, Unassign, assign it by CLI.
3. Assign "Cache expert" by CLI. `expert list --item I --json`.
4. "Release helper" on Whole item: start architect.
5. Remove every project expert. Open a new item.

Expected: 1 "Release helper" suggested by "board". List holds each name once, project ones first. 2 works both ways, same row. 3 assigned one is the project's (`id`). 4 its line is there. 5 no "No experts yet", global ones on offer.

### TC9 Assigned expert that can't help any more

Covers: R2.2-R2.6, R3.4, R6.3, R6.5

Steps 1-3 rig D, project experts only, can run early. Steps 4-6 **[LOOKUP]**, need it_987ccdc321.

1. Assign "PostgreSQL DBA" to Design and "Mongo DBA" to Whole item. `auth` signed out. Open `I`, then `expert list --item I`. Back to signed in, hide the tab, show it again.
2. Remove "Mongo DBA" from the project. Look at row, `expert list --item I`, same with `--json`.
3. Add "Mongo DBA" again. Look at panel. Assign it. `unassign "Mongo DBA"` by CLI, look at the rows. Unassign the last "Mongo DBA" row in the web app.
4. **[LOOKUP]** Assign global "Release helper", then remove it from this computer. Look at row, list, `--json`.
5. **[LOOKUP]** Rig C: stop pernixd, add an `assigned` line for a global expert with an id this computer's `settings.json` never had, computer `mac-7f3a`, never asked on this item. Start. List, `--json`. Start architect. `change` its part, then `unassign`.
6. **[LOOKUP]** Rig C: like step 5, but the id is in this computer's global history as live, computer name in the line is an old one.

Expected: 1 both rows "Can't run" with the reason Settings gives, Change and Unassign there, CLI says it too, mark gone after. 2 "Removed from the project", only Unassign, in text and `state` too. 3 old row stays removed, new expert suggested. After Assign two rows, CLI takes the live one, web app drops the old one. 4 "Removed from this computer", only Unassign. 5 "only on mac-7f3a" in text, `state` and `computer` in JSON, no line in the start text, change and unassign work. 6 normal row, no "only on".

### TC10 Panel follows Expert chats

Covers: R1.5, R3.3, R3.7

Rig S, item open, no reload.

1. "Mongo DBA" assigned, "Not asked yet". Fake streams a first chat of it by Architect, then a second question by Coordinator.
2. Unassign it.

Expected: 1 count, last asker and time follow both times, wording as approved. 2 row gone, both questions still under Expert chats.

## Not covered by a case

- R4.6: nothing to see. Code review: suggestion is computed on read, no stored line, no model call.

## Changelog

- 2026-12-26: first draft.
