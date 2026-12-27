---
status: pending-review
createdAt: 2026-12-27T18:00:00Z
updatedAt: 2026-12-27T18:00:00Z
approvedAt: null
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
- **F7.** Pernix passes `--model`/`--effort` to Orca worker-start with `--worktree new-child|new-top-level` (`crates/pernix-cli/src/orca_write.rs:95-109`). Orca takes Codex, Antigravity ids as opaque. OpenCode model only with an existing worktree, verified CLI, available model (spike Q5).
- **F8.** Spike patterns: OpenCode `provider/model` (model part may hold `/ : @ . _`, upper case; optional `#variant`), up to 128 B. Codex `[A-Za-z0-9][A-Za-z0-9._:/-]*` up to 128 B. Antigravity `[a-z0-9][a-z0-9.-]*`, base id, effort separate.
- **F9.** `ROLE_AGENT_WRITES` switch pattern (`crates/pernix-model/src/role_agent.rs:16`).

## Goals

- **G1.** Person saves model names for OpenCode, Codex, Antigravity once, chooses them everywhere a model is chosen, and the started agent runs that model.
- **G2.** Previous release keeps every repo readable after the new names are stored.

## Non-goals

- **NG1.** Checking a name against the account or the agent's own list. Offline check impossible (spike, "What cannot work" 2).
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

1. A `pernix settings` command SHALL add, list and remove saved names per agent, with the R1.2 check and R2.3, R2.4 rules. Same rights as the other global settings writes (human, or foreman with `--quote`); see Q1.
2. `pernix agents` (text and `--json`) SHALL list saved names with each own-model agent's models, marked apart from Orca's.
3. WHEN another command takes a model for an own-model agent (`item role-agent`, `project role-agent`, `settings role-agent`, `--use-model`, `expert add|edit`, `settings ai-help`, `item create`) THEN a matching name SHALL be accepted even when not saved and not listed by Orca, and SHALL NOT be saved.
4. Every web action of R2, R3 SHALL be possible from the CLI (K14).

### Requirement 5: Names outside Orca's list (Q4)

1. For own-model agents, a name matching R1 SHALL NOT be refused because Orca's list lacks it: not by `ModelMissing`, not by expert `check_agent`, not at start. Applies to Codex where Orca lists only the account's models.
2. Pernix SHALL NOT claim a saved or typed name is available to the account.

### Requirement 6: Model reaches the agent

1. WHEN an item, a role or an expert starts on an own-model agent with a model THEN the agent SHALL run that model.
2. WHEN AI help runs on an own-model agent with a model THEN it SHALL use that model.
3. IF Orca or the agent refuses the start because of the model THEN Pernix SHALL report the start as failed, naming agent and model, and SHALL NOT start the agent silently on another model. [R3: OpenCode start in an existing worktree. R1: when and how an unknown model fails.]
4. OpenCode starts SHALL meet Orca's rule "existing worktree" (F7) for items, roles and experts. [R3]

### Requirement 7: Effort

1. For an own-model agent with a model the person SHALL choose effort from a fixed per-agent level set in Pernix code, or none. The design picks the sets (Orca's list, spike Q3).
2. IF an effort outside that set is given THEN Pernix SHALL refuse it, naming the allowed levels.
3. The chosen effort SHALL reach the agent at start in the form it takes (OpenCode `#variant`, Codex `model_reasoning_effort`, Antigravity `--effort` or id suffix). [R2: Antigravity suffix vs `--effort`.]
4. Effort SHALL NOT be part of the saved name (OpenCode `#variant`, Antigravity suffix are stored as effort).

### Requirement 8: Compatibility with the previous release

1. WHILE new names (with `/`, upper case, or >32 B) are stored in any place (item, history, DAG picks, project role agents, project experts, item experts and consultations, global settings, saved-name list) the previous release SHALL open every repo without `Corrupt` or `Unreadable` caused by them.
2. WHEN the previous release runs on such data THEN it SHALL lose no other data; at most it ignores the new names. Design picks the way: field or file older versions skip, or writes behind a switch for one release as `ROLE_AGENT_WRITES` (F9).
3. No UI or CLI text SHALL expose a switch state.

## Constraints

- Web only for auto-save on type (R3.2). CLI never auto-saves (R4.3).
- Agents without a Pernix pattern unchanged (R1.4).
- Not more tests than necessary. Never trade function for bundle size.
- Builds on it_e72ec900de (E2) and it_4dffe2cdb3 (expert agents); implementation after both merge.
- [R1-R3] facts open, foreman tests with real agents. Marked criteria (R6.3, R6.4, R7.3) hold whatever the result; the design fills in the mechanism.

## Open questions

1. **Q1.** Who may add and remove saved names from the CLI? O1: human, or foreman with `--quote`, as other global settings (R4.1 assumes this). O2: any agent, no quote: list only, the web saves without asking too.

## Changelog

- 2026-12-27: first draft.
