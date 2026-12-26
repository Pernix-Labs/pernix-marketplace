---
status: approved
createdAt: 2026-12-26T09:17:44Z
updatedAt: 2026-12-26T09:46:30Z
approvedAt: 2026-12-26T09:46:30Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Choose the agent for Pernix's own AI help

**Spec ID:** 2026-12-26-assist-agent
**Requirements:** [requirements.md](./requirements.md)
**Base:** [expert-settings design](../2026-12-26-expert-settings/design.md) D1-D9, [global-experts design](../2026-12-26-global-experts/design.md) D2, D3. Only differences stand here.

## Overview

One key `aiHelp` in `settings.json`, set like a global role agent. `POST /api/experts/draft` reads it at start and runs that agent. Allowed agents are a data table, one entry per agent: name, arguments, reply reader, sign-in check. Settings shows it as one more row under role agents.

```mermaid
flowchart TD
  F[Fill in or pernix expert draft] --> S[setting now, else claude haiku low]
  S --> L{agent in AI_HELP_AGENTS?}
  L -- no --> R1[refused: not offered, named]
  L -- yes --> E{pernixd finds it?}
  E -- no --> R2[refused: can't find, named]
  E -- yes --> X[run with its arguments]
  X -- codex exit 2 --> R6[too old: update]
  X -- 5 minutes over --> R4
  X -- error --> O{signed out?}
  O -- yes --> R3[signed out]
  O -- no or unknown --> R4[couldn't do it]
  X -- reply fails check --> R5[didn't fit]
  X -- reply ok --> D[draft]
```

No arrow leads to another agent (R5.4).

## Which agents (R2.1)

`AI_HELP_AGENTS = ["claude", "codex"]` in `crates/pernix-model/src/role_agent.rs`, apart from `EXPERT_AGENTS` (R2.6). Human said yes to both (thread th_3e5bb6cc89). Both answer by JSON schema (project ruling pe_ccc86502da).

Limits per agent (R5.3, foreman ruling msg_070efec693cc):

- **claude:** no tools.
- **codex:** no tool that reads or writes files or runs commands. Second line: read-only sandbox, no web search.

Proof for claude: public docs, 2026-12-26 (code.claude.com/docs/en: cli-reference, headless). Proof for codex: spike it_3f408dfc20, 15 real runs of 0.180.0 on macOS.

| | claude | codex |
| --- | --- | --- |
| No tools | `--tools ""`: "disable all" | `--disable` list (D3). Run 15: no tool call. Model still lists a code-mode `exec`, codex says it "will fail closed". Others left: wait, ask user, clock |
| Second line | | `-s read-only`: write refused (run 7). `--web-search disabled` |
| Prompt on stdin | `-p` | `-` |
| Reply by JSON schema | `--json-schema`, `--output-format json` → `structured_output` | `--output-schema`, `--json` → last `agent_message`. Runs 2-6: 5 of 5 fit |
| No session on disk | `--no-session-persistence` (new, D2) | `--ephemeral`. Codex still updates its own caches in its home |
| Person's own config | `--safe-mode`. Some managed settings stay on | `--ignore-user-config`, `--ignore-rules`, `--disable hooks`, `apps`, `plugins` |
| Signed out | `claude auth status --json` | `codex login status`: exit 0 signed in, exit 1 with "Not logged in" |

Known for codex:

- Names and paths of person's skills still reach the model, no flag stops it. It can't open them. Accepted (foreman msg_22887112668b).
- An `AGENTS.md` in codex's own home would reach the model, no flag found.
- Codex's own base instructions come before Pernix's.

Out (foreman ruling msg_3fe3d95b7d2e):

- **opencode:** found no schema reply, no prompt on stdin, no way to keep no session. (opencode.ai/docs: cli/commands, permissions)
- **antigravity:** global hooks and MCP servers load, conversations are saved, found no switch for one run. (antigravity.google/docs: cli/headless, cli/reference, subagents, hooks)
- **Others:** `pernix agents` lists none here.

## Decisions

- **D1. Table, not branches.** `crates/pernix-store/src/assist.rs`: `Claude` becomes `Agent { spec: &'static Spec, exe, env }`. `Spec` holds `name`, `args`, `reply`, `signed_in` as plain `fn`. `find_claude()` becomes `find(name)`, same folders. Cleared env, empty folder, slot, cancel, kill, `assist.json` stay shared. `reply` gives today's `Reply` (`Draft`, `Failed`, `Bad`) plus new `TooOld`, only from codex. `signed_in` gives yes, no or unknown.
- **D2. claude arguments.** As today, plus `--no-session-persistence`: docs say print mode saves sessions to disk without it, against approved "Prompt is in no file". Fix of today, PR body names it (foreman). `--model`, `--effort` from setting, each left out when unset.
- **D3. codex command.** From spike it_3f408dfc20, foreman ruling msg_22887112668b. Prompt on stdin, cwd = empty folder, schema file beside it.

  ```sh
  codex exec --ephemeral --ignore-user-config --ignore-rules --no-subagents --skip-git-repo-check \
    -s read-only --web-search disabled \
    --disable shell_tool --disable code_mode_host --disable apps --disable plugins --disable hooks \
    --disable multi_agent --disable browser_use --disable computer_use --disable in_app_browser \
    --disable image_generation --disable view_image \
    [-m <model>] [--effort <effort>] --output-schema <run dir>/schema.json --json \
    -c developer_instructions=<TOML string of SYSTEM> -
  ```

  - **Fixed text:** `toml_string(&str)` in `assist.rs` (store): `serde_json::to_string`, then U+007F as `\u007f`. JSON's escapes are all valid in a TOML basic string, DEL is the one character JSON leaves raw and TOML forbids. No TOML crate in `Cargo.lock`, so no new dependency. Argument is joined, never quoted by a format string.
  - **Reply:** stdout only, JSON lines. Exit 0: `text` of last `item.completed` with `item.type` `agent_message`, parsed as an object = `Draft`, else `Bad`. Exit 2 = `TooOld`. Any other exit = `Failed`.
  - **Signed in:** `codex login status`, exit 0 = yes. Not 0 with "Not logged in" = no. Else unknown. Same 30 s limit as claude's.
  - **Model:** Orca lists none for codex, so agent alone is the normal case: no `-m`, no `--effort`, codex's own default runs. A model set by CLI is passed on (D6). `codex debug models` isn't read, no stable interface.
  - **Kill:** group kill stays. With tools off there are no children.
  - **`TOOLS`** in `crates/pernix-svc/src/capture.rs` gains `"codex"`, last, so `pernix daemon install` captures its folder (R6.7).
- **D4. Finding it after install (R6.7).** Lookup runs at each start and missing is never cached, so a new agent in a known folder works at once.
- **D5. Storage (R1).** `aiHelp`: array of changes `{entry, at, by, quote}`, oldest first, last one counts, `entry: null` = cleared. Same shape as `RoleAgentSet` without `role`.
  - Unreadable last change → default (R1.7), log line. An older change must not come back to life.
  - Raw array stays in `Settings.file`, a write appends to it, as `push_expert`. `list()` is not used: its next save drops bad entries.
  - No array: default, writes refused, value stays, as `experts_bad`. File unread at start: `Settings.unread` already refuses saves.
  - Older pernixd keeps the key (global-experts D3).
- **D6. Who and checks.** Rights and quote check of `set_role_agent_global` (`crates/pernix-engine/src/core.rs:3018`) become one helper for both. Then own checks, in this order:
  - Agent not in `AI_HELP_AGENTS`: refused, names the list (R2.2).
  - Models known for agent and model not among them, or effort not among that model's: refused (R2.3). `Matrix::check` skips effort unless source is `orca`, here source is `agents-only`, so this check is own code beside it.
  - Entry equal to default: always allowed (R2.4). No models known: any model goes through, agent alone is valid.
  - Not installed or signed out: saved (R2.5).
- **D7. Agent leaves the list later (foreman point 6).** Entry stays. Settings and CLI show it with a mark. Run is refused with new error kind `ai-help-agent`, before any process starts. No fallback to default: R5.4.
- **D8. State.** Own route, since a sign-in read can take 30 s. `Avail` keeps its cache per agent, so experts and AI help share claude's. `not-installed` here = pernixd can't find it, because that is what fails the run. Experts keep their rule: Orca's list decides.
- **D9. Settings (R3).** Row "AI help" under role rows, same columns, plus one line below.
  - Shown for every "Applies to" choice. Its source says "Set for all of Pernix" or "Built-in default", so a chosen project doesn't mislead. Not in count "1 of 5 are set".
  - Own `<ul>` under the role list: dialog must not be a child of the row, `.px-set__role > :last-child` would move it to the screen edge.
  - Dialog is `AgentDialog`, with new props `title` and `only`. `only` = `agents` from the route, no copy of the list in web code.
  - Codex: shared Model and Effort fields stay, locked, with today's text "Agent only, no model/effort choice". Row shows only "Codex". Same as role agents (R3.2), no second version.
  - Own load and own Retry: roles stay usable if this read fails. Read again on resync.
- **D10. Prompt box help.** New expert reads the setting when it opens and on resync. Until read, or if it can't be read: "AI fills in the form. …".
- **D11. Errors name the agent that ran.** Stream error line gains `agent`, so a change during a run can't misname it (R5.2, R6.4).
- **D12. Size.** Prototype against base: entry +14 B, `RoleDefaults.tsx` +765 B over record, `ExpertForm.tsx` +314 B. Slack 1024. No new import in the entry.
- **D13. Schema.** `schema(&Matrix, agent)` in `crates/pernix-api/src/assist.rs`. Every field required. `model` and `effort` nullable, null = not set, `Raw` already reads it so. No models known for expert agents: both left out, as today. `SYSTEM` gains one sentence: "model and effort: null unless the person asks for one."
  - One function, two forms of a nullable enum. codex: `"type": ["string","null"]` with `null` in `enum`, proven by the spike. claude: `anyOf` of the enum and `{"type":"null"}`. Claude's docs give this form when there is an `enum`, and don't describe codex's form. (platform.claude.com/docs: structured-outputs/schema-rules)
- **D14. Upper limit.** `Run::wait` gets `RUN_LIMIT` = 5 minutes, same for both agents, in place of `NO_LIMIT`. Reason: codex without network never ends. Spike's runs took 5-12 s, rest is room for a big model.
  - `child::wait` already kills and reaps at its limit. `Ok(None)` with cancel not set = limit reached: `failed`, no sign-in read. No matching on codex's "Reconnecting" lines.
  - Changes expert-settings D3 "no clock of ours". Stop works as before.

## Code reuse

- **Run, cancel, reap, leftover** (`crates/pernix-store/src/assist.rs`): shared by both agents.
- **`push_expert` pattern** (`crates/pernix-engine/src/settings.rs`): raw append.
- **`save_settings`, `log.resync()`** (`crates/pernix-engine/src/core.rs`): atomic write, open pages read again.
- **`AgentDialog`, `MatrixPickers` with `only`, `toSaved`, `shortOf`** (`web/src/assign/`): no second dialog or fields.
- **`Avail`** (`crates/pernix-api/src/assist.rs`): one probe at a time, `ok` kept 5 min.
- **`cards-per-column`** (`crates/pernix-cli/src/cli.rs`): one command reads, or sets with a value.

## Components and interfaces

### pernixd

- `GET /api/settings/ai-help` → `{entry, builtIn, agents, history}`. `entry: null` = default.
- `PUT /api/settings/ai-help {entry, quote?}` → same. Both `On::Both`.
- `GET /api/settings/ai-help/state` → `{agent, state}`, `state`: `ok | not-installed | signed-out | unknown | not-offered`.
- `POST /api/experts/draft`: setting and matrix read in one `with_core`, before the slot is taken.

### CLI

- `pernix settings ai-help [--agent <a>] [--model <m>] [--effort <e>] [--unset] [--quote <text>]`. No flag: read. `--model`, `--effort` need `--agent`. `--quote` needs `--agent` or `--unset`.
- Read calls both GET routes. State not readable: no line, exit 0. `--json`: route's body plus `state`.
- Skill: one line in Role agents section of `SKILL.md`, in all three copies (`pernix/skills`, `pernix/agy/skills`, `pernix/opencode/skills`).

### Web

- `web/src/system/AiHelp.tsx` (new): row, dialog, load error. Imported by lazy `RoleDefaults.tsx`.
- `web/src/assign/RoleRows.tsx`: `AgentDialog` props `title`, `only`.
- `web/src/system/ExpertForm.tsx`: agent's name in help and errors.
- `web/src/client/settings.ts`: three calls.

## Data and wire changes

- `settings.json`: key `aiHelp` (D5).
- New types: `AiHelpSet`, `AiHelpView`, `SetAiHelp`, `AiHelpState`.
- New error kind `ai-help-agent` (409). `claude-missing` becomes `agent-missing` (503). Both carry agent in `detail.unavailable.reason`. CLI exit 18 for both.
- Stream error: `{"error": "signed-out" | "bad-reply" | "failed" | "too-old", "agent": "codex"}`. `failed` (R6.3) and `too-old` are new.
- New rule error with reason agent, model or effort (D6).
- `PROTOCOL` stays 13: no release has it.
- `docs/architecture/experts.md` lines 64-69: agent from the setting, new errors, codex command, upper limit.

## Texts that change (R6)

`{Agent}` = display name of agent, "Claude" or "Codex". Web: `web/src/system/ExpertForm.tsx`. CLI: `crates/pernix-cli/src/expert.rs`.

| Old | New | File |
| --- | --- | --- |
| Claude fills in the form. You can change anything before you save. | {Agent} fills in the form. You can change anything before you save. | Web |
| Claude is signed out on this computer. Sign in and try again. | {Agent} is signed out on this computer. Sign in and try again. | Web, CLI |
| Claude's reply didn't fit the form. Try again or fill it in yourself. | {Agent}'s reply didn't fit the form. Try again or fill it in yourself. | Web, CLI |
| Same text, when agent ended with an error (F5) | {Agent} couldn't fill in the form. Try again or check AI help in Settings. | Web |
| Same text, when agent ended with an error (F5) | {Agent} couldn't fill in the form. Try again or check `pernix settings ai-help`. | CLI |
| Pernix can't find Claude. Run `pernix daemon install` again. | Pernix can't find {Agent}. If it is installed, run `pernix daemon install` again. | Web, CLI |
| claude is not found on this computer | {agent} is not found on this computer | `crates/pernix-api/src/errors.rs` |

Unchanged: busy, nothing changed, lost connection, "Couldn't fill in the form…", expert row marks.

New:

| Where | Text |
| --- | --- |
| Row name | AI help |
| Row line, dialog line | Fills in the form for a new expert. |
| Dialog title | Agent for AI help |
| Mark, signed out | Can't run: Codex is signed out on this computer |
| Mark, missing | Can't run: Pernix can't find Codex |
| Mark, left the list | Can't run: AI help no longer works with Codex |
| Load error | Can't load AI help. (button: Retry) |
| Fill in, agent left the list | AI help no longer works with Codex. Choose another agent in Settings. |
| Fill in and CLI, codex too old | Codex is too old for AI help. Update Codex and try again. |
| CLI, agent left the list | AI help no longer works with Codex. Choose another with `pernix settings ai-help --agent`. |
| Refused agent | AI help can't run on opencode. Choose claude or codex. |
| Refused model | claude doesn't offer the model "x". |
| Refused effort | haiku doesn't offer the effort "x". |
| CLI read | AI help: claude, haiku, effort low (built-in default) |
| CLI read, set | AI help: codex (set for all of Pernix) |
| CLI read, second line | Can't run: codex is signed out on this computer |
| CLI help | Agent for Pernix's own AI help, such as filling in a new expert |

## Screens that change

Rendered headless with Playwright from a scratch prototype on the real web components and the e2e fake server, both agents on offer. Each: desktop light, desktop dark, phone.

1. **Row, default:** [light](./P1-default-light.png), [dark](./P1-default-dark.png), [phone](./P1-default-phone.png).
2. **Row, set and signed out:** [light](./P1-signed-out-light.png), [dark](./P1-signed-out-dark.png), [phone](./P1-signed-out-phone.png).
3. **Change, claude:** [light](./P2-change-claude-light.png), [dark](./P2-change-claude-dark.png), [phone](./P2-change-claude-phone.png).
4. **Change, codex:** [light](./P2-change-codex-light.png), [dark](./P2-change-codex-dark.png), [phone](./P2-change-codex-phone.png). Orca lists no models for codex here, so existing locked fields show.
5. **Agent list:** [light](./P2-agents-light.png), [dark](./P2-agents-dark.png), [phone](./P2-agents-phone.png).
6. **New expert, help and error:** [light](./P3-failed-light.png), [dark](./P3-failed-dark.png), [phone](./P3-failed-phone.png).

Blue note in the dialog is today's text of the shared fields, it shows when Orca lists no models for some agent.
Not rendered: missing mark and left-the-list mark (same look as signed out), load error (same line as other groups), refused save (error line of the same dialog).

## Error handling

| Case | Result |
| --- | --- |
| Chosen agent not found | 503 `agent-missing`, prompt and fields stay |
| Signed out | "signed out" text, prompt and fields stay |
| Agent ends with an error, sign-in ok or unknown | `failed` |
| Codex exits 2, its argument parser refused a flag | `too-old`, prompt and fields stay. Not known before a run, so no mark in Settings |
| No network, codex never ends | Stop works. After 5 minutes `failed` |
| Unknown model, no quota, schema refused | `failed` |
| Wait on the process fails | `failed`, was bad reply |
| Reply misses schema or field rules | `bad-reply` |
| Agent left the list | 409 `ai-help-agent`, nothing starts |
| Setting changes during a run | Run goes on, next one uses the new setting |
| Unreadable last change, or `aiHelp` no array | Default runs, other settings work, value stays |
| `settings.json` can't be written | Store error, old setting stays, fields keep the choice |
| Item agent writes | Refused as global role agents. Foreman without quote: `HumanWordRequired` |

## Unit tests

- `assist.rs` (store): arguments per agent, including `--no-session-persistence` and codex's full `--disable` list, model or effort left out when unset.
- `toml_string`: quote, backslash, new line, tab, control character, DEL, non-ASCII.
- Codex reply: last `agent_message` wins, no message, text no JSON, exit 1, exit 2. Sign-in: "Not logged in" against another failure.
- `assist.rs` (api): both schemas require every field, null reads as not set.
- `settings.rs`: bad last change gives default and survives a save, no array refuses the write.
- Engine: rights, quote, agent outside the list, unknown model, unknown effort, default allowed when the list lacks it.
- `AiHelp`: marks per state, none for `unknown`.

## Integration tests

- Daemon with fake claude and fake codex: setting decides which one starts, change during a run, each error with agent's name, stored agent outside the list starts nothing, restart keeps the setting. Fake codex: too old, signed out, and one that never ends with limit zero from the test `Hook`: `failed`, tree gone. No wall clock.
- CLI: read, set, `--unset`, `--json`, quote, draft texts.
- Web e2e on fake server: change, back to default, signed-out mark, resync, load error with Retry, read-only, refused save. axe on row and dialog, desktop and phone.
- Existing `web/e2e/experts.spec.ts` and `crates/pernix-cli/tests/expert.rs`: new missing text and error kind.
- QA covers end to end. No real agent in any test.

## Real codex run

Foreman's, after release or before verdict. PR body says how:

1. Codex 0.180.0 or newer, signed in. `pernix settings ai-help --agent codex --quote "<human's words>"`.
2. `pernix expert draft` with a short description, and Fill in once in New expert: draft comes back.
3. While it runs: `ps` shows D3's arguments. After it: no `pernix-assist-*` folder in the temp folder, no new file in codex's `sessions`.
4. Set it back with `--unset`.

## Open questions

1. **Q1.** Codex on the list: yes (human, th_3e5bb6cc89). JSON schema replies, spike first.
2. **Q2.** How codex runs: D3 (spike it_3f408dfc20, foreman msg_22887112668b).

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: codex is on the list (human), limits per agent, open codex points in one section for spike it_3f408dfc20.
- 2026-12-26: spike report folded in: codex command (D3), schema (D13), upper limit for both agents (D14), too-old text, real run for foreman.
