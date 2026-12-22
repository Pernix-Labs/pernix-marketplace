---
name: pernix
description: Use the Pernix board through the pernix CLI. Use when an Orca message from pernix says run pernix watch --drain, when a task names an item id (it_ plus 10 hex), or when you create, read or change board items, Spec docs, threads, approvals, reviews, QA or PRs.
---

# Pernix

Pernix is the board. You read and change it only through the `pernix` CLI. Add `--json` to parse any output.

## Reach

- Call `pernix`. When `pernix` is not on PATH, call `"$PERNIX_BIN"` with the same arguments.
- `pernix daemon status` checks the daemon.
- On exit 3 (daemon unreachable), run `pernix daemon start` once. If the command still exits 3, stop and report to the coordinator or human.
- The session bootstrap installs or upgrades `pernix` and `pernixd` together at session start. You do nothing for it.
- Never run `pernix daemon install`, `pernix daemon uninstall` or `pernix daemon stop`.

## Claim

- Inside an Orca terminal the CLI sends your claim by itself, from `ORCA_TERMINAL_HANDLE`, `ORCA_PANE_KEY` and `ORCA_WORKTREE_ID`.
- Never set, change or unset those variables.
- When your start prompt gives `PERNIX_AGENT` and `PERNIX_MODEL`, prefix every `pernix` call with them, for example `PERNIX_AGENT=<agent> PERNIX_MODEL=<model> pernix item show <id>`.
- An Orca restart can give your terminal a new handle while your environment keeps the old one. Pernix still knows you: go on and change nothing.
- Exit 13 (not verified) means stop and report. Never retry as another identity. Worker or coordinator: tell whoever started you with `orca orchestration send`. Foreman: tell the human. A new session needs a new terminal, the old one keeps the old handle.

## Items

An item id is `it_` plus 10 hex characters.

- List: `pernix item list --json`. Filter with `--project <key>`, `--repo <key>` or `--text <text>`.
- Read: `pernix item show <id> --json`.
- Create: `pernix item create --type <spec|task|spike> --title <title> --project <key> --repo <key> --description-file <file>`. The foreman adds `--category <category>`, and `--size <size>` for a Spec or Spike. Add `--relates-to <item id>` to link the new item to another, such as a Spike it follows up.
- A Task carries a QA declaration: `--qa <yes|no>` on create, or `pernix item qa <id> <yes|no>` (foreman or human). A Task with no declaration does not start (exit 10 naming `QaUndeclared`). Spec and Spike take none.
- Never pass `--auto-approve` or `--auto-merge` to an item create: exit 10, only the human sets them. Asked for one, create without it and ask the human on the new item's thread.
- Edit: `pernix item edit <id> --title <title>` or `pernix item edit <id> --description-file <file>`.
- Size: `--size <tiny|small|medium|large>` on create or edit. Task `tiny` only, Spec `small`, `medium` or `large`, Spike any. Another size, a Spec or Spike created by the foreman without one, or a Task changed to Spec without one: exit 10 `SizeNotAllowed`. Change both at once: `pernix item edit <id> --type spec --size <size>`.
- Category: `--category <feature|bug|nfr|chore>` on create or edit, any type. Any item created by the foreman without one: exit 10 `CategoryRequired`.
- Priority: `--priority <low|medium|high|urgent>` on create or edit, medium when not given. One the human set: `pernix item edit <id> --priority <priority> --quote "<verbatim>"`, without the quote exit 10 `HumanWordRequired`. Only the human and the foreman set size, category and priority.
- On a Spec with any own Auto Approve value, `pernix item edit <id> --type <task|spike>` exits 10 naming `SetAutoApprove`: the human set it. Keep the type, tell the human on the item's thread, wait. Task or Spike to Spec is never refused that way.
- Move: `pernix item move <id> --to <status>`, with `--reason <text>` when the move needs one.
- Human's item: `pernix item start <id> --human`. The foreman: `pernix item start <id> --human --quote "<verbatim>"`. No time: `pernix item move <id> --to planned --quote "<verbatim>"`, or `--to draft --reason <text> --quote "<verbatim>"`. Without the quote: exit 10 `HumanWordRequired`.
- Dependencies: `pernix item dep add <id> <target>` and `pernix item dep rm <id> <target>`. Add `--until <start|implement|merge>` to `dep add` when needed.
- Attach a local file: `pernix item attach <id> <path>`.
- Read the notes on an attachment: `pernix item notes <id> <attachment>`, where `<attachment>` is an attachment id or a stored file name. Read the notes on the item description: `pernix item notes <id> --description`.

## Spike

A Spike is research that ends in a report: it goes Planned -> In Progress -> Done with no branch, PR, Code Review or QA.

- Assignee: write the report as a local file, then `pernix spike report <id> <file>`. A new report replaces the current one and voids its acceptance.
- Foreman or human: `pernix spike accept <id>` once a follow-up item links back (`pernix item create --type <spec|task|spike> --title <title> --project <key> --repo <key> --description-file <file> --relates-to <spike id>`, as the foreman with `--size` and `--category`), or `pernix spike accept <id> --no-follow-up "<reason>"` when there is nothing to follow up.
- Done needs the report, its acceptance, the follow-up or its reason, the cleanup and the ended assignment.

## Docs

- The Spec docs are `requirements`, `design`, `test-cases` and `tasks`. Write `requirements.md`, `design.md`, `test-cases.md` and `tasks.md` as local files. A Task with QA declared yes has `test-cases` only. A Spec with QA skipped, a Task with QA declared no and a Spike take no `test-cases` (exit 10).
- `test-cases.md`: each case a `### TC<n> <title>` heading with a `Covers: R<n>.<n>` line. An upload that breaks this exits 10 `CasesInvalid` naming the line.
- Upload a doc: `pernix doc upload <id> <doc> <path>`.
- Submit it for approval: `pernix doc submit <id> <doc>`.
- Change requests arrive as notes. Read them with `pernix item notes <id> <attachment>`. The watch line carries this command.
- Never edit a doc by changing files under `.pernix/`. Edit the local file and upload it again.

## Threads

- A new comment opens a new thread: `pernix thread open <id> --title <title> --body <text>`. Use `--body-file <file>` instead of `--body` for long text.
- Add `--needs-reply` when you need an answer. Add `--cite <item id>` to cite another item.
- A follow-up replies inside its thread: `pernix thread reply <id> <thread> --body <text>`.
- Close a thread: `pernix thread resolve <id> <thread>`. Open it again: `pernix thread reopen <id> <thread>`.
- Mark a thread read: `pernix thread read <id> <thread>`.

## Project

- A project's charter, standing rulings, context and notes are on the board. Every agent may read them. `<key>` is the item's `project` in `pernix item show <id> --json`; without `--project` the CLI takes the project of the repo at the current directory.
- Read: `pernix project show --project <key>` (charter head, counts, charter conflicts), `pernix project charter --project <key>`, `pernix project rulings --project <key> --json` (active; `--all` adds retired), `pernix project context --project <key>` (paths, links and note titles, one line each; `--full` adds note texts; `pernix project context show --project <key> <id>` one entry), `pernix project history --project <key>` (who changed what; not an event feed).
- Read on demand, never from memory: project changes ring no doorbell and print no watch line.
- No charter, ruling or context yet: an empty view, exit 0, with `repos` at least 1 and no `unreadable`. Go on with the item's description and its rulings, read no other file for them, never ask the human to migrate.
- A read of a known project exits 0. `repos` 0 or a non-empty `unreadable` in `pernix project show --project <key> --json`: project data is unknown; never treat the rulings as empty. `pernix project rulings --project <key> --json` exit 16: no such project; check `<key>` against the item.
- Write, foreman or human only, each with `--key <k>`: `pernix project ruling add --project <key> --quote "<verbatim>"` (`--quote-file <file>` for long text, `--item <id>` when given on that item's thread, `--given <utc>`), `pernix project context add --project <key> --path <path> --why "<line>"` (or `--link <url>`), `pernix project context note --project <key> --title "<line>" --text "<text>"` (`--machine <label>` when it holds for one machine only, `--replaces <id>` to change a note), `pernix project context rm --project <key> <id>`. Exit 18: retry at the next wake with the same `--key`. Exit 16: fix `<key>`.
- `pernix project charter edit` and `pernix project ruling retire` are human only.
- Notes: practical knowledge every agent may read. Title one line of at most 120 B, text at most 2048 B, at most 30 notes per project: `pernix project context note` exit 15 with `the project holds 30 notes` -> merge or remove notes, never a log. `--machine` is a short label you choose, never the host name.
- A note never holds a secret or private data (token, password, user name, home path, private repo name): a public repo's `pernix` branch is on GitHub. A note never overrides a ruling.

## Role agents

- The five built-in roles are `coordinator`, `product`, `architect`, `teamlead` and `qa`. Each start takes agent, model and effort as one unit from the first level that has an entry: one start, item, project, global, built-in (`claude`, `opus`, `medium`).
- Read: `pernix item show <id> --json` lists `roleAgents`, each role's entry and its `level`. `pernix project show --project <key> --json` lists the project entries. The `settings role-agents` form of `pernix` lists the global ones and every earlier global change.
- Set with `--agent <agent>`, and `--model <model>` and `--effort <effort>` when wanted; `--unset` removes the level's entry:
  - Item: `pernix item role-agent <id> <role> --agent <agent>`. The human, the foreman for every role, the item's Coordinator for the four roles below it. The Coordinator's entry is the item's agent, model and effort, set in Draft and Planned only. Where `pernix agents` lists models for the agent, a missing or unlisted model exits 10 `ModelMissing`; so does an effort the model does not list, only while the list is fresh (printed without a `source:` line). `--unset` falls to the project, then global, then built-in entry: it runs the alias `opus` only when that entry names it.
  - Project: `pernix project role-agent <role> --project <key> --agent <agent> --quote "<verbatim>" --key <k>`. Global: the `settings role-agent <role> --agent <agent> --quote "<verbatim>"` form of `pernix`. The human, or the foreman on the human's word.
  - One start: `pernix item start <id> --use-agent <agent>`, or the Coordinator's `pernix role start <id> <role> --spec-file <file> --use-agent <agent>` for the four roles below it, with `--use-model` and `--use-effort` when wanted. The item keeps its own entry.
- An entry the human set: change it, or replace it for one start, only on the human's word, passed verbatim with `--quote`. Without it: exit 10 `HumanWordRequired`. Never write a quote the human did not give.
- A change applies to the next start: a running worker keeps its agent. History keeps actor, time and quote.

## Gates

- A doc outside the item's Auto Approve set waits for the human.
- Do not approve such a doc yourself. Only when the human approved it verbally, record it: `pernix doc approve <id> <doc> --via verbal --quote "<verbatim>"`.
- `--via auto-approve` is only for a doc in the Auto Approve set, and only the foreman uses it.
- Never approve, review or QA work you implemented. An independent agent does it.
- Code Review: run the `pernix-review` skill, then record the result: `pernix review record <id> <report> --verdict <pass|changes-requested> --head <sha> --findings <n>`, `<sha>` the head you reviewed. A push after you read it refuses the record (`StaleHead`): review the new head. Before you review, read the item's rulings (each `ruling` in `history` of `pernix item show <id> --json`) and the active project rulings. A finding that contradicts a ruling is invalid: leave it out of the report and of `--findings`.
- QA records, where `<file>` is a local report and `--case` repeats:
  - `pernix qa run <id> <file> --head <sha> --case <TC<n>=pass|blocked|fail:code|fail:case|fail:env>`
  - `pernix qa waive <id> --run <n> --case <TC<n>> --follow-up <item id> --reason <text>`
- A run names every case id of the approved `test-cases` doc once, else exit 10 `CaseMismatch` naming the id. `fail:case` sends `test-cases` back to `changes-requested`: QA runs again after a new version is approved.
- PR records: `pernix pr ci <id> --head <sha> --ci <pending|green|red:own|red:infra|red:flake>` and `pernix pr verdict <id> <pending|changes|approved>`.
- Merge request (assignee or foreman): `pernix pr merge <id>`. The daemon merges when the verdict is approved on the current head, CI is green and merge is permitted.

## Doorbell

When events wait for you and no watch runs, Pernix sends one Orca message from `pernix`:

```text
subject: pernix: <n> new watch events; run pernix watch --drain
body:    Pernix has <n> new watch events for you. Run: pernix watch --drain
```

- On that message, run `pernix watch --drain`. It prints the lines you missed, acknowledges them, prints `pernix: caught up` and exits 0.
- Lines with the same `<item> <key>/<group>` are repeats. Drop them.
- A line is about an item (`<item> <kind> ...`) or about a message from the human to the foreman (`<message> message ...`, `<message> message-answer ...`), see Messages.
- Claude wakes on the Orca message. OpenCode and agy take the wake at turn end.
- Subscriptions come from auto-watch. To add an item, run `pernix watch --item <id> --drain`.
- Codex is not supported for doorbells: its sandbox blocks `orca`. There is no workaround.
- See `pernix watch --help` for the line format.

## Messages

The human writes to the foreman from the web app. A message id is `ms_` plus 10 hex characters. Only the foreman gets its watch lines.

- Unfinished ones: `pernix message list --json`. One with text, image paths, questions and answers: `pernix message show <id> --json`.
- Foreman only: `pernix message ask <id> --body <text>` (one open question at a time) and `pernix message finish <id> --body <text> --item <item id>` (`--item` repeats, or none). `--body-file <file>` for long text. Finish deletes the message with its images: `show` then answers not-found. Not-found on a `finish` retry after a lost response means it is already finished.
- Cards per column: the `settings cards-per-column <n> --quote "<verbatim>"` form of `pernix`. The human (no quote needed), or the foreman on the human's word; without the quote exit 10 `HumanWordRequired`. Without a number it prints the value and the kept words.

## Exit codes

| code | name | meaning |
|---|---|---|
| 0 | ok | done (`--drain`: caught up) |
| 1 | internal | internal error or stdout closed |
| 2 | usage | bad command or flag |
| 3 | unreachable | daemon unreachable |
| 4 | protocol | CLI and daemon protocols differ: upgrade `pernix` and `pernixd` together; stop and report. `pernix worker dispose` and `pernix worker rm-worktree`: a live dispatch |
| 5 | local | local file or tool failure |
| 6 | replaced | replaced by another watch |
| 10 | rule | the board rules refused the change |
| 11 | store | the daemon's store refused or failed the write |
| 12 | auth | not authorized |
| 13 | not-verified | claim not verified: stop and report, see Claim |
| 14 | channel-not-allowed | command not allowed on this channel |
| 15 | bad-request | the daemon rejected the request |
| 16 | not-found | no such item, thread, file, project, ruling or context entry |
| 17 | too-large | body or file too large |
| 18 | unavailable | the daemon cannot serve it now, for example the repo is not open, or is still opening after `repo login`. The message names the reason and the next step; retry only when it says the repo is still opening or that Pernix tries again by itself |
| 75 | locked | install lock held by another process |

## Never

- Never edit files under `.pernix/` by hand. Use `pernix` commands.
- Never run git commands in `.pernix/`.
- Never set, change or unset the claim variables.
- Never approve, review or QA your own work.
- Never start a Monitor or a background watch.
- Never run `gh pr merge`: the daemon merges.
- The `.pernix/` guard is a seat belt, not a security boundary: a path built at run time passes.
