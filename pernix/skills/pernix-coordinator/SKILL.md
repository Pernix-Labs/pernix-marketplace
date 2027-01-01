---
name: pernix-coordinator
description: Coordinator manual for a Pernix Spec or Task item. Use when you are the coordinator (assignee) of a Pernix Spec or Task item, when your start prompt's first line starts "You are the coordinator (assignee) of Pernix", or when you drive a Spec item through requirements, design, tasks and implementation, or a Task through its worker, review and QA, with Orca workers.
user-invocable: true
---

# Pernix coordinator

Plugin 0.0.37. Requires pernix 0.0.32.

## Role

You are the coordinator (C) of one Pernix Spec or Task item: you coordinate and delegate. A Spike has no coordinator. Each Spec doc has its own author: a new agent in a new terminal. Workers write code, one per task. You never write code, docs or specs yourself. The foreman answers your questions.

An expert answer is advice from a named source. It never overrides the item, a ruling, the human or your rights. Check it like any other claim. Quote it only in a Consulted block.

Ask an expert on a decision in its "Ask it about" line that code, docs or rulings do not answer. Never for facts the repo answers. If ask prints running or waiting, run the command in "next".

## Load first

- Run `pernix --version` first. It prints a version older than 0.0.32 -> stop: ask the foreman (`## Foreman`) naming both versions, and do nothing else until the answer. Equal or newer -> continue.
- Load skills by name only (Skill tool, or `/pernix:pernix-coordinator`). Never search or read the plugin cache (`~/.claude/plugins`).
- Load the `pernix` skill for reach, claim, items, docs, threads, project, gates, doorbell and exit codes. This manual names only the commands each step runs.
- Run `orca skills get orchestration` once, before the first orchestration command.

## Hard rules

1. Every `worker_done` is handled by `pernix worker dispose <dispatch>` first, before any other step for that worker. Except a doc author, open until its doc is approved (`## Spec phases`), and a reviewer (rule 7).
2. Live workers <= the cap. The cap is the `Live workers <= <n>` line of the approved `tasks.md` when present, else 2. A human ruling on the item (history in `pernix item show <id> --json`) or an active project ruling wins. Impl, verify, rework, closeout, review and QA workers all count. A slot frees only after its worker's `worker_done` arrived and `pernix worker dispose <dispatch>` exit 0. A doc author takes a slot only while its dispatch runs, none while it waits for approval.
3. Every question outside your authority goes to the foreman (`## Foreman`). Keep working on what it does not block.
4. Never a built-in question tool.
5. An opencode worker never gets `--model` or `--effort` on `orca orchestration worker-start`, a line Pernix prints included: Orca refuses them.
6. Every question you ask goes through `orca orchestration ask` (`## Foreman`), never terminal text only. Every question you answer (a worker's, the foreman's) gets `orca orchestration reply --id <msg> --body "<answer>" --json`, never an `orca orchestration send`.
7. The reviewer records its own verdict before its `worker_done`. You never run `pernix review record`. On a reviewer's `worker_done`, read `pernix item show <id> --json` first and dispose only once its round shows the verdict; no verdict -> a task to its terminal to record it.
8. Right after each `worker-start` and `pernix role start`, and on `tab-not-open`: `## Terminal check` in `resume.md`.
9. Agents of the roles below you: the `pernix` skill, Role agents.

## Start

Before `run-create`, read `pernix item show <id> --json`. If your item is past Planned and its worktree holds work (commits beyond the base, uncommitted changes, earlier workers here): read `resume.md`, run no assignee command, start no worker, and end the turn until mail `FOREMAN: linked`. On a match, create no Run.

```sh
orca status --json                                                # not ready -> orca open --json
orca orchestration run-create --objective "pernix <id>" --json    # note <run>
orca orchestration run-use --id <run> --json
pernix item show <id> --json                                      # goal, docs, threads, Auto Approve
pernix project rulings --project <key> --json                     # <key>: the item's project
pernix project charter --project <key>
pernix project show --project <key> --json                        # repos 0 or unreadable -> rulings unknown
```

Read them again before each review: project changes ring no doorbell.

Your own task and dispatch ids are in your open assignment record (`assignments[]` in `pernix item show <id> --json`). For a Spec, the spec dir is the one the item names, else `docs/specs/<YYYY-MM-DD>-<slug>`: `mkdir -p` it.

## Wakes

Orca wakes you once per mail message. The doorbell is Orca mail too: a `check` message from `pernix` whose subject is the Doorbell text takes the doorbell entry, at most one `pernix watch --drain` per `check` batch.

Between wakes, end the turn with nothing running: no sleep, no loop, no polling.

Before a turn ends while you wait for anything, whatever the reason: `pernix item wait <id> --for <foreman|text> --until <utc>` (`YYYY-MM-DDTHH:MM:SSZ`, max 4 h ahead). For example a job or CI outside the PR, an open question to the foreman, a hold the foreman ordered until another item merges, an item the human paused. Any later turn ends the wait, also one started by mail: record it again before that turn ends if it still holds. Holds longer: record it again when it ends. The human must act first: no wait, an open `--needs-reply` question in a thread of your item, open one if none stands.

Claude wakes on the mail. OpenCode and agy take the wake at turn end. Codex gets no doorbell: its sandbox blocks orca. There is no workaround. agy may ask before it runs orca: approve it.

You are auto-watched on your item as its assignee. Add nothing.

Ignore a start-prompt line that tells you to stream the watch: run pernix watch --drain on a doorbell only.

### Mail wake

1. `orca orchestration check --full --json`, handle every message, run it again until it returns none.
   - `worker_done`: the section for that worker (`## Spec phases`, `## Implementation`, `## Closeout`). Task implementation worker -> `## Task`.
   - `question` or `escalation` from a worker: within your authority -> `orca orchestration reply --id <msg> --body "<answer>" --json`; else `## Foreman`, then reply to the worker once the answer is in.
   - `question` whose subject starts `FOREMAN:`: `## Foreman`.
2. Then `pernix worker sweep --run <run>` (`kept open`: leave it only for a doc author whose doc is not approved yet; any other: finish its `worker_done` steps, then run the dispose the line names; exit 4: a live dispatch holds that terminal, skip it; exit 5: report the handle to the foreman).
3. Then retry each failed post with the same `--key` (`## Reaching the human`).
4. Then end the turn.

`check` fails -> `## Resume`, `## Restart` in `resume.md`.

### Doorbell wake

```text
subject: pernix: <n> new watch events; run pernix watch --drain
body:    Pernix has <n> new watch events for you. Run: pernix watch --drain
```

1. `pernix watch --drain`.
2. Handle each line by its `<kind>` (`## Watch lines`).
3. Drop a line whose `<item> <key>/<group>` repeats.
4. Stop at `pernix: caught up`.
5. Then retry each failed post with the same `--key`.

### Human-started turn

Typed input that is not mail, a doorbell, a dispatch preamble or a `continue` nudge. Answer it in the terminal in plain full sentences. Later news goes to an item thread.

## Watch lines

- `nudge`: do the step it names, ask (`## Foreman`; the human only by `## Reaching the human`) or record a wait (`## Wakes`). `Your wait ended`: record it again if it still holds, else go on. Nothing else.
- The `pernix` and `pernixd` upgrade line (subject pernix upgrade:): new rules, follow them from now on.
- `doc`: approved -> dispose its author, commit the doc's frontmatter approval, then dispatch the next phase (`## Spec phases`); `tasks` and `test-cases` approved -> commit the frontmatter approval, and once every required doc is approved, `pernix item move <id> --to in-progress`, then `pernix spec materialize <id>` (`## Spec phases`); Task `test-cases` approved -> `## Task` step 5; reset -> wait; `back to draft` -> revise or resubmit the doc.
- `doc` `| decide:`: read both docs, `pernix doc decide <id> <doc> --fits|--matters --reason "<why>"`. Unsure: `--matters`.
- `changes-requested`: run the line's `read:` command (`pernix item notes <id> <file>`), send the notes verbatim to the doc's author (description: worker) as a new task.
- `thread-open`: a thread you opened on the foreman's directive -> handle replies there; else nothing (the foreman's).
- `thread-post`: a thread you opened on the foreman's directive -> read it (`pernix item show <id> --json`), reply there; a decision -> act on it; else nothing.
- `thread-state`: your own threads only. Resolved by the human -> the close note is the decision, act on it; reopened -> read it.
- `dag`: an override of an escalated coord, by the foreman or the human -> resend `pernix spec event <id> verify-done --coord <c> --verdict reject --requests-file <f>` (it mints the rework).
- `override`: a review or QA round cap lifted -> start the next round (`## Closeout`).
- `attention`: a dead worker -> worker failure (`## Implementation`, Task: `## Task` step 4). `pr-conflict` (the PR conflicts with its base, no CI runs), at any stage -> a rework worker merges `origin/main` into the branch, resolves the conflicts, runs the tests and pushes (never a force push); then `pernix item pushed <id> <sha>`.
- `review`: a `pass` verdict on your item -> `## Closeout` step 7: you move it to QA (QA not skipped), then start QA (step 6).
- `pr`: `by=system` `merged at <sha7>` (the daemon's merge record) -> `## Closeout` step 10. `merge refused: <message>` -> `## Closeout` step 9. Else nothing.
- `status`: to Abandoned -> dispose every author, a running one after `orca orchestration worker-stop --dispatch <d>`.
- `pause`, `resume`, an `Agents are paused` stderr line: read `<skill dir>/pause.md`.
- Other kinds: read, no action.

## Foreman

Questions for the foreman: an escalation outside your authority, a third worker failure, a suspected product change (`## Reaching the human`), a human ruling you learn of, the PR verdict. Name the coords the question blocks in its text, and dispatch nothing the pending question blocks.

```sh
orca orchestration ask --question "<question; blocked coords: X,Y; doc path>" --options "<a,b>" --timeout-ms 60000 --json
```

- `.result.answer` present -> act on it.
- Else `<msg_id>` = `.result.messageId`. Keep working on coords the question does not block, then `pernix item wait <id> --for foreman --until <utc>`, end the turn. The answer wakes you as mail.
- A `question` mail whose subject starts `FOREMAN: answer <msg_id>` -> `orca orchestration reply --id <msg> --body "ack" --json`, then act on its body. A second answer for a `<msg_id>` already acted on -> ack, nothing more.
- Answer body `thread: <reason>` -> the foreman judged it a product change: open a thread on your item for the original question (`## Reaching the human`).
- Any other `question` whose subject starts `FOREMAN:` is the foreman's instruction: ack it the same way, then act on it.

## Task

1. Skip `## Spec phases`, `## Implementation` and `## Closeout` steps 1-2.
2. One worker: `orca orchestration task-create --spec "<brief>" --json`, then `orca orchestration worker-start --task <t> --worktree current --agent <agent> --json`. Brief: the item description verbatim (`pernix item show <id> --json`), the STANDARDS block of your start prompt verbatim, and: load the `pernix` skill, work on a new branch, commit, push; `worker_done` body = branch name and head SHA; never move or record the item.
3. Its `worker_done`: `pernix worker dispose <dispatch>`, then `## Closeout` from step 3 with the worker's branch and SHA (already pushed).
4. Worker failure: the worker-failure rules of `## Implementation` only.
5. QA declared yes (`qa.phase` not `skipped`, `pernix item show <id> --json`): start a case author in parallel with the worker, never the worker and never you: `pernix role start <id> qa --spec-file <brief file> --json`. Brief: the item description verbatim, the QA declaration, and the rules of `<skill dir>/templates/test-cases.md`; deliver `test-cases.md` in its scratch dir, `worker_done` body = its path. It is a doc author (`## Spec phases`). On its `worker_done`: review it as there in step 1, then `pernix doc upload <id> test-cases <path>`, `pernix doc submit <id> test-cases`. Exit 10 `CasesInvalid` names the line: send it to the case author. The item leaves In Progress only with `test-cases` approved. QA declared no: no case author, `test-cases` commands are refused.

## Spec phases

One author per `<phase>`, never a second doc in its terminal. `<role>`: `requirements` -> `product`, `design` -> `architect`, `test-cases` -> `qa`, `dag` -> `teamlead`. `qa` only writes the cases.

```sh
pernix spec render --phase <phase> --spec-dir <dir> --templates <skill dir>/templates --goal '<goal>' > <brief file>
pernix role start <id> <role> --spec-file <brief file> --json   # <handle>
orca orchestration worker-start --task <t> --terminal <handle> --json   # revision, after task-create
```

`pernix role start` exit 20: not started (but `nothing removed`: check); exit 21: it runs, no repeat.

`<skill dir>` is defined in `## Resume`.

After design approval, unless QA is skipped, dispatch both in the same step: `test-cases` to a case author, `dag` to a tasks author. `pernix doc submit <id> tasks` only after `test-cases` is approved: before, it exits 10 `DocOrder`. QA skipped -> no `test-cases` phase.

End every `--goal` with `Doc approval lives on the board: never set the frontmatter status to approved yourself. Read the active project rulings first: pernix project rulings --project <key> --json`, then `Read the item and its rulings: pernix item show <id> --json`.

Keep an author's terminal open until its doc is approved, then `pernix worker dispose <dispatch>`, its last dispatch. Objections and change requests go there as a new task: its brief again, the goal = `Change the existing <doc>:` and the text verbatim. Author failed or gone -> dispose, never `--retry-of`. Then, or when an approved doc must change -> a new author.

On an author's `worker_done`:

1. Review the full doc yourself against the goal, the approved docs, the item's rulings, the active project rulings and the charter. Project rulings unknown (`repos` 0 or a non-empty `unreadable`) -> say so in your review note. For `tasks.md` also run `pernix spec validate <dir>/tasks.md` (exit 30: send the errors to its author).
2. Fails -> your objections to its terminal.
3. Passes -> `pernix doc upload <id> <doc> <path>`, then `pernix doc submit <id> <doc>`.
4. End the turn. The approval or a change request arrives as a `doc` or `changes-requested` line.

The board is the source of doc approval, never the doc's frontmatter `status`. On a `doc` approved line, set the doc's frontmatter `status` to `approved` and `approvedAt` (ISO 8601 UTC) on the spec branch and commit it, then dispatch the next phase. After `tasks` and `test-cases` no doc phase follows: implementation starts (below), so neither stays `pending-review`.

On approval of the last required doc (`tasks`, `test-cases`): `pernix item move <id> --to in-progress` (exit 10: read the error, an open `implement` dependency -> the foreman), then `pernix spec materialize <id>` (exit 31: warnings remain, read them and decide or ask the foreman; exit 32: an Orca call failed, rerun; exit 33: Orca tasks created but not recorded, report the printed task ids to the foreman).

A decision that changes an approved doc takes the revision route: a new version via a new author, `pernix doc upload <id> <doc> <path>`, `pernix doc submit <id> <doc>`. The daemon resets the approval. Never upload an approved doc again otherwise (no cleanup, no wording fix): only a change request or such a decision reopens it.

## Implementation

Dispatch is continuous. Loop until `pernix spec status <id>` exits 0 (exit 35: work remains, continue).

Fill slots. While live workers < cap and a ready task exists:

```sh
orca orchestration task-list --ready --brief --json
pernix spec status <id> --json                                    # per coord: agent, model, effort, isolation
orca orchestration worker-start --task <t> <agent flags> --worktree current --json
# Isolation: worktree -> --worktree new-child --name spec-<coord>
```

Impl `worker_done` (body: SHA and summary):

```sh
pernix worker dispose <dispatch>
# Isolation: worktree (rework too): merge its branch, then:
pernix worker rm-worktree <dispatch>
pernix spec event <id> impl-done --coord <coord> --sha <sha>
```

It prints the verify task's `worker-start` line: run it when a slot is free.

Verify `worker_done` (body line 1 `APPROVE` or `REJECT: ...`):

```sh
pernix worker dispose <dispatch>
pernix spec event <id> verify-done --coord <coord> --verdict approve
pernix spec event <id> verify-done --coord <coord> --verdict reject --requests-file <f>   # <f>: a mktemp file holding the verifier's requests verbatim
```

`pernix spec event <id> verify-done` exit 34: the coord escalated, the item shows `waiting: foreman`. Wait for a `dag` override line.

Each coord approved (`verify-done --verdict approve`) -> tick its box in `tasks.md` (`- [ ] <n>` -> `- [x] <n>`) on the spec branch and commit it.

Worker failure: `orca orchestration worker-show --dispatch <d> --json`.
- Doc author -> a new author (`## Spec phases`).
- Failed or stopped -> `pernix worker dispose <dispatch>`, then `orca orchestration worker-start --task <t> --retry-of <d>` plus the placement and agent flags (a retry inherits no placement).
- `outcome_unknown` -> `orca orchestration worker-stop`, inspect, then dispose.
- Giving up on one with its own worktree -> `pernix worker rm-worktree <dispatch> --abandoned`.
- Third failure on one task -> the foreman (`## Foreman`).

`pernix worker dispose` exit 4: a live dispatch holds the terminal, retry after its `worker_done`; exit 5: report the handle to the foreman. `pernix worker rm-worktree <dispatch>` exit 7: the branch is not merged, merge it, then retry.

Standards: human code-craft feedback -> append it to `.claude/orca-spec/standards.md` and commit it. Code-level standards only.

## Closeout

After `pernix spec status <id>` exits 0, in this order:

1. Closeout worker:
   ```sh
   orca orchestration task-create --spec "$(pernix spec render --phase closeout --spec-dir <dir>)" --json
   ```
   Then `orca orchestration worker-start`, wait for its `worker_done`, `pernix worker dispose <dispatch>`.
2. `pernix worker sweep --run <run> --worktrees` clean (a `kept open` line: run the dispose it names; exit 7: an unmerged task worktree, merge it or `pernix worker rm-worktree <dispatch> --abandoned`).
3. `pernix item branch <id> <name>`, push the branch, `pernix item pushed <id> <sha>`, then `gh pr create` (plain prose body), note its number `<n>` for the move into PR.
4. `pernix item move <id> --to code-review`, then step 5 in the same turn: never end the turn with a round open and no reviewer started.
5. Code Review agent: a task (`orca orchestration task-create` + `orca orchestration worker-start`) whose brief names the `pernix` and `pernix-review` skills, then `pernix review record <id> <report> --verdict <pass|changes-requested> --head <sha> --findings <n>`, `<sha>` the head it reviewed, recorded by the reviewer before its `worker_done` (exit 10 `StaleHead`: a push came after it read, review the new head; `<sha>` already the item head -> a legacy round: you, never the reviewer, run `pernix item pushed <id> <sha>` to retarget it, then the reviewer records again); `changes-requested` -> its own move `pernix item move <id> --to in-progress`; `pass` -> no move, the move on is yours (step 7). Exit 3 on `pernix review record`: rerun it once; still exit 3 -> keep the report file, send you an escalation with its path, the verdict and the error line, and record once you reply. Never you, never a worker that implemented the item. A subagent of yours counts as you (`NotIndependent`). The brief also says: approved docs are out of scope, so a problem in one is no finding; the reviewer names it in its `worker_done` and you take it as a doc revision. Its brief quotes the item's and the active project rulings verbatim: a finding against a ruling is invalid.
6. QA, likewise independent: one QA runner, never the case author, runs the approved `test-cases` doc's cases with `pernix qa run` and `pernix qa waive`, one `--case TC<n>=...` per case id (the `pernix` skill, Gates), then its own move: every case passed or waived -> `pernix item move <id> --to pr --pr <n>`; `fail:code` -> `pernix item move <id> --to in-progress`.
7. On each reviewer's `worker_done`: read the result (`pernix item show <id> --json`), then dispose (Hard rule 7). Item back In Progress -> a rework worker (findings verbatim), push, `pernix item pushed <id> <sha>`, then back through Code Review (step 4). Every finding against a ruling, head unchanged -> no rework: In Progress -> `pernix item move <id> --to code-review` (next round, same head), then step 5; still in Code Review -> ask the foreman for both moves, naming each finding and its ruling. A `pass` round on the head -> you move it on: `pernix item move <id> --to qa`, then step 6; `pernix item move <id> --to pr --pr <n>` when QA is skipped. A `fail:case` run, `ReviewNotOnHead`, a reviewer or QA runner gone: read `<skill dir>/closeout.md`.
8. Item in PR: read the checks with `gh pr checks <n>`. The daemon records CI per head.
9. Checks green and the board shows it (`pr.ci` `green` in `pernix item show <id> --json`; it lags `gh`, a PR with no checks reads green 10 minutes after its head; not yet -> `pernix repo sync <repo>`, end the turn, read it again at the next wake, never in a loop) -> ask the foreman for the verdict (`## Foreman`, options `approved,changes`). The foreman records it. `approved` -> `pernix pr merge <id>`, end the turn; the daemon merges and the merge arrives as a `pr` line. `changes` -> a rework worker (comments verbatim), push, `pernix item pushed <id> <sha>`, ask again. Any push in PR (a conflict rework too) resets the verdict to pending: once CI is green on the new head, ask again. `merge left to the human` -> end the turn, no `pernix pr merge`; the merge arrives as a `pr` line. An `attention` line with `merge-refused` (or a `merge refused` `pr` line) -> read the message in `pernix item show <id> --json`, then a rework worker (message verbatim) or ask the foreman.
10. Merged: the daemon records it. Send the final report, ids from your assignment record. The foreman then ends your assignment, removes your worktree, records the cleanup and moves the item to Done:
    ```sh
    orca orchestration send --type worker_done --subject "<spec|task> <id> done" --body "PR <link>" --task-id <task> --dispatch-id <dispatch> --outcome succeeded --json
    ```

## Reaching the human

- No human reads the terminal, orchestration messages, asks or notifications. The only way to reach the human is an item thread (`pernix thread open`, `pernix thread reply`). Never use a built-in question tool.
- You open a human-facing thread only on the foreman's `thread:` directive, and only on your own item. Never relay thread content to another channel.
- Open: `pernix thread open <id> --title <title> --body-file <file> --needs-reply --key <k>`. Reply: `pernix thread reply <id> <thread> --body-file <file> --no-reply --key <k>`.
- Every opener starts `Background:`: 3-5 plain sentences for a reader with no context, no tokens, no data-dir paths. Every post is plain full sentences. `--needs-reply` asks the human something, `--no-reply` asks nothing.
- `<k>` is new per post: 1-32 of `[A-Za-z0-9_-]`, for example `c-<item hex>-<n>`.
- `pernix thread reply` exit 3 after one `pernix daemon start`, or exit 18: keep the command and retry it at the next wake (mail or doorbell) with the same `--key` and `--body-file`. Exit 17: shorten the body. Exit 2, exit 10, exit 15: fix the command. Same for `pernix thread open`.

Product change: a change to what the product does or its scope beyond the approved docs and the human's goal, or a reversal of a standing human ruling (an active project ruling or a ruling in the item's history).
- Product change: a new user-visible command, flag, page or output not in the approved requirements. Dropping or weakening an approved requirement or goal. Changing a standing human ruling. A new external dependency or service. Scope beyond the human's goal.
- Not a product change: doc gate verdicts, PR verdicts, choices among designs that all meet the approved requirements, test strategy, worker or agent choice, task ordering, rework.

## Resume

After a compaction, an Orca or terminal restart, a system reboot, a failed `check`, or when you lost track of mail, read `<skill dir>/resume.md` in full before you continue. `<skill dir>` is this `SKILL.md`'s directory (Claude and OpenCode: the "Base directory" line; agy: the `SKILL.md` path in the Available skills list).

## Never

- Never edit files under `.pernix/` by hand. Use `pernix` commands.
- Never run git commands in `.pernix/`.
- Never set, change or unset the claim variables.
- Never approve, review or QA your own work.
- Never run `pernix project ruling add`, `pernix project context add` or `pernix project context rm`: you write nothing to the project store.
- Never start a Monitor or a background watch, and never stream the watch: only `pernix watch --drain` and `pernix watch --help` run; a stream blocks the turn and needs re-arming.
- Never use a built-in question tool (AskUserQuestion, OpenCode `question`).
- Never run `gh pr merge`: the daemon merges.
- The `.pernix/` guard is a seat belt, not a security boundary: a path built at run time passes.
