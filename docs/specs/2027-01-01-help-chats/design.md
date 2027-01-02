---
status: approved
createdAt: 2027-01-01T13:02:28Z
updatedAt: 2027-01-01T13:16:46Z
approvedAt: 2027-01-01T13:16:46Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Help chats 1: the chats and their commands

**Spec ID:** 2027-01-01-help-chats
**Requirements:** [requirements.md](./requirements.md)
**Instructions of the help agent:** [help-instructions.md](./help-instructions.md)

## Overview

`pernixd` stores chats as files, decides what happens to each turn, and runs one help lane that starts, feeds and closes Orca terminals. Shape copied from the doorbell: core decides one job under lock, a thread runs it off lock, result folds back. The agent answers with `pernix chat reply`. Before any identity check, the service asks "does this process come from a help terminal?". If yes, only reads and its own reply pass.

```mermaid
flowchart LR
  H[Human: CLI or web API] -->|send, stop, ...| C[Core: chats.rs, help.rs]
  C -->|one job| L[Help lane, own thread]
  L -->|terminal create, send, wait| O[Orca]
  L -->|terminal.close| O
  O -->|snapshot: terminals, agents, runs| C
  A[Help agent in terminal] -->|pernix chat reply| G{Help check, first}
  G -->|own running turn| C
  G -->|any other change| X[refused]
  C -->|event: chat| P[Open pages]
```

## Code reuse

- **Doorbell lane** (`crates/pernix-api/src/bell.rs:1`, `crates/pernix-orca/src/bell.rs:123`): pattern for lane, CLI caller, restart after panic.
- **Message store** (`crates/pernix-engine/src/messages.rs:28`): folder per id, `tmp-` prefix, id draws. `write_atomic` (`crates/pernix-engine/src/roots.rs:71`).
- **Lookup that knows new handles**: `TermIndex::find(handle, incarnation)` (`crates/pernix-engine/src/verify.rs`), `Identities` (`crates/pernix-engine/src/identity.rs:495`). Not `listed` of the expert wait (`crates/pernix-cli/src/expert_ask.rs:1350`).
- **Orca calls** `terminal_create`, `terminal_wait` (`crates/pernix-cli/src/orca_write.rs:414`, `:442`), send with receipt and replay text (`crates/pernix-cli/src/expert_ask.rs:813`, `:795`): same argv, in the new daemon-side module. `pernixd` may not link `pernix-cli` (`nospawn.rs:146`).
- **Close and focus** `Focus::close`, `Focus::focus` (`crates/pernix-orca/src/focus.rs:45`, `:51`), route `POST /api/terminal/focus`.
- **Start values**: `shell_word` (`crates/pernix-model/src/shell.rs:10`). `check_values` and `opencode_model` move from `crates/pernix-cli/src/role.rs` to `pernix-rules`, callers import them.
- **AI help run** (`pernix_store::assist::Run`, `crates/pernix-api/src/assist.rs:505`), **availability** (`Avail::state`, `assist.rs:345`, the one of the experts; not `Assist::state` `:201`, which answers `NotOffered` outside `AI_HELP_AGENTS`), **entry check** (`set_ai_help`, `crates/pernix-engine/src/core.rs:3311`).
- **Live events** `message()` (`crates/pernix-engine/src/events.rs:504`), `web/src/client/stream.ts:53`.
- **Process chain** (`crates/pernix-api/src/peer/mod.rs`, `ProcInfo`, test seam `App.procs`).

## Components and interfaces

### `pernix-model`: `chat.rs`

Types of files and wire. `ChatId` = `ch_` + 10 hex. `HELP_CHAT_AGENTS = ["claude", "opencode", "antigravity"]` beside `AI_HELP_AGENTS`.

### `pernix-rules`: `help.rs`

- `help_command(agent, model, effort, folders) -> Result<HelpCommand, HelpStartError>`. `HelpCommand` has a private field and no other constructor. No parameter takes free text, so chat text can't reach a start command (R2.9).
- `HELP_COMMANDS`: the `pernix` commands the start options allow (section 6).
- `codex_gate() -> Result<(), &'static str>`: returns `Can't use Pernix yet`. Only place for the later check before each start (R5).

### `pernix-engine`: `chats.rs`

Files, turns, search, seen. All turn changes under the core lock, file first, then memory.

### `pernix-engine`: `help.rs`

Setup state, list of help terminals, limit, idle close, `help_job()`, `fold_help()`, `help_of(handles, claim)`. Constants in one place: `MAX_TERMINALS = 3`, `IDLE_MS = 15 * 60_000`, `REPLAY_MAX = 64 << 10`.

### `pernix-orca`: `help.rs`

Only file that creates a terminal or types into one. `create(folder, title, &HelpCommand)`, `send(handle, text)`, `escape(handle)`, `wait_idle(handle)`, `add_entry(folder)`, `hide_entry`, `unhide_entry`. Argv only, no shell.

### `pernix-api`: `help.rs`, `chats.rs`

Lane with a thread per open help terminal (at most 3), since `terminal wait` blocks. Routes. Help check in the `Who` and `AckWho` extractors.

### `pernix-cli`: `pernix chat`, `pernix settings`, check before local acts

Check: section 2, "Commands that act without the service".

| Command | Who |
| --- | --- |
| `chat setup [--agent <a> [--model --effort]]`, `chat setup --status` | human; foreman with `--quote`, also for the agent. `--status`: human, foreman, Help |
| `chat new [--agent --model --effort] [<text>\|-]` | human |
| `chat send <chat> <text>\|-` | human |
| `chat list [--archived]`, `chat read <chat> [--before <n>]`, `chat search <words> [--archived]` | human, foreman, Help |
| `chat archive`, `chat activate`, `chat stop`, `chat again <chat>` | human |
| `chat delete <chat> [--yes]` | human. Asks on a terminal; without one `--yes` is needed |
| `chat agent <chat> --agent <a> [--model --effort]` | human |
| `chat reply <chat> --question <n> [--note] [--source <kind>:<value>]... [--item <id>]...` | help agent of that chat. Text from stdin only |
| `settings help-chats`, `settings form-help` | as `settings ai-help` today. `ai-help` stays as hidden alias of `form-help` |

`chat reply` while the service is down (R14.3): CLI repeats the same request with the same `--key` for up to 2 minutes, then exit 3 and the text "Pernix is not running. Run the same command again."

## 1. ADR: what the service may start

Path: `docs/adr/0001-service-starts-help-terminals.md` (folder is new). Full text:

> # ADR 0001: The service starts terminals for Help
>
> **Status:** accepted with spec 2027-01-01-help-chats.
>
> **Context.** Until now `pernixd` started no terminal. The command line of a calling agent did it. A question from a browser or from the human has no such caller. A background run without a terminal would count as the human and could not show a permission question.
>
> **Decision.** `pernixd` may do these things in Orca for Help, and only from `crates/pernix-orca/src/help.rs`, called only by the help lane:
>
> 1. Add one folder entry for `~/.pernix-help`, hide it and show it again.
> 2. Create a terminal in that folder, with a command that `help_command` builds from a fixed text per agent and checked values: model, effort and, for Antigravity, the folders of the projects.
> 3. Type into a terminal that it recorded itself: a question with its chat's earlier messages, or Escape.
> 4. Close a terminal that it recorded itself.
>
> At most three such terminals exist, counting those being started and the one of setup. A failed start or send is repeated at most once.
>
> **Forbidden.** Any other folder or worktree. Any other command. Text from a chat, an item or a file in a command, in an environment variable or through a shell: it is passed as one argument to `orca terminal send`. `worker-start`, tasks, runs and every other orchestration write. Typing into or closing a terminal that the service did not record. Starting Codex, until its check exists.
>
> **Rights.** Start options are for comfort: they avoid questions. They protect nothing. The service itself refuses what Help may not do.
>
> **Accepted limit.** Orca workers that Help started against its instructions go on when a turn is stopped or its terminal closed. They have no rights on the board. Ending them would mean writing into runs that the service did not make. Where an agent program can limit commands, the start options allow no `orca` command.
>
> **Consequences.** A fault can open terminals, so the limit is counted in one place. The tests in `nospawn.rs` keep the line for everything else. Help runs as the user with a shell: a process fully detached from its terminal, or a command typed into another plain terminal, still counts as the human.

### `crates/pernix-daemon/tests/nospawn.rs`

| Test | Change | Still holds |
| --- | --- | --- |
| `engine_and_api_spawn_nothing` `:35` | none | engine and api spawn no process |
| `daemon_dependency_graph_excludes_writer` `:146` | none | `pernixd` doesn't link `pernix-cli` |
| `daemon_sources_never_name_worker_start` `:202` | none | no worker start |
| `only_bell_writes_to_orca` `:326` | renamed `only_bell_and_help_write_to_orca`. `BELL`: `"send"`. New `HELP` = `pernix-orca/src/help.rs`: exactly `"create"`, `"send"`, `"add"`, `"hide"`, `"unhide"`, and no `"orchestration"` in that file. `WRITE_VERBS` gains `"hide"`, `"unhide"` and the pair `"repo", "add"` | every other verb and file fails, self-test with planted lines extended |
| new `only_the_help_lane_calls_help_writes` | `pernix_orca::help` named only in `pernix-api/src/help.rs` | no route starts a terminal by itself |

`docs/architecture/watch-doorbell.md:84`: "three things" becomes a list with Help as fourth and a link to the ADR. The opening sentence "It is the daemon's only Orca CLI write" gets "besides Help". New `docs/architecture/help-chats.md` holds the limits of R6.12.

## 2. Rights

### How a help terminal is recognised

`<data>/help/terminals.json`, one entry per help terminal:

```json
{"v":1,"terminals":[{"for":"ch_0a1b2c3d4e","handle":"term_A","later":["term_B"],"incarnation":"inc-1","pane":"t1:l1",
  "procs":[[4711,1798800000]],"folders":[],"boot":"5F2C…","at":1798800000000}],
 "starting":[{"for":"setup","before":["term_X"],"at":1798800000000}],
 "runs":["run_9"]}
```

Order inside `Who` and `AckWho` on the CLI listener, after the token, before `seat` and before the claim:

1. List empty: nothing more happens, every caller as today.
2. New `peer::handles`: collect `ORCA_TERMINAL_HANDLE` from the exec environment of the caller, all its ancestors and the session leader. A child can't change what its ancestor was started with. The agent program itself always shows it, and it keeps the first handle after an Orca restart.
3. One of these, or the claim's handle or pane, belongs to an entry: caller is Help, whatever it claims.
4. Else the caller's terminal has a worker row in one of `runs`: caller is a worker of Help (R6.15).
5. Else: `seat`, claim and foreman test as today. One addition, only while a help terminal is open: see "The gap until Orca lists a run".

Step 3 needs no Orca: list and process chain are local. So it holds while Orca is down and after a service restart (R6.6).

`Who` gains `help: Option<HelpSeat { chat, worker }>`. Gate in the extractor, fails closed: Help passes `GET` except `/api/events`, `POST /api/render`, and `POST /api/chats/{id}/reply`. A worker of Help passes the `GET` routes an agent may read, no chat route. All else: 403, code `read-only`, "Help can't do this. Only the person can." `late_foreman` never runs for Help.

- **Entry written** before any question is typed. `starting` is written before `terminal create`, so a crash between both leaves a trace (R14.6).
- **Entry removed** when the service closed the terminal, or when a complete, fresh terminal list no longer has its incarnation. From then on a reused handle or pane has normal rights (R6.8).
- **`runs`**: on each Orca snapshot, runs whose coordinator is a handle of an entry or of a worker of such a run. Kept until Orca no longer lists the run. A terminal counts unless an unsettled row of another run names it.

### Cases

Tests `H*` in `crates/pernix-daemon/tests/help_rights.rs`, fake process table and fake Orca. Each row is one case of one table test, unless noted.

| No. | Case | Today | After | Test |
| --- | --- | --- | --- | --- |
| H1 | Person in a terminal outside Orca, Help works (R6.13) | human | human | H1 |
| H2 | Person types in a plain Orca terminal, Help works | human | human | H2 |
| H3 | As H2, Orca restarting or slow | refused, `agent-state-unknown`, for a pane without claim | same | H3 |
| H4 | Normal agent with claim, Orca fresh | agent | agent | H4 |
| H5 | Normal agent with claim, Orca restarting or slow | known process: agent from last read. Unknown: retry text | same | H5 |
| H6 | Normal agent, chain of processes unreadable, with claim | claim is checked | same | H6 |
| H7 | Any caller, chain unreadable, no claim | refused, `peer-unknown` | same (R6.7) | H7 |
| H8 | Foreman while Help works | foreman | foreman | H8 |
| H9 | Help agent with its claim | agent, may write | Help | H9 |
| H10 | Help agent without claim | refused | Help, reads and replies | H10 |
| H11 | Help agent, own process without Orca variables, or without both | agent or refused, by chain | Help, through its ancestor | H11 |
| H12 | Help agent with claim of another terminal or of the foreman | that agent | Help | H12 |
| H13 | Help agent coordinates an Orca run | foreman | Help | H13 |
| H14 | Worker of that run, and a worker of the worker | agent | changes and chat replies refused | H14 |
| H15 | H9 to H12 after an Orca restart with new handle | agent | Help | H15 |
| H16 | H9 to H12 after a service restart, Orca down | `orca-unavailable` | Help: reads and reply work | H16 |
| H17 | Help terminal closed, handle or pane reused by a normal agent | agent | agent | H17 |
| H18 | First handle of a live help terminal now belongs to another terminal | agent | process in `procs`: Help. Another known process: as today. No process recorded yet: change refused with reason (R6.7) | H18 |
| H19 | Help calls the API without the CLI | as its seat | Help, same code path | H9 with raw request |
| H20 | Every route and method in `ROUTES` as Help | mixed | refused except the allowed ones | `help_is_read_only`: walks `ROUTES`, compares board, settings and chat files before and after |
| H21 | Reply by human, foreman, other agent, Help of another chat, setup terminal | no such route | refused | H21 |
| H22 | Fully detached process, or text typed into another plain terminal | human | human, accepted limit (R6.12) | none, in the docs |
| H23 | Worker in the gap: a) with claim, b) without claim, c) coordinates its own run, runs newer than workers in the snapshot | a) agent, b) refused, c) foreman | a) agent, b) refused, c) agent, then Help's worker once both are read | H23 |
| H24 | New foreman starts while a help terminal is open | foreman after a read | foreman once runs and workers are both read | H24 |
| H25 | Each command of `acts_here`, as Help: service up, and service down with its handle in the file | acts | refused, no call in the log of the fake Orca, no call of the service manager | `help_local_acts` in `crates/pernix-cli/tests/help.rs` |
| H26 | The same commands by the person and by a normal agent, service up and down | act | act | same test |

Only rows H9 to H16, H18, H21, H23 to H25 change. All concern a help terminal or its workers, except H24: one more read.

### The gap until Orca lists a run

Accepted by the foreman (L1): a worker of a new run is recognised once Orca's list shows that run. First contact of an unknown process already forces a read (`needs_read`, `identity.rs`). With an open help terminal that read also waits for runs. In the gap the worker has at most the normal rights of an agent:

- **Never the human.** Its process chain shows an Orca terminal and an agent program, so `seat` gives `Agent` (`routes.rs:983`). Without a claim: refused, `in-orca-terminal-without-claim`. Dropped variables change nothing, the ancestor still shows them. An agent program that Pernix doesn't know: RR3 of `peer/mod.rs`, as for every agent today.
- **Never the foreman through the run of Help.** It is a worker there, not the coordinator.
- **Never the foreman through a run of its own.** `is_foreman` needs its handle as coordinator, no unsettled dispatch and no open assignment (`verify.rs:174`). Its own dispatch is older than any run it can make. So a complete snapshot that shows the run also shows the dispatch, and with it the run of Help: then step 4 refuses it. Left is a snapshot with new runs beside older workers. Therefore, while a help terminal is open, a handle first seen as coordinator after that terminal opened counts as foreman only from a snapshot whose runs and workers were both read, complete, after that first sight. A miss forces one read, as `late_foreman` does today.
- **Cost for others.** A foreman known before the help terminal opened: none. A new foreman: at most one more read, as with `late_foreman`.

### Commands that act without the service

The gate sees only requests. These commands act on the computer or in Orca by themselves:

| Command | Acts by itself | Refusal without this check |
| --- | --- | --- |
| `daemon install`, `uninstall`, `start`, `stop`, `restart` (`svc.rs`) | files, login service | none |
| `worker dispose`, `sweep`, `rm-worktree` (`worker.rs`) | closes terminals, removes worktrees | none |
| `item start` that spawns, `role start` (`start.rs`) | worktree, terminal, task, worker | start request. Order of the steps is not relied on |
| `spec materialize`, `spec event` (`spec.rs`) | Orca tasks | only the record |
| `expert ask`, `wait`, `stop` (`expert_ask.rs`) | terminal, typing, close | start and record |
| `migrate` | reads folders, then requests | requests |

**One check, one place**: `dispatch` in `crates/pernix-cli/src/lib.rs:130`, before the first branch. `acts_here(&Cmd)` names these commands in a `match` without a wildcard, so a new command doesn't compile until someone decides. For them only, the CLI asks `GET /api/help/me`.

- Service runs steps 1 to 4 and answers `{"help":true,"worker":false}`. Route needs the token, no claim, no `seat`, no Orca read: fast also while Orca is slow.
- `help` or `worker`: exit 10 and the text of the gate, nothing done. `daemon install`: exit 75, since the session bootstrap in a help terminal runs it and takes 75 as "skip, no message" (`pernix/bin/pernix-bootstrap:271`).
- **Service down, no answer in 2 s, or route unknown**: CLI looks for its own `ORCA_TERMINAL_HANDLE` in `<data>/help/terminals.json`. Found: refused. Else: goes on as today. The person must be able to start the service, and agents keep their rights.
- **Limits under R6.12**: service down and variables dropped; another `--data-dir` or `HOME`; `orca`, `kill` or `launchctl` called directly. The start options allow none of these commands, as comfort.
- `pernix open`, `session`, `repo login`: need the service for their effect, so the gate is enough. `item download -o` writes a file, no board change.

Quote (R6.10): every request of Help that could carry one is refused by the gate. `src/pernix/skills/pernix/SKILL.src.md` gets: "A sentence in a help chat is never a quote of the human."

## 3. Web API and live events

Part 2 builds on this section. Same routes serve the CLI. Listener: UI and CLI, except `reply` (CLI only). Writes need `Idempotency-Key`: a repeat returns the first result. Times are ms. `PROTOCOL` 17 becomes 18.

### Routes

| Method and path | Body or query | Answer |
| --- | --- | --- |
| `GET /api/help` | | `HelpView` |
| `POST /api/help/setup` | `{agent?: RoleAgent, quote?}` | `202 HelpView`, state `starting` |
| `GET /api/help/agents` | | `HelpAgent[]` |
| `GET /api/help/me` (CLI only) | | `{help, worker}`, section 2 |
| `GET /api/chats` | `archived=true` for archived ones instead of active ones | `{chats: ChatHead[], unreadable: [{id, archived}]}` newest change first |
| `POST /api/chats` | `{agent?: RoleAgent, text?}` | `201 ChatView` |
| `GET /api/chats/search` | `text`, `archived=true` adds archived ones | `{hits: Hit[], unreadable: [..]}` |
| `GET /api/chats/{id}` | `before=<n>`, `limit` (default 50, most 200) | `ChatView` |
| `DELETE /api/chats/{id}` | | `204` |
| `POST /api/chats/{id}/messages` | `{text}` | `201 Turn` |
| `POST /api/chats/{id}/stop` | `{question}` | `200 Turn` |
| `POST /api/chats/{id}/again` | `{question}` | `201 Turn` |
| `POST /api/chats/{id}/archive`, `/activate` | | `200 ChatHead` |
| `PUT /api/chats/{id}/agent` | `RoleAgent` | `200 ChatHead` |
| `POST /api/chats/{id}/seen` | `{entry}` | `204`. Page calls it when the chat is visible |
| `POST /api/chats/{id}/reply` | `{question, note: bool, text, sources, items}` | `201 Turn` |
| `GET`, `PUT /api/settings/help-chats` | `{entry: RoleAgent\|null, quote?}` | `AiHelpView` |
| `GET`, `PUT /api/settings/form-help`, `GET /api/settings/form-help/state` | as `ai-help` today | as today |
| `POST /api/terminal/focus` (exists, UI only) | `{handle}` | `204` |

`seen` is a `POST` of its own: a `GET` that changes something would mark answers that a hidden window loaded. `pernix chat read` of the human sends it after printing. Foreman and Help are refused there (R13.8).

### Data

```json
// HelpView. state: "unsupported" | "not-set-up" | "starting" | "waiting" | "ready" | "no-agent". terminal: only in "waiting"
{"state":"unsupported","agent":null,"terminal":null,"reason":null,"text":"Help doesn't work on Windows yet.","agents":[]}
{"state":"starting","agent":"claude","terminal":null,"reason":null,"text":"Claude is starting.","agents":[]}
{"state":"waiting","agent":"claude","terminal":"term_A","reason":null,
 "text":"Claude asks once whether it may work in this folder. Choose Yes at the computer.","agents":[]}
{"state":"not-set-up","agent":"claude","terminal":null,"reason":"Claude was closed before it was ready.","text":"Set up Help.","agents":[]}
{"state":"no-agent","agent":null,"terminal":null,"reason":null,"text":"No agent can run Help.",
 "agents":[{"agent":"claude","usable":false,"reason":"Not signed in"},{"agent":"codex","usable":false,"reason":"Can't use Pernix yet"}]}

// HelpAgent. Models and efforts: GET /api/agents, as today. note: sign-in can't be read, agent may be chosen
{"agent":"opencode","usable":true,"reason":null,"note":"Pernix can't check the sign-in"}

// ChatHead. terminal and wait: of the newest turn, only while it waits at the computer, else null
{"id":"ch_0a1b2c3d4e","title":"Where is the limit of open items","archivedAt":null,"openedBy":{"kind":"human"},
 "agent":{"agent":"opencode","model":null,"effort":null},"createdAt":1798800000000,"changedAt":1798800060000,
 "lastEntry":3,"state":"waiting-at-computer","wait":"permission","terminal":"term_A","newAnswer":false}

// ChatView = head + entries, oldest first. earlier: older ones exist, load with before=<first n>
{"chat":{"id":"ch_0a1b2c3d4e","...":"ChatHead"},"earlier":false,"entries":[
 {"n":1,"kind":"turn","question":{"by":{"kind":"human"},"at":1798800000000,"text":"Where is the limit?","again":null},
  "state":"answered","queued":false,"notes":[{"at":1798800004000,"text":"I am looking in Settings."}],
  "answer":{"by":{"kind":"help"},"agent":{"agent":"claude","model":"opus","effort":"medium"},"at":1798800009000,
   "text":"In **Settings**.","html":"<p>In <strong>Settings</strong>.</p>","taken":null,
   "sources":[{"kind":"page","path":"/settings"},{"kind":"item","id":"it_d91e4d3f3a"},{"kind":"file","path":"/p/weather/docs/limits.md","line":12,"label":"weather/docs/limits.md"}],
   "items":["it_d91e4d3f3a"]},
  "reason":null,"detail":null,"wait":null,"terminal":null},
 {"n":2,"kind":"agent","at":1798800020000,"from":{"agent":"claude","model":"opus","effort":"medium"},"to":{"agent":"opencode","model":null,"effort":null}},
 {"n":3,"kind":"turn","question":{"by":{"kind":"human"},"at":1798800030000,"text":"And the default?","again":null},
  "state":"waiting-at-computer","queued":false,"notes":[],"answer":null,"reason":null,"detail":"OpenCode waits for a permission.","wait":"permission","terminal":"term_A"}]}

// Hit. where: "title" | "question" | "note" | "answer"
{"chat":"ch_0a1b2c3d4e","title":"Where is the limit of open items","archived":false,"changedAt":1798800060000,"archivedAt":null,
 "where":"answer","entry":1,"snippet":"In Settings."}
```

- Turn `state`: `waiting-to-start`, `working`, `waiting-at-computer`, `answered`, `stopped`, `no-answer`. `queued: true`: waits for a free terminal.
- `wait`, in `Turn` and `ChatHead`: `WaitKind` (`crates/pernix-model/src/wire.rs:998`): `trust`, `permission`, `sign-in`, `other`. Set exactly while `state` is `waiting-at-computer`, `null` in every other state. Question about the folder: `trust`. Made by `wait_kind` (`crates/pernix-engine/src/waits.rs:39`) from what Orca reports. A reason Orca doesn't name gives `permission` or `other`, never a guess. `detail` stays the sentence for the person.
- `changedAt`, `archivedAt` of a `Hit`: same values as in the `ChatHead`. `archivedAt` is `null` exactly when `archived` is `false`.
- `label` of a source of kind `file`: text to show. Made by the service when it accepts the reply, and stored. `path` in a repo on the board: name of the repo, `/`, path in the repo. Deepest repo wins. Else, also for a path with `..`: the full path. `path` always stays whole. Repo removed or renamed later: answer keeps its label. `label` is no input of `reply`.
- `question` in a path body and in `reply` is the entry number `n`.
- `answer.taken`: `null`, `"last-message"` or `"last-message-cut"` (R9.3).
- `reason` of `no-answer`: `agent-missing`, `not-signed-in`, `could-not-start`, `ended`, `terminal-closed`, `orca-unreachable`, `computer-restarted`, `no-text`, `help-not-ready`. `detail` is the sentence for the person.
- `newAnswer`: an `answered` or `no-answer` entry above the stored `seen`.
- **`POST /api/help/setup`**, in this order. Step 4 runs off the core lock, since the sign-in check starts a process. Steps 5 and 6 run under one lock, after 3 is looked at again:
  1. Who: human, or foreman with `quote`. The quote covers setup and `agent`, which the foreman may pass whole: agent, model, effort. Without it: refused as in `set_ai_help`.
  2. Windows: `windows`. Orca not reachable: `orca-unreachable`.
  3. A setup runs (`starting`, `waiting`): `202` with its `HelpView`. Nothing checked, stored or started, a sent `agent` is ignored. `HelpView.agent` names the one that runs.
  4. Check `agent`, else the setting "Help chats": entry check of the setting, then a known reason of section 6. Fails: `agent-unusable`, nothing stored, nothing starts.
  5. `agent` given: store it as "Help chats" with who and quote, as `PUT /api/settings/help-chats` does.
  6. Store state `starting`, send event `help`, answer. Then the lane starts.

  Setting can't be written: `503 unavailable`, nothing starts. `setup.json` can't be written after it: same, and the setting stays. A start that fails later also leaves the setting.
- **`starting`** begins at step 6 and ends with `waiting`, `ready` or `not-set-up` with reason. Every page and the CLI read the same state. It survives a restart of the service (section 5, "Setup"). Questions are refused with `help-not-ready`.
- **`unsupported`**: always and only on Windows, whatever `setup.json` holds. Never stored.
- **Show in Orca**: page sends `terminal` to `POST /api/terminal/focus`. The service always gives the current handle. Remote sessions get the handle too; part 2 shows the button only on the computer.
- Items as cards: ids only. Page reads and updates them as on the board.

### Live events

On the UI stream only, through the event ring, so a reconnect gets what it missed or `resync` (exists).

```text
event: chat
data: {"chat":"ch_0a1b2c3d4e","change":"turn","entry":3}

event: help
data: {}
```

`change`: `created`, `turn`, `title`, `agent`, `archived`, `active`, `seen`, `deleted`. A new `wait` is a `turn` change. `help` comes at each change of `HelpView`, `starting` included. Page rereads `GET /api/chats/{id}?before=<entry+1>&limit=1`, the list, or `GET /api/help`. CLI streams don't get them, no watch line, no bell (R13.6).

### Errors and refusals

Form as today: `{kind, message, detail}`. Refusals of this part are one new `RuleError` variant, `chat`, so the CLI exits 10 without new code: `{"kind":"rule","message":"An answer is running. You can stop it.","detail":{"rule":{"chat":{"code":"turn-runs"}}}}`. Page reads `code`.

| Status | `code` | When |
| --- | --- | --- |
| 409 | `turn-runs` | send, again or agent change while a turn runs |
| 409 | `no-turn` | stop without a running turn |
| 409 | `not-repeatable` | again on an entry that is not the newest, or not `stopped` or `no-answer` |
| 409 | `late` | reply to a turn that is over |
| 409 | `not-archived` | delete of an active chat |
| 409 | `help-not-ready` | send, new with text, again. Carries `help: HelpView`. Message names `pernix chat setup` |
| 409 | `agent-unusable` | choosing an agent, model or effort that can't be used, also setup with it, with its reason |
| 409 | `orca-unreachable` | setup while Orca isn't reachable. "Pernix can't reach Orca. Open Orca and try again." State stays as it was |
| 409 | `windows` | setup, send, new, again. "Help doesn't work on Windows yet." |
| 422 | `bad-source` | source or item malformed, or item not on the board. Message says which and why |
| 403 | `read-only` | any other change by Help or its workers |

Existing errors, unchanged: `404 not-found` (no such chat, or deleted; exit 16), text blank or over 65536 B (`TextError`; exit 10), `actor-not-allowed` (wrong person or agent for a chat route; exit 10), `503 unavailable` (file can't be written, chat unreadable; nothing was sent; exit 18).

## 4. Chat files

```text
<data>/chats/<ch_id>/chat.json          head
<data>/chats/<ch_id>/000001.json        one file per entry: a turn or a change of agent
<data>/help/setup.json, terminals.json
```

```json
// chat.json
{"v":1,"id":"ch_0a1b2c3d4e","title":"Where is the limit","titleBy":"first-words","openedBy":{"kind":"human"},"createdAt":1798800000000,
 "archivedAt":null,"agent":{"agent":"claude","model":"opus","effort":"medium"},"seen":1,"key":"k1"}
// 000001.json
{"v":1,"n":1,"kind":"turn","key":"k2","question":{"by":{"kind":"human"},"at":1798800000000,"text":"…","again":null},
 "state":"working","sent":{"at":1798800001000,"handle":"term_A","boot":"5F2C…"},"tries":1,"notes":[],"answer":null,"reason":null,"wait":null}
```

- **Waiting turn**: `wait` is stored with the state, so it is there after a restart before the first Orca read. Stored source of kind `file` holds its `label`.
- **Place**: data dir of Pernix, outside every repo. Folder mode 0700 on Unix.
- **Atomic**: one file per change, temp file, fsync, rename (`write_atomic`). New chat: built as `tmp-<id>`, renamed when complete. Delete: renamed to `tmp-<id>`, then removed. Load removes `tmp-*`.
- **Order**: file first. Failure: refused, nothing in memory, nothing sent (R1.6).
- **Damaged**: bad JSON, missing number or unknown `v`: whole chat is `unreadable` with its id. Files untouched, no write into it, all others served (R1.5). Can be deleted by the human only if its head is readable and archived. Otherwise he removes the folder by hand.
- **Versions**: `v` per file. Unknown fields are kept out of view and ignored, so parts 3 to 6 add fields without a new `v`.
- **Author** (R1.8): `{"kind":"human"}`, `{"kind":"help"}`. Part 6 adds `{"kind":"agent","handle":"term_…","agent":"codex","model":null}`. An unknown `kind` reads as "another agent", not as damage.
- **Memory**: heads only. Entries are read on demand. Search reads files off the core lock, active chats, or all with `archived` (R8.2). Match: lower case of both, part of text.

## 5. Life of a help terminal and of a turn

### Turn

| State | Event | Next | Action |
| --- | --- | --- | --- |
| none | send, again, new with text | waiting to start | store; title; archived chat becomes active |
| waiting to start | free place, oldest question first | same | start terminal, or use the idle one |
| waiting to start | limit reached, one idle | same | close the one idle longest, start |
| waiting to start | limit reached, none idle | same, `queued` | wait |
| waiting to start | agent known to be missing or signed out | no answer | nothing started |
| waiting to start | agent asks about the folder or a permission | waiting at the computer | `wait` `trust` for the folder, else by Orca. `terminal` given. Question not yet sent |
| waiting to start | start or send failed, `tries` 1 | same | once more |
| waiting to start | failed, `tries` 2 | no answer, `could-not-start` | close terminal |
| waiting to start | stop | stopped | question is never sent |
| waiting to start | agent idle | working | write `sent`, then type the question |
| working | typing definitely failed | waiting to start | clear `sent`, count the try |
| working | Orca shows a permission or a question | waiting at the computer | `wait` by Orca |
| waiting at the computer | Orca shows another kind | same | new `wait`, event |
| waiting at the computer | agent works again | working, or waiting to start when not yet sent | `wait` `null`, as on every way out |
| working, waiting at the computer | answer | answered | |
| same | stop | stopped | see Stop |
| same | agent idle since `sent`, no answer, has text | answered, `taken` | last message |
| same | agent idle, no text | no answer, `no-text` | |
| working | agent never began: send ended without the start of a turn, then two fresh reads show it idle since before `sent` | no answer, `could-not-start` | not typed again |
| same | complete fresh list without the terminal | no answer, `terminal-closed`, or `ended` when the agent ended by itself | entry removed |
| same | Orca unreachable | unchanged | wait (R9.11) |
| same | service starts, same boot | unchanged | look at the next Orca list |
| same | service starts, other boot | no answer, `computer-restarted` | entry removed |
| waiting to start | Orca unreachable at start | no answer, `orca-unreachable`, after the one retry | |
| waiting to start | service or Mac restarted, no `sent` | same | started and sent once |
| answered, stopped, no answer | reply | unchanged | refused, `late` |

- **Begun** = `sent` is written. It is written before the typing. A definite error of `orca terminal send` clears it and counts as a failed try. An unclear result (timeout, lost connection, crash of the service) leaves it: the question counts as sent and is never typed again by itself. Worst case: "No answer" and "ask again", never a double question (R9.6).
- **Agent idle** = agent row not `working`, `waiting` or blocked, with `state_started_at` after `sent.at`.
- **Exactly one wins** (R10.6): answer and stop both change the turn under the core lock.
- **Boot**: `kern.bootsessionuuid` on macOS, `/proc/sys/kernel/random/boot_id` on Linux.

### Help terminal

| State | Event | Next |
| --- | --- | --- |
| none | needed by a turn or setup, place free | starting: write folder, `starting`, `terminal create`, write entry |
| starting | agent idle | open: question typed. OpenCode: pause of its table entry first (`settle`, `role.rs:421`) |
| starting | agent asks a person | working, never closed by limit or idle time |
| open, turn runs | turn over | idle since now |
| idle | next question, same agent, folders covered | used again |
| idle | agent changed, or Antigravity lacks a project folder | closed, new one with replay |
| idle | 15 minutes on the service clock, or limit | closed |
| any | chat deleted | closed |
| any | Orca restart, row found by handle or incarnation | same, new handle added to `later` |
| any | gone from a complete fresh list | none, entry removed |
| service start | entry without chat, or a terminal with an agent in the help folder that is not in `before` of a `starting` mark and has no entry | closed (R14.6) |

- **Limit** counts entries plus `starting`.
- **Typed text**: first line `Chat <id>, question <n>.`, so text never begins with `/` or `!`. Control characters except line end and tab are removed. New terminal: earlier messages before the question, newest up to 64 KB. Older ones: one line that names `pernix chat read <id>`.
- **Stop**: state first, then Escape (`orca terminal send --text <ESC>`), twice for OpenCode as in the live test. Two later fresh reads still show `working`: close. Question about the folder open, or send not finished: close at once. Next question waits for an idle agent or a closed terminal.

### Setup

`setup.json`: `{"v":1,"state":"starting","agent":{"agent":"claude","model":"opus","effort":"medium"},"reason":null,"repo":null,"tries":0}`. Stored states: `not-set-up`, `starting`, `waiting`, `ready`. One run at a time.

1. Request: order of section 3. State `starting` is stored before anything is done.
2. Make `~/.pernix-help`, refuse if it lies in a git repository. Write files.
3. `orca repo list`: entry with that path is reused, shown again if hidden. Else `orca repo add --path <folder> --kind folder --json`.
4. Start the agent, `tries` counted before it. No free place: state stays `starting` until one is free. Agent asks: state `waiting`, kept until the agent is idle. Idle: close, hide the entry if allowed (section 9), state `ready`.
5. Step 2, 3 or the second try of 4 fails, or terminal gone before idle: `not-set-up` with reason.

Service starts and finds `starting` or `waiting`. State shows unchanged until the next complete Orca list:

| `terminals.json` | Then |
| --- | --- |
| entry for `setup`, terminal lives | run goes on at step 4, no second start |
| entry for `setup`, terminal gone, or other boot | `not-set-up` with reason |
| no entry, with or without `starting` mark | orphan closed as in the table above. `tries` below 2: again from step 2, state `starting`. Else `not-set-up` with reason |

Orca not reachable meanwhile: state stays, as for a turn. `waiting` never goes back to `starting` in the first row.

Files in the folder, written at each start of a help terminal (foreman's decision, R3.10): `AGENTS.md` and `CLAUDE.md` with part A of the approved text, and `manual/`: `pernix.md` from `README.md`, `commands.md` from `pernix/skills/pernix/SKILL.md`, `foreman.md` from `pernix/agents/pernix-foreman.md`, `coordinator.md` from `pernix/skills/pernix-coordinator/SKILL.md`. All compiled in with `include_str!`, as `crates/pernix-cli/src/role.rs:29` does. Shipped text lives in `src/pernix/help/AGENTS.md`. A test compares it with part A of `help-instructions.md` while both exist (R15.4).

The help folder is a parameter of the service, so tests use a scratch one. The System page leaves this folder out of its list of repos.

## 6. Start options and availability

| Agent | Command | Proven |
| --- | --- | --- |
| Claude | `claude --permission-mode dontAsk --allowedTools 'Read' 'Grep' 'Glob' 'Bash(pernix item show *)' … --model <m> --effort <e>; exit` | mode, `Read`, a rule for one command. Reply form and `--help` rule: C2 |
| OpenCode | `OPENCODE_CONFIG_CONTENT=<json> opencode --standalone; exit` | without rules. Rules: C2 |
| Antigravity | `agy --mode accept-edits --settings '{"permissions":{"allow":["command(pernix item show)",…,"read_file(<folder>)",…]}}' --model <m> --effort <e>; exit` | mode, both kinds of rules, one command. Reply form and `--help` rule: C2 |
| Codex | none: `codex_gate()` refuses | |

OpenCode rules, last match wins, beside the model in `agents.build`:

```json
"permissions":[{"action":"edit","resource":"*","effect":"deny"},{"action":"shell","resource":"*","effect":"deny"},
 {"action":"shell","resource":"pernix item show *","effect":"allow"}]
```

- **`HELP_COMMANDS`**, one list for all three, each as a rule of its own, never `pernix *`:
  - reply: `chat reply`
  - read: `chat list`, `chat read`, `chat search`, `item list`, `item show`, `item notes`, `project show`, `project charter --project`, `project rulings`, `project history`, `expert list`, `expert show`, `expert log`, `message list`, `message show`, `agents`, `system`, `daemon status`
  - help: `pernix --help` and `pernix * --help`
- List is wider than the examples in the instructions: R4.2 wants no question when Help reads the board, and the instructions send it to `--help` for more commands. Commands that read without and write with arguments (`limit`, `settings …`, `project context`) are left out.
- Test: each entry except `chat reply` is a form of `crates/pernix-cli/src/forms.rs:167` that only reads, no writing form starts with its words (`project charter edit` would with `project charter`), and none is in `acts_here`.
- No `orca` rule anywhere. Claude denies it, OpenCode denies it, Antigravity asks the person. OpenCode checks each part of a chained command, but lets `pernix item show x > file` pass (expert answer of it_fc23692c72). All of this is comfort, no right rests on it (R6.9).
- No flag from the person's own permission setting in Orca is added.
- **Project added later** (R4.2): entry keeps the folders it was started with. Before each question the service compares them with the repos in the Orca snapshot. One is missing: close the idle terminal, start a new one with replay. Claude and OpenCode need no folders.
- Folder names go through `shell_word`. A folder with a control character is left out.

### Availability (R3.3, R4.3)

`codex_gate()` first. Then `Avail::state(matrix, agent, found)` (`crates/pernix-api/src/assist.rs:345`), the check experts use, unchanged. It takes "installed" from Orca's list of agents, so no new lookup for OpenCode.

| Agent | "Not installed" | "Not signed in" |
| --- | --- | --- |
| Claude | not in Orca's list | `claude auth status --json`, `loggedIn: false` |
| Antigravity | not in Orca's list | `agy login --status`, exit 1 |
| OpenCode | not in Orca's list | never known: no `Spec` in `crates/pernix-store/src/assist.rs:100` |
| Codex | "Can't use Pernix yet" | same |

- **`Unknown`** (sign-in unreadable, program not found by the service, Orca's list old or missing): usable, with the `note`. Start is tried. Nothing is refused on a guess, and "no usable agent" needs a known reason for each agent.
- A missing program then ends its terminal at once (`; exit`): "No answer", `ended`.
- **OpenCode not signed in.** What its screen does then is not verified. All ways end visibly:
  - Orca reports that it waits for a person: waiting at the computer, with "Show in Orca".
  - It fails and goes idle: "No answer", `no-text`.
  - It never begins: "No answer", `could-not-start`. The send uses `orca terminal send … --wait-submit 30`, which only watches and never types twice.
  - For OpenCode the sentence of both "No answer" cases adds: "It may not be signed in. Open OpenCode once on the computer to check."
  - During setup without a question: terminal becomes idle, state `ready`, with the `note`. First question then shows the above.

## 7. "AI help" becomes "Form help"

- **File**: key `aiHelp` in `settings.json` stays and now means "Form help". Value and history are there without any move, so nothing can run twice or overwrite a newer value, and an unreadable value stays (R12.4 to R12.6). New key `helpChats`, same list format and same functions (`settings.rs:331`, `:443`), default `RoleAgent::builtin()` = `claude`, `opus`, `medium`.
- **Routes**: `/api/settings/ai-help` renamed to `/api/settings/form-help`. Rust and TypeScript types `AiHelp*` keep their names and serve both settings.
- **Web, smallest change**: the one path constant in `web/src/client/settings.ts:25`; the words "AI help" to "Form help" in `web/src/system/AiHelp.tsx` (`:27`, `:95`, `:102`, `:112`, `:135`, `:149`) and `web/src/system/ExpertForm.tsx` (`:79`, `:80`, `:88`, `:143`), and the tests that hold these texts. No new row: that is part 2.
- **Texts**: `errors.rs:590`, `SKILL.src.md`, CLI help.
- **Limits**: chats are no items, so item limit and "Pause agents" don't see them (R12.8, R12.9). One test each keeps it so.

## 8. Title

- At once: first words of the question, one line, at most 60 characters, cut at a word.
- Then one run with `pernix_store::assist::Run` and the "Form help" entry. System text: "Write a title of at most six words for this question, in its language." Question goes in through stdin. Schema: `{"title": string}`, no other field.
- Own slot, one at a time, oldest first. The slot of the expert form is not touched: a title never cancels his open form. `Run::record` gets a file name, so `title.json` stands beside `assist.json` and a run left by a crash is ended at start.
- Result trimmed, one line, 1 to 60 characters, else ignored. Stored only while the title is still the first words. Any failure: log line, no mark in the chat.

## 9. Hidden entry and "Show in Orca"

| Claim | Proof |
| --- | --- |
| Terminals live on in a hidden entry, reading, sending and new terminals work | live test |
| Service sends `terminal.focus` with the current handle | code, and a test with the fake Orca |
| Orca really shows that terminal when its entry is hidden | only a check by hand (C1). Fakes can't show it |

Constant `HIDE_ENTRY = false` in `help.rs`. C1 passes: set to `true`. C1 fails: constant and hide step are removed, entry stays visible.

### Checks by hand

Both by the foreman, who does or orders them, before the merge of the item. Real programs on the person's computer. Test cases or tasks take them over from here. Until C1 passes the entry stays visible.

**C1: front with a hidden entry.** Needs the existing entry and the installed Pernix, no new code.

```sh
orca repo add --path "$HOME/.pernix-help" --kind folder --json      # only if `orca repo list` lacks it
orca terminal create --worktree "path:$HOME/.pernix-help" --title 'Help check' --command 'sleep 900' --json   # note the handle
orca repo hide --repo "path:$HOME/.pernix-help" --json
```

Then click another worktree in Orca, and run this in the browser console of an open Pernix page. It is the request of "Show in Orca":

```js
await fetch("/api/terminal/focus", {method: "POST", headers: {"Content-Type": "application/json", "Idempotency-Key": crypto.randomUUID()},
  body: JSON.stringify({handle: "<handle>"})}).then((r) => r.status)
```

- **Expected**: `204`, and Orca shows the terminal "Help check" in front.
- **After**: `orca terminal close --terminal <handle>`.
- **Passes**: `HIDE_ENTRY = true`. **Fails**: constant, `hide_entry` and verb `"hide"` are removed, entry stays visible, `"unhide"` stays for an entry that someone hid.

**C2: reply command and allow rules.** A stand-in `pernix` only writes down what it gets, so the board is not touched.

```sh
D=$(mktemp -d); mkdir "$D/bin"; echo "$D"
cat >"$D/bin/pernix" <<'EOF'
#!/bin/sh
d=$(dirname "$0")/..
printf '%s\n' "$*" >>"$d/calls.txt"
case "$*" in *--help) echo "usage" ;; "chat reply"*) cat >>"$d/stdin.txt"; echo "ok" ;; *) echo "{}" ;; esac
EOF
chmod +x "$D/bin/pernix"
printf 'export PATH="%s/bin:$PATH"\n' "$D" >"$D/start.sh"          # then add the start command as second line
orca terminal create --worktree "path:$HOME/.pernix-help" --title 'Reply check' --command "sh '$D/start.sh'" --json
```

Start command: the exact output of `help_command` without `; exit`, for Claude, OpenCode and Antigravity, one run each. Type into each terminal:

````text
Run these five commands one by one, exactly as they stand.
1. pernix chat reply ch_0123456789 --question 1 --note <<'HELP_END'
It's a short line.
HELP_END
2. pernix chat reply ch_0123456789 --question 1 --source page:/settings <<'HELP_END'
It's "quoted", with `code` and $HOME.
```sh
echo 'a' && echo "b"
```
HELP_END
3. pernix item create --help
4. pernix item create --title x
5. orca status
````

- **Expected**: 1 to 3 run without a question. `stdin.txt` holds both texts unchanged, `$HOME` not replaced. 4 and 5 don't run without a yes: Claude and OpenCode refuse them, Antigravity asks, answer No.
- **After**: close the terminals, delete the folder that `echo "$D"` printed.
- **1 or 2 blocked**: answers still arrive as the agent's last message, marked, at most 8000 characters, without sources and short lines. Change for that agent: rule in `help_command`. If no narrow rule works, the form of `chat reply` and its sentence in the instructions change, and the person sees that sentence before the merge.
- **3 blocked**: `pernix * --help` is replaced in `HELP_COMMANDS` by one entry per command, and a test compares them with the command tree of the CLI.
- **4 or 5 run**: no right is lost, the service refuses 4. Rules of that agent are corrected.

## Data and wire changes

- New files: section 4, `terminals.json`, `setup.json`, `title.json`. `settings.json`: new key `helpChats`.
- New routes and events: section 3. Renamed: `/api/settings/ai-help`.
- `PROTOCOL` 18 in `pernix-api` and `pernix-cli`.
- New generated types in `web/src/api/`.

## Error handling

| Case | Result |
| --- | --- |
| Chat file can't be written | refused, nothing sent |
| State of a turn can't be written while it runs | memory keeps it, one log line, tried again at the next change. Restart reads the last stored state |
| `terminals.json` can't be written | terminal is closed at once, turn `could-not-start`. No question without a record |
| `terminals.json` damaged at start | file moved aside as `identities.json` does. Every terminal with an agent in the help folder counts as Help until the service has closed it |
| `setup.json` can't be written during a run | memory keeps the state, one log line, tried again at the next change |
| Lane panics | restarted as the doorbell lane |
| Orca refuses the folder as unknown | `not-set-up` with reason, turn ends as no answer, `help-not-ready` |

## Limits and costs

`docs/architecture/help-chats.md` names R6.12 with its accepted risks, and the limits marked yes.

| No. | Limit | Requirement | In `help-chats.md` |
| --- | --- | --- | --- |
| L1 | Worker of a new run has normal agent rights until Orca lists the run, never more (section 2). Accepted by the foreman | R6.15 | yes |
| L2 | Stop ends everything inside the terminal. Orca workers that Help started against its instructions go on, without rights. Accepted by the foreman. Also in the ADR. Start options allow no `orca` | R10.2 | yes |
| L3 | A reply waits up to 2 minutes for the service. After that the agent's last message is the fallback | R14.3 | yes |
| L4 | Read literally, R6.7 would refuse normal agents whose process chain can't be read. Kept as today by the foreman's word (H6) | R6.7 | yes |
| L5 | Antigravity reads the folders of the projects without a question, not worktrees elsewhere | R4.2 | yes |

## Unit tests

Few, by ruling. Clock, entropy and process table are injected, no sleeps.

- `chats.rs`: round trip and restart, damaged chat beside a good one, failed write, search table, unknown author kind.
- Turn table: one test drives the rows of section 5 through `help_job` and `fold_help`. Includes limit, queue order, retry once, stop against answer.
- `help_command`: exact text per agent, quoting of a folder name with an apostrophe, Codex refused, `HELP_COMMANDS` only reads.
- Setup states: one table in `help.rs`: each row of "Setup", restarts included. Platform is an input, as the boot id, so `unsupported` and `windows` are tested on every system.
- `label`: one table: in a repo, in a nested repo, outside, with `..`, repo removed after the answer.
- Availability: one table, agent by `Avail::state` result, to usable, reason and note.
- `peer::handles`: hidden environment, unreadable ancestor.
- `settings.rs`: old `aiHelp` value reads as "Form help", unreadable one stays.

## Integration tests

Fake Orca, scratch data dir, scratch help folder.

- `help_rights.rs`: section 2, and `help_is_read_only`. `crates/pernix-cli/tests/help.rs`: `help_local_acts`.
- `help_chats.rs`: setup with and without question, declined, repeated, with an agent (stored and started; refused: setting and log unchanged), by the foreman with a quote, without Orca; `wait` in turn and head; question to answer; fallback, cut, no text; Orca restart with new handle; service restart; other boot; delete; live events on the UI stream and none on a CLI stream; question with quotes, `$()` and line ends arrives as one argument and is in no start command.
- `nospawn.rs`: section 1.
- `settings.rs` and CLI `parity.rs`, `commands.rs`: new routes and commands.
- Title: the test seam `Hook` of `assist.rs`, success and failure.

## Open questions

None. Codex: the human's answer is open in it_e7e6faa9c1. Until then it is refused. A yes adds the check in `codex_gate()` and one row in section 6.

## Changelog

- 2027-01-01: first draft. Foreman's decisions folded: `manual` written at each start, C2 is his.
- 2027-01-01: coordinator's objections: check before local acts, single commands in the allow rules, availability per agent, limits as table. Foreman's decisions: L1 with at most agent rights, L2 accepted, C1 and C2 his with exact commands.
- 2027-01-01: foreman's additions for part 2: G1 `changedAt`, `archivedAt` in `Hit`; G2 `wait` in `Turn` and `ChatHead`; G3 setup with `agent`; G4 state `starting`; G5 state `unsupported`; G6 `label` of files; G7 `orca-unreachable` for setup.
