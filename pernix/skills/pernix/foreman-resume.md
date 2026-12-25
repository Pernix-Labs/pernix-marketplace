# pernix-foreman: resume

For the foreman only. Read in full before anything else after a compaction, an Orca or terminal restart, a reboot or lost mail. Links name sections of the foreman manual.

## Resume

- **Compaction** (process, run binding and C terminals intact): `orca orchestration run-current --json`, `orca orchestration run-use --id <run> --json`, `orca orchestration check --terminal <my handle> --full --json` (handle as in restart step 3) and handle it, `pernix watch --drain`, `pernix message list --json` ([Messages](#messages)), `pernix item list --json`, `orca orchestration worker-list --run <run> --json`, start sweep, [Notes](#notes). Never re-dispatch a `dispatched` worker.
- **Orca or terminal restart**:
  1. `orca status --json` (not ready -> `orca open --json`).
  2. Run id from `.pernix-foreman/foreman.md`; missing -> the `run-list` lookup in [First action](#first-action). Legacy lines: [Project data](#project-data).
  3. Your handle can be new: `<my handle>` = `handle` of the `orca terminal list --limit 500 --json` row whose `tabId:leafId` equals `ORCA_PANE_KEY` exactly. No row or several -> stop, tell the human. `orca orchestration run-use --id <run> --json`, then `orca orchestration check --terminal <my handle> --full --json` and handle it. Use `--terminal` for every later `check` of this session.
  4. `orca orchestration worker-list --run <run> --json`. Nudge each `dispatched` worker, never re-dispatch: `orca terminal send --terminal <handle> --text "continue" --enter --json`. Handle missing from `orca terminal list --json` -> `.result.dispatch` of `orca orchestration worker-show --dispatch <d> --json --full`: row with `tabId:leafId` = `assigneePaneKey` and `incarnationId` at the end of `processIncarnation` -> nudge its handle, text "continue dispatch <d>, ignore this if it is not yours". None -> halt rule; after a reboot -> Reboot. Same lookup before a dispose: row there but dispose prints `gone` -> still open, tell the human its handle.
  5. `pernix watch --board --drain` with the same `--project` or `--repo` as before (a new handle has no board subscription), `pernix message list --json` ([Messages](#messages)), start sweep, [Notes](#notes). Exit 13 with "new handle" -> no retry, no change to the claim variables. Tell the human to start a new foreman session in this folder in a NEW terminal (this one keeps the old handle): it takes over the Run by First action step 2.
- **Reboot**: as restart, once the environment the workers need is back. Coordinator terminal gone, item in Specifying, In Progress, Code Review, QA or PR -> link a new one; `<task>`, `<path>`: `task` and `worktree` of its last `assignments[]`.
  1. Resumed in a new terminal: `orca orchestration dispatch --task <task> --to <handle> --json`.
  2. Not resumable: `orca orchestration worker-start --task <task> --worktree "id:<item's repo>::<path>" --agent <agent> --json` plus the item's `--model` and `--effort` (opencode: neither). No creation flags, no `--retry-of` (`task_not_startable`).
  3. `pernix item dispatched <id> --dispatch <new d> --task <task> --worktree <path> --handle <handle> --agent <agent> --model <model>`.
  4. Mid-run instruction `FOREMAN: linked` to `dispatch:<new d>`. A new coordinator lacks the old one's notes: name the worktree's handoff file; none -> branch, status, PR, last review report.
- **Lost mail**: `orca orchestration inbox --terminal run:<run> --limit 50 --full` lists already-read mail.
