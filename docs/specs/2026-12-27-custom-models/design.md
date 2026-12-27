---
status: pending-review
createdAt: 2026-12-27T17:10:00Z
updatedAt: 2026-12-27T17:12:00Z
approvedAt: null
---

# Design: Add your own models for agents like OpenCode, Codex and Antigravity

**Spec ID:** 2026-12-27-custom-models
**Requirements:** [requirements.md](./requirements.md) (approved, `0624ba810`)

## For the human

1. Settings gets a "Models" section: one block per agent found here (OpenCode, Codex, Antigravity). Add a name, remove a name. Pictures 1-3.
2. Every model field (item, role agents, defaults, experts, new item, AI help) lists your names under "Saved" and Orca's under "Orca".
3. The open list has a "New model" line: type a name, press Use. It is used there and saved in Settings. Pictures 4-10.
4. A wrong name is refused with the form it needs, e.g. "OpenCode takes provider/model".
5. Next to a logo only the model shows ("Sonnet 5.5"), never the agent name.
6. OpenCode: Pernix checks the name and effort level against OpenCode's own list before it starts. Not listed: the start fails and says so.
7. Codex: an unknown name starts and fails at its first question, in its terminal, as Codex does today.
8. Older Pernix stays readable: a new name is stored as a short code plus a file older Pernix never opens.
9. Your choices: C1 and C2 below.

### Choices for you

- **C1. How older Pernix sees a new name** (only if another computer still runs the older Pernix on the same project).
  - O1: new names work at once. Older Pernix shows a code such as `px-k3m…` in place of the name and may start OpenCode on its own default model. **Recommended**: no wait, nothing is lost.
  - O2: new names can be saved only from the next release on. Older Pernix never sees them. Until then the Settings section and the "New model" line are missing.
- **C2. Effort levels offered for Codex and Antigravity names.**
  - O1: low, medium, high, xhigh, max. **Recommended**: every Codex and Antigravity model of today takes them.
  - O2: also ultra for Codex. Only some Codex models take it; on the others Codex fails at its first question.

## Pictures

Real renders: headless Chromium, scratch export of `avataraps/it_e72ec900de-1` (E2 `MatrixPickers`, `Select`, `Menu`, `TextField`, `Group`, `AgentTag`), plus mock-ups of the new parts (Settings block, "New model" line in `Menu`'s existing `head` slot, "Saved"/"Orca" groups). Data shapes as Orca and OpenCode give them.

| # | Picture | Shows |
|---|---|---|
| 1 | [Settings, light](images/01-settings-light.png) | OpenCode with 3 names, Codex with none ("None yet"), Antigravity with a refused name |
| 2 | [Settings, dark](images/02-settings-dark.png) | same |
| 3 | [Settings, phone](images/03-settings-phone.png) | same, one column |
| 4 | [Model list, Codex](images/04-model-menu-light.png) | "Saved" and "Orca" groups, empty "New model" line |
| 5 | [Typed name](images/05-model-typed-light.png) | OpenCode, typed `openrouter/anthropic/claude-sonnet-5.5` |
| 6 | [Refused name](images/06-model-refused-light.png) | "OpenCode takes provider/model" |
| 7 | [Saved hint](images/07-model-saved-light.png) | field holds the typed name, hint "Saved in Settings"; logo tag shows "Sonnet 5.5" |
| 8 | [Typed name, dark](images/08-model-menu-dark.png) | as 5 |
| 9 | [Typed name, phone](images/09-model-phone.png) | bottom sheet with the "New model" line |
| 10 | [Saved hint, dark](images/10-model-saved-dark.png) | as 7 |

The "Next to the logo:" words in 7 and 10 label the picture only; they are not UI.

## Overview

- One pattern table in Pernix code per own-model agent (R1). Rules check it in one place (`Matrix::check`) and drop `ModelMissing` for these agents (R5).
- `ModelName` keeps its old stored shape `[a-z0-9.-]{1,32}`. A name outside that shape (OpenCode `/`, upper case, over 32 B) is stored as a **token** `px-` + 29 base32 chars of its SHA-256, and the name goes to a **dictionary** an older pernixd never reads (R8). In memory, on the wire and on screen the name is used.
- Saved names: `settings.json` key `ownModels`. Web: Settings section + "New model" line in E2's model list. CLI: `pernix settings models`.
- Starts: OpenCode always through the terminal path (`role_start`), model in `OPENCODE_CONFIG_CONTENT`, checked first against OpenCode's own model list, variants included (R6.4, R6.7, D9). Codex and Antigravity: as today, model passed as given.

```mermaid
graph LR
  In["Web / CLI / Orca / claim: name"] --> Parse["parse_model_name: old shape, or wide -> intern"]
  Parse --> Mem["ModelName in memory: as_str, Display, Serialize = name"]
  Mem --> Rules["Matrix::check + own_model::check (R1, R5, R7)"]
  Mem --> Store["store / settings write inside models::stored scope"]
  Store --> Old["old fields: token px-..."]
  Store --> Dict["dictionary: project/models.jsonl, settings modelNames"]
  Dict --> Open["open: intern every dictionary name"]
  Mem --> Start["CLI start: name -> word() -> agent"]
```

## Code reuse

- **Role and expert launch** (`crates/pernix-cli/src/role.rs:223-336`, `:452-557`): already pass model and effort to OpenCode through `OPENCODE_CONFIG_CONTENT` (agent entry `model: <m>#<effort>`), to agy and claude through `--model`/`--effort`, to Codex through `-m` and `model_reasoning_effort`. Kept.
- **Quoting `word`** (`role.rs:566-589`): single-quote shell word. Moved to `pernix-model` as the one helper for every start and the prompt line (R9, D-d).
- **`role_start`** (`crates/pernix-cli/src/start.rs:891-`): worktree create, then terminal, idle wait, task. It is the "create the worktree first" path; OpenCode Spikes join it (D8).
- **`first_turn`** of PR #288 (`it_ffafdcd595-opencode-send`, `start.rs`, `orca_write.rs`): kept as is; D8-D10 build on top. Implementation waits for #288 to merge.
- **`spawn::run_in(Prog::OpenCode, ..)`** (`crates/pernix-cli/src/spawn.rs:167-178`): CLI PATH and env, `OPENCODE_CONFIG_CONTENT` removed, kill after `Prog::OpenCode.timeout()` 30 s. Used for the OpenCode list call of D9 (D-b).
- **`Matrix::check`** (`crates/pernix-rules/src/matrix.rs:114-142`): single rule point for item, role, start entries.
- **`Menu` `head` slot** (`web/src/ui/Menu.tsx`, E2 branch): a line inside the open list, outside the menu role. Holds "New model".
- **`SelectOption.group`** (`web/src/ui/Select.tsx`): "Saved" / "Orca" groups, no new list code.
- **`Group`, `TextField`, `IconButton`, `Button`** (`web/src/system/Row.tsx`, `web/src/ui/`): the Settings block.
- **`settings.json` keeps unknown keys** (`crates/pernix-engine/src/settings.rs:1-5`, `save` starts from `s.file.clone()`): new keys survive an older daemon's save.
- **New files an older pernixd skips**: precedent `consultations.jsonl`, `experts.jsonl` (`crates/pernix-store/src/layout.rs:24-38`).

## Decisions

### Names

- **D1. Own-model table** `crates/pernix-model/src/own_model.rs`:
  ```rust
  pub struct OwnModel { agent: &'static str, label: &'static str, placeholder: &'static str, hint: &'static str,
      pattern: &'static str, max: usize, check: fn(&str) -> bool,
      efforts: &'static [&'static str], suffixes: &'static [&'static str] }
  pub const OWN_MODELS: [OwnModel; 3];
  pub fn of(agent: &str) -> Option<&'static OwnModel>;
  pub fn check(agent: &str, model: Option<&ModelName>, effort: Option<Effort>) -> Result<(), OwnModelRefusal>;
  ```
  | agent | placeholder (UI field) | hint (UI refusal: the form) | pattern (CLI text) | max | efforts | suffixes |
  |---|---|---|---|---|---|---|
  | `opencode` | `provider/model` | provider/model | `<provider>/<model>`: provider `[a-z0-9][a-z0-9-]*`, model `[A-Za-z0-9._:@/-]+` | 128 | D13 | none |
  | `codex` | `model` | A-Z, a-z, 0-9, . _ : / and - | `[A-Za-z0-9][A-Za-z0-9._:/-]*` | 128 | low medium high xhigh max (C2) | none |
  | `antigravity` | `model` | a-z, 0-9, . and - | `[a-z0-9][a-z0-9.-]*` | 64 | low medium high xhigh max (C2) | `-low -medium -high -xhigh -max` |

  OpenCode `#` is not in the pattern: the variant is the effort (R7.4). A new agent = one row (R1.1). Names of the token shape `px-[a-z2-7]{29}` are refused for every agent.
- **D2. `check` refusals** (`OwnModelRefusal`, a `RuleError` variant; text names agent and pattern, R1.2, R7.2, R7.5):
  - `Pattern`: web "<Agent> takes <hint>": "OpenCode takes provider/model", "Codex takes A-Z, a-z, 0-9, . _ : / and -", "Antigravity takes a-z, 0-9, . and -" (picture 1). CLI: "opencode takes `<provider>/<model>`", with the pattern.
  - `Effort`: "codex takes effort low, medium, high, xhigh or max".
  - `Suffix`: "gemini-helium-high names an effort already: choose no effort, or gemini-helium".
  - Agent without a row, model outside the old shape: today's `[a-z0-9.-]{1,32}` refusal (R1.4).
- **D3. `ModelName`** becomes a newtype over `InlineStr<32>` (Copy, same size) in `crates/pernix-model/src/text.rs`:
  - `parse_model_name(s)`: old shape as today; else up to 128 printable ASCII, no space, then `models::intern(s)` returns the token. Agent patterns are checked by D2, not here.
  - `as_str()`, `Display`, `Serialize`: the name. Inside `models::stored(|| ..)`: the token.
  - `Deserialize`: through `parse_model_name`.
  - Narrow names (all of today's Codex, Antigravity, Claude ids) are their own token: stored bytes unchanged.
- **D4. Intern table** `crates/pernix-model/src/models.rs`: process-wide `RwLock<HashMap<token, &'static str>>`, names leaked once (few). `intern`, `name_of`, `stored(f)` (thread-local flag), `tokens_in(&[u8]) -> Vec<token>`. Token = `px-` + 29 lower base32 chars of SHA-256(name): same on every computer. `sha2` is already a workspace dependency; `pernix-model` adds it.

### Storage (R8)

- **D5. Write scope.** Every persisted write runs inside `models::stored`: `Repo::journal` (`crates/pernix-store/src/repo.rs:1376`), project append (`repo.rs:1235`), item `experts.jsonl`/`consultations.jsonl` appends (`repo.rs:647`, `:692`), `settings::save` (`crates/pernix-engine/src/settings.rs:352`). DTO code in `lines.rs`, `item_io.rs`, `project.rs` stays as is: its `as_str()` gives the token in scope.
- **D6. Repo dictionary** `<login>/project/models.jsonl`, one `{"name":"<name>"}` a line, append-only, line-union merge like every `*.jsonl`.
  - `Repo::journal` runs `tokens_in` over the bytes it writes; a token not yet in the repo's dictionary gets its line in the same journal write.
  - `Repo::open` reads every `*/project/models.jsonl` and interns each name. A line whose name does not parse is skipped.
  - An unknown token (dictionary line not synced yet) shows as the token, starts refuse it (Error handling).
- **D7. Global settings** `settings.json`, two new keys:
  - `ownModels`: `{"opencode":["openai/gpt-6-luna",..],"codex":[..]}`. Names as typed, order of adding. Remove deletes from here only (R2.4).
  - `modelNames`: every wide name any global entry ever used (role agents, AI help, experts, `ownModels`). Never shrinks. Interned at load.

| Place | Stored field | Old reader | Old release sees |
|---|---|---|---|
| `item.md` `model:` | token | `parse_model_name` (`crates/pernix-store/src/item_io.rs:356`) | code `px-…` |
| history `agent-model`, `start-requested` | token | `lines.rs:1188`, `:1192`, `:1334` | code |
| history `role-agent` | token | `RoleAgentChange` serde → `parse_model_name` (`text.rs:451`) | code |
| DAG picks | token | `lines.rs:2343` | code |
| actors (`AgentActor.model`, claim or Orca) | token | actor text parse (`lines.rs:167`) | code |
| project role agents, project experts | token | `project.rs:296`, `:331` | code |
| item experts, consultations | token | serde, line skipped on error (`item_io.rs:892-896`) | code |
| global `roleAgents`, `aiHelp`, `experts` | token | serde (`settings.rs:217`, `:257`, `:285`) | code |
| saved-name list | names, key `ownModels` | key unknown, kept on save (`settings.rs:1-5`) | nothing |
| repo dictionary | `project/models.jsonl` | not read: only `events.jsonl`, `experts.jsonl` (`repo.rs:1215-1231`) | nothing |
| global dictionary | key `modelNames` | kept on save | nothing |

No switch (D-a). C1 O2 would add `OWN_MODEL_WRITES: bool = false` in `own_model.rs`, refusing a wide name at `parse_model_name`; the Settings section and "New model" line then hide (no text about it, R8.3).

### Starts (R6, R9)

- **D8. One OpenCode start (R6.7, D-c).** An OpenCode start with a model always takes `role_start`:
  - Spec/Task coordinator, roles: as today (`role.rs:302-336`).
  - Spike (no role, today `worker_start` without model): `launch_of` takes `Option<Role>`; `None` + OpenCode builds `OPENCODE_CONFIG_CONTENT='{"agents":{"build":{"model":"<m>[#<e>]"}}}' opencode --standalone` (OpenCode's own default agent `build`). New worktree: `role_start`'s `Place::New` creates it first, then the terminal (`start.rs:916-929`).
  - Expert: as today (`role.rs:522-538`).
  - No fallback that drops the model: the `RoleError::Agent | Shell` fallback (`start.rs:390-395`) fails the start for an own-model agent with a model: "opencode with model openai/gpt-6-luna cannot start here: <why>".
- **D9. OpenCode list check (R6.4, D-b, D13)** `crates/pernix-cli/src/opencode_check.rs`: `listed(model, effort, dir, env) -> Result<(), String>`:
  - Call: `spawn::run_in(Prog::OpenCode, ["api","GET","/api/model","--standalone"], dir, env)`: CLI PATH, killed after 30 s.
  - Why not `opencode models`: in OpenCode 2.6.7 it takes no flag but the server ones, so there is no `--verbose` ([`commands.ts` L349-352](https://github.com/anomalyco/opencode/blob/v2.6.7/packages/cli/src/commands/commands.ts#L349-L352)), and it prints only `providerID/id` lines ([`handlers/models.ts`](https://github.com/anomalyco/opencode/blob/v2.6.7/packages/cli/src/commands/handlers/models.ts)). Its data comes from the same `GET /api/model` call.
  - `opencode api <method> <path>` prints the server's JSON body, exit 1 on a non-2xx answer ([`commands.ts` L133-149](https://github.com/anomalyco/opencode/blob/v2.6.7/packages/cli/src/commands/commands.ts#L133-L149), [`handlers/api.ts`](https://github.com/anomalyco/opencode/blob/v2.6.7/packages/cli/src/commands/handlers/api.ts)).
  - Shape relied on ([`api/model.md`](https://github.com/anomalyco/opencode/blob/v2.6.7/packages/core/src/plugin/skill/opencode/api/model.md)): `{ "location": {..}, "data": [ { "providerID": "opencode", "id": "deepseek-v4.1-flash-free", "variants": [ { "id": "high", .. } ], .. } ] }`. Pernix reads only `data[].providerID`, `data[].id`, `data[].variants[].id`.
  - Name: `providerID + "/" + id` equals the name. Level: a `variants[].id` equals the effort. OpenCode's own check of `<m>#<v>` uses the same two fields ([`model.ts` L109-136](https://github.com/anomalyco/opencode/blob/v2.6.7/packages/core/src/model.ts#L109-L136)), and its `run` refusal matches the foreman's run (a).
  - Refusals, exit `StartFailed`, nothing created:
    - name not listed: "OpenCode does not list model openai/gpt-6-lunaa. Check the name: opencode models".
    - level not listed: "OpenCode model opencode/deepseek-v4.1-flash-free has no effort xhigh. It has: high, max" (or "has no effort levels").
    - exit ≠ 0, timeout, not on PATH, body not this shape (an OpenCode without `api`): "OpenCode model check failed: <why>".
  - Called first in `role_start` (before worktree create) when the agent is OpenCode with a model, and in `expert_ask::open_terminal` before `terminal_create`. `dir`: repo path for a new worktree, else the worktree.
- **D10. Other agents.**
  - Codex, Antigravity via `worker_start` (Spike, no role launch): `worker_args` (`crates/pernix-api/src/start.rs:241-255`) passes the model of an own-model agent always, and the effort when in D1's set, also when Orca lists none. Orca takes `--effort` with a Codex model it does not list: `worker-start --agent codex --model gpt-pernix-unlisted --effort high` was accepted, state ready, model and effort in the receipt (foreman run (b), 2026-12-27).
  - Antigravity exit at start (R6.5): `role_start` idle-wait failure and `failure()` for `worker_start` add "(agent antigravity, model <m>)" to the line when a model was passed.
  - Codex unknown name (R6.6): unchanged.
  - AI help (R6.2, Codex): `crates/pernix-store/src/assist.rs:326` takes `as_str()` = name. No change.
- **D11. Quoting (R9, D-d).** `word` moves to `crates/pernix-model/src/shell.rs` as `shell_word`; `role.rs` and `prompt.rs` (`PERNIX_MODEL={model}`, `crates/pernix-engine/src/prompt.rs:69`, `:85`, `:97`) use it. JSON for OpenCode stays `serde_json::json!` then `shell_word`. Windows: `shell_word` refuses quoting (`RoleError::Shell`) → D8 fails the start, never drops the model.

### Effort (R7)

- **D12.** Saved and typed names get D1's effort set in the view (`ModelEntryView.efforts`). Orca-listed models keep Orca's efforts. `check` refuses an effort outside the set for own names and the agy suffix conflict.
- **D13. OpenCode (R7.6, D-e).** Set: `minimal low medium high xhigh max` (Orca's OpenCode levels without `none` and `default`). Delivery: agent entry `model: "<m>#<effort>"` (`role.rs:284-299`, already built).
  - Foreman run (a), OpenCode 2.6.7: `opencode run` with this agent entry takes `#high` and refuses `#pernix-no-such-variant` ("Variant unavailable …", exit 1). The interactive screen starts silently with either, no variant shown.
  - So the interactive start never tells: D9 checks the level against the model's `variants` before anything is created. Variants differ per model; the fixed set only limits what Pernix offers and stores.

### Rules (R1, R5)

- **D14.** `Matrix::check` (`crates/pernix-rules/src/matrix.rs:114`): own-model agent → `own_model::check` and return; never `ModelMissing` (R5.1). Other agents → today's path plus the old-shape refusal of D2. Expert `check_agent` (`crates/pernix-cli/src/expert.rs:1100-1108`) and the project/global expert and AI-help rules call `own_model::check` instead of the catalog membership for own-model agents.

### Web

- **D15. View fields** (`crates/pernix-model/src/wire.rs`, generated `web/src/api/`):
  - `ModelEntryView.saved: bool`.
  - `AgentEntryView.own: OwnModelView | null`, `OwnModelView = { placeholder: string, hint: string, pattern: string }`.
  - Engine merges `ownModels` into the matrix view at read time (`crates/pernix-engine/src/catalog.rs`), saved first, each id once (R3.1). Never into `agents.json`.
- **D16. Model list (E2).** `lists()` (`web/src/assign/matrix.ts`): for an agent with `own`, options get group "Saved" or "Orca", saved names shown as given, `agentOnly` false (R3.5). `Select` gets `head?: ComponentChildren`, passed to `Menu head`. `MatrixPickers` passes `<NewModel>` as `head` for own agents, and `helper` "Saved in Settings" after a typed pick until the next change.
- **D17. `NewModel`** (`web/src/assign/NewModel.tsx`): `TextField` "New model", placeholder `own.placeholder`, button "Use", Enter = Use. Use → `POST /api/settings/models {agent, name}`; ok → `onChange(modelChange(..))`, menu closes, matrix re-read; refused → refusal text under the field, nothing saved (R3.3). Saving twice saves one (R2.3).
- **D18. Settings section** `web/src/system/OwnModels.tsx`, lazy like `Experts` (`SettingsPage.tsx:28-66`), after "Experts": `Group` "Models", help "Your own model names. Pernix offers them wherever you choose a model." One block per own-model agent in the matrix (R2.1; none found → no section): names one a line with remove (`IconButton` "Remove <name>"), "None yet", `TextField` "New <Agent> model" + "Add". Phone: one column (picture 3).
- **D19. Texts.** "Models", "Saved", "Orca", "New model", "Use", "Add", "None yet", "Saved in Settings", "<Agent> takes <hint>", "Remove <name>". No agent name next to a logo (K26): E1 shows `modelLabel` ("Sonnet 5.5", "gpt-6-luna").

### CLI (R4)

- **D20.** `pernix settings models` (list, every agent may run it), `pernix settings models add <agent> <name> [--quote]`, `pernix settings models rm <agent> <name> [--quote]` → `GET|POST|DELETE /api/settings/models`. Rights as `settings role-agent`: human, or foreman with `--quote`; otherwise exit 10 `HumanWordRequired`.
- **D21.** `pernix agents`: saved names after Orca's, marked `(saved)`; `--json` `saved: true`.
- **D22.** Every other model flag (`--model`, `--use-model`) takes a wide name through `parse_model_name`; rules check it (D14); nothing is saved (R4.3).

## Components and interfaces

Files per part, disjoint, for task split. P1 first; P2-P7 after P1; P6 after PR #288 merges.

| Part | Files | Interfaces |
|---|---|---|
| P1 model | `crates/pernix-model/Cargo.toml`, `src/lib.rs`, `src/text.rs`, `src/models.rs` (new), `src/own_model.rs` (new), `src/shell.rs` (new), `src/wire.rs`, `src/error.rs` (`RuleError`), `web/src/api/*` (generated: `ModelEntryView`, `AgentEntryView`, `OwnModelView`, `OwnModelsView`, `RuleError`) | D1-D4, D11 helper, D15 types |
| P2 store | `crates/pernix-store/src/repo.rs`, `src/layout.rs`, `tests/models.rs` (new) | D5, D6 |
| P3 engine | `crates/pernix-engine/src/settings.rs`, `src/catalog.rs`, `src/prompt.rs` | D7, D15 merge, D11 prompt |
| P4 rules | `crates/pernix-rules/src/matrix.rs`, `src/project.rs` (expert rule), `tests/matrix.rs` | D14 |
| P5 api | `crates/pernix-api/src/own_models.rs` (new), `src/routes.rs`, `src/start.rs`, `src/assist.rs` (AI-help check) | D10 `worker_args`, D20 routes |
| P6 cli | `crates/pernix-cli/src/cli.rs`, `src/build.rs`, `src/out.rs`, `src/start.rs`, `src/role.rs`, `src/expert.rs`, `src/expert_ask.rs`, `src/opencode_check.rs` (new), `tests/item_start.rs`, `tests/role_start.rs`, `tests/fixtures/` | D8-D11, D20-D22 |
| P7 web | `web/src/ui/Select.tsx`, `web/src/assign/matrix.ts`, `web/src/assign/Pickers.tsx`, `web/src/assign/NewModel.tsx` (new), `web/src/assign/pickers.css`, `web/src/client/settings.ts`, `web/src/system/OwnModels.tsx` (new), `web/src/system/SettingsPage.tsx`, `web/src/system/settings.css` | D16-D19 |

## Data and wire changes

- New file `<login>/project/models.jsonl` (D6). New `settings.json` keys `ownModels`, `modelNames` (D7). Old fields unchanged in shape (D3, D5; table above).
- API: `GET /api/settings/models` → `OwnModelsView { agents: [{ agent, names }] }`; `POST` / `DELETE /api/settings/models` body `{ agent, name, quote? }` → `OwnModelsView`.
- Views: `ModelEntryView.saved`, `AgentEntryView.own` (D15). Model strings on the wire: the name, never the token.
- `RuleError::OwnModel(OwnModelRefusal)` (D2).

## Error handling

| Case | Result |
|---|---|
| Name not matching agent pattern (web, CLI) | refused, D2 text; nothing saved |
| Effort outside set; agy suffix + effort | refused, D2 text |
| Name already saved | no second copy, ok (R2.3) |
| Remove a name in use | removed from `ownModels` only; entries keep it and start with it (R2.4) |
| `opencode api GET /api/model` missing, exit ≠ 0, over 30 s, other shape | start fails "OpenCode model check failed: <why>", nothing created |
| OpenCode model lacks the chosen level | start fails naming model and level, nothing created |
| OpenCode name not listed | start fails naming agent and model, nothing created |
| Antigravity exits at start | start fails, line names agent and model |
| Codex unknown name | starts; Codex's own error at first question |
| Own-model start would drop the model (no role launch, Windows quoting) | start fails naming agent and model |
| Token without dictionary line (sync lag, older data) | shown as `px-…`; start refuses "model name not known on this computer yet: <token>" |
| Dictionary line with bad name | line skipped |
| Older pernixd on new data | opens; shows token codes; never `Corrupt` (table above) |

## Unit tests

Few (ruling "do not add more tests than necessary"):

- `own_model.rs`: one table test: good and bad name per agent, token-shape refusal, effort set, agy suffix conflict.
- `models.rs`: wide name → token → name; narrow name stays itself; `stored` scope switches `Serialize` and `as_str`.
- `shell.rs`: `shell_word` of a name with `'`, space, `$( )`, backtick round-trips through `/bin/sh -c 'printf %s <word>'` unchanged (D-d).
- `opencode_check.rs`: name listed / not listed, level listed / not listed, non-zero exit, against a fake `opencode` script on a scratch PATH that prints a `GET /api/model` body.
- `lists()` in `web/src/assign/matrix.test.ts`: groups and `agentOnly` false for an own agent.

## Integration tests

- `crates/pernix-store/tests/models.rs`: write every place of the table with `openai/gpt-6-luna`; assert no stored byte holds the name, every model field parses with today's `[a-z0-9.-]{1,32}` check, the dictionary holds it, reopen gives the name back.
- `crates/pernix-cli/tests/role_start.rs`: OpenCode Spike with a model takes the terminal path with the model in `OPENCODE_CONFIG_CONTENT`; not-listed name fails before `worktree create` (fake orca records no call).
- `crates/pernix-rules/tests/matrix.rs`: Codex name outside Orca's list passes; Claude wide name refused.
- One Playwright spec in `web/e2e/`: type a name in "New model", Use, field holds it, Settings lists it; refused name shows the text.

QA is skipped for this item; no end-to-end section.

## Open questions

None.

## Changelog

- 2026-12-27: first draft.
- 2026-12-27: foreman runs (a), (b): D13 takes the OpenCode level set; D9 reads models and variants from `opencode api GET /api/model` (no `--verbose` in 2.6.7) and fails a start on an unlisted level; D10 states Orca takes `--effort` for an unlisted Codex model; D1/D2 refusal hint names the form. Open points closed.
