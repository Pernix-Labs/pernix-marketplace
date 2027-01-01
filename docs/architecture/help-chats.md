# Help chats

How Pernix recognises Help, the built-in agent that answers the human's questions in chats, and keeps it from changing the board.

Spec: [2027-01-01-help-chats](../specs/2027-01-01-help-chats/requirements.md), [design](../specs/2027-01-01-help-chats/design.md).

## Components

| Component | Where | Role |
|---|---|---|
| Help terminals | `crates/pernix-engine/src/help.rs` | `<data>/help/terminals.json`: the terminals of Help, the ones being started, the Orca runs of Help, and the terminals of their workers. `fold` takes each Orca view in, `find` says who a caller is. `label` names a file source. |
| Process chain | `crates/pernix-api/src/peer/mod.rs` | `handles`: Orca handle of the caller, all its ancestors and its session leader. |
| Check and gate | `crates/pernix-api/src/routes.rs` | `help_found` runs in `Who` and `AckWho`, before every other identity. `help_who` is the gate, closed for everything it doesn't name. |
| Chat routes | `crates/pernix-api/src/chats.rs` | `reply` takes a note or the answer from the help agent of that chat only. |

## Who a caller is

1. No help terminal and no run of Help: nothing more happens, every caller is as without Help.
2. A handle of the process chain, or the handle or pane of the claim, belongs to a help terminal: Help, whatever it claims. This needs no Orca.
3. Its terminal is a worker of a run of Help: a worker of Help.
4. Else the normal check.

- Help passes `GET` except `/api/events`, `POST /api/render`, and the reply to the running turn of its own chat. Its workers pass `GET`, but no route of chats or Help. All else: `read-only`.
- A terminal leaves the list when a complete terminal list of Orca no longer has its incarnation. From then on its handle and pane have normal rights.
- A terminal listed once as a worker of a run of Help stays one until Orca no longer lists the run or the terminal. It is kept by its incarnation, with its handles and agent processes, so a new handle after an Orca restart changes nothing. An unsettled worker row of another run takes it out. Another terminal that gets its old handle has normal rights.
- The first handle of a live help terminal can come to name another terminal. A process that Pernix knows from neither then reads, but changes nothing.
- While a help terminal is open, a coordinator not seen as foreman before counts as foreman only from one read of both runs and workers.
- A damaged list is moved aside as `terminals.json.bad-<ms>` and the service starts with an empty one. It is never written over without that copy. What then happens to terminals in the help folder belongs to the help lane.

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
