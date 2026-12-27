---
status: approved
createdAt: 2026-12-27T18:00:00Z
updatedAt: 2026-12-27T16:50:12Z
approvedAt: 2026-12-27T16:50:12Z
---

# Requirements: Add your own models for agents like OpenCode, Codex and Antigravity

**Spec ID:** 2026-12-27-custom-models

## Introduction

Orca cannot list (all) models of OpenCode, Codex and Antigravity. Pernix offers none or only Orca's few, and refuses names such as `openai/gpt-6-luna`. Human (thread th_a95c6812b5): save own model names per agent in settings, list them wherever a model is chosen, one generic mechanism, name pattern per agent fixed in Pernix code. Item ruling: "You may plan it. Design waits for my approval". Base main `a2832dd`. Spike report: it_807e348194 (at_d4075ad8e7).

## Facts

- **F1.** `ModelName` is `[a-z0-9.-]{1,32}`, serde uses same check (`crates/pernix-model/src/text.rs:138`, `:451`).
- **F2.** Catalog skips model ids that do not parse, stores no models for an agent Orca cannot list (`crates/pernix-engine/src/catalog.rs:28-33`).
- **F3.** Rules: where agent has listed models, an unlisted model exits 10 `ModelMissing`; agent with no listed models takes any model (`crates/pernix-rules/src/matrix.rs:128-141`).
- **F4.** Expert `check_agent` refuses a model outside Orca's list when the list is not empty (`crates/pernix-cli/src/expert.rs:1100-1108`). Orca lists only the account's 2 Codex models, bundled catalog has 15 (spike Q2, Q4).
- **F5.** Web picker shows `AGENT_ONLY` "Agent only, no model/effort choice" for an agent without models (`web/src/assign/matrix.ts:10`, `:82`). it_e72ec900de approved design replaces it: E2 `MatrixPickers`, "None offered" plus `noModels` line.
- **F6.** Older pernixd reading a name with `/`, upper case or >32 B: `item.md` `model:`, history lines, DAG picks, project role agents, project experts -> `Corrupt` -> whole repo `Unreadable`. Global settings entries dropped. `experts.jsonl`, `consultations.jsonl` lines skipped (spike Q6, `crates/pernix-engine/src/core.rs:758-768`).
- **F7.** Pernix passes `--model`/`--effort` to Orca worker-start with `--worktree new-child|new-top-level` (`crates/pernix-cli/src/orca_write.rs:95-109`). Orca takes Codex, Antigravity ids as opaque. OpenCode: see F12.
- **F8.** Spike patterns: OpenCode `provider/model` (model part may hold `/ : @ . _`, upper case; optional `#variant`), up to 128 B. Codex `[A-Za-z0-9][A-Za-z0-9._:/-]*` up to 128 B. Antigravity `[a-z0-9][a-z0-9.-]*`, base id, effort separate.
- **F9.** `ROLE_AGENT_WRITES` switch pattern (`crates/pernix-model/src/role_agent.rs:16`).
- **F10.** Foreman real runs 2026-12-27 (Codex 0.180.0, OpenCode 2.6.7, agy 1.6.4), unknown name: OpenCode `run --model` exits 1 "Model unavailable"; OpenCode config `model` unknown -> no error, silently runs default model. Codex starts, fails only at first question ("model is not supported ..."). agy exits 1 before any call ("invalid model selection ..."), knows custom models from its own settings.
- **F11.** agy `--model gemini-helium-high --effort low` refused: "--model gemini-helium-high conflicts with --effort=low".
- **F12.** OpenCode: `orca agent models` fails also in an existing worktree. worker-start `--agent opencode --model` refused (`capability_unsupported`) unless the person's Orca setting finds OpenCode. Works: `orca terminal create --worktree id:<wt> --command "OPENCODE_CONFIG_CONTENT='{\"model\":\"<provider>/<model>\"}' opencode"`, no file written. Variant through that root `model` untested; docs: root `model` keeps no variant. Role and expert terminals already start via `terminal create`.

## Goals

- **G1.** Person saves model names for OpenCode, Codex, Antigravity once, chooses them everywhere a model is chosen, and the started agent runs that model.
- **G2.** Previous release keeps every repo readable after the new names are stored.

## Non-goals

- **NG1.** Checking a name against the account. Offline check impossible (spike, "What cannot work" 2). Exception: OpenCode start check R6.4.
- **NG2.** Suggesting names from `opencode models`, `codex debug models`, `agy models`. Not asked.
- **NG3.** Change for agents without a Pernix pattern (Claude and others): stay as they are.
- **NG4.** Auto-save of a name typed in the CLI. Human's words: web only.

## Requirements

Terms: **own-model agent** = agent with a name pattern in Pernix code: `opencode`, `codex`, `antigravity`. **Saved name** = model name in the settings list of an own-model agent. **Model place** = any place a model is chosen: item assignment and coordinator entry, item/project/global role agents, one start (`--use-model`), project and global experts, new item, AI help (`settings ai-help`).

### Requirement 1: Name pattern per agent

1. Pernix SHALL hold one fixed name pattern per own-model agent in code: OpenCode `<provider>/<model>`, Codex and Antigravity per F8. Adding an agent SHALL need only a new pattern entry.
2. IF a name for an own-model agent does not match its pattern THEN Pernix SHALL refuse it in web and CLI, the message naming the agent and the pattern (e.g. `<provider>/<model>`).
3. WHEN a name matches THEN Pernix SHALL keep it as typed (case, `/`), no rewrite.
4. Agents without a pattern SHALL keep today's name check and behaviour (F1, F3).

### Requirement 2: Settings section, web

1. WHILE an own-model agent is found on this computer (in Orca's agent list) the Settings page SHALL show a section for its models. WHILE not found, no section.
2. The section SHALL list saved names, add a name (R1.2 check), remove a name.
3. IF a name is already saved for that agent THEN adding it SHALL save no second copy.
4. Removing a saved name SHALL NOT change any item, role, expert or AI-help entry that uses it; those keep the name and still start with it.

### Requirement 3: Model places, web

1. WHEN a model place has an own-model agent chosen THEN the model list SHALL show that agent's saved names, plus the models Orca lists for it, each once.
2. The model field SHALL take a typed new name. WHEN the person picks a typed name that matches R1 THEN it SHALL be used there and saved to the agent's settings list, no further step.
3. IF the typed name does not match THEN R1.2 applies and nothing is saved.
4. Model places SHALL use it_e72ec900de's shared E2 `MatrixPickers`, no second picker. Next to an agent logo only the model shows, never the agent name (K26).
5. WHILE an own-model agent has no saved names and Orca lists none, the model field SHALL still take a typed name. "Agent only, no model/effort choice" SHALL NOT show for own-model agents.

### Requirement 4: Command line

1. A `pernix settings` command SHALL add, list and remove saved names per agent, with the R1.2 check and R2.3, R2.4 rules. Add and remove: same rights as the other global settings (human, or foreman with `--quote`). List: every agent. An agent needing an unsaved name asks through its coordinator (foreman, Q1 ruling).
2. `pernix agents` (text and `--json`) SHALL list saved names with each own-model agent's models, marked apart from Orca's.
3. WHEN another command takes a model for an own-model agent (`item role-agent`, `project role-agent`, `settings role-agent`, `--use-model`, `expert add|edit`, `settings ai-help`, `item create`) THEN a matching name SHALL be accepted even when not saved and not listed by Orca, and SHALL NOT be saved.
4. Every web action of R2, R3 SHALL be possible from the CLI (K14).

### Requirement 5: Names outside Orca's list (Q4)

1. For own-model agents, a name matching R1 SHALL NOT be refused because Orca's list lacks it: not by `ModelMissing`, not by expert `check_agent`, not at start. Applies to Codex where Orca lists only the account's models.
2. Pernix SHALL NOT claim a saved or typed name is available to the account.

### Requirement 6: Model reaches the agent

1. WHEN an item, a role or an expert starts on an own-model agent with a model THEN the agent SHALL run that model.
2. WHEN AI help runs on an own-model agent with a model THEN it SHALL use that model.
3. No own-model agent SHALL start silently on another model than the chosen one.
4. WHEN an OpenCode start has a model THEN Pernix SHALL check it against OpenCode's own list (`opencode models`) before the start. IF not listed THEN the start SHALL fail, naming agent and model, and OpenCode SHALL NOT start (F10: config fallback is silent).
5. IF Antigravity exits at start on an unknown model THEN Pernix SHALL report the start as failed, naming agent and model (F10).
6. Codex with an unknown name SHALL start as today; Codex's own error shows at the first question in its terminal, unchanged (F10). Pernix SHALL NOT check Codex names before the start (R5) and SHALL show the chosen model wherever the assignment shows, so the person sees which name ran.
7. OpenCode with a model SHALL start for items, roles and experts without Orca's OpenCode model support and without any Orca setting of the person (F12). New worktrees included.
8. The model SHALL reach OpenCode without writing a file into the worktree, the repo or OpenCode's config.

### Requirement 7: Effort

1. For an own-model agent with a model the person SHALL choose effort from a fixed per-agent level set in Pernix code, or none. The design picks the sets (Orca's list, spike Q3).
2. IF an effort outside that set is given THEN Pernix SHALL refuse it, naming the allowed levels.
3. The chosen effort SHALL reach the agent at start in the form it takes (OpenCode `#variant`, Codex `model_reasoning_effort`, Antigravity `--effort`).
4. Effort SHALL NOT be part of the saved name for OpenCode (`#variant` stored as effort).
5. Antigravity: base id plus effort is the stored form. IF an Antigravity name ends in an effort suffix (`-high`) AND an effort is chosen THEN Pernix SHALL refuse it in web and CLI, naming the conflict, and SHALL NOT pass both at start (F11).
6. [Open for design: OpenCode variant through the config route untested, F12.] IF the design finds no way to pass an OpenCode variant at start THEN OpenCode's level set SHALL be empty and the effort field SHALL show none offered.

### Requirement 8: Compatibility with the previous release

1. WHILE new names (with `/`, upper case, or >32 B) are stored in any place (item, history, DAG picks, project role agents, project experts, item experts and consultations, global settings, saved-name list) the previous release SHALL open every repo without `Corrupt` or `Unreadable` caused by them.
2. WHEN the previous release runs on such data THEN it SHALL lose no other data; at most it ignores the new names. Design picks the way: field or file older versions skip, or writes behind a switch for one release as `ROLE_AGENT_WRITES` (F9).
3. No UI or CLI text SHALL expose a switch state.

### Requirement 9: Safe start command

1. A model name comes from the person and can land in a shell command or JSON text. WHEN a start passes a name THEN it SHALL reach the agent quoted, unchanged, so no name can run a command or change the command. The R1 pattern alone SHALL NOT be the guard.

## Constraints

- Web only for auto-save on type (R3.2). CLI never auto-saves (R4.3).
- Agents without a Pernix pattern unchanged (R1.4).
- Not more tests than necessary. Never trade function for bundle size.
- Builds on it_e72ec900de (E2) and it_4dffe2cdb3 (expert agents); implementation after both merge.
- Design open per foreman: how effort reaches OpenCode (R7.6), what `pernix item start` does for a new OpenCode worktree (R6.7).

## Changelog

- 2026-12-27: first draft.
- 2026-12-27: review 1: R1-R3 foreman results folded in (F7 fixed, F10-F12, R6.3-R6.8, R7.5, R7.6 open for design), NG1 narrowed, R9 safe start command added.
- 2026-12-27: Q1 ruled O1 by the foreman (msg_f99d4320911c): saved names are a global setting, human or foreman with `--quote`, every agent lists. Folded into R4.1.
