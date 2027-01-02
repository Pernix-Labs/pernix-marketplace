# Experts

Expert agents other agents consult about an item. A project expert is a stored definition (name, "Ask it about" description, instructions, one agent unit). An asking agent runs `pernix expert ask`, the CLI starts the expert in its own Orca terminal in a worktree of the item's repo (see [Where the expert works](#where-the-expert-works)) and types the question, and pernixd records each turn on the item. A doc quotes an answer in a `Consulted` block that `pernix expert verify` checks against the record. The human and the foreman manage experts in Settings or the CLI, and a prompt box fills in a new expert or changes a saved one with a headless `claude -p` or `codex exec` run.

Spec: [2026-12-24-experts](../specs/2026-12-24-experts/requirements.md), design in its [design.md](../specs/2026-12-24-experts/design.md). Settings and prompt box: [2026-12-26-expert-settings](../specs/2026-12-26-expert-settings/requirements.md), [design.md](../specs/2026-12-26-expert-settings/design.md). Assignment to an item: [2026-12-26-expert-assign](../specs/2026-12-26-expert-assign/requirements.md), [design.md](../specs/2026-12-26-expert-assign/design.md). Expert agents beyond claude: [2026-12-26-expert-agents](../specs/2026-12-26-expert-agents/design.md). Form help agent (called AI help there): [2026-12-26-assist-agent](../specs/2026-12-26-assist-agent/design.md). Required consultation: [2026-12-26-required-consult](../specs/2026-12-26-required-consult/design.md). One expert in several projects: [2026-12-29-expert-projects](../specs/2026-12-29-expert-projects/requirements.md), design in its [design.md](../specs/2026-12-29-expert-projects/design.md). Settings list, form and Form help in Edit: [2026-12-29-expert-form](../specs/2026-12-29-expert-form/requirements.md), [design.md](../specs/2026-12-29-expert-form/design.md). Project data it extends: [project store](project-store.md). Item store: [store](store.md).

## Components

| Component | Where | Role |
|---|---|---|
| Model | `crates/pernix-model/src/expert.rs`, `consult.rs`, `wire.rs`, `expert_run.rs`, `toml.rs` | `ExpertDef { name, description, persona, agent: RoleAgent, reason }`. `ExpertName` 1-60 chars, unique per project case-insensitively (`same`). `DESCRIPTION_MAX` 200 chars, `PERSONA_MAX` 100 KB. `EXPERT_AGENTS` = `claude`, `codex`, `opencode`, `antigravity` (Orca's ids; `agy` is stored as `antigravity`). `ProjectOp::Expert { expert, def, reason }`: no `expert` adds, `expert` with `def` edits, `expert` without `def` removes. `ExpertMark` (`crates/pernix-model/src/expert_mark.rs`) is the place mark in `origin`: `On { rev, at, by }` or `Off { machine }`. `ConsultLine`: `started`, `sent`, `stop`, `ended` (`answered`, or `failed`: `closed`, `stopped`, `not-sent`, `no-answer`), keyed by `cs_` id and turn. Views `ExpertView` (`added`: creator, time and reason from the add event, kept by edits), `ExpertDraft`, `ExpertAvailability` (`ok`, `not-installed`, `signed-out`, `unknown`), `ConsultSessionView`, `ConsultTurnView`, `ConsultLive`, `ConsultFileView`. `expert_run.rs`: names and line format of `<data>/expert-chats` and `<data>/expert-run`, written by the CLI and read by the sweep. `toml.rs`: `toml_string` for codex's instructions. |
| Rules | `crates/pernix-rules/src/project.rs`, `consult.rs` | Pure. `project::fold` reads `events.jsonl` plus `experts.jsonl`. Expert commands: human or foreman only (`RuleError::ExpertsWho`), unique name, agent with a start command. `consult::check`: item not sealed (a seal first ends open turns as `failed: stopped`), expert live, one open turn per session, `sent` and `ended` need an open `started`, first `ended` wins; a later `ended` is stored only when it is the first with a changed files list, as a copy of the first plus that list. `turn_end` decides a turn ended from the Orca agent row, `live` says answering or waiting. |
| Store | `crates/pernix-store/src/project.rs`, `item_io.rs`, `layout.rs` | `<login>/project/experts.jsonl` holds `expert` project events, with the place mark in `origin`. `settings.json` `localExperts` holds the local copies ([store](store.md#local-expert-copies)). `items/<id>/consultations.jsonl` holds `ConsultLine`s, appended by `append_consult` on the journal path, `Sealed` on a sealed item. Lines stay out of `Item`; `load_consults` reads them leniently on purpose: a line it cannot decode (a line kind or value from a newer pernixd) is skipped and unknown keys are ignored, so a newer line never hides an item's other chats. Both merge by line union. `assist.rs`: the prompt-box run (`find`, `Run`, `signed_in`, `clear_leftover`), see [Prompt box](#prompt-box). |
| Engine | `crates/pernix-engine/src/consult.rs`, `project.rs`, `expert_run.rs`, `expert_save.rs`, `expert_sync.rs` | `expert_save.rs` runs one save over projects ([Save](#save)), `expert_sync.rs` holds and syncs copies ([Repair and hold](#repair-and-hold)). Records every line through `consult::check`, builds session views, and watches this machine's expert terminals: saves a turn end no CLI saw, raises the `ExpertWaiting` flag (`waiting: human`) while a turn waits in its terminal, closes terminals (after a stop, when the asker's terminal is gone, and every terminal of a sealed item, also one a merge sealed; never after a failed `terminal send` into a live terminal, recorded `failed: not-sent`, whose terminal waits for the next question). `ask` or `wait`, not pernixd, closes the terminal of a lost question (D9a below). `expert_run.rs` deletes the agy files a gone `ask` left (Agy's file below). Expert instructions leave pernixd only in the expert-start reply and in views for the human and the foreman (D7a). |
| Events | `crates/pernix-engine/src/events.rs` | `EventLog::consultation`: item `ev` frame kind `consultation` to UI streams. No history line and no `Meta`, so `pernix watch` and the doorbell never see it. |
| API | `crates/pernix-api/src/consult.rs`, `project.rs` | `GET /api/items/{id}/consultations` (both listeners; `?session=<cs>` returns that chat only). `POST /api/items/{id}/consultations` (CLI, one line per `Idempotency-Key`). `POST /api/items/{id}/consultations/{cs}/stop` (both listeners; the asker or the human). `POST /api/items/{id}/expert-start` (CLI): the expert with its instructions for one start, and `worktree`, Orca's id of the request's `folder` (none when Orca does not know it, after one fresh Orca read). `GET /api/project` gains `experts`; `POST /api/project/commands` keeps `add-expert`, `edit-expert` (also renames) and `rm-expert`, which call the save below. `POST /api/experts/save` (one save over projects, `Idempotency-Key`) and `GET /api/experts/all` (every expert with its copies), both listeners. `assist.rs`: `POST /api/experts/draft` and `GET /api/experts/availability` (both listeners, human or foreman), error kinds `draft-busy` (409), `ai-help-agent` (409) and `agent-missing` (503). `GET|PUT /api/settings/form-help` and `GET /api/settings/form-help/state` (both listeners). |
| Orca | `crates/pernix-orca/src/schema.rs`, `focus.rs` | Agent rows gain `address`, `stateStartedAt`, `lastAssistantMessage` and `programStatus.message`. `Focus::close` sends socket `terminal.close` for a handle a `started` line of this machine records. |
| CLI | `crates/pernix-cli/src/expert.rs`, `expert_ask.rs`, `expert_assign.rs`, `role.rs`, `http.rs`, `exit.rs` | `pernix expert add`, `edit` (`--name` renames), `draft` (`--expert` changes a saved expert), `rm`, `show`, `list`, `log`, `verify` (`expert.rs`). `--global` on `edit`, `rm`, `list` and `show` takes the global experts, on `add` it is refused. `edit` takes `--add-project`, `--rm-project` and `--git`, `rm` takes `--all-projects`, `list` takes `--all` ([CLI](#cli)). `list` and `show` read `GET /api/experts/availability`: text `(can't run: <reason>)`, `--json` `availability: {state, reason}`; `ask`, `wait`, `stop` (`expert_ask.rs`). `role::expert_command` builds the start command from `EXPERT_LAUNCH`, one entry per agent (see [Expert agents](#expert-agents)): `expert_frame` before the instructions, model, effort, the human's Orca permission flags, `; exit`. Windows refused. `http::request` refuses every write except render, read-now and watch acks while `PERNIX_EXPERT_RUN` is set (exit 10). `settings form-help` (`--agent`, `--model`, `--effort`, `--unset`, hidden alias `ai-help`) sets the prompt-box agent, which also makes the titles of [help chats](help-chats.md). |
| Web | `web/src/item/Experts.tsx`, `item/ExpertAssign.tsx`, `item/ExpertChats.tsx`, `item/Notice.tsx`, `item/chips.ts`, `project/History.tsx`, `system/Experts.tsx`, `system/ExpertForm.tsx`, `system/Place.tsx`, `system/expertFields.ts`, `system/AiHelp.tsx` | Item Expert chats list and session dialog (Open terminal, Stop), an expert's wait (a row of the agent waits notice while the item has `waits`, else the chip "Waiting on you" with its tooltip; with two or more waiting things the list on the main button names it too), Project History lines for `expert-added`, `expert-edited`, `expert-removed`. Settings Form help row (`AiHelp.tsx`): the prompt-box agent and its sign-in state. Settings Experts group: each expert once from `GET /api/experts/all`, with its projects, their git state, "Added by" and the can't-run mark; chips narrow the list to one project or to the global experts. Remove confirm. New and Edit form (loaded lazily): the prompt box, "Applies to" with one row per project and its "Commit to git" (`Place.tsx`), then the fields. A global expert moves into projects by ticking them in Edit. The form is locked while a run is open, and one Undo puts back the form as it was before the run. `ExpertChats.tsx` labels a global expert's chat from another computer "Expert from <computer>". `expertFields.ts`: a run in New writes every field, in Edit only the `changed` ones, and Save sends only what differs from the newest text. |
| Manuals | `src/pernix/skills/pernix/experts.md`, `src/pernix/agents/*.src.md` | How to ask, wait and quote. Role agents get one line pointing to it. |

## Ask

```mermaid
sequenceDiagram
  participant C as pernix CLI (asker's terminal)
  participant D as pernixd
  participant O as Orca
  C->>D: POST expert-start (folder) -> expert, instructions, worktree id
  alt no live terminal for the session
    C->>O: terminal create --worktree id:<worktree id> --command "<start>; exit"
    C->>O: terminal wait --for tui-idle
  end
  C->>D: POST started
  C->>O: terminal send --text <question> --enter
  C->>D: POST sent (git snapshot)
  loop until the turn ends or --wait passes
    C->>D: GET consultations
  end
  D->>D: Orca row done after sent -> ended (answer = lastAssistantMessage)
```

- **Where the expert works**: see below.
- **Answer**: the expert's last assistant message, cut at Orca's 8000 characters (`cut`). Thinking and tool calls are never stored.
- **Wait**: `--wait` default 100 s, below Claude Code's 120 s shell limit. Past it `ask` exits 50 `running` with the `pernix expert wait cs_<id> --turn <n>` command in `next`. A turn that waits for a person in its terminal exits 51. The turn lives in the terminal, so a killed `ask` loses nothing.
- **Changed files**: a git snapshot at send and at end. Files changed while the expert worked exit 52 unless `--allow-changes`. pernixd has no end snapshot: when it records the end first, `ask` or `wait` compares and adds the list to the stored turn. `null` in the output: nobody compared.
- **Follow-up**: `--session cs_<id>` types into the same live terminal. When that terminal is gone, a new one starts with the earlier messages. A chat whose name now finds another expert is refused (`other-expert`) before a terminal opens.
- **Stop**: `pernix expert stop` or the dialog's Stop; pernixd closes the recorded terminal (`terminal.close`). Exit 53 when the agent, terminal or turn is gone.
- **Verify**: every blockquote whose first line is `**Consulted** <name>, \`cs_<10 hex>#<turn>\``; the quote, whitespace collapsed and split on `…`, must occur in order in the recorded answer. Exit 13 unless all are verified.

## Where the expert works

The item, not the asking terminal, decides the folder (it_03a183860d). `ask` takes the first of these that exists on this computer:

1. The worktree the current directory belongs to (its top folder), when it is a worktree of the item's repo. For an item's agents this is their own worktree.
2. The worktree of the item's open assignment.
3. The main checkout of the item's repo that pernixd knows.

Whenever the chosen folder is the main checkout, also when the asker stands in it, `--allow-changes` is refused before anything starts (compared as real paths).

So `ask` works from any folder, still from a terminal in Orca. A follow-up with `--session` stays in the folder its chat started in (the `root` of its last `sent` snapshot); when that folder is gone, it is a chat whose terminal is gone, and the folder is chosen again. A live chat terminal that Orca lists under another worktree (opened by v0.0.28 to v0.0.30) is closed and replaced the same way once its answer is done; while it works or waits, `ask` waits as for every other terminal. pernixd maps the folder to Orca's worktree id from its Orca read (`worktree.ps`); a folder Orca does not know is refused before anything starts, and nothing is recorded. The git snapshots for the changed files list and `wait` use the same folder. When it is not the asker's own worktree, `ask` prints `The expert works in <folder>, ...` on stderr and adds `folder` to its JSON (`advice`, `running`, `waiting`); `wait` adds `folder` when it runs outside that folder.

## Expert agents

One table, `EXPERT_LAUNCH` in `crates/pernix-cli/src/role.rs`, one entry per name of `EXPERT_AGENTS`. An entry holds what differs: the start command, Orca's permission flags for the human's choice, a sign-in check, a model fallback and the `settle` pause. `ask`, the turn rule, the record and stop are one code path for all agents. Adding an agent is a new entry and its name; removing one deletes its name (stored experts then show and refuse as today).

| Agent | Start command | Sign-in | Notes |
| --- | --- | --- | --- |
| `claude` | `claude --agents <json> --agent pernix-expert` | own check in the asker's environment | model fallback `opus` |
| `codex` | `codex -c developer_instructions=<TOML string> [-m <m>] [-c model_reasoning_effort=<e>]` | pernixd: `codex login status`, exit 0 is signed in, a non-zero exit with "Not logged in" is signed out, any other result is unknown | trust prompt of the repo root has no Orca row: the idle wait reports it as `waiting` |
| `opencode` | `OPENCODE_CONFIG_CONTENT=<json> opencode --standalone` | unknown: no check | `settle` 2 s; a model is checked against `opencode models --standalone` before the terminal opens (`crates/pernix-cli/src/opencode_check.rs`) |
| `antigravity` (`agy`) | `agy --add-dir <dir> --agent pernix-expert [--model <m>] [--effort <e>]` | pernixd: `agy login --status`, exit 0 signed in, exit 1 signed out, else unknown | needs its file, below |

- **Agy's file.** agy takes its instructions only from `<data>/expert-run/<cs>.<ask pid>/.agents/agents/pernix-expert.md`: folder 0700, file 0600. The header holds `name`, `description` and the `tools` line of `AGY_DEFAULT_TOOLS` (`scripts/lib/agy.mjs`, the same list as agy roles); the expert's frame and instructions are the body. `ask` writes it before the terminal opens and deletes it once the agent is idle, before the first question. Every other way out of `ask` where the terminal closes or never opens deletes it too. A prompt still open at the end of `--wait` keeps it, and the next `ask` of that asker closes that terminal and deletes the file. A killed `ask` leaves it: pernixd deletes a folder whose pid no longer runs when no live terminal is noted for its consultation in `<data>/expert-chats`. It checks on each complete terminal list, the first one after start included, and reads `expert-chats` only when a folder's pid no longer runs. An `expert-chats` that exists but can't be read deletes nothing. `ask` also leaves a folder whose terminal a cut-short terminal list does not show.
- **Lost first question (D9a).** opencode 2.6.7 can take a first question that was sent after idle and lose it: its input box is not ready when idle and the boot row say it is. `ask` waits `settle` after idle before it types. `ask` and `wait` run one rule on every turn: a turn is lost when more than 10 s passed since the send, Orca reports idle without a blocked reason, and the row read again is still the `done` from before the send. A lost turn is recorded `failed: not-sent` (exit 53) and its terminal closes after that record. The question is never sent twice: the next ask meets a new agent.
- **No answer (R2.6).** A turn whose row reads `done` after the send with no text is `failed: no-answer` (exit 53). The terminal stays open and a follow-up goes to it. `pernix_rules::consult::turn_end` decides it for every agent. The text names the agent and points to its terminal, and copies nothing from the screen.

## Projects

One expert has one id in every project. Each project keeps its own `expert` lines in its repo, and this computer may keep local copies in `settings.json`. Two questions are answered from these lines: where the expert is, per project (place), and which text it has, over all projects (text).

### Place and text

- **Place.** The newest place choice of a project decides. A place choice is an add line, a removal line, or a line with an `on` or `off` mark. A plain edit is no choice. For each project, in order:
  1. The newest place line in the repos of the project is an add or an `on` line: **in git**, whatever a local copy says. An `off` or removal line as the newest place line is not in git.
  2. A local copy newer than every add, removal and `on` line in the repos: **local**. An `off` line never ends a local copy.
  3. Else the newest of the last repo place line and a local removal decides: an `off` line gives **off** (git off in the repo), anything else **removed**.
- **Text.** The newest edit over all projects wins as a whole. Its version is the `(at, id)` of the edit. A line that repeats an edit carries that edit's version in its mark.
- **Place mark.** The line's `origin` holds JSON. `{"place":"on","rev":"pe_…","at":"…","by":"…"}` marks a place choice in git or local, and `rev`, `at` and `by` name the edit whose text the line repeats. `{"place":"off","machine":"m-7f3a"}` marks git off, where `machine` is Pernix's name of this computer (`Slot::machine()`, never the hostname). A mark counts only when all its fields are valid and it fits the line: `on` needs text, `off` needs a removal. Else the line counts as plain, which is never an error. Unknown keys inside the JSON are ignored.
- **Why `origin`.** Every project line already has `origin`, and pernixd v0.0.31 reads and keeps it. The marks need no new key and no new file in the repo.

### Local copies

- Key `localExperts` in `<data>/settings.json`: lines of the same shapes, oldest first, with the real project name. A local add line, or a text line with an `on` mark, means "here, local". No `off` lines are kept here. Store: [store](store.md#local-expert-copies).
- Loaded with the settings at start, before the first repair.
- A damaged entry is kept in the raw array, skipped and logged with its index and reason, never its text. A value that is not an array gives no local copies and refuses writes with `local-store`, and the value stays.
- One save writes all its local lines in one write. A copy of a project that is not on this computer stays and shows as `here: false`.

### Repair and hold

- **Repair** copies each missing line to the repos of its project. A line is there when project, id, `k` and `at` match. A line with text of an expert whose place is local, off or removed is not copied to another repo. Lines without text are.
- **Hold.** A text is held back from the repos of its project while both hold: not all repos of the project can be read, and the newest place line in the local store is newer than the newest place line in the readable repos. While held, no line with text of that expert goes to any repo of the project. Lines without text, other experts and local copies still go. The hold ends with the trigger that makes the last unreadable repo readable: it opens, or its data is read again. No timer. The copy shows `later` with the reason code of that repo.
- Orca lists the repos of a project. A repo Orca does not list is not counted (L8).

### Sync

After each repair and each expert save, `sync_experts` brings every live copy to the newest text:

- A copy in git gets an edit line in the repos of its project. A local copy gets the edit in the local store.
- A copy whose name is taken there, or whose names can't be read, waits as `later` and follows when the name is free.
- Sync never adds a project, never carries a removal and never writes a repo for a local copy. A held copy gets nothing.
- A carried line has the edit's id, `k`, time and author, and no `origin`. It names its expert (`expert: X`), so it is never read as a place choice.

## Save

`POST /api/experts/save` with `Idempotency-Key`, on both listeners, for the human and the foreman. The body is one `ExpertSave`:

- `save`: `expert` (absent for a new expert), `name`, `description`, `instructions`, `agent`, `reason` (absent: the change has no reason, the other fields keep their value) and `projects`, a list of `add {project, git?}`, `remove {project}` and `git {project, git}`. An absent `git` on `add` means off. `add` and `git` are separate, so a git choice never adds a project.
- `remove`: `expert` and `project`. Absent `project` means everywhere this computer knows the expert.
- Unknown fields are refused, and a project named twice is refused.

A client sends only the fields the person changed, with the agent as one unit when agent, model or effort change, and pernixd fills every field it does not name from the newest text (R12.2): this holds for the web form and for `edit` in the CLI alike.

Checks run before any write: rights, fields, the name in each project concerned, writability of each project added, removed or switched, a valid name of this computer for each git off, the last project, and a git choice for a project the expert is not in. A refusal lists every project concerned. A removal, a git off or an add with git off of an expert this computer does not see in git needs every repo of a listed project readable, with or without an edit, because a closed repo may hold a newer `on` line; else `not-writable` names that repo's reason (R5.1). A whole removal (`rm --all-projects`) is not refused for an unreadable repo while another repo of the project takes writes: its result says the reason instead (see Texts). With no such repo it is refused as `not-writable` (R5.2).

Writes, in order:

1. The local store, in one write.
2. The repos of each project: an edit, `on`, `off` or removal line. Each project is `done`, `later` or `failed` on its own.
3. The global expert ends or gets the edit, last.

A save that switches git off or removes a project, and also edits, runs in two parts. Part A writes the leaving changes with the text as it is now. Part B writes the edit, adds and git on, and starts only when every `off` and removal line is in every git repo of its project. A text never reaches a repo that the save wanted to leave.

**Results.** Per project: `did` (`edited`, `added`, `removed`, `git-on`, `git-off`, `unchanged`), `code` (`done`, `later`, `failed`), `reason`, `git`, `textInRepo`, `held`, `repos`, and the `computer` of an `off` line. The save is `complete` when every project is `done` and the edit is in some store. `editSaved` says whether the edit's text is in some store. `nothing-saved` is the answer when no project is `done` and the edit is in no store. The old route `POST /api/project/commands` sets `partial: true` on its answer when the save is not complete (R12.6).

**Same key.** Every line of a save has the request's key as `k`. A repeat finds the lines with that key and writes only what is missing. A request that differs from the first under the same key is `idempotency-conflict`.

A repeat while the edit is still missing is refused with `idempotency-conflict`, and nothing is written, when one of these holds for a project the save found lines in:

- The save has a place choice that does not leave the project: an add or a git on.
- The edit is missing, the save has no place line in a project it leaves, and somebody chose a place there after the first try, with the expert in git there.
- A newer place line in the repos of the project puts the expert back in git, after the save's own line.
- The save removes a local copy of the project, every repo of the project can be read, and the newest place line in the repos still puts the expert in git.

When the edit is missing and the save has a removal or git off of an expert in git, every git repo of that project must be open and writable before anything is written. Else the refusal is `not-writable` (exit 18) and nothing is written.

A repeat never undoes a newer place choice of somebody else. A project where somebody chose a place after the first try is kept as it is.

| Refusal | HTTP | CLI exit | When |
|---|---|---|---|
| `name-taken` | 409 | 10 | another expert of that name is in a project concerned |
| `not-in-project` | 409 | 10 | a git choice for a project the expert is not in here |
| `no-project` | 409 | 10 | the save would leave the expert in no project here, without removing it |
| `not-writable` | 503 | 18 | a project can't be changed now, with its reason. Nothing is saved |
| `nothing-saved` | 503 | 18 | no project is `done` and the edit is in no store |
| `no-new-global` | 409 | 10 | `add-expert` on any channel but the web UI's: a new expert belongs to projects, choose them with `--add-project` |
| `idempotency-conflict` | 409 | 10 | the same key with another request |

Reason codes, one list for refusals, results and `list`:

| Reason | When |
|---|---|
| `project-not-here` | Orca here does not list the project |
| `no-repo` | the project has no repo Pernix can use here. In the offers of `GET /api/experts/all`, a project whose repos all belong to earlier projects and are all closed has the code of its repo instead, so one without a login is left out of the page too |
| `repo-opening` | the first fetch of a repo still runs. Core sends `resync` when a repo starts to open, opens, or closes for another reason (`note_closed`), so an open page follows it |
| `repo-closed` | Pernix failed to open the repo, or it is not open |
| `repo-not-set-up` | no GitHub login is chosen for the repo, or its folder is gone or is not a git checkout, or Orca lists it and Pernix has not scanned it yet. Settings, Experts leaves the project out and shows no error |
| `repo-read-only` | the data is from a newer Pernix |
| `data-unreadable` | the project data can't be read |
| `repo-list-incomplete` | Orca's list of repos is incomplete, so a removal or git off waits for the full list |
| `computer-name-missing` | this computer has no valid Pernix name for a git off (`pernix.machine`) |
| `names-unreadable` | a local copy waits with a new name, and the names of the other experts can't be read |
| `name-taken` | the text's name is taken there: `another expert there is already named "<name>"`. In a refusal also the id of that expert |
| `local-store` | `settings.json` can't be read or written |
| `place-first` | an edit, add or git on waits for a git off or removal of the same save |
| `write-failed` | a repo refused the write |

## CLI

```text
pernix expert add <name> --about … --persona … [--project <key>] [--add-project <key>]... [--git [<key>=]<on|off>]...
pernix expert edit <expert> [--project <key> | --global] [fields] [--add-project <key>]... [--rm-project <key>]... [--git [<key>=]<on|off>]...
pernix expert rm <expert> [--project <key> | --all-projects | --global] [--reason <text>]
pernix expert list [--project <key> | --all | --global | --item <id>]
pernix expert show <expert> [--project <key> | --global | --item <id>]
```

- `<expert>` is a name or an id (`pe_…`). An id that exists goes first. `assign`, `change --to` and `ask` take a name or an id too: a matching name goes first, else the id picks its row among the experts the command reads. Two experts with one name are refused with exit 10, and the refusal lists their ids. An expert only on another computer has no id here, so it is not listed.
- `--project`, or the project of the current directory, says which expert a name means. `show` and `edit` with an id need no project.
- `add` keeps git off unless `--git on`. `--git on` without a key is for the project of `--project`. `--git <key>=on` names another project.
- `rm` without a flag removes from the current project only, and says so. `--all-projects` removes the expert from every project on this computer. A project that is not on this computer keeps its copy.
- `edit --rm-project` may not take the expert's last project: it is refused with `no-project`. `rm` may.
- `add --global` is refused with `no-new-global` (exit 10): `New experts belong to projects. Choose them with --add-project <project>.`
- `list --all` prints each expert once, with its id and its projects. `list` and `show` print the id.
- Lines of `list` and `show`, one per project under the expert: `alpha: in git`, `beta: only on this computer`, `gamma: in git, gets the last change later: <reason>`, `delta: in git, not updated: another expert there is already named "DBA"`, `old-app: only on this computer, the project is not here now`, `epsilon: only on mac-7f3a` (git off in its repo, named by another computer), `text still in the repo of zeta`. `show` adds the author and time of each copy.
- **Refusals with `--json`.** A refusal from pernixd prints its error body on stdout, one line, unchanged, for every save (`add`, `edit`, `rm`), for `edit --global` and `rm --global` too, and for an unknown id that `edit --add-project` sends. Its text stays on stderr. A refusal the CLI decides itself, before any request, prints nothing on stdout.
- **Exit.** 0 when the save is `complete`. 54 when it reached only some projects: `Saved only in some projects.` on stderr, then the command to run again with the printed `--key`. When `edit` or `rm` named the expert by its name, the printed line gives its id, to use in place of the name. With `--json` that head is not printed: stderr holds the key line alone, and stdout the body. 18 when nothing was saved. 10 for the refusals of the table above. 16 for an unknown expert id in `show`, `edit` and `rm`.
- **Adding by id.** `edit <id> --add-project <p>` also adds an expert that a removal left in no project: pernixd decides, and an unknown id is 16 with `No expert with id <id> on this computer.` A lone `--model` or `--effort` needs `--agent`, because the expert's agent is not known here.
- **Texts.** Printed after the results. `rm --all-projects` without `--json` adds one sentence for the listed projects whose experts can't be read and that the result does not name: `Can't read the experts of <projects> now. If the expert is there, it stays there.` A local copy that a whole removal takes away from a listed project whose repo can't be read gets its own line instead: `<project>: removed on this computer. <reason>. If the expert is in git there, it comes back.` The exit stays 0. Per project: the local-only note of a new local copy, the git on note, the git off note with the name of the `off` line's computer, and the note that a removal keeps the text in the repo. Once per complete save: the note of a whole removal (`A project that is not on this computer keeps its copy.`), and the global note (`Projects you did not choose can no longer use this expert.`) after a global expert's move into projects.
- A save with `editSaved: false` starts with `Saved only in part. The edit was not saved.`

## Global experts

A global expert is one expert for all projects on this computer. It is an `expert` project event with the project key `global` (`settings::global_key`), kept in `<data>/settings.json` under `experts`: an array, oldest first, every change with `by`, `at` and `reason`. It is written to no repo until it goes into a project. `pernix expert edit <name> --global --add-project <key>` moves it there with its id. The global expert itself never syncs.

- **Storage**: an entry that can't be read is logged and kept, and the next save keeps it. An `experts` value that is not an array is logged, gives no global experts, and refuses writes. A pernixd of v0.0.28 ignores the key and keeps it on save.
- **Which expert a name means**: `pernix_rules::expert::find` (pure), served by `GET /api/experts` with `?item=<id>`, `?project=<key>` or `?scope=global`. Order: the live project expert of the item's project, else the live global expert here, else an expert elsewhere (see the next bullet). Two live experts of one scope are `Ambiguous` and never fall through.
- **Experts elsewhere**: `chat_holder` and `row_state` (`crates/pernix-rules/src/expert.rs`) decide. A project expert is elsewhere when its place here is off and an `off` line names another computer that holds it. A global `started` line is from another computer when its `rev` is not in the global history here and its `machine` is not this clone's name. The machine name alone is no test, because each data clone has its own. `rev` alone is no test either: a lost `settings.json` would show this computer as another.
- **rev**: a global `started` line carries `rev`, the id of the expert's last add or edit event. `ConsultPost::Started` requires it for a global expert and answers 400 without it. The global history keeps every event, so `rev` finds the expert after a rename, edit or removal.
- **Writes**: `POST /api/experts/commands` takes `add-expert`, `edit-expert` and `rm-expert` on the global fold, checked by `project::authorize`: human or foreman only. Any other command kind is 400. Global changes appear in no project history, and UI streams get a plain `resync`.
- **New ones**: neither the web form nor the CLI makes one. `add-expert` is refused with `no-new-global` (exit 10) on every channel but the web UI's, after `authorize`, and the form no longer sends it. Existing global experts keep their edit, ask, list, show, move into projects and removal.
- **Instructions**: `reveal_instructions` gates them on `GET /api/experts`, as on the project routes. An expert elsewhere never has any.
- **Protocol**: since `PROTOCOL` 17, `ExpertStartView.expert` is an `ExpertRef`, so the start reply names a global expert by its `rev`.

## Assigned experts

The human or the foreman assigns experts to an item, for the whole item or one part, and the item shows suggestions by word match. Assignment alone never makes a consultation required: the `required` mark does (below).

- **Storage**: `items/<id>/experts.jsonl`, lines `assigned {expert, part}`, `changed {from, expert, part}`, `unassigned {expert}`, each with key, time, author and channel, plus the expert's name and agent unit, and `computer` for a global or a local expert, never for an expert in git. Neither the instructions nor "Ask it about" are stored (`ExpertAssignLine`, `crates/pernix-model/src/expert_assign.rs`), and `approved-without` (below). Read leniently, merged by line union. No new `history.jsonl` op: an older pernixd skips the file and keeps it. Lines show in the item History only.
- **Fold and checks**: `crates/pernix-rules/src/expert_assign.rs`. `fold` orders lines by (time, key), one row per expert, last line wins. `check`: human or foreman, item not Done or Abandoned, expert assignable, not assigned twice, part on the item (`parts_of`: Whole always; a Spec adds Requirements, Design, Tasks and Test cases unless QA is skipped; a Task adds Test cases when QA is declared yes). `suggest`: whole words of title, then description, against the expert's name and "Ask it about", a fixed list of everyday words skipped.
- **Row state**: `row_state` (`crates/pernix-rules/src/expert.rs`), by id. The project's history first. A live place is `here`. An off place with another computer named is `only-on` with that computer (the stored one when it is among them, else the newest). Otherwise it is `removed-project`. Then this computer's global history: live `here`, else `removed-computer`. Else `only-on` with the computer the row stored. A computer name never decides: an id in a history does.
- **Assignable**: live project experts, then live global experts here, each name once, from `pernix_rules::expert::all`. An expert elsewhere is not assignable. Change of an `only-on` row keeps that expert and its stored computer.
- **Routes**: `GET /api/items/{id}/experts` gives `{assigned, suggested, choices, parts}`; `assigned` rows carry `state`, `computer` for `only-on`, and the asked count (global turns matched by `rev`). `POST /api/items/{id}/experts` `{op: assign|change|unassign}` with `Idempotency-Key`. UI event `item-experts`; the panel also reads again on project events and on the plain `resync` that a global expert change sends.
- **Start lines**: `prompt::expert_lines` writes one line per `here` expert of the whole item and of the role's part (product Requirements, architect Design, qa Test cases, teamlead Tasks). `only-on` and `removed-*` rows get none. Assignee prompts carry them before STANDARDS, `RoleStartPlan.experts` carries them to `pernix role start`.
- **CLI**: `pernix expert assign|change|unassign <name> --item <id>` (`crates/pernix-cli/src/expert_assign.rs`). `resolve_name` finds `assign` and `--to` names through `GET /api/experts?item=<id>`, `change` and `unassign` names among the assigned rows, the live one first. `expert list --item` shows "Assigned:" with part and state (`removed from the project`, `removed from this computer`, `only on <computer>`) and "Others:" with suggestions; `--json` adds `assignment {part, by, at, state, computer?}` or `suggested`. `assign` and `change --to` of a local expert print the R2.9 text after the result, from the copies of the lookup row and the item's project; `--json` prints none of it.
- **Required mark**: `required` on `assigned` and `changed` lines, absent when false. `assign --required yes`; `change` without `--required` keeps the row's mark, `--required yes|no` sets or clears it. `list --item` shows "required" after the part, `--json` `assignment.required`.
- **Missing experts**: computed on read, never stored. For each doc at gate `pending-review`, a required row of that doc or of the whole item with no answered turn of that expert (any part, any asker). The item view carries `missingExperts`, absent when empty. It blocks nothing. `doc submit` prints one line per missing expert from its answer, `item show` prints the same lines.
- **Approval record**: when a doc is approved with a missing expert, `approved-without {key, at, by, channel, doc, experts}` is appended to `experts.jsonl` before the approval, in one core call with the approval's key. A retry with the same key writes no second record. History shows the record only when the item has an approval event of that doc with that key.
- **Watch line**: the `doc-submitted` summary of a waiting doc names its missing experts, "Design submitted; no answer yet from required expert PostgreSQL DBA". Live and replay (`pernix watch --drain`) take the names from the core, replay with the state at read time, for the latest submit only.
- **Web**: `web/src/item/Experts.tsx` panel above Expert chats, `ExpertAssign.tsx` dialog loaded on click. `here` and `only-on` rows offer Change and Unassign, removed rows Unassign only. "No experts yet" shows only when neither the project nor this computer has an expert. The dialog has a Required switch under Part, its help follows the part ("Flags the design until this expert answers. You or the foreman can still approve it."). A required row gets the tag "Required" after its part. `item/MissingNote.tsx` shows one note per waiting doc from `missingExperts`, on the item page and in the approve dialog (`docs/DocHead.tsx`).

## Prompt box

`POST /api/experts/draft {prompt, form, expert?}`: the open request is the run. No run id, no stop route. Without `expert` the run fills in a new expert. With it (an Edit run) it changes the six fields sent.

- **Agent**: the `aiHelp` key of `settings.json`, named Form help in the UI and `settings form-help` (`GET`/`PUT /api/settings/form-help`) (array of changes, last one counts; `entry: null` or none = built-in `claude`, `haiku`, `low`). It is read once at start, before the slot is taken, with the matrix. `AI_HELP_AGENTS` = `claude`, `codex`. A stored agent outside the list is refused with 409 `ai-help-agent` before any process starts; an agent not found is 503 `agent-missing`. A change during a run leaves that run alone.
- **Expert form reply**: the schema offers the `EXPERT_AGENTS` in Orca's matrix (`claude` alone when Orca's list is unread). A reply naming another agent is a bad reply. When that list holds none of them, the request is refused with 503 `unavailable` (`expert-agents`) before any run. Model and effort stay null for an agent Orca lists no models for.
- **Edit run**: stdin is one JSON object `{request, expert}`, so the expert's text is data. The reply has a new value or `null` per field, and `null` keeps the field as it was. pernixd merges the reply over the expert and checks only changed texts. Agent, model and effort change as one unit, and a combination the matrix does not offer leaves all three. Instructions the agent can't return whole are refused before the slot is taken: over 25,000 characters for codex (`CODEX_EDIT_MAX`), over `PERSONA_MAX` for claude.
- **Run**: pernixd runs the agent on its own thread, in an empty owner-only temp dir, prompt on stdin, env cleared to a short list, schema from the matrix (every field required, `model` and `effort` null when not set). `claude -p` (tools off, JSON schema, `--no-session-persistence`). codex: `codex exec --ephemeral --ignore-user-config --ignore-rules --no-subagents --skip-git-repo-check -s read-only --web-search disabled`, each `shell_tool`, `code_mode_host`, `apps`, `plugins`, `hooks`, `multi_agent`, `browser_use`, `computer_use`, `in_app_browser`, `image_generation`, `view_image` turned off with `--disable`, `--output-schema <run dir>/schema.json --json`, the system text as `-c developer_instructions=` (TOML string), prompt from stdin. `find(name)` looks in pernixd's `PATH`, then `$HOME/.local/bin`, at each start, never cached; `pernix daemon install` captures the dirs of `claude`, `codex` and `agy` in the service `PATH` (`crates/pernix-svc/src/capture.rs`).
- **Stream**: a blank line per keepalive (1 s), then one line `{"draft"}` (an Edit run: the whole expert, plus `"changed": [<field>]`) or `{"error": "signed-out" | "bad-reply" | "failed" | "too-old" | "timed-out", "agent": "<agent that ran>"}`. `failed`: the run ended with an error and the sign-in is not "no", or a run for a new expert hit the limit, or its wait failed. `timed-out`: an Edit run hit the limit. `too-old`: codex exit 2, its argument parser refused a flag. pernixd checks the reply with the expert field rules and the agent matrix. Nothing is stored.
- **Limit**: 5 minutes for either agent (`RUN_LIMIT`). The limit ends the tree as a cancel does and answers `failed` (an Edit run: `timed-out`), with no sign-in read.
- **End**: closing the connection (Stop, form closed, tab gone, Ctrl-C of `pernix expert draft`) cancels the run: the process group (Windows: job object) is killed, reaped and its dir deleted. pernixd stop does the same. A hard kill leaves `<data>/assist.json`; the next start kills that group if the pid start time matches. Apart from the 5 minute `RUN_LIMIT` (see Limit), no clock ends a run.
- **Slot**: one run per pernixd. Same `form` replaces its open run, another `form` gets 409 `draft-busy`.
- **Availability**: `GET /api/experts/availability` per expert agent. Installed from the Orca agent matrix, signed in per agent (its sign-in in the Expert agents table; opencode unknown; 30 s kill limit), the checks at the same time. Only `ok` is cached (5 min). Read by the Experts group, its Retry, tab return and `pernix expert list|show`, never by `GET /api/project`. `pernix expert ask` reads `?agent=<name>`, only its own agent's check, and only for an agent whose sign-in pernixd checks (codex, agy). Form help has its own `GET /api/settings/form-help/state` (`ok | not-installed | signed-out | unknown | not-offered`), with one cache per agent: a codex sign-in read never changes claude's `ok`.

## Compatibility

No store `SCHEMA` bump and no write gate. `experts.jsonl` holds the `expert` events of projects, and `origin` holds the place marks. `PROTOCOL` is now 19 ([watch doorbell](watch-doorbell.md#protocol)): a CLI and a pernixd of different protocols refuse at `/healthz`.

- pernixd v0.0.31 reads `experts.jsonl` and the `origin` key of its lines, and carries them on. It never reads `localExperts`, and it keeps that key and other unknown settings keys on save. Its effects on mixed computers are L1 to L4.
- `consultations.jsonl` is read by item load only. The seal hashes every file, old and new pernixd alike.

## Limits

- Expert agents `claude`, `codex`, `opencode`, `antigravity`, not on Windows. opencode has no sign-in check: providers also come from env and cloud logins, and `opencode auth list` cannot say signed out, so its sign-in is unknown and a signed-out opencode shows in its terminal (`waiting`) or as no answer. agy's tools come from one list (`AGY_DEFAULT_TOOLS`) for roles and experts: an agy release that renames or removes a tool breaks both at once, seen as no answer or a hanging turn, with no automatic check. Run a real expert per agent after an agy or opencode update.
- Form help runs `claude` or `codex` only; codex needs a version whose `exec` takes the D3 flags (exit 2 otherwise: `too-old`).
- Upper limit of a prompt-box run: 5 minutes, for both agents.
- A global expert never syncs between computers. Its copy in a project syncs as a project expert ([Projects](#projects)).
- The write guard is in the `pernix` CLI, keyed on `PERNIX_EXPERT_RUN` that the start command sets (D9), not in pernixd.

## Known limits

| No. | What must happen | What the person sees | How to put it right |
|---|---|---|---|
| L1 | A pernixd v0.0.31 web shows the place mark of an expert line in project history | The line is labelled "Imported from plan.md" | Nothing is lost. Update pernix on that computer |
| L2 | Two computers add the same project for one expert id without knowing of each other | A pernixd of v0.0.31 shows an older text, or "removed". A newer pernixd uses both lines | Update both computers to a newer pernixd |
| L3 | A removal or a git off is saved together with an edit, or an edit follows it, while the expert is in git in another project too, and another computer gets the edit from there before it has synced this project. Or another computer edits the expert before it knows of the removal or git off | That computer can write the new text into this project's repo. After its next sync the removal or git off holds again, but the text stays in the repo and its git history. A pernixd of v0.0.31 also shows the expert as live there | A text in a repo can't be taken back. To be safe, remove the project or switch git off first, let the other computers sync, then save the edit. Update a computer with v0.0.31 |
| L4 | A person removes an expert that a pernixd of v0.0.31 shows as live (L3) | It is a real, newer removal. It also ends the local copy | Add the expert again with `pernix expert add` if it is wanted |
| L5 | Two computers switch git off for one project without knowing of each other | Each computer names only one of them, in a row or a refusal. Both have a copy | Check both copies with `pernix expert list --all` on each computer. Remove the copy that is not wanted with `pernix expert rm <expert> --project <key>` |
| L6 | Local copies get many edits | `settings.json` grows with each edit. Measured: 26 MB after 50 edits of 100 KB text in 5 projects | Remove local copies that are not needed with `pernix expert rm`. No other fix now |
| L7 | A removal or git off made on another computer, or a removal made here whose local line failed to store, while one repo of the project that has that line can't be read here | No hold applies without that local line, so a newer text can reach the other repos. A removal made here whose local write failed still says `done` and prints no key | Removal from another computer: repair copies it when the unreadable repo opens, and a text already in a repo stays. Removal made here: check `settings.json` in the data folder (log line `pernixd: local expert copies not saved`) |
| L8 | Orca lists fewer repos of a project than it has, and does not say so | Pernix counts only the listed repos. A text can reach the other repos, and no hold applies | Make Orca list every repo of the project again. Pernix reads Orca's list at Orca's next read. `pernix repo sync <repo>` does not read the list |
| L9 | A new expert reaches one repo of a project, and that repo is closed when the command is repeated with its key | Pernix can't see the first expert, and creates a second one with the same name. Both show once the repo is open | Remove one of them by id: `pernix expert rm <id> --project <key>` |
| L10 | A computer adds an expert again with a local copy, while another computer's `on` line for it is older than that add, and the command is repeated with its key | Repeating the command switches git off in that project. No text leaks: the `off` line has none | Add the expert to git again: `pernix expert edit <expert> --project <key> --git on` |
| L11 | A save holds only adds where the expert already is, or git choices that are already so. It changes nothing and leaves no record of its key. The same command is sent again after another computer removed the expert or switched git off | No live copy is left on this computer there: an add counts as new, so the expert is in the project again, with git on also in git, with its text. A git choice is refused as `not-in-project`. This computer still has a live local copy there: an add changes nothing, but git on counts as new and puts the expert in git again, with its text. The CLI names a key only for an incomplete save | Remove it again with `pernix expert rm <expert> --project <key>`, or switch git off again with `pernix expert edit <expert> --project <key> --git off`. Committed text can't be fully taken back |
| L12 | One save takes an expert out of its last project and adds it to another, and the add fails | The expert is in no list until the same command is repeated with the printed key. Its text is still in the stored data | Repeat the same command with the printed `--key`, and the id in place of the name |
| L13 | With `--json` a whole removal does not name the projects that can't be read | The result body alone, with no sentence about those projects. The expert may still be in them | `pernix expert list --all --json` names them (`unreadable`) |
| L14 | A save reaches only some projects. In another project it had nothing to change, and a repo of that project closes before the command is repeated with its key | The whole repeat can be refused with the reason of the closed repo, because nothing records that this project was done. The projects that are not finished wait too | Open the repo, then repeat the same command with the printed `--key`, and the id in place of the name |
| L15 | The newest text of an expert is only in repos that this computer can't read now. Then git is switched on for a copy that is behind, the expert is added with git on, or an edit does not name every field. For example: one save renames and edits the expert and adds alpha with git on, while a repo of gamma is closed, so gamma waits. Then the repo of alpha closes, the repo of gamma opens, and git is switched on for gamma | Pernix does not know the newer text. It writes the older one into the project's repo and answers `done`. That text can't be taken back. When the closed repo opens, the newest text follows, unless its name is taken in the project. An edit keeps the older text in the fields it does not name, and wins as a whole: these fields then go to every copy, in git too, and the newer ones stay only in the history | Before any of the three, open the repos of all projects that `pernix expert list --all` names under "Can't read the experts of", and check the text with `pernix expert show <id>` |
