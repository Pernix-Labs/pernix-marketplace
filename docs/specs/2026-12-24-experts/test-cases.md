---
status: approved
createdAt: 2026-12-25T06:58:59Z
updatedAt: 2026-12-25T09:48:31Z
approvedAt: 2026-12-25T09:48:31Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Expert agents that other agents can consult

**Spec ID:** 2026-12-24-experts

Scope: QA cases only for what a person must look at, plus one post-release check by hand on the real Orca. Foreman rule: every behaviour a unit or integration test can prove stays in the tasks' tests (design: Unit tests, Integration tests, Web e2e), not here. That covers CLI `add`/`edit`/`rm`/`list`/`show`/`log`/`verify`, D18 refusals, guards (D8, D9), turn rule, follow-up replay, stop and close by fake Orca, files changed, restart persistence, `WaitingHuman` `ExpertWaiting` raise and clear, axe runs.

## Preconditions

### Screens (TC1-TC4)

- QA builds `web/dist`, serves it with the e2e fake server `web/e2e/fake`, drives it with headless Playwright, saves screenshots and looks at each one. No desktop browser.
- Each step is captured three times: desktop 1440 px light, desktop 1440 px dark, phone 393 px light. Clock `web/e2e/clock.ts` at 2026-12-25 14:10 local.
- Fake project events: `expert-added` "PostgreSQL DBA" by foreman with reason "design needs a DBA" and persona, `expert-edited` by human, `expert-removed`.
- Fake item `it_x`, sessions of expert "PostgreSQL DBA":
  - S-a: asker Architect (Opus), turns answered 14:02 and 14:07, turn 2 `changed_while_working:["a.txt"]`, `cut:true`.
  - S-b: asker Coordinator, 1 turn `failed: closed` at 13:40.
  - S-c: asker Architect, open turn, `live: answering`, `terminal` on this computer.
  - S-d: asker Architect, open turn, `live: waiting`, `terminal` on this computer. Item flag `waiting-human` reason `expert-waiting` S-d.
- Fake item `it_y`, no sessions.

## Cases

### TC1 Project History shows expert changes

Covers: R2.4, R3.1, R11.3, R11.4

1. Open Project page, History card.
2. Open the persona details of the added line.

Expected: 1 three lines "Added expert PostgreSQL DBA", "Changed expert PostgreSQL DBA", "Removed expert PostgreSQL DBA", each with actor and time, foreman line shows its reason. 2 persona text readable. Lines match the History card's other lines in all three captures.

### TC2 Expert chats list and a finished chat

Covers: R8.1, R8.2, R11.3, R11.4, R14.1, R14.2

1. Open `it_x`. Hover, then keyboard-focus, the S-a row.
2. Click S-a on its question text, close, click S-a on blank row space (phone: tap).
3. Click Copy id.
4. Close by X, by Escape, by click outside.
5. Open S-b.
6. Open `it_y`.

Expected: 1 "Expert chats", four rows, texts of Appendix B screen 5 (no ids, first question one line cut with …, chevron), S-b "No answer", S-c "Answering…", S-d "Waiting for you", app's hover and focus look. 2 both clicks open the dialog, sheet on phone, no second panel below the list. Dialog: title only, no Close button, both turns with headers and times, Pernix line under turn 2 only (files changed, answer cut), no footer, no tool calls. 3 "Copied". 4 each closes, focus back on the row. 5 muted "No answer: the expert stopped without reporting back." 6 empty-state text. Nothing clipped or overlapping in any capture.

### TC3 Open chat: answering, waiting, stop

Covers: R6.10, R9.5, R11.3, R14.2

1. Open S-d.
2. Open S-c. Click Stop.
3. Fake streams S-c `ended` `failed: stopped` by human.
4. S-c variant with `terminal` on another computer. Open it.

Expected: 1 "Waiting for you in its terminal." under the expert, footer Open terminal and Stop. 2 "Answering…", then "Stopping…". 3 muted "No answer: stopped by You at 14:10.", footer gone, row ends "No answer". 4 Stop shown, no Open terminal.

### TC4 Waiting expert reaches the person outside the item

Covers: R9.5, R11.3, R11.4

1. Open Needs you.
2. Open the board.
3. Open `it_x` with the consultations request held, then release it.
4. Fake streams S-d `ended` answered and the flag cleared.

Expected: 1 group "An expert waits for you" with its note, entry opens `it_x`. 2 `it_x` card chip "Waiting on you". 3 notice "An expert waits for you in its terminal.", then "PostgreSQL DBA waits for you in its terminal." 4 entry, chip and notice gone without reload.

## Post-release check (not a QA case)

Real Orca and real `claude` on haiku, by hand, on macOS, once the release that ships this item is installed. Not part of the QA run of this item: a scratch pernixd on the real Orca cannot open a repo the real pernixd holds (store lock, `crates/pernix-store/src/repo.rs:57`), and pernixd reads Orca's repo list over the socket (`crates/pernix-orca/src/route.rs:87`), so a PATH shim on `orca` cannot hand it a scratch clone. Checks R6.1, R6.2, R6.3, R6.9, R6.10, R9.5, R14.2, R15.2.

Setup:

- Real installed `pernix` and `pernixd`, real Orca, real `claude` (record `pernix --version`, `orca --version`, `claude --version`). Orca permission choice `Ask`. Every command under `nice -n 15` and a hard timeout. No change to `~/.claude` or any login.
- Repo pernix-e2e-sandbox (Orca repo `cf6d9b8b-b8bc-4cee-830d-c781d6d84a79`). Record `git ls-remote origin refs/heads/pernix` and the current push setting. `pernix repo push pernix-e2e-sandbox off`. Its local `pernix` branch takes the check's item: test repo only.
- A Task item `it_s` in the sandbox, created for the check. Asker `A` = a plain Orca terminal in a sandbox worktree made through Orca. If claude shows a trust prompt in any step: stop, report, answer nothing.
- Foreman `F`: `pernix expert add Files --about "Files in this repo." --persona "Answer about the files in this folder." --model haiku --effort low`.

1. Note the Orca tab the human has active. `A`: `pernix expert ask Files --item it_s "Read README.md and give its first line."`.
2. `A`: `pernix expert ask Files --item it_s --session cs_<id> "Which file did I ask about?"`.
3. `A`: `ask … --session cs_<id> --wait 0 "Run touch x.txt with your Bash tool, then reply DONE."`. Answer nothing in the terminal. Open Needs you in the web app, then the chat's dialog. Do not click Open terminal.
4. `A`: `pernix expert stop cs_<id>`. `orca terminal list`. Open the dialog again.
5. `A`, in a shell killed with Ctrl-C right after the send: `ask Files --item it_s "Read README.md, then reply with its first line."`. Wait for pernixd's tick. `pernix expert wait cs_<id> --turn 1`. Open the chat's dialog.
6. `orca terminal list`, `pgrep -f cs_`. `git ls-remote origin refs/heads/pernix`. Put the push setting back as recorded.

Expected: 1 tab "Expert Files" opens in the asker's worktree without taking focus: the create call is `terminal create --worktree id:<W> --title "Expert Files" --command … --json` with no focus flag, and the human's active Orca tab and window stay as noted. A switch to the expert's tab is a defect. Exit 0, `kind:"advice"`, answer = first line of `README.md`. 2 no new tab, answer names `README.md`, `turn:2`. 3 exit `waiting`, permission question visible in the expert's tab, Needs you entry present, dialog shows "Waiting for you in its terminal." with Open terminal and Stop. 4 tab gone, no `x.txt`, dialog shows the stopped line. 5 answer saved without the asker, shown by `wait` and in the dialog. 6 no expert terminal or process left, remote `pernix` sha unchanged.

## Changelog

- 2026-12-25: rewritten to the foreman rule (few cases, only what a person must see plus one real run): 16 cases to 5. CLI, guards, turn, stop, close, files-changed and restart cases moved to the tasks' unit and integration tests.
- 2026-12-25: foreman on TC5: real run moved out of the QA run into a post-release check in pernix-e2e-sandbox with push off (scratch pernixd blocked by store lock, socket read defeats an orca shim), no Open terminal click, expert tab must not take focus, haiku low, four questions.
