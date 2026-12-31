# Closeout

## Build and size lines

Final build on the branch before the merge of main with #313. The foreman approved both numbers (msg_2311594043c9).

| Part | Old (B gzip) | New (B gzip) | Change |
| --- | --- | --- | --- |
| `src/system/Experts.tsx` | 31463 | 35434 | +3971 |
| `src/system/ExpertForm.tsx` | 40055 | 47516 | +7461 |
| entry | 60210 | 60215 | +5, within slack, line kept at 60210 |

No other size line changed. After the merge of main with #313 the build is measured again. Numbers go to the foreman only if a part leaves its slack.

## Details added after design approval (foreman, 2026-12-29)

### Save results (task 6)

The texts come from the code by code, never from the server's words. Source: `web/src/system/Place.tsx` (`saveRefused`, `savedText`, `removedText`).

| Result | Text |
| --- | --- |
| All projects done | "Saved for <projects>." Without a project list: "Saved." |
| `later` only | "Saved, but not everywhere." Then per project: "<project> gets the change later: <reason>." Form closes. |
| `failed` or `editSaved: false` | "Saved only in part." Then "The edit was not saved." when the edit is not saved. Then per project: "<project> was not changed: <reason>." Form stays open. |
| `nothing-saved` | "Not saved." Then the reasons grouped by text. Form stays open. |
| `name-taken` | "<names> already has an expert with this name." Text has no name or id of the other expert. Input stays. |
| `not-writable` | "Not saved: <project> can't be changed now, <reason>." Input stays. |
| `no-project`, `not-in-project` | Texts of the design. Input stays. |
| `idempotency-conflict` | "Not saved. This expert was changed somewhere else. Close the form and open it again." |

Save again rules:

- Nothing changed since the save: same request, same key.
- Create after a partial create: the form goes on as an edit of `ExpertSaved.expert`, with a new key. Projects that are `done` count as saved, so the failed ones are added now.
- Partial edit: new key, changes compared with what is `done`.
- After `nothing-saved`: same kind of request, new key.
- No answer: nothing changed means same request and same key. Something changed means the old request is repeated once with its key, then the change follows with a new key. The repeat names each field of the lost try with its value in the form now (FR3). Fields stay locked until the repeat has an answer. A second missing answer is an error, and nothing more is sent.

### Removal with a reason (task 5, foreman msg_2a3c78abb625)

Not in the design "Texts". Source: `removedText` in `web/src/system/Place.tsx`.

- `done` with a reason: "Removed from <project> on this computer. <Reason>. If the expert is in git there, it comes back."
- Example: "Removed from alpha on this computer. Its repo isn't open on this computer. If the expert is in git there, it comes back."
- `failed` or `later`: "<project> was not changed[: <reason>]."
- Not complete without a reason: "Removed only in part. Try again."

## Scope addition (foreman): FR1 to FR5

- FR1: a field is sent only when it differs from the newest text (`ExpertEverywhere`, by id). Agent, model and effort go as one unit. A copy that is behind sends only the effort when only the effort changed. Built in task 6, e2e test "only the effort changed while a copy is behind". This closes point 1 of the closeout of it_4d170cf0e7.
- FR2: the web app has no "Copy to project" anymore. `pernix expert copy` is hidden. It takes any arguments, sends nothing, prints the message to stderr and exits with the refusal code. Built in tasks 3 and 5 (`crates/pernix-cli/src/cli.rs:295`, `crates/pernix-cli/src/expert.rs:2378`). This closes point 2 of the closeout of it_4d170cf0e7: an old text can no longer go into the repo of the target project through a copy.
- FR3: a field put back by the person or by Undo after a lost answer is sent with the repeat (task 6, step 5). Covered by a row of the table test.
- FR4: `GIT_HELP` for `--git` in `expert add` and `expert edit` names the computer of a repo that is off: "The repo of <project> now names it: <computer>." Built in task 3 (`crates/pernix-cli/src/expert.rs:1279`). This closes the waiver of TC1 of it_4d170cf0e7.
- FR5: done in one place only, `no_machine` in `crates/pernix-engine/src/expert_save.rs:1112`. The text names the repo by its label and its id: "repo <label> (<id>) has no valid name for this computer". The id is the one `pernix repo login` takes. Left as they are, on the foreman's word (one place): the other repo-id texts in `crates/pernix-engine/src/core.rs:328`, `crates/pernix-cli/src/run.rs:750` and `crates/pernix-cli/src/out.rs:632`. When the repo has no name, the label reads as the id.

## Built for FR1 to FR3

Both points under "For it_56b7d99f8d" in the closeout of it_4d170cf0e7 are solved (FR1 and FR2 above).

## Still open from it_4d170cf0e7

Not solved here, see the closeout of it_4d170cf0e7: L3, L15, P2.

## Other differences from the design

| Difference | Approved by |
| --- | --- |
| Save results are a line in the open form, not a toast | Foreman (msg_ace39c54c2a2) |
| Light border colours are the values of the approved pictures | Human, approved pictures |
| The list is sorted by name, ignoring case, in the page. The API sorts by the time an expert was added (`crates/pernix-engine/src/expert_all.rs`, `experts_all`) | Foreman (msg_ace39c54c2a2) |
| AI help in Default agents says "Fills in the form for a new expert and changes experts." | Foreman (msg_ace39c54c2a2) |
| `Checkbox.tsx` label type and `TextField.tsx` `key=box` changed outside the Files lines | Coordinator |
| `expert copy` form row kept as `local()` for clap parity (`crates/pernix-cli/tests/parity.rs:262`) | Coordinator |
| "Too long for Claude (over 100 KiB). Edit by hand." text (task 1) | Foreman |
| `--ai-blue` and `--ai-pink` are not in `design/build/core.py` | Noted, no change |

## Known gaps

- No e2e test for Undo after a save without an answer.
- No real screen reader was tried.

## Commands of the list and form (R10.1)

Checked in the merged CLI source (`crates/pernix-cli/src/cli.rs`, enum `Expert`): `list`, `add`, `edit`, `draft`, `rm`. Each action has its command:

- List: chips, Edit, Remove, New expert (`list`, `edit`, `rm`, `add`).
- Form: Save and Create expert (`add`, `edit`), Fill in and Change with AI (`draft`), Remove (`rm`).

`copy` is hidden (`cli.rs:295`). Nothing is missing.
