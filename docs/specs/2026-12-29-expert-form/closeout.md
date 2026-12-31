# Closeout

## Build and size lines

Build on the branch before the merge of main with #313. #313 is open (head `452902cf9`), not in main. The foreman's word on both numbers (msg_e28ff56ff2a7) came before commit `ab8fab0e4`, which recorded them.

| Part | Line on main (B gzip) | Recorded line here (B gzip) | Built at `1c30e3fe1` (B gzip) | Built minus recorded |
| --- | --- | --- | --- | --- |
| `src/system/Experts.tsx` | 31463 | 35434 | 35477 | +43 |
| `src/system/ExpertForm.tsx` | 40055 | 47516 | 47640 | +124 |
| entry | 60210 | 60210 | 60216 | +6 |
| `src/item/Experts.tsx` | 2661 | 2661 | 3302 | +641 |

Built sizes are from `pnpm run build` at `1c30e3fe1` (exit 0). Each is inside the slack of 1024 of its recorded line. No line changed in this rework. The final build after the merge of main with #313 is the coordinator's step before the PR.

## Built-screen pictures

The pictures of the built screens are not in the repo or this diff. The coordinator keeps them. The foreman approved them in msg_1c856b51b361 (after msg_ace39c54c2a2). Not verified here: this rework did not open the set.

## Details added after design approval (foreman, 2026-12-29)

### Save results (task 6)

The texts come from the code, never from the server's words. Source: `web/src/system/Place.tsx` (`saveRefused`, `savedText`, `removedText`). "Line" is shown under the form. "Toast" is shown after the form closes.

| Result | Text | Shown as |
| --- | --- | --- |
| All projects done | "Saved for <projects>." Without a project list: "Saved." | Toast |
| Saved project hidden by the list | "The list shows only <name>." added to the toast (`Experts.tsx:361`) | Toast |
| `later` only | "Saved, but not everywhere." Then per project: "<project> gets the change later: <reason>." | Toast, form closes |
| `failed` or `editSaved: false` | "Saved only in part." Then "The edit was not saved." when the edit is not saved. Then per project: "<project> was not changed: <reason>." | Line, form stays open |
| `nothing-saved` | "Not saved." Then the reasons grouped by text. | Line, form stays open |
| `name-taken` | "<names> already has an expert with this name." Text has no name or id of the other expert. | Line at Name, input stays |
| `not-writable` | "Not saved: <project> can't be changed now, <reason>." | Line, input stays |
| `no-project`, `not-in-project` | Texts of the design. | Line, input stays |
| `idempotency-conflict` | "Not saved. This expert was changed somewhere else. Close the form and open it again." | Line, form stays open |

Save again rules. Source: task 6 step 5 of `docs/specs/2026-12-29-expert-form/tasks.md` and the "Save again" table of design D28, from the foreman (msg_9133290f78c7, msg_c3b832b52f2c). Every rule below is in those sources.

- "Changed" means any field, tick or git choice since that save.
- Nothing changed: same request, same key. A create stays a create, never an edit with its key.
- Changed after a partial create: the form goes on as an edit of `ExpertSaved.expert`, with a new key. Projects that are `done` count as saved, so the failed ones are added now. Title may stay until the save is complete.
- Changed after a partial edit: new key, changes compared with what is `done`.
- Changed after `nothing-saved`: same kind of request, new key.
- No answer: nothing changed means same request and same key. Something changed means the old request is repeated once with its key, then the change follows with a new key. The repeat names each field of the lost try with its value in the form now (FR3). Fields stay locked until the repeat has an answer. A second missing answer is an error, and nothing more is sent.

### Removal with a reason (task 5, foreman msg_2a3c78abb625)

Not in the design "Texts". Source: `removedText` in `web/src/system/Place.tsx`.

- `done` with a reason: "Removed from <project> on this computer. <Reason>. If the expert is in git there, it comes back."
- Example: "Removed from alpha on this computer. Its repo isn't open on this computer. If the expert is in git there, it comes back."
- `failed` or `later`: "<project> was not changed[: <reason>]." Same text as the "Saved in part" row of the design "Texts".
- Not complete without a reason: "Removed only in part. Try again." Not in the design "Texts". Approved by the task 5 verifier (ctx_405c30209f36, APPROVE) and the coordinator, and the foreman approved the built removal pictures (msg_ace39c54c2a2, msg_1c856b51b361).

## Scope addition (foreman): FR1 to FR5

- FR1: a field is sent only when it differs from the newest text (`ExpertEverywhere`, by id). Agent, model and effort go as one unit. A copy that is behind sends only the effort when only the effort changed. Built in task 6, e2e test "only the effort changed while a copy is behind" (`web/e2e/experts.spec.ts`). This closes point 1 of the closeout of it_4d170cf0e7.
- FR2: the web app has no "Copy to project" anymore. `pernix expert copy` is hidden. It takes any arguments, sends nothing, prints the message to stderr and exits with the refusal code. Built in tasks 3 and 5 (the `Copy(ExpertCopy)` entry of the `Expert` enum in `crates/pernix-cli/src/cli.rs`, and `copy_gone` in `crates/pernix-cli/src/expert.rs`). This closes point 2 of the closeout of it_4d170cf0e7: an old text can no longer go into the repo of the target project through a copy.
- FR3: a field put back by the person or by Undo after a lost answer is sent with the repeat (task 6, step 5). Covered by the row "no answer, field and tick put back, list shows the stored try: both are still sent" of the "Save again" table test (`web/e2e/experts.spec.ts`).
- FR4: the text of `GIT_OFF_NAME` is part of `GIT_HELP` for `--git` in `expert add` and `expert edit`. It names the computer of a repo that is off: "The repo of <project> now names it: <computer>." Built in task 3 (`crates/pernix-cli/src/expert.rs:1279`). This closes the waiver of TC1 of it_4d170cf0e7.
- FR5: done in one place only, `no_machine` in `crates/pernix-engine/src/expert_save.rs:1112`. The whole text: "repo <label> (<id>) has no valid name for this computer (git setting pernix.machine). Set one with: pernix repo login <id> --login <login> --machine <name>". The repo is named by its label and its id, and the id is the one `pernix repo login` takes. Left as they are, on the foreman's word (one place): the other repo-id texts in `crates/pernix-engine/src/core.rs:328`, `crates/pernix-cli/src/run.rs:750` and `crates/pernix-cli/src/out.rs:632`. When the repo has no name, the label reads as the id.

## Points of it_4d170cf0e7 for the web form

Source: `docs/specs/2026-12-29-expert-projects/closeout.md`, section "For it_56b7d99f8d: the web form". That section says "Change no code for them". This form changes both points, as FR1 and FR2 above say. Both are solved:

1. Quoted: "Only the effort is changed in the web form of a copy that is behind. Agent, model and effort go as one unit, so the old model that the form showed goes to every project." Solved by FR1: a field is sent only when it differs from the newest text, and agent, model and effort go as one unit. Test: "only the effort changed while a copy is behind" in `web/e2e/experts.spec.ts`.
2. Quoted: "'Copy to project' in the web app makes a new expert from the row that is shown, with git on. When that copy is behind, its old text goes into the repo of the target project." Solved by FR2: the web app has no "Copy to project", and `pernix expert copy` is hidden and sends nothing.

## Still open from it_4d170cf0e7

Not solved here, see the closeout of it_4d170cf0e7: L3, L15, P2.

## Other differences from the design

| Difference | Approved by |
| --- | --- |
| The list is sorted by name, ignoring case, in the page. The API sorts by the time an expert was added (`crates/pernix-engine/src/expert_all.rs`, `experts_all`) | Foreman msg_ace39c54c2a2; coordinator msg_59d3a39646d7; verifiers of tasks 5 and 6 |
| Removal done with a reason: "Removed from <project> on this computer. <Reason>. If the expert is in git there, it comes back." | Foreman msg_2a3c78abb625 (task 5) |
| Removal not complete: "Removed only in part. Try again." | Task 5 verifier (ctx_405c30209f36); coordinator; foreman msg_ace39c54c2a2, msg_1c856b51b361 (pictures) |
| Removal, project not changed: "<project> was not changed: <reason>." Reuses the "Saved in part" row of the design "Texts" | Foreman msg_c3b832b52f2c (D28) |
| Light border colours are the values of the approved pictures | Human, approved pictures |
| AI help in Default agents says "Fills in the form for a new expert and changes experts." | Foreman msg_ace39c54c2a2 |
| `Checkbox.tsx` label type and `TextField.tsx` `key=box` changed outside the Files lines | Coordinator |
| `expert copy` form row kept as `local()` for clap parity (`crates/pernix-cli/tests/parity.rs:262`) | Coordinator |
| "Too long for Claude (over 100 KiB). Edit by hand." text (task 1) | Foreman |
| `--ai-blue` and `--ai-pink` stay only in `web/src/ui/tokens.css`, not in `design/build/core.py` (D26 names them) | Foreman msg_3a00705fba41: approved, the values are those of the approved pictures and the drift test passes. Earlier: task 7 verifier (ctx_f75fbdb4550a, msg_09d2820b9b38), coordinator |
| An error of a form field goes when that field changes. An error at Applies to goes when a tick or a git choice changes. Design "Error handling" is silent (H1) | Foreman msg_1c856b51b361 |

## Red results of the new tests (foreman H1, H2)

Each test ran once in a scratch copy, desktop project, against the code before its fix.

| Test in `web/e2e/experts.spec.ts` | Code | Failing line | Message |
| --- | --- | --- | --- |
| "the list is sorted by name without case, also narrowed and after a save" | `ab8fab0e4`, before `73c572cbc` | 168, `expect(names).toHaveText(["Cache expert", ...rest, "Release Notes"])` | `expect(locator).toHaveText(expected) failed`. Received: PostgreSQL DBA, Release Notes, mongo DBA, Cache expert, Ops Runbook |
| "a removal that could not read a repo is an info toast with the reason" | `ab8fab0e4`, before `73c572cbc` | 126, `expect(row(page, "Release Notes")).toHaveCount(0)` | `expect(locator).toHaveCount(expected) failed`. Expected: 0, Received: 1 |
| "the project error goes with a tick and with Select all" (H1) | `04aac25a1`, before the H1 fix | 490, `expect(error).toHaveCount(0)` after the tick | `expect(locator).toHaveCount(expected) failed`. Expected: 0, Received: 1 |
| "a taken name and a project that can't be written keep the input", lines added for H1 | `04aac25a1`, before the H1 fix | 651, `expect(name).not.toHaveAttribute("aria-invalid")` | `expect(locator).not.toHaveAttribute() failed`. Received: have attribute |

The removal check is red because of the old fake server (`web/e2e/fake/server.ts`), which kept a removed expert in its list. With the old app code and the fake server of `73c572cbc` it passes: the app had no defect there. The sort test is red with both fake servers.

H1: no field error of the form went away on a change before. Now an error at Applies to goes when a tick or a git choice changes, and an error at a field goes when that field changes. Agent, model and effort count as one field. Errors of the whole form stay until the next save.

Sizes with H1: `Experts.tsx` 35477 (+43), `ExpertForm.tsx` 47640 (+124), inside the slack of 1024, no line changed.

## Code review round 1 of PR #314

Both tests ran once, desktop project, against `ExpertForm.tsx` of `7f6c487d9`.

| Test in `web/e2e/experts.spec.ts` | Finding | Failing check |
| --- | --- | --- |
| "Save with only a request for AI asks as Cancel does" | BUG-1 | "Discard changes?" is not found after Save |
| "Undo after a save in part unticks and puts back git choices saved after the run" | BUG-2 | after Undo, gamma stays ticked and "Commit to git for alpha" stays ticked |

Undo puts back every tick and git choice that a save after the run sent. A project the person did not touch and that changed elsewhere keeps following the newest state (design D3, D6).

## QA run 1 of PR #314

Head `9771146ef`. Rulings: foreman msg_c95f769cd594.

- TC1: the differences D1 to D7 of the QA report are accepted: sizes and gaps of Pernix's shared controls, and D7 is the focus ring of the drawing that a tap does not show. Touch areas are confirmed at 44 px (R8.9).
- TC5, known point: after a restart with a closed repo Pernix does not know that the expert is there. The row is off and locked.
- TC11, exception to design D14: OpenCode takes own model names, so a missing list does not limit it (R7.3). The Model field says itself that it is empty, and there is no line at Agent.
- TC7, fixed: a project that turns git off or loses the expert, and answers `done` with a reason, counts as the one the others wait for.
- TC12, fixed: after "Select all" by keyboard the focus stays on the button.

Both checks ran once against the code of `9771146ef`.

| Test | Finding | Failing check |
| --- | --- | --- |
| "a git off or removal that is done with a reason is what the others wait for" (`web/src/system/Place.test.ts`) | TC7 | Received "alpha was not changed: Pernix can't change it now." in place of "alpha waits until git is off in gamma." |
| "Select all ticks what can be ticked, and a global expert moves only by a tick" (`web/e2e/experts.spec.ts`), lines added | TC12 | Shift+Tab after Enter on "Select all": "About Commit to git" is not focused |

## Known gaps

- Save with real changes and a request in "What should change?" that was never sent saves the changes and closes the form. The request is dropped without a question. Foreman: not in PR #314.
- No e2e test for Undo after a save without an answer.
- No real screen reader was tried.
- `no-new-global` has no web text. The form never creates a global expert since H3 (no All projects choice), so the refusal is not reachable from the form (`web/src/system/Place.tsx`, `saveRefused`, default case returns null). Coordinator answer.
- The closeout of it_4d170cf0e7 is `docs/specs/2026-12-29-expert-projects/closeout.md`. The item's closeout text is not in `pernix item show it_4d170cf0e7 --json`, which has no match for its "For it_56b7d99f8d" section. Its two web points are quoted from that file (see "Points of it_4d170cf0e7"). The FR4 waiver rests on the task text.

## Commands of the list and form (R10.1)

Checked in the merged CLI source (`crates/pernix-cli/src/cli.rs`, enum `Expert`): `list`, `add`, `edit`, `draft`, `rm`. Each action on an expert has its command:

- List: chips, Edit, Remove, New expert (`list`, `edit`, `rm`, `add`).
- Form: Save and Create expert (`add`, `edit`), Fill in and Change with AI (`draft`), Remove (`rm`). Projects: Select all is repeated `--add-project`. A tick is `--add-project` when ticked and `--rm-project` when unticked (`edit` only). Commit to git is `--git`.

Page actions with no command: Retry of the list (R1.6), Stop (R6.1) and Undo (R10.2) of the AI bar. They act on the page and store nothing.

`copy` is hidden (the `Copy(ExpertCopy)` entry of the `Expert` enum, `crates/pernix-cli/src/cli.rs`). Nothing is missing.
