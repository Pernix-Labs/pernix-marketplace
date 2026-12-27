---
status: approved
createdAt: 2026-12-26T20:47:37Z
updatedAt: 2026-12-26T20:48:50Z
approvedAt: 2026-12-26T20:48:50Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Required consultation of an expert

**Spec ID:** 2026-12-26-required-consult

## Preconditions

- Fakes and scratch dirs only: scratch `HOME` and data dir, loopback ephemeral ports. Never real `claude`, `orca`, installed pernixd, desktop or the human's browser. `CLAUDE_CONFIG_DIR` and every `ORCA_*` unset, except fake values rig E sets. No sleeps: wait on a visible state.
- Headless Playwright. Desktop 1440x900, phone 393x852, light unless a step says dark. Look at every capture.
- "As designed" = "Texts" of [design](./design.md), with doc and expert names of the step.

**Rig S (screens):** `web/dist` on e2e fake server `web/e2e/fake`, clock `web/e2e/clock.ts`. States set through its fixtures.

**Rig E (whole flow on real pernixd):** throwaway test file in a scratch worktree, never committed, on helpers of `crates/pernix-cli/tests/common`, claims and starts of `crates/pernix-cli/tests/role_start.rs`, fake expert terminal of `crates/pernix-cli/tests/expert_ask.rs`. Foreman, Coordinator and human (CLI without claim) run the built `pernix`. Daemon serves embedded `web/dist`, browser signs in with the link from `pernix open --no-browser`. Every output goes into the QA report.

**Data, rig E, fresh per case:** Spec `I`, Coordinator started, no doc uploaded. Project experts "PostgreSQL DBA", "Mongo DBA", "Cache expert".

## Cases

### TC1 Built screens match the pictures

Covers: R1.4, R1.5, R3.1-R3.4, R4.3

Rig S. Bring built screen to state, size and theme of P1-P6 in [pictures](./pictures/), compare side by side.

Expected: note, switch, tag and History line match in place, text, size and colour. Report names every difference. Agent names and logos may differ if it_e72ec900de is merged.

### TC2 Screens without a picture

Covers: R1.4, R3.1-R3.4

Rig S. Attach the captures to it_1398ec9ec3.

1. Design waits, two experts missing. Item page and approve dialog, desktop light and phone.
2. Assign dialog, desktop: turn Required on, part Design, then Whole item.
3. Assign dialog on a Task with QA declared no, desktop.
4. Phone: Assign dialog, then Change dialog of a required expert.

Expected: 1 one note, both names, as designed. The doc's approval flag stays on the page. Approve button reachable on phone. 2 switch off at first, stays on when part changes, help follows the part. 3 help for an item without docs. 4 switch and full help readable, Change opens with switch on, buttons reachable. Nowhere clipped or overlapping text.

### TC3 Person marks an expert, sees the note, approves anyway

Covers: R1.1, R1.2, R1.5-R1.7, R3.1-R3.9, R4.1-R4.4

Rig E, `I` open in the browser from step 1 on, no reload.

1. Browser: assign "PostgreSQL DBA" to Requirements with Required on. Assign "Mongo DBA" to Whole item, switch untouched.
2. Coordinator: upload and submit `requirements`. Foreman: `watch --drain`. Coordinator: `item show I`, then `--json`.
3. Coordinator asks "PostgreSQL DBA", its fake terminal closes without an answer.
4. Human by CLI: `expert change "Mongo DBA" --item I --required yes`, then `--part requirements`, `expert list --item I` and `--json`, then `--required no`.
5. Browser: open approve dialog, approve.
6. Coordinator asks "PostgreSQL DBA" again, it answers. Human renames it, then unassigns it. Reload, open History.

Expected:

- 1: tag on the first row only.
- 2: submit exits 0 and prints name and ask command. Watch line and both `item show` outputs name doc and expert. Note on the page, approval flag beside it.
- 3: same note, panel row says asked 1 time.
- 4: note gains "Mongo DBA", keeps it after the part change, then loses it. List shows part and mark of both experts.
- 5: same note in the dialog, no extra step. Doc approved, note gone.
- 6: History holds the assignment as required, mark set and cleared, and the approval without an answer from "PostgreSQL DBA", each with who and when. Rename, answer and unassign change nothing on that approval line.

### TC4 Foreman approves, then a new version waits

Covers: R3.1, R3.5, R3.6, R3.8, R3.10, R4.1-R4.5

Rig E, human sets Auto Approve of `I` to Requirements. "Mongo DBA" required on Whole item, "PostgreSQL DBA" required on Requirements. `I` open in the browser, no reload.

1. Coordinator uploads and submits `requirements`. Foreman approves with `--via auto-approve`. Look at History.
2. Coordinator uploads and submits a new version. Human requests changes in the browser. Coordinator uploads and submits the next version.
3. Foreman removes "PostgreSQL DBA" from the project.
4. Coordinator asks "Mongo DBA", it answers.
5. Human unassigns "PostgreSQL DBA" in the browser. Foreman: `watch --drain`, then approves. Look at History.

Expected:

- 1: submit names both experts, approval works as today, History line names both and the foreman. Note gone.
- 2: note back with both names after each submit, gone while changes are requested.
- 3: note still names both, panel row says removed.
- 4: note names only "PostgreSQL DBA".
- 5: note gone. Watch line of the last submit is today's, without a name. Second approval adds no "without an answer" line, the first one stays.

### TC5 Agents are told, only person and foreman set the mark

Covers: R1.3, R2.1-R2.3

Rig E, second Spec, not started. Start texts from the fake Orca.

1. Foreman by CLI: "PostgreSQL DBA" required on Design, "Mongo DBA" required on Whole item, "Cache expert" on Design without mark.
2. Start Coordinator, then with `pernix role start` product and architect.
3. Coordinator: `expert change "Cache expert"` with `--required yes`, `expert change "Mongo DBA"` with `--required no`.

Expected: 2 Coordinator and product get only the "Mongo DBA" line, as designed for whole item. Architect gets three lines: two required, "Cache expert" with today's words "Ask it when it can help." 3 both refused as for assigning today, `expert list --item` unchanged.

## Not covered by a case

- R1.8: `pernix-rules` tests. A line without the mark is the same line as before this version (design D1).
- Older pernixd on a synced computer: `pernix-store` integration test (design).
- Accessibility: axe spec (design).

## Changelog

- 2026-12-26: first draft.
