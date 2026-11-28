---
name: pernix
description: Use the Pernix board through the pernix CLI. Use when an Orca message from pernix says run pernix watch --drain, when a task names an item id (it_ plus 10 hex), or when you create, read or change board items, Spec docs, threads, approvals, reviews, QA or PRs.
---

# Pernix

Pernix is the board. You read and change it only through the `pernix` CLI. Add `--json` to any command when you need to parse its output.

## Reach

- Call `pernix`. When `pernix` is not on PATH, call `"$PERNIX_BIN"` with the same arguments.
- `pernix daemon status` checks the daemon.
- On exit 3 (daemon unreachable), run `pernix daemon start` once. If the command still exits 3, stop and report to the coordinator or human.
- The session bootstrap installs or upgrades the binary and its service at session start. You do nothing for it.
- Never run `pernix daemon install`, `pernix daemon uninstall` or `pernix daemon stop`.

## Claim

- Inside an Orca terminal the CLI sends your claim by itself, from `ORCA_TERMINAL_HANDLE`, `ORCA_PANE_KEY` and `ORCA_WORKTREE_ID`.
- Never set, change or unset those variables.
- When your start prompt gives `PERNIX_AGENT` and `PERNIX_MODEL`, prefix every `pernix` call with them, for example `PERNIX_AGENT=<agent> PERNIX_MODEL=<model> pernix item show <id>`.
- Exit 13 (not verified) means stop and report. Never retry as another identity.

## Items

An item id is `it_` plus 10 hex characters.

- List: `pernix item list --json`. Filter with `--project <key>`, `--repo <key>` or `--text <text>`.
- Read: `pernix item show <id> --json`.
- Create: `pernix item create --type <one-off|spec> --title <title> --project <key> --repo <key> --description-file <file>`.
- Edit: `pernix item edit <id> --title <title>` or `pernix item edit <id> --description-file <file>`.
- Move: `pernix item move <id> --to <status>`, with `--reason <text>` when the move needs one.
- Dependencies: `pernix item dep add <id> <target>` and `pernix item dep rm <id> <target>`. Add `--until <start|implement|merge>` to `dep add` when needed.
- Attach a local file: `pernix item attach <id> <path>`.
- Read the notes on an attachment: `pernix item notes <id> <attachment>`, where `<attachment>` is an attachment id or a stored file name.

## Docs

- The Spec docs are `requirements`, `design` and `tasks`. Write `requirements.md`, `design.md` and `tasks.md` as local files.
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

## Gates

- A doc outside the item's Auto Approve set waits for the human.
- Do not approve such a doc yourself. Only when the human approved it verbally, record it: `pernix doc approve <id> <doc> --via verbal --quote "<verbatim>"`.
- `--via auto-approve` is only for a doc in the Auto Approve set, and only the foreman uses it.
- Never approve, review or QA work you implemented. An independent agent does it.
- Code Review: run the `pernix-review` skill, then record the result: `pernix review record <id> <report> --verdict <pass|changes-requested> --findings <n>`.
- QA records, where `<file>` is a local report and `--case` repeats:
  - `pernix qa cases <id> <file> --path docs/test-cases/<product|feature>/<PATH>`
  - `pernix qa case-review <id> <file> --verdict <pass|changes-requested> --case docs/test-cases/<product|feature>/<PATH>=<pass|changes-requested>[:<NOTE>]`
  - `pernix qa run <id> <file> --head <sha> --case <NAME=pass|blocked|fail:code|fail:case|fail:env>`
  - `pernix qa waive <id> --run <n> --case <NAME> --follow-up <item id> --reason <text>`
- PR records: `pernix pr ci <id> --head <sha> --ci <pending|green|red:own|red:infra|red:flake>` and `pernix pr verdict <id> <pending|changes|approved>`.

## Doorbell

When events wait for you and no watch runs, Pernix sends one Orca message from `pernix`:

```text
subject: pernix: <n> new watch events; run pernix watch --drain
body:    Pernix has <n> new watch events for you. Run: pernix watch --drain
```

- On that message, run `pernix watch --drain`. It prints the lines you missed, acknowledges them, prints `pernix: caught up` and exits 0.
- Lines with the same `<item> <key>/<group>` are repeats. Drop them.
- Claude wakes on the message. OpenCode and agy take the wake at turn end.
- Subscriptions come from auto-watch. To add an item, run `pernix watch --item <id> --drain`.
- Codex is not supported for doorbells: its sandbox blocks `orca`. There is no workaround.
- See `pernix watch --help` for the line format.

## Exit codes

| code | name | meaning |
|---|---|---|
| 0 | ok | done (`--drain`: caught up) |
| 1 | internal | internal error or stdout closed |
| 2 | usage | bad command or flag |
| 3 | unreachable | daemon unreachable |
| 4 | protocol | CLI and daemon versions do not match |
| 5 | local | local file or tool failure |
| 6 | replaced | replaced by another watch |
| 10 | rule | the board rules refused the change |
| 11 | store | the daemon's store refused or failed the write |
| 12 | auth | not authorized |
| 13 | not-verified | claim not verified: stop and report |
| 14 | channel-not-allowed | command not allowed on this channel |
| 15 | bad-request | the daemon rejected the request |
| 16 | not-found | no such item, thread or file |
| 17 | too-large | body or file too large |
| 18 | unavailable | the daemon cannot serve it now, for example the repo is not open |
| 75 | locked | install lock held by another process |

## Never

- Never edit files under `.pernix/` by hand. Use `pernix` commands.
- Never run git commands in `.pernix/`.
- Never set, change or unset the claim variables.
- Never approve, review or QA your own work.
- Never start a Monitor or a background watch.
- The `.pernix/` guard is a seat belt, not a security boundary: a path built at run time passes.
