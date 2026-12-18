# pernix-coordinator: resume

Read in full on an interruption. When the item already reached PR, run `## PR verdict first` before anything else.

| Event | Lost | Kept |
|---|---|---|
| Compaction | your context window | your process, run binding, every worker still running |
| Orca or terminal restart | run binding; every agent terminal is paused until nudged | full context, worker terminals and their state |
| System reboot | all of the above, plus services and other background processes | on-disk and board state only |

Durable in all of them: the board (item, docs, history, threads, assignment record), Orca tasks and mail, worker transcripts.

## Compaction

Nothing is broken. Re-bind and read what you missed. `<my handle>`: lookup in `## Restart`.

```sh
orca orchestration run-current --json                               # the bound <run>; none or fails -> ## Restart
orca orchestration run-use --id <run> --json                        # idempotent
orca orchestration check --terminal <my handle> --full --json       # unread mail: handle each (dispose first, not a doc author)
orca orchestration inbox --terminal run:<run> --limit 50 --full     # mail already read
```

Act once on each `FOREMAN: answer <msg_id>` mail your summary does not show acted on: `orca orchestration reply --id <msg> --body "ack" --json`, then act on its body (`## Foreman` in `SKILL.md`). Then:

```sh
pernix watch --drain                                                # missed watch lines
pernix item show <id> --json                                        # docs, threads, own task and dispatch ids (assignment record)
pernix spec status <id>                                             # exit 35: work remains
orca orchestration worker-list --run <run> --json                   # live count vs the cap
pernix worker sweep --run <run> --worktrees --dry-run               # terminals kept open, task worktrees left
```

Each `kept open` line of that dry run (`<dispatches>  <handle>  kept open`) is a finished worker that Orca keeps open: a doc author, or any worker started in a new child worktree.
- A doc author whose doc is not approved yet -> leave it open, its revisions go to that handle. The doc path is in its `worker_done` (the inbox above).
- Any other worker -> finish its `worker_done` steps, then run the dispose the line names.
- A doc author whose doc is approved, or the item is Abandoned -> run the dispose the line names.
- A doc not approved with no open author -> a new author once the doc needs work (`## Spec phases` in `SKILL.md`).

A task worktree left whose `worker_done` you already handled: merged -> `pernix worker rm-worktree <dispatch>`; unmerged -> merge it first, or `pernix worker rm-worktree <dispatch> --abandoned` for a task you gave up on. Never re-dispatch a worker that is `dispatched`. Continue the loop.

## Restart

Orca or terminal restart. Workers are alive but paused. Find your Run, re-bind, read mail, nudge:

```sh
orca status --json                                                  # not ready -> orca open --json
orca orchestration run-list --json
```

Find your own handle, an Orca restart can replace it: in `orca terminal list --limit 500 --json` take the row whose `tabId:leafId` equals `ORCA_PANE_KEY` exactly. Its `handle` is `<my handle>`. No row or several -> stop and report to the foreman, never guess. For the rest of this session every `orca orchestration check` takes `--terminal <my handle>`, also on later mail wakes. Never change the claim variables: `pernix` works with the old ones.

`.result.runs[]` holds only `{id, objective}`, newest first, with no creation-time field. Pick the Run whose objective is exactly `"pernix <id>"`, as `## Start` created it. Several match -> take the first match in list order. Then `orca orchestration run-use --id <run> --json`. Only when several matched, send the foreman one status line, ids from your assignment record:

```sh
orca orchestration send --type status --subject "run lookup: <n> runs match pernix <id>, using <run>" --task-id <task> --dispatch-id <dispatch> --json
```

None matches -> a question to the foreman naming the item (`## Foreman` in `SKILL.md`).

```sh
orca orchestration check --terminal <my handle> --full --json       # unread mail: handle each (dispose first, not a doc author)
orca orchestration worker-list --run <run> --json
orca terminal send --terminal <handle> --text "continue" --enter --json   # each dispatch still dispatched; never re-dispatch
pernix watch --drain
```

`pernix watch --drain` (or any other `pernix` command) exits 13 and says that Orca gave this terminal a new handle -> no retry, no change to the claim variables. Tell the foreman with `orca orchestration send`, then end the turn.

A `dispatched` worker whose handle is missing from `orca terminal list --json`: read `.result.dispatch` of `orca orchestration worker-show --dispatch <d> --json --full`. The row whose `tabId:leafId` equals `assigneePaneKey` and whose `incarnationId` ends `processIncarnation` is its terminal: nudge that row's handle with `--text "continue dispatch <d>, ignore this if it is not yours"`. No such row -> worker failure: `pernix worker dispose <dispatch>`, then `orca orchestration worker-start --task <t> --retry-of <d>`. A doc author is never retried: after the dispose, a new author (`## Spec phases` in `SKILL.md`).

After an Orca restart, do that lookup before each `pernix worker dispose <d>`. Dispose prints `<old handle>  gone` although the row is there -> the terminal is still open: report its handle to the foreman. Never close it: the pane can hold another agent.

Then the dry-run sweep from `## Compaction`: terminals kept open, worktrees.

## Reboot

New terminal: until the foreman has linked it to the item (mail `FOREMAN: linked`), run no assignee command. Then read your new task and dispatch ids from the open assignment record (`pernix item show <id> --json`): the old dispatch is dead. A new coordinator first reads what that mail names: the handoff file, or without one the branch, status, PR and last review report.

As `## Restart`, after the environment the workers need is back: start the services and anything workers or tests depend on, and check it with the project's own preflight (build or smoke test) before the first nudge.

## Lost mail

```sh
orca orchestration inbox --terminal run:<run> --limit 50 --full
```

## PR verdict first

```sh
gh pr view <branch> --json state,url
```

`MERGED` -> run `## Closeout` step 10 in `SKILL.md`: the final `worker_done`. A settled-dispatch error means it was already sent. `OPEN` -> the verdict question stands, continue with the matching section above.

## Terminal check

Orca can run a worker without showing its terminal: the handle's row in `orca terminal list --json` has `orphaned: true` and a `tabId` that starts `pty:`. The worker runs, but every `pernix` command there is refused with `tab-not-open`. The state can start after your check and can clear by itself.

1. Right after each `worker-start` and `pernix role start`, read the row of its handle. Normal tab -> go on.
2. No tab, and the worker's brief has no `pernix` command -> go on.
3. No tab, and the worker still must run `pernix` -> replace it now: `orca orchestration worker-stop --dispatch <dispatch> --json`, `pernix worker dispose <dispatch>`, then:
   - Doc author: a new author (`## Spec phases` in `SKILL.md`). Its goal also names the draft the first one left.
   - Every worker except a doc author, reviewer or QA runner: the worker-failure rule of `## Implementation` in `SKILL.md`, `orca orchestration worker-start --task <t> --retry-of <dispatch> <placement> <agent flags> --json`, with the placement and agent flags of the first start. Never `task-create`: the task id, its brief and the tasks that depend on it stay. One placement changes:
     - `--worktree new-child --name <name>` -> `--worktree path:<path>`, the first worker's worktree as the dispose printed it, no `--name`. Its work stays there. Every later `pernix worker rm-worktree` names the first dispatch: the retry created no worktree.

     Once its row passes step 1 and the first worker left work, name it: `orca terminal send --terminal <handle> --text "Continue, do not start over. Left by the first worker: <branch, commits, files, doc paths>" --enter --json`.
   - Reviewer or QA runner: `orca orchestration task-create --spec "<brief>" --json` with the same brief, then `orca orchestration worker-start --task <t> <agent flags> --worktree new-child --name <name> --json`. Its brief also says: first run `git reset --keep <head sha>` in your new worktree and stay on its branch, never detach. After its own dispose, from your worktree: `pernix worker rm-worktree <dispatch>`. It deletes that branch too, and only when the worktree is on it.
4. A worker reports `tab-not-open` later -> read its row again. Normal tab -> reply that it runs the command again. No tab -> step 3; a reviewer's new brief names the report file the first one kept, as input to check, never to record unread.
5. The second terminal has no tab either -> ask the foreman, naming both handles.

Never make Orca open the tab yourself: that is for the human's request only. Never record for the worker.
