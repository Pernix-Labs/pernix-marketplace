# ADR 0001: The service starts terminals for Help

**Status:** accepted with spec 2027-01-01-help-chats.

**Context.** Until now `pernixd` started no terminal. The command line of a calling agent did it. A question from a browser or from the human has no such caller. A background run without a terminal would count as the human and could not show a permission question.

**Decision.** `pernixd` may do these things in Orca for Help, and only from `crates/pernix-orca/src/help.rs`, called only by the help lane:

1. Add one folder entry for `~/.pernix-help`, hide it and show it again.
2. Create a terminal in that folder, with a command that `help_command` builds from a fixed text per agent and checked values: model, effort and, for Antigravity, the folders of the projects.
3. Type into a terminal that it recorded itself: a question with its chat's earlier messages, or Escape.
4. Close a terminal that it recorded itself.

At most three such terminals exist, counting those being started and the one of setup. A failed start or send is repeated at most once.

**Forbidden.** Any other folder or worktree. Any other command. Text from a chat, an item or a file in a command, in an environment variable or through a shell: it is passed as one argument to `orca terminal send`. `worker-start`, tasks, runs and every other orchestration write. Typing into or closing a terminal that the service did not record. Starting Codex, until its check exists.

**Rights.** Start options are for comfort: they avoid questions. They protect nothing. The service itself refuses what Help may not do.

**Accepted limit.** Orca workers that Help started against its instructions go on when a turn is stopped or its terminal closed. They have no rights on the board. Ending them would mean writing into runs that the service did not make. Where an agent program can limit commands, the start options allow no `orca` command.

**Consequences.** A fault can open terminals, so the limit is counted in one place. The tests in `nospawn.rs` keep the line for everything else. Help runs as the user with a shell: a process fully detached from its terminal, or a command typed into another plain terminal, still counts as the human.
