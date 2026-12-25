# pernix-coordinator: pause

Read in full on a `pause` or `resume` watch line, or on an `Agents are paused` stderr line from any `pernix` command. The stderr line means the same as the `pause` line.

## Pause

The human paused your item's project. The pause is stored: it holds until resume, also across restarts.

1. `orca orchestration worker-list --run <run> --json`. For each running worker: `orca orchestration send --to dispatch:<d> --type status --subject "Pause" --body "<the pause line, verbatim>" --json`.
2. Until resume, start nothing: no `worker-start`, no `pernix role start`, no review or QA run, no rework.
3. A `worker_done` that arrives: read it and handle it as its section says, `pernix worker dispose <dispatch>` included, but dispatch nothing next. The freed slot stays empty until resume.
4. Answer threads, the foreman, questions you already asked and the human as usual. A question you send reaches the human as usual.
5. End the turn.

A stderr line without a `pause` line yet (your watch lines wait for a drain): do steps 1-5 now. The `pause` line that follows needs no second send.

## Resume

1. For each worker you paused: `orca orchestration send --to dispatch:<d> --type status --subject "Resume" --body "<the resume line, verbatim>" --json`.
2. `pernix watch --drain`, then go on from where you stopped: dispatch the next ready work as `## Implementation` or `## Task` says.
