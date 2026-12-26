# Experts

Expert agents other agents consult about an item. A project expert is a stored definition (name, "Ask it about" description, instructions, one agent unit). An asking agent runs `pernix expert ask`, the CLI starts the expert in its own Orca terminal in the asker's worktree and types the question, and pernixd records each turn on the item. A doc quotes an answer in a `Consulted` block that `pernix expert verify` checks against the record. The human and the foreman manage experts in Settings or the CLI, and a prompt box fills in a new expert with a headless `claude -p` or `codex exec` run.

Spec: [2026-12-24-experts](../specs/2026-12-24-experts/requirements.md), design in its [design.md](../specs/2026-12-24-experts/design.md). Settings and prompt box: [2026-12-26-expert-settings](../specs/2026-12-26-expert-settings/requirements.md), [design.md](../specs/2026-12-26-expert-settings/design.md). Assignment to an item: [2026-12-26-expert-assign](../specs/2026-12-26-expert-assign/requirements.md), [design.md](../specs/2026-12-26-expert-assign/design.md). Project data it extends: [project store](project-store.md). Item store: [store](store.md).

## Components

| Component | Where | Role |
|---|---|---|
| Model | `crates/pernix-model/src/expert.rs`, `consult.rs`, `wire.rs` | `ExpertDef { name, description, persona, agent: RoleAgent, reason }`. `ExpertName` 1-60 chars, unique per project case-insensitively (`same`). `DESCRIPTION_MAX` 200 chars, `PERSONA_MAX` 100 KB. `EXPERT_AGENTS` = `claude`, `codex`, `opencode`, `antigravity` (Orca's ids; `agy` is stored as `antigravity`). `ProjectOp::Expert { expert, def, reason }`: no `expert` adds, `expert` with `def` edits, `expert` without `def` removes. `ConsultLine`: `started`, `sent`, `stop`, `ended` (`answered`, or `failed`: `closed`, `stopped`, `not-sent`, `no-answer`), keyed by `cs_` id and turn. Views `ExpertView` (`added`: creator, time and reason from the add event, kept by edits), `ExpertDraft`, `ExpertAvailability` (`ok`, `not-installed`, `signed-out`, `unknown`), `ConsultSessionView`, `ConsultTurnView`, `ConsultLive`, `ConsultFileView`. |
| Rules | `crates/pernix-rules/src/project.rs`, `consult.rs` | Pure. `project::fold` reads `events.jsonl` plus `experts.jsonl`. Expert commands: human or foreman only (`RuleError::ExpertsWho`), unique name, agent with a start command. `consult::check`: item not sealed (a seal first ends open turns as `failed: stopped`), expert live, one open turn per session, `sent` and `ended` need an open `started`, first `ended` wins; a later `ended` is stored only when it is the first with a changed files list, as a copy of the first plus that list. `turn_end` decides a turn ended from the Orca agent row, `live` says answering or waiting. |
| Store | `crates/pernix-store/src/project.rs`, `item_io.rs`, `layout.rs` | `<login>/project/experts.jsonl` holds `expert` project events. `items/<id>/consultations.jsonl` holds `ConsultLine`s, appended by `append_consult` on the journal path, `Sealed` on a sealed item. Lines stay out of `Item`; `load_consults` reads them leniently on purpose: a line it cannot decode (a line kind or value from a newer pernixd) is skipped and unknown keys are ignored, so a newer line never hides an item's other chats. Both merge by line union. `assist.rs`: the prompt-box run (`find`, `Run`, `signed_in`, `clear_leftover`), see [Prompt box](#prompt-box). |
| Engine | `crates/pernix-engine/src/consult.rs`, `project.rs` | Records every line through `consult::check`, builds session views, and watches this machine's expert terminals: saves a turn end no CLI saw, raises the `ExpertWaiting` flag (`waiting: human`) while a turn waits in its terminal, closes terminals (after a stop, when the asker's terminal is gone, and every terminal of a sealed item, also one a merge sealed; never after `failed: not-sent`, whose terminal waits for the next question). Expert instructions leave pernixd only in the expert-start reply and in views for the human and the foreman (D7a). |
| Events | `crates/pernix-engine/src/events.rs` | `EventLog::consultation`: item `ev` frame kind `consultation` to UI streams. No history line and no `Meta`, so `pernix watch` and the doorbell never see it. |
| API | `crates/pernix-api/src/consult.rs`, `project.rs` | `GET /api/items/{id}/consultations` (both listeners; `?session=<cs>` returns that chat only). `POST /api/items/{id}/consultations` (CLI, one line per `Idempotency-Key`). `POST /api/items/{id}/consultations/{cs}/stop` (both listeners; the asker or the human). `POST /api/items/{id}/expert-start` (CLI): the expert with its instructions for one start. `GET /api/project` gains `experts`; `POST /api/project/commands` gains `add-expert`, `edit-expert` (also renames), `rm-expert`. `assist.rs`: `POST /api/experts/draft` and `GET /api/experts/availability` (both listeners, human or foreman), error kinds `draft-busy` (409), `ai-help-agent` (409) and `agent-missing` (503). `GET|PUT /api/settings/ai-help` and `GET /api/settings/ai-help/state` (both listeners). |
| Orca | `crates/pernix-orca/src/schema.rs`, `focus.rs` | Agent rows gain `address`, `stateStartedAt`, `lastAssistantMessage` and `programStatus.message`. `Focus::close` sends socket `terminal.close` for a handle a `started` line of this machine records. |
| CLI | `crates/pernix-cli/src/expert.rs`, `expert_ask.rs`, `expert_assign.rs`, `role.rs`, `http.rs`, `exit.rs` | `pernix expert add`, `edit` (`--name` renames), `draft`, `rm`, `show`, `list`, `log`, `verify`, `copy` (`expert.rs`). `--global` on `add`, `edit`, `rm`, `list` and `show` takes the global experts. `list` and `show` read `GET /api/experts/availability`: text `(can't run: <reason>)`, `--json` `availability: {state, reason}`; `ask`, `wait`, `stop` (`expert_ask.rs`). `role::expert_command` builds the start command from `EXPERT_LAUNCH`, one entry per agent (see [Expert agents](#expert-agents)): `expert_frame` before the instructions, model, effort, the human's Orca permission flags, `; exit`. Windows refused. `http::request` refuses every write except render, read-now and watch acks while `PERNIX_EXPERT_RUN` is set (exit 10). `settings ai-help` (`--agent`, `--model`, `--effort`, `--unset`) sets the prompt-box agent. |
| Web | `web/src/item/Experts.tsx`, `item/ExpertAssign.tsx`, `item/ExpertChats.tsx`, `item/Notice.tsx`, `project/History.tsx`, `text/flags.ts`, `system/Experts.tsx`, `system/ExpertForm.tsx`, `system/expertFields.ts`, `system/AiHelp.tsx` | Item Expert chats list and session dialog (Open terminal, Stop), the waiting notice, Project History lines for `expert-added`, `expert-edited`, `expert-removed`. Settings AI help row (`AiHelp.tsx`): the prompt-box agent and its sign-in state. Settings Experts group: rows with "Added by" and the can't-run mark, New and Edit form (loaded lazily, prompt box in New only), Remove confirm, the "All projects on this computer" choice for global experts and their Copy to project window. `ExpertChats.tsx` labels a global expert's chat from another computer "Expert from <computer>". `expertFields.ts`: Fill in writes only fields the person has not changed. |
| Manuals | `src/pernix/skills/pernix/experts.md`, `src/pernix/agents/*.src.md` | How to ask, wait and quote. Role agents get one line pointing to it. |

## Ask

```mermaid
sequenceDiagram
  participant C as pernix CLI (asker's terminal)
  participant D as pernixd
  participant O as Orca
  C->>D: POST expert-start (expert, instructions)
  alt no live terminal for the session
    C->>O: terminal create --worktree <asker's> --command "<start>; exit"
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

- **Answer**: the expert's last assistant message, cut at Orca's 8000 characters (`cut`). Thinking and tool calls are never stored.
- **Wait**: `--wait` default 100 s, below Claude Code's 120 s shell limit. Past it `ask` exits 50 `running` with the `pernix expert wait cs_<id> --turn <n>` command in `next`. A turn that waits for a person in its terminal exits 51. The turn lives in the terminal, so a killed `ask` loses nothing.
- **Changed files**: a git snapshot at send and at end. Files changed while the expert worked exit 52 unless `--allow-changes`. pernixd has no end snapshot: when it records the end first, `ask` or `wait` compares and adds the list to the stored turn. `null` in the output: nobody compared.
- **Follow-up**: `--session cs_<id>` types into the same live terminal. When that terminal is gone, a new one starts with the earlier messages. A chat whose name now finds another expert is refused (`other-expert`) before a terminal opens.
- **Stop**: `pernix expert stop` or the dialog's Stop; pernixd closes the recorded terminal (`terminal.close`). Exit 53 when the agent, terminal or turn is gone.
- **Verify**: every blockquote whose first line is `**Consulted** <name>, \`cs_<10 hex>#<turn>\``; the quote, whitespace collapsed and split on `…`, must occur in order in the recorded answer. Exit 13 unless all are verified.

## Expert agents

One table, `EXPERT_LAUNCH` in `crates/pernix-cli/src/role.rs`, one entry per name of `EXPERT_AGENTS`. An entry holds what differs: the start command, Orca's permission flags for the human's choice, a sign-in check, a model fallback and the `settle` pause. `ask`, the turn rule, the record and stop are one code path for all agents. Adding an agent is a new entry and its name; removing one deletes its name (stored experts then show and refuse as today).

| Agent | Start command | Sign-in | Notes |
| --- | --- | --- | --- |
| `claude` | `claude --agents <json> --agent pernix-expert` | own check in the asker's environment | model fallback `opus` |
| `codex` | `codex -c developer_instructions=<TOML string> [-m <m>] [-c model_reasoning_effort=<e>]` | pernixd: `codex login status`, exit 1 is signed out | trust prompt of the repo root has no Orca row: the idle wait reports it as `waiting` |
| `opencode` | `OPENCODE_CONFIG_CONTENT=<json> opencode --standalone` | unknown: no check | `settle` 2 s |
| `antigravity` (`agy`) | `agy --add-dir <dir> --agent pernix-expert [--model <m>] [--effort <e>]` | pernixd: `agy login --status`, exit 0 signed in, exit 1 signed out, else unknown | needs its file, below |

- **Agy's file.** agy takes its instructions only from `<data>/expert-run/<cs>.<ask pid>/.agents/agents/pernix-expert.md`: folder 0700, file 0600. The header holds `name`, `description` and the `tools` line of `AGY_DEFAULT_TOOLS` (`scripts/lib/agy.mjs`, the same list as agy roles); the expert's frame and instructions are the body. `ask` writes it before the terminal opens and deletes it once the agent is idle, before the first question. Every other way out of `ask` where the terminal closes or never opens deletes it too. A prompt still open at the end of `--wait` keeps it, and the next `ask` of that asker closes that terminal and deletes the file. A killed `ask` leaves it: pernixd deletes a folder whose pid no longer runs when no live terminal is noted for its consultation in `<data>/expert-chats`. It checks at start and on each good terminal list.
- **Lost first question (D9a).** opencode 2.6.7 can take a first question that was sent after idle and lose it: its input box is not ready when idle and the boot row say it is. `ask` waits `settle` after idle before it types. `ask` and `wait` run one rule on every turn: a turn is lost when more than 10 s passed since the send, Orca reports idle without a blocked reason, and the row read again is still the `done` from before the send. A lost turn is recorded `failed: not-sent` (exit 53) and its terminal closes after that record. The question is never sent twice: the next ask meets a new agent.
- **No answer (R2.6).** A turn whose row reads `done` after the send with no text is `failed: no-answer` (exit 53). The terminal stays open and a follow-up goes to it. `pernix_rules::consult::turn_end` decides it for every agent. The text names the agent and points to its terminal, and copies nothing from the screen.

## Global experts

A global expert is one expert for all projects on this computer. It is an `expert` project event with the project key `global` (`settings::global_key`), kept in `<data>/settings.json` under `experts`: an array, oldest first, every change with `by`, `at` and `reason`. Nothing is written to a repo. Sync is by copy only (`pernix expert copy`).

- **Storage**: an entry that can't be read is logged and kept, and the next save keeps it. An `experts` value that is not an array is logged, gives no global experts, and refuses writes. A pernixd of v0.0.28 ignores the key and keeps it on save.
- **Lookup**: `pernix_rules::expert::find` (pure), served by `GET /api/experts` with `?item=<id>`, `?project=<key>` or `?scope=global`. Order: the live project expert of the item's project, else the live global expert here, else an expert that the item's record shows only on another computer. Two live experts of one scope are `Ambiguous` and never fall through.
- **Elsewhere**: a global `started` line is from another computer when its `rev` is not in the global history here and its `machine` is not this clone's name. The machine name alone is no test, because each data clone has its own. `rev` alone is no test either: a lost `settings.json` would show this computer as another.
- **rev**: a global `started` line carries `rev`, the id of the expert's last add or edit event. `ConsultPost::Started` requires it for a global expert and answers 400 without it. The global history keeps every event, so `rev` finds the expert after a rename, edit or removal.
- **Writes**: `POST /api/experts/commands` takes `add-expert`, `edit-expert` and `rm-expert` on the global fold, checked by `project::authorize`: human or foreman only. Any other command kind is 400. Global changes appear in no project history, and UI streams get a plain `resync`.
- **Instructions**: `reveal_instructions` gates them on `GET /api/experts`, as on the project routes. An expert elsewhere never has any.
- **Protocol**: `PROTOCOL` 13 (`crates/pernix-api/src/lib.rs`, `crates/pernix-cli/src/conn.rs`). `ExpertStartView.expert` is an `ExpertRef`, so the start reply names a global expert by its `rev`.

## Assigned experts

The human or the foreman assigns experts to an item, for the whole item or one part, and the item shows suggestions by word match. Assignment never makes a consultation required.

- **Storage**: `items/<id>/experts.jsonl`, lines `assigned {expert, part}`, `changed {from, expert, part}`, `unassigned {expert}`, each with key, time, author and channel, plus the expert's name and agent unit, and `computer` for a global expert (`ExpertAssignLine`, `crates/pernix-model/src/expert_assign.rs`). Read leniently, merged by line union. No new `history.jsonl` op: an older pernixd skips the file and keeps it. Lines show in the item History only.
- **Fold and checks**: `crates/pernix-rules/src/expert_assign.rs`. `fold` orders lines by (time, key), one row per expert, last line wins. `check`: human or foreman, item not Done or Abandoned, expert assignable, not assigned twice, part on the item (`parts_of`: Whole always; a Spec adds Requirements, Design, Tasks and Test cases unless QA is skipped; a Task adds Test cases when QA is declared yes). `suggest`: whole words of title, then description, against the expert's name and "Ask it about", a fixed list of everyday words skipped.
- **Row state**: `row_state` (`crates/pernix-engine/src/item_experts.rs`), by id: project history first (live `here`, else `removed-project`), then this computer's global history (live `here`, else `removed-computer`), else `only-on` with the computer the line stored. A computer name never decides. An assigned expert never asked on the item still gets `only-on` from its line, because the shared lookup knows another computer only from consultation lines.
- **Assignable**: live project experts, then live global experts here, each name once, from `pernix_rules::expert::all`. An expert elsewhere is not assignable. Change of an `only-on` row keeps that expert and its stored computer.
- **Routes**: `GET /api/items/{id}/experts` gives `{assigned, suggested, choices, parts}`; `assigned` rows carry `state`, `computer` for `only-on`, and the asked count (global turns matched by `rev`). `POST /api/items/{id}/experts` `{op: assign|change|unassign}` with `Idempotency-Key`. UI event `item-experts`; the panel also reads again on project events and on the plain `resync` that a global expert change sends.
- **Start lines**: `prompt::expert_lines` writes one line per `here` expert of the whole item and of the role's part (product Requirements, architect Design, qa Test cases, teamlead Tasks). `only-on` and `removed-*` rows get none. Assignee prompts carry them before STANDARDS, `RoleStartPlan.experts` carries them to `pernix role start`.
- **CLI**: `pernix expert assign|change|unassign <name> --item <id>` (`crates/pernix-cli/src/expert_assign.rs`). `resolve_name` finds `assign` and `--to` names through `GET /api/experts?item=<id>`, `change` and `unassign` names among the assigned rows, the live one first. `expert list --item` shows "Assigned:" with part and state (`removed from the project`, `removed from this computer`, `only on <computer>`) and "Others:" with suggestions; `--json` adds `assignment {part, by, at, state, computer?}` or `suggested`.
- **Web**: `web/src/item/Experts.tsx` panel above Expert chats, `ExpertAssign.tsx` dialog loaded on click. `here` and `only-on` rows offer Change and Unassign, removed rows Unassign only. "No experts yet" shows only when neither the project nor this computer has an expert.

## Prompt box

`POST /api/experts/draft {prompt, form}`: the open request is the run. No run id, no stop route.

- **Agent**: the `aiHelp` key of `settings.json` (array of changes, last one counts; `entry: null` or none = built-in `claude`, `haiku`, `low`). It is read once at start, before the slot is taken, with the matrix. `AI_HELP_AGENTS` = `claude`, `codex`. A stored agent outside the list is refused with 409 `ai-help-agent` before any process starts; an agent not found is 503 `agent-missing`. A change during a run leaves that run alone.
- **Run**: pernixd runs the agent on its own thread, in an empty owner-only temp dir, prompt on stdin, env cleared to a short list, schema from the matrix (every field required, `model` and `effort` null when not set). `claude -p` (tools off, JSON schema, `--no-session-persistence`). codex: `codex exec --ephemeral --ignore-user-config --ignore-rules --no-subagents --skip-git-repo-check -s read-only --web-search disabled`, each `shell_tool`, `code_mode_host`, `apps`, `plugins`, `hooks`, `multi_agent`, `browser_use`, `computer_use`, `in_app_browser`, `image_generation`, `view_image` turned off with `--disable`, `--output-schema <run dir>/schema.json --json`, the system text as `-c developer_instructions=` (TOML string), prompt from stdin. `find(name)` looks in pernixd's `PATH`, then `$HOME/.local/bin`, at each start, never cached; `pernix daemon install` captures both agents' dirs in the service `PATH` (`crates/pernix-svc/src/capture.rs`).
- **Stream**: a blank line per keepalive (1 s), then one line `{"draft"}` or `{"error": "signed-out" | "bad-reply" | "failed" | "too-old", "agent": "<agent that ran>"}`. `failed`: the run ended with an error and the sign-in is not "no", or the run hit the limit, or its wait failed. `too-old`: codex exit 2, its argument parser refused a flag. pernixd checks the reply with the expert field rules and the agent matrix. Nothing is stored.
- **Limit**: 5 minutes for either agent (`RUN_LIMIT`). The limit ends the tree as a cancel does and answers `failed`, with no sign-in read.
- **End**: closing the connection (Stop, form closed, tab gone, Ctrl-C of `pernix expert draft`) cancels the run: the process group (Windows: job object) is killed, reaped and its dir deleted. pernixd stop does the same. A hard kill leaves `<data>/assist.json`; the next start kills that group if the pid start time matches. Apart from the 5 minute `RUN_LIMIT` (see Limit), no clock ends a run.
- **Slot**: one run per pernixd. Same `form` replaces its open run, another `form` gets 409 `draft-busy`.
- **Availability**: `GET /api/experts/availability` per expert agent. Installed from the Orca agent matrix, signed in from `claude auth status --json` (30 s kill limit). Only `ok` is cached (5 min). Read by the Experts group, its Retry, tab return and `pernix expert list|show`, never by `GET /api/project`. AI help has its own `GET /api/settings/ai-help/state` (`ok | not-installed | signed-out | unknown | not-offered`), with one cache per agent: a codex sign-in read never changes claude's `ok`.

## Compatibility

No store `SCHEMA` bump and no write gate (D10): `experts.jsonl` and `consultations.jsonl` are files an older pernixd never reads (item load opens named files only, project load reads `events.jsonl` only). The seal hashes every file, old and new pernixd alike. A machine on an older pernixd neither shows nor breaks on experts.

## Limits

- Expert agents `claude`, `codex`, `opencode`, `antigravity`, not on Windows. opencode has no sign-in check: providers also come from env and cloud logins, and `opencode auth list` cannot say signed out, so its sign-in is unknown and a signed-out opencode shows in its terminal (`waiting`) or as no answer. agy's tools come from one list (`AGY_DEFAULT_TOOLS`) for roles and experts: an agy release that renames or removes a tool breaks both at once, seen as no answer or a hanging turn, with no automatic check. Run a real expert per agent after an agy or opencode update.
- AI help runs `claude` or `codex` only; codex needs a version whose `exec` takes the D3 flags (exit 2 otherwise: `too-old`).
- Upper limit of a prompt-box run: 5 minutes, for both agents.
- Global experts never sync between computers (copy into a project is the way). Required consultation and other agents are later items.
- The write guard is in the `pernix` CLI, keyed on `PERNIX_EXPERT_RUN` that the start command sets (D9), not in pernixd.
