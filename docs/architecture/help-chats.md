# Help chats

The human asks Pernix a question, and Help, a built-in agent in an Orca terminal, answers in a chat. How chats are kept, how `pernixd` runs the help terminals, and how Help is kept from changing the board.

Spec: [2027-01-01-help-chats](../specs/2027-01-01-help-chats/requirements.md), [design](../specs/2027-01-01-help-chats/design.md), shipped state in its [closeout](../specs/2027-01-01-help-chats/closeout.md). What the service may do in Orca: [ADR 0001](../adr/0001-service-starts-help-terminals.md).

## Components

| Component | Where | Role |
|---|---|---|
| Types | `crates/pernix-model/src/chat.rs` | Wire types, `ChatRefusal` codes, file types of a chat. |
| Chat files | `crates/pernix-engine/src/chats.rs` | `<data>/chats/<id>/`: `chat.json` and one file per entry. Heads in memory, entries read on demand, search off the core lock. |
| Turns and terminals | `crates/pernix-engine/src/core.rs` | `chat_*` changes a chat. `help_job` gives the next thing to do in Orca, `fold_help` takes its result and the newest Orca view. |
| Help terminals | `crates/pernix-engine/src/help.rs` | `<data>/help/terminals.json`: the terminals of Help, the ones being started, the Orca runs of Help, and the terminals of their workers. `fold` takes each Orca view in, `find` says who a caller is. Limits `MAX_TERMINALS`, `IDLE_MS`, `REPLAY_MAX`. `setup.json`. `label` names a file source. |
| Start command | `crates/pernix-rules/src/help.rs` | `help_command`: fixed text per agent, checked values. `HELP_COMMANDS`, `ANTIGRAVITY_HELP`, `codex_gate`. |
| Help lane | `crates/pernix-api/src/help.rs` | One lane, one thread per job. Writes the help folder at each start. The only caller of `pernix_orca::help`. |
| Orca writes | `crates/pernix-orca/src/help.rs` | `repo add`, `hide`, `unhide`, `terminal create`, `terminal send`. `HIDE_ENTRY` is `false`. |
| Folder of Help | `roots_of` in `crates/pernix-api/src/lib.rs`, `own_projects` in `crates/pernix-engine/src/orca.rs` | The folder gets no repo slot. A project of Orca with no other repo is left out of every published Orca read, so no list shows it. The lane still sees the folder among Orca's repos. |
| Process chain | `crates/pernix-api/src/peer/mod.rs` | `handles`: Orca handle of the caller, all its ancestors and its session leader. |
| Check and gate | `crates/pernix-api/src/routes.rs` | `help_found` runs in `Who` and `AckWho`, before every other identity. `help_who` is the gate, closed for everything it doesn't name. |
| Chat routes | `crates/pernix-api/src/chats.rs` | `/api/help*` and `/api/chats*`. `reply` takes a note or the answer from the help agent of that chat only. |
| Titles | `crates/pernix-api/src/title.rs` | One title run at a time with the agent of [Form help](experts.md#prompt-box), not in the slot of the expert form. |
| Commands | `crates/pernix-cli/src/chat.rs`, `help_guard.rs` | `pernix chat`. The guard refuses Help before commands that act without the service. |
| Instructions | `src/pernix/help/AGENTS.md` | Compiled into `pernixd`, written to `~/.pernix-help` as `AGENTS.md` and `CLAUDE.md`, beside the five files of `manual/` (`MANUAL` in `crates/pernix-api/src/help.rs`). |

## Life of a question

1. The question is stored, then the lane is woken. The first words are the title until the title run ends.
2. A free place: a terminal starts in `~/.pernix-help`. At most three are open, those being started and the one of setup included. The one idle longest makes room, else the turn is `queued`.
3. The agent is idle: `sent` is written, then the question is typed, in a new terminal with the earlier messages before it (newest 64 KB).
4. `pernix chat reply` ends the turn. Without it the agent's last message is the answer once the agent is idle.
5. 15 minutes without a turn close the terminal.

- All states come from Orca reads. The lane asks for one every 5 seconds while a question or setup runs. No clock ends a turn.
- `sent` on disk means the question is never typed again by itself. Before it, a start or send is tried twice at most.
- **Held turn.** The service ends or moves a turn and can't write it: memory keeps it (`Chats::pending`), and every reader takes it in place of the file. It is written before the next change of its chat is stored, at each turn of the lane (every 5 seconds at least), and when the service stops. Still not writable: the next change of the chat is refused with 503. A retry is no change: no event, same time, same place in the list.
- A crash while a turn is held leaves its last stored state. The newest turn goes on from there. An older turn still open on disk ends at the start as `no-text`, and is not typed again.
- A terminal is gone once a newer complete list of Orca doesn't have it. A list with no terminal at all counts only the second time: an Orca that just started shows nothing at first.
- The chat's agent changed, or Antigravity lacks a project folder: the next question gets a new terminal.
- Each start writes the folder's files where they differ, so an update needs no new setup. A folder or a file of Help that is a link is refused. A link above the folder is fine.

## Help terminals after a restart

- **Mark.** `starting` is written before `terminal create`, with the handles Orca listed then. After an interrupted or unclear start, a terminal in the help folder that the mark doesn't list is a left-over (`orphan`). It is closed once an agent shows in it. Without a mark a terminal there is the person's.
- **Owners** in `terminals.json`: a chat id, `setup`, `retired` (of a setup that is over, closed), `orphan`, `unknown` (found after a damaged list, never closed, takes no place).
- **Damaged list.** Moved aside as `terminals.json.bad-<ms>`, never written over without that copy. The new list says `damaged`, also over another restart. Until the second complete read of terminals, worktrees and agents, every agent in the help folder is Help without a chat, and a caller whose terminal isn't listed yet is refused.
- **Other boot.** Entries of another boot are dropped. Their begun turns end as `computer-restarted`.

## Who a caller is

1. No help terminal, no run of Help and no damaged list: nothing more happens, every caller is as without Help.
2. A process of the chain was seen in a help terminal, or a handle of the chain or the claimed handle is one of it: Help, whatever it claims. This needs no Orca.
3. Its claimed pane is the one of a help terminal: Help too, unless the pane now belongs to another terminal.
4. Its terminal is a worker of a run of Help: a worker of Help.
5. Else the normal check.

- Help passes `GET` except `/api/events`, `POST /api/render`, and the reply to the running turn of its own chat. Its workers pass `GET`, but no route of chats or Help. All else: `read-only`.
- A terminal leaves the list when a complete terminal list of Orca no longer has its incarnation. From then on its handle and pane have normal rights.
- A terminal listed once as a worker of a run of Help stays one until Orca no longer lists the run or the terminal. It is kept by its incarnation, with its handles and agent processes, so a new handle after an Orca restart changes nothing. An unsettled worker row of another run takes it out. Another terminal that gets its old handle has normal rights.
- The first handle of a live help terminal can come to name another terminal. A process that Pernix knows from neither then reads, but changes nothing.
- While a help terminal is open, a coordinator not seen as foreman before counts as foreman only from one read of both runs and workers.
- Commands that act without the service (`acts_here`) ask `GET /api/help/me` first. No answer in 2 seconds: the caller's own handle is looked up in `terminals.json`. Help also never restarts the service after an update.

## Limits

Help runs as the person's own user with a shell. The checks stop mistakes and simple tricks, not a determined program (R6.12). Still counted as the human:

- a process fully detached from its terminal;
- a command typed into another plain terminal, for example through `orca terminal send`.

| No. | Limit |
|---|---|
| L1 | A worker of a new run has the rights of a normal agent until Orca lists the run. It is never the human or the foreman. |
| L2 | Stop ends everything inside the help terminal. Orca workers that Help started against its instructions go on, without rights on the board. |
| L3 | A reply waits up to 2 minutes for the service. After that the agent's last message is the answer. |
| L4 | A normal agent whose process chain can't be read keeps its rights when it has a claim. Without a claim it is refused. |
| L5 | Antigravity reads the folders of the projects without a question, but not worktrees elsewhere. |

More limits, and what was not tried: [closeout](../specs/2027-01-01-help-chats/closeout.md).
