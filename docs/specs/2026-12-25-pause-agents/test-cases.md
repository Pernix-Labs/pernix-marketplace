---
status: approved
createdAt: 2026-12-25T09:58:13Z
updatedAt: 2026-12-25T10:01:59Z
approvedAt: 2026-12-25T10:02:47Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Pause agents per project, with a reason

**Spec ID:** 2026-12-25-pause-agents

Scope (foreman): QA cases only for what a person must look at, before the merge, on the built web app. Real Orca behaviour (design M1, M2, M3, restarts, agents obeying the manuals) is one post-release check by hand, not a QA case. Every behaviour a unit, vitest, Playwright or daemon integration test proves (design "Unit tests", "Integration tests": texts, refusals, actor matrix, watch lines, `seen` table, CLI forms, `--json`) stays in the tasks' tests, not here.

## Preconditions

### Screens (TC1-TC3)

- QA builds `web/dist`, serves it with the e2e fake server `web/e2e/fake`, drives it with headless Playwright, saves screenshots and looks at each one. No desktop browser.
- Every step captured four times: desktop 1440 px light, desktop 1440 px dark, phone 393 px light, phone 393 px dark. Clock `web/e2e/clock.ts` at 2026-12-25 14:10 local.
- Reference: `design/screens/pause/exports/*.png` (export numbers below) and `design/screens/pause/ux-notes.md`. Each difference from an export is named in the QA report.
- Fake `system.projects`: `alpha`, `beta`, `gamma`.
- Fake items:
  - `A1` Spec in `alpha`, open agent assignment (`liveness` working), flag `attention` `terminal-gone`, and an assignment pause older than the project pause.
  - `A2` Task in `alpha`, no assignment, `start_request` recorded (`waiting-foreman` `start-requested`).
  - `B1` Task in `beta`, open agent assignment. `G1` Task in `gamma`, open agent assignment.
- Fake board `pauses` and `restart` set per step through the fake server, page not reloaded between states unless a step says so. Pauses: `alpha` reason "Orca Restart" by human 14:00, `beta` no reason by foreman 14:05.
- Restart states (`Board.restart`), named in steps:
  - `S2`: two `working` entries for `alpha` (coordinator and worker of `A1`).
  - `S1`: one `working` entry for `alpha`.
  - `SW`: `A1` worker `waiting`.
  - `SU`: one `unseen` entry, `who: other`.
  - `SO`: `G1` agent `working`, `project` none.
  - `SS`: empty.

## Cases

### TC1 Pause and Resume dialogs

Covers: R1.1-R1.9, R5.1, R5.2, R6.7, R9.8

1. No pause. Board. Hover, then keyboard-focus, top bar Pause (phone: header button beside +).
2. Open Pause dialog. Open Projects list.
3. Click chip "Orca Restart", then type after it. Unchoose every project.
4. Cancel. Reopen. Confirm `alpha` only.
5. Pauses `alpha` and `beta`, state `S2` for `alpha`, `beta` stopped. Open Resume from the board banner.
6. Pauses `alpha`, `beta`, `gamma`, state `SS`. Top bar.

Expected: 1 matches exports 01, 08 (1024, 768, 393), name and tooltip as R1.1. 2 exports 04, 05 (phone: bottom sheet), counts and pre-chosen rows as R1.4, R1.5. 3 chip text in field, still editable; confirm disabled with none chosen. 4 dialog closes with no request on Cancel, one request on confirm. 5 export 13: `alpha` row disabled, not chosen, stopping helper; `beta` chosen, helper "Paused". 6 export 07, top bar `play` "Resume agents", its dialog lists the three, all chosen (export 06). Nothing clipped or overlapping in any capture.

### TC2 Banners through the restart states, busy Resume

Covers: R1.2, R6.2, R6.4-R6.8, R9.3-R9.7, R9.9

1. Pause `alpha` only. Board, then `A1` page. Walk states `S2`, `S1`, `SW`, `SU`, `SO`, `SS` in that order on each page, one capture per state.
2. Pauses `alpha` and `beta`. State `SS`. Board.
3. Pauses `alpha`, `beta`, `gamma`, every project has a `working` entry. Board, `A1` page.
4. As step 3. Keyboard: Tab to the top bar Resume, then to the banner Resume. Press Enter and Space on each. Hover each.
5. As step 3, `emulateMedia({ reducedMotion: "reduce" })`. Board.
6. As step 3, then state `SS` without reload.

Expected: 1 exports 09, 12, 15, 14, 10 for `S2`, `SW`, `SU`, `SO`, `SS`; `S1` n = 1 forms; each change without reload; item page shows the project banner (export 03) with its own status sentence; banner action icon-only at the right at every size, text wraps beside it. 2 one line per project, `beta` without reason, actor texts. 3 exports 09 and 11: banner and top bar Resume busy, ring in the button's text colour, visible against the disabled background in light and dark. 4 both reached by Tab, tooltip and name say why, Enter, Space and click do nothing, no dialog. 5 ring static, still differs from the `play` icon. 6 `play` icon and plain name back in banner and top bar, no reload.

### TC3 Item page shows one notice, other flags stay

Covers: R4.4, R6.1, R6.3, R6.4

1. No pause. Board: note `A1`, `A2` cards and the Needs you count. Open `A1` page.
2. Pause `alpha`, state `SS`. Board.
3. Open `A1` page, then `A2` page.

Expected: 1 `A1` shows its own "Paused" notice. 2 `A1` card keeps `attention` and its Paused flag carries the older time, `A2` card has Waiting on foreman and no Paused flag, Needs you count unchanged. 3 `A1`: project banner only, item's own "Paused" notice gone, never two. `A2`: project banner, header line of F9 under it.

## Post-release check (not a QA case)

Real Orca, real agents, by hand, on macOS, once the release that ships this item is installed. Not part of the QA run: the real Orca serves one pernixd (store lock, `crates/pernix-store/src/repo.rs:57`), so no scratch pernixd can run beside it. Checks design M1, M2, M3 and R2.2, R3.1-R3.5, R3.7, R3.8, R4.4, R5.3-R5.5, R9.1, R9.2, R9.4, R9.5 on the real Orca.

Setup:

- Real installed `pernix`, `pernixd`, real Orca (record `pernix --version`, `orca --version`). Every command under a hard timeout.
- Project A = pernix-e2e-sandbox. Record `git ls-remote origin refs/heads/pernix` and the push setting, then `pernix repo push pernix-e2e-sandbox off`. Test items only, created for the check, cancelled at the end:
  - `A1` Spec, coordinator started, one Orca worker running a chain of small steps (e.g. append one line to `notes.txt`, `git status`, reply, 20 times).
  - `A2` Task, Planned, no assignment.
- Project B: another project, only when no real work runs there. Test item `B1`, agent running a chain of small steps as above. No such project: skip M3, note it.
- Foreman terminal running. Web app in a desktop browser, reference exports as above.
- Nobody but the human quits or restarts the real Orca or the Mac. Steps marked **human only** are his.

M2, pause and safe sentence (`B1` idle):

1. Top bar Pause, chip "Orca Restart", confirm A only.
2. Watch board and `A1` page without reload. Hover the busy Resume.
3. Read `A1` coordinator, worker and foreman terminals.

Expected: 2 "still finishing" sentence, then "You can restart now." without reload; Resume busy until then, then `play`; `A1` Paused flag, `A2` none. 3 coordinator forwarded the line to its worker and started nothing; worker ended its turn after its current step, no half-written file; foreman ran nothing for A; no terminal closed.

M1, worker at a permission prompt (resume, then):

1. Tell `A1` worker to run a command that needs a permission answer. Leave the prompt open.
2. `orca worktree ps --json`: worker's agent row.
3. Pause A. Watch the board banner. Then answer the prompt.

Expected: 2 row has `agentWait` non-null or `programStatus.kind == "permission"`; record which. 3 "A worker on <A1 title> waits for an answer. A restart loses it.", no safe sentence; after the answer the sentence moves on without reload.

M3, other project still works (resume, `B1` working, then):

1. Pause A. Watch the board banner while `B1` works, then after its turn ends.

Expected: other-projects sentence with `B` count, Resume enabled; after `B1` idle, safe sentence.

Start request during pause, then resume (A paused, all stopped):

1. Start `A2` from the app.
2. Resume A from the top bar or banner. Read the terminals.

Expected: 1 `A2` Waiting on foreman under the project banner, not started. 2 coordinator forwards resume to its worker, both go on from where they stopped; foreman start sweep starts `A2`; no other agent started; banner gone without reload.

Restart (A paused with reason "Machine Restart", safe sentence shown), **human only**:

1. Quit and reopen Orca. Reload board.
2. Restart the Mac. Reopen Orca, reload board.
3. In `A1` coordinator terminal run `pernix item show <A1 id>`.
4. Resume A.

Expected: 1-2 banner, reason, actor, time and `A1` flag unchanged. 3 one stderr line naming the pause and reason, exit 0, coordinator starts nothing. 4 resume line reaches the coordinator, work goes on.

End: cancel test items, close test terminals, `git ls-remote origin refs/heads/pernix` unchanged, put the push setting back as recorded.

## Changelog

- 2026-12-25: first draft, post-release real-Orca and visual checks only (foreman scope).
- 2026-12-25: foreman change request: three headless QA cases on the e2e fake server (dialogs, banner states with busy Resume, one notice); real Orca checks moved to one post-release check in pernix-e2e-sandbox, Orca and Mac restart human only, test agents run small steps.
