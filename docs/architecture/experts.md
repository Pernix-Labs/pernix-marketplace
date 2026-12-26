# Experts

Expert agents other agents consult about an item. A project expert is a stored definition (name, "Ask it about" description, instructions, one agent unit). An asking agent runs `pernix expert ask`, the CLI starts the expert in its own Orca terminal in the asker's worktree and types the question, and pernixd records each turn on the item. A doc quotes an answer in a `Consulted` block that `pernix expert verify` checks against the record. The human and the foreman manage experts in Settings or the CLI, and a prompt box fills in a new expert with a headless `claude -p` run.

Spec: [2026-12-24-experts](../specs/2026-12-24-experts/requirements.md), design in its [design.md](../specs/2026-12-24-experts/design.md). Settings and prompt box: [2026-12-26-expert-settings](../specs/2026-12-26-expert-settings/requirements.md), [design.md](../specs/2026-12-26-expert-settings/design.md). Project data it extends: [project store](project-store.md). Item store: [store](store.md).

## Components

| Component | Where | Role |
|---|---|---|
| Model | `crates/pernix-model/src/expert.rs`, `consult.rs`, `wire.rs` | `ExpertDef { name, description, persona, agent: RoleAgent, reason }`. `ExpertName` 1-60 chars, unique per project case-insensitively (`same`). `DESCRIPTION_MAX` 200 chars, `PERSONA_MAX` 100 KB. `EXPERT_AGENTS` = `claude` only. `ProjectOp::Expert { expert, def, reason }`: no `expert` adds, `expert` with `def` edits, `expert` without `def` removes. `ConsultLine`: `started`, `sent`, `stop`, `ended` (`answered`, or `failed`: `closed`, `stopped`, `not-sent`), keyed by `cs_` id and turn. Views `ExpertView` (`added`: creator, time and reason from the add event, kept by edits), `ExpertDraft`, `ExpertAvailability` (`ok`, `not-installed`, `signed-out`, `unknown`), `ConsultSessionView`, `ConsultTurnView`, `ConsultLive`, `ConsultFileView`. |
| Rules | `crates/pernix-rules/src/project.rs`, `consult.rs` | Pure. `project::fold` reads `events.jsonl` plus `experts.jsonl`. Expert commands: human or foreman only (`RuleError::ExpertsWho`), unique name, agent with a start command. `consult::check`: item not sealed (a seal first ends open turns as `failed: stopped`), expert live, one open turn per session, `sent` and `ended` need an open `started`, first `ended` wins. `turn_end` decides a turn ended from the Orca agent row, `live` says answering or waiting. |
| Store | `crates/pernix-store/src/project.rs`, `item_io.rs`, `layout.rs` | `<login>/project/experts.jsonl` holds `expert` project events. `items/<id>/consultations.jsonl` holds `ConsultLine`s, appended by `append_consult` on the journal path, `Sealed` on a sealed item. Lines stay out of `Item`; `load_consults` reads them leniently on purpose: a line it cannot decode (a line kind or value from a newer pernixd) is skipped and unknown keys are ignored, so a newer line never hides an item's other chats. Both merge by line union. `assist.rs`: the prompt-box run (`find_claude`, `Run`, `signed_in`, `clear_leftover`), see [Prompt box](#prompt-box). |
| Engine | `crates/pernix-engine/src/consult.rs`, `project.rs` | Records every line through `consult::check`, builds session views, and watches this machine's expert terminals: saves a turn end no CLI saw, raises the `ExpertWaiting` flag (`waiting: human`) while a turn waits in its terminal, closes terminals (after a stop, when the asker's terminal is gone, and every terminal of a sealed item, also one a merge sealed; never after `failed: not-sent`, whose terminal waits for the next question). Expert instructions leave pernixd only in the expert-start reply and in views for the human and the foreman (D7a). |
| Events | `crates/pernix-engine/src/events.rs` | `EventLog::consultation`: item `ev` frame kind `consultation` to UI streams. No history line and no `Meta`, so `pernix watch` and the doorbell never see it. |
| API | `crates/pernix-api/src/consult.rs`, `project.rs` | `GET /api/items/{id}/consultations` (both listeners; `?session=<cs>` returns that chat only). `POST /api/items/{id}/consultations` (CLI, one line per `Idempotency-Key`). `POST /api/items/{id}/consultations/{cs}/stop` (both listeners; the asker or the human). `POST /api/items/{id}/expert-start` (CLI): the expert with its instructions for one start. `GET /api/project` gains `experts`; `POST /api/project/commands` gains `add-expert`, `edit-expert` (also renames), `rm-expert`. `assist.rs`: `POST /api/experts/draft` and `GET /api/experts/availability` (both listeners, human or foreman), error kinds `draft-busy` (409) and `claude-missing` (503). |
| Orca | `crates/pernix-orca/src/schema.rs`, `focus.rs` | Agent rows gain `address`, `stateStartedAt`, `lastAssistantMessage` and `programStatus.message`. `Focus::close` sends socket `terminal.close` for a handle a `started` line of this machine records. |
| CLI | `crates/pernix-cli/src/expert.rs`, `expert_ask.rs`, `role.rs`, `http.rs`, `exit.rs` | `pernix expert add`, `edit` (`--name` renames), `draft`, `rm`, `show`, `list`, `log`, `verify` (`expert.rs`). `list` and `show` read `GET /api/experts/availability`: text `(can't run: <reason>)`, `--json` `availability: {state, reason}`; `ask`, `wait`, `stop` (`expert_ask.rs`). `role::expert_command` builds the claude start command: `--agents` JSON with `expert_frame` before the instructions, model, effort, the human's Orca permission flags, `; exit`. Windows refused. `http::request` refuses every write except render, read-now and watch acks while `PERNIX_EXPERT_RUN` is set (exit 10). |
| Web | `web/src/item/ExpertChats.tsx`, `item/Notice.tsx`, `project/History.tsx`, `text/flags.ts`, `system/Experts.tsx`, `system/ExpertForm.tsx`, `system/expertFields.ts` | Item Expert chats list and session dialog (Open terminal, Stop), the waiting notice, Project History lines for `expert-added`, `expert-edited`, `expert-removed`. Settings Experts group: rows with "Added by" and the can't-run mark, New and Edit form (loaded lazily, prompt box in New only), Remove confirm. `expertFields.ts`: Fill in writes only fields the person has not changed. |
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
- **Changed files**: a git snapshot at send and at end. Files changed while the expert worked exit 52 unless `--allow-changes`.
- **Follow-up**: `--session cs_<id>` types into the same live terminal. When that terminal is gone, a new one starts with the earlier messages.
- **Stop**: `pernix expert stop` or the dialog's Stop; pernixd closes the recorded terminal (`terminal.close`). Exit 53 when the agent, terminal or turn is gone.
- **Verify**: every blockquote whose first line is `**Consulted** <name>, \`cs_<10 hex>#<turn>\``; the quote, whitespace collapsed and split on `…`, must occur in order in the recorded answer. Exit 13 unless all are verified.

## Prompt box

`POST /api/experts/draft {prompt, form}`: the open request is the run. No run id, no stop route.

- **Run**: pernixd runs `claude -p` (tools off, JSON schema, haiku, low effort) on its own thread, in an empty owner-only temp dir, prompt on stdin, env cleared to a short list. `find_claude` looks in pernixd's `PATH`, then `$HOME/.local/bin`; `pernix daemon install` captures claude's dir in the service `PATH` (`crates/pernix-svc/src/capture.rs`).
- **Stream**: a blank line per keepalive (1 s), then one line `{"draft"}` or `{"error": "signed-out" | "bad-reply"}`. pernixd checks the reply with the expert field rules and the agent matrix. Nothing is stored.
- **End**: closing the connection (Stop, form closed, tab gone, Ctrl-C of `pernix expert draft`) cancels the run: the process group (Windows: job object) is killed, reaped and its dir deleted. pernixd stop does the same. A hard kill leaves `<data>/assist.json`; the next start kills that group if the pid start time matches. No clock ends a run.
- **Slot**: one run per pernixd. Same `form` replaces its open run, another `form` gets 409 `draft-busy`.
- **Availability**: `GET /api/experts/availability` per expert agent. Installed from the Orca agent matrix, signed in from `claude auth status --json` (30 s kill limit). Only `ok` is cached (5 min). Read by the Experts group, its Retry, tab return and `pernix expert list|show`, never by `GET /api/project`.

## Compatibility

No store `SCHEMA` bump and no write gate (D10): `experts.jsonl` and `consultations.jsonl` are files an older pernixd never reads (item load opens named files only, project load reads `events.jsonl` only). The seal hashes every file, old and new pernixd alike. A machine on an older pernixd neither shows nor breaks on experts.

## Limits

- Expert agent `claude` only, and not on Windows.
- Project experts only. Global experts, the item Experts panel, required consultation, other agents and a setting for the prompt-box agent are later items.
- The write guard is in the `pernix` CLI, keyed on `PERNIX_EXPERT_RUN` that the start command sets (D9), not in pernixd.
