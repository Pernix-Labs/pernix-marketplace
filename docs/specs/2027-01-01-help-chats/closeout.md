# Closeout: Help chats 1

The approved documents stay as they are. Where they differ from the code, this file says what the code does. Checked at `a61bf4627`. The points on refusals, repeated keys and text size were checked at `789b437dd`.

## Still open

- **The text of Help on the real agents:** the foreman tried it on 2027-01-02 with `1af46c4d0`. Claude and OpenCode passed (files of another project, `.git/HEAD`, the folder of an item). Antigravity needed the deny list, see "Start commands". Nothing in the text waits for the human any more. The lines on the documents of an item and on the page of the experts came after that try. The foreman tried the first one on Antigravity, together with the deny list.
- **Check C1 is open:** does "Show in Orca" bring a help terminal to the front while the folder's entry is hidden? Until it passes, `HIDE_ENTRY` stays `false` and the entry stays visible in Orca.
- **Codex is refused for Help,** in one place, `codex_gate()` in `crates/pernix-rules/src/help.rs`. The human wants it ("Yes, from the start"). It comes as an item of its own, it_72fc53cc65, after this one is merged.

## The text of Help

The human approved the whole text on 2027-01-02 (R15.2), in his words: "I approve this prompts" for the shorter text, and "I approve" for the section "Questions about a project", which came on his wish. On the same day he approved the line on the documents of an item and the page of the experts: "I approve both corrections". It is `src/pernix/help/AGENTS.md`, the same text as part A of `help-instructions.md`. Another wording is one change in both files.

## Where the code differs from the approved documents

### Web API (design section 3), important for part 2

- `PROTOCOL` is 19, not 18. Pull request #317 took 18.
- The list of agents, `HELP_CHAT_AGENTS`, has four names, not three. Codex is in it with the reason "Can't use Pernix yet".
- The state `no-agent` is worked out at each read and never stored. It shows only when setup was finished and every agent has a known reason why it can't run. Before setup the state stays `not-set-up`, whatever the agents are.
- `note` of an agent is left out when there is none. It is not `null`.
- `state` of a chat in the list is `null` while the chat has no question.
- An author of an unknown kind reads as `{"kind":"other"}`. So another agent's handle and name, which part 6 will store, are not sent to the page yet.
- The setting "Help chats" (`PUT /api/settings/help-chats`): a wrong model or effort answers 409 with the rule `ai-help`. A model that the agent takes only by its own name rules answers 422 with `own-model`. A wrong agent answers 409 `agent-unusable`. The chat routes answer 409 `agent-unusable` for all three, with the reason in the message, for example `claude doesn't offer the model "x".`
- A repeated request with the same key gives the same chat or turn as it is now, not as it was at the first answer.
- Stop, delete, archive, activate and seen need a key but don't remember it. A repeated stop answers 409 `no-turn`, a repeated delete 404. The others do nothing the second time.
- The two settings routes take no key, as "AI help" before.
- A short line (`note`) may have 8192 bytes at most, like a note of the foreman's messages. Only questions and answers may have 65536.
- A question in an archived chat makes the chat active and sends the event `turn` only, no event `active`. The first question of an empty chat makes its title and also sends `turn` only, no event `title`. The page should reread the chat's head at every `turn`.
- A change to the agent the chat already has answers 200, and stores and sends nothing.
- "Ask again" after a change of agent uses the agent chosen now.

### Terminals and setup (design section 5)

- The design has one thread per open terminal that waits with `terminal wait`. The code has one lane and one thread per job. It learns everything from Orca's lists, which it reads every 5 seconds while a question or a setup runs. `wait_idle` exists and nothing calls it.
- `help/terminals.json` has more in it: the workers of Help's runs (`workers`), the boot id (`boot`), and `damaged`. Besides a chat or `setup`, a terminal can belong to `orphan`, `unknown` or `retired`. `docs/architecture/help-chats.md` explains them.
- The design closes every terminal with an agent in the help folder that has no entry. The ADR forbids closing what the service did not record, and the ADR wins. Such a terminal is closed only when a start was interrupted and the terminal was not there before that start.
- After a damaged list nothing is closed. Agents in the folder count as Help without a chat and can only read. The damage ends at the second complete read of Orca.
- A state of a turn that can't be written is tried again at the next change, as in the design, and also at each turn of the lane, before any other change of the chat is stored, and when the service stops. Until it is written, the chat takes no question, archiving, change of agent or "seen" (503).
- An older turn that is open on disk although a newer one exists ends at the start of the service as no answer, `no-text`. The design has no row for it.
- Setup and every start refuse a folder or a file of Help that is a link. A home folder behind a link works, and the terminal then opens under the path that Orca lists.
- The help folder holds five manual files. Design section 5 names four. `manual/experts.md` came with the review of the text.
- The folder of Help is no project of the person. A project of Orca that holds only this folder is in no list: not in Settings, Experts, the Projects page, the Pause dialog, `pernix system` or `pernix expert list --all`. A pause set on it earlier stays and can be ended.

### Start commands (design section 6)

- Help may also run `pernix item path` and `pernix project context --project`. The list in the design doesn't have them. The second rule also matches `add`, `note` and `rm`. The service refuses those to Help, and a test shows it.
- Antigravity has one help entry per command (145 of them), because it takes no star in the middle of a rule. A test compares them with the commands of `pernix`.
- Antigravity also gets a deny list: `ls`, `rg`, `grep`, `cat`, `find`, `head`, `tail`, `sed` and `git`. Without it, Antigravity asks the person for these commands. With it, it refuses them and goes on with its file tools. The foreman tried this on the real program.
- The help entries and the deny list make its start line long. Measured with `help_command`, without model and effort: 6,388 characters with the two folders `/p/repo` and `/p/other`, and 7,265 with 20 projects whose folders have 32 characters each. Model `opus` with effort `high` adds 27. Each project adds the length of its folder and 14 characters.
- Nothing in Pernix checks that length, and no limit of Orca's terminal line is known to us. Read in the code, not tried: if a terminal cut the line, the agent would not start and no agent would show in the terminal. The question would then wait to start, without a reason, until the person stops it or closes the terminal.

### Titles (design section 8)

- A late title does not count as a change of the chat, so the chat keeps its place in the list.
- Titles that still wait are lost when the service restarts. The first words then stay.
- One title run that hangs holds the others for up to 5 minutes.
- A title with line separators or with characters that turn the direction of the text is refused.

### Commands and uninstall

- After an update Help does not restart the service by itself. Its command ends with the message about the two versions.
- `pernix daemon uninstall --purge` now also deletes `settings.json`, `chats` and `help` in the data folder, by exact name and without following links, and the copies and leftovers named `settings.json.*`. This is the old rule Q4 of `docs/specs/2026-11-23-service`. A plain uninstall keeps them. `~/.pernix-help` is never touched. The test `purge_removes_known_and_keeps_unknown` could fail on main since #317 for this reason.
- Changed on Windows: while the service is down, `pernix chat reply`, the project commands and the expert commands look for its address again at each try, and say the same as on Unix. `uninstall --purge` removes a linked folder as the link only.
- The manual of the foreman names `pernix chat setup` with the human's quote. The shared manual says that a sentence in a help chat is never a quote of the human.

### Tests

- From #291 on, the test harness could reach the real `claude` of the computer for a moment after the start of a test service. Help made that reachable, and `aeafad6f7` closed it: the agents are now set before anything runs (`Opts::assist_hook`, see `docs/architecture/test-seams.md`).

### Dependencies

- serde, serde_core and serde_derive are at 1.0.230 instead of 1.0.229 (`4120f47f3`). crates.io withdrew 1.0.229, and `deny.toml` forbids withdrawn versions, so CI would fail on Linux. This has nothing to do with help chats and changes no Pernix behaviour that we know of.

## Known limits

The limits L1 to L5 of the design, and who still counts as the human, are in `docs/architecture/help-chats.md`. These came up later:

- **Service down:** the command line then knows only the help terminals, not the workers of Help. A worker could run a command that works without the service, for example `pernix worker sweep`.
- **Agent ended while the service was down:** if its terminal stays open, the turn waits. Put it right: stop the turn, or close the terminal. A setup in the same state has no stop, so close its terminal in Orca.
- **Antigravity can still ask the person** when it tries a command that is on neither list. The chat then shows that it waits at the computer. R4.2 (no permission question) holds for reading files, not for every guess of the agent.
- **Your own terminal in `~/.pernix-help`:** if a person opens a terminal or an agent there around an interrupted start, Pernix takes it for a left-over and closes it once an agent shows in it.
- **The folder of Help under a path that Pernix doesn't know:** the home folder is a real path, but Orca lists the folder through a link. Pernix then takes it for a plain folder of the person. Its project is in the lists and can be paused, and the form of a new item offers it, but creating the item is refused. Settings, Experts leaves it out.
- **Very late terminal:** a terminal that Orca lists only long after an unclear start is not recognised as a left-over.
- **Damaged list where Help doesn't run** (Windows, or no home folder): nothing ends the damage there. Agents whose terminal Orca has not listed stay refused.
- **The same setup key twice at the same moment, with two different requests:** both answer 202, one setup starts. Later the second one would be refused as a conflict.
- **Setup keys are forgotten** when the service restarts, and only the newest 32 are kept.
- **`pernix daemon uninstall --purge` doesn't know `title.json`** (nor `assist.json`, which main has too). One that a hard kill of the service left behind stays in the data folder, unless the service starts once more before.
- **New chat or delete on Windows:** both rename a folder. Windows refuses that while a file in it is open, so it can fail once. The person tries again. The messages of the foreman work the same way today.
- **A setup that can't be stored** leaves the new "Help chats" setting in place.
- **Deleted key holder:** the service looks at a known key, then stores the request in two steps. If the archived chat that holds the key is deleted at exactly that moment, the request is stored without the check of readiness and agent. Found by reading, not reproduced. It grants no one a right they do not have.

## Not tried

- Windows. Only the refusal is tested, on every system.
- The real programs beyond check C2. The foreman ran C2 with Claude, OpenCode and Antigravity, and it passed. Not part of it: model and effort of OpenCode and Antigravity, and a second question in the same terminal.
- An OpenCode that is not signed in.
- A start line of Antigravity with many projects in a real Orca terminal.
