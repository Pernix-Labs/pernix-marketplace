---
status: approved
createdAt: 2026-11-26T13:09:28Z
updatedAt: 2026-11-26T19:00:02Z
approvedAt: 2026-11-26T19:00:02Z
---

# Design: Assignee start (agent matrix, liveness join, start request, `pernix item start`)

**Spec ID:** 2026-11-26-assignee-start
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-26T13:00:47Z)

## Overview

Four parts, one PR, crates + regenerated `web/src/api` + granted compile-only web arms:

1. **Matrix** (`pernix-rules/src/matrix.rs`): const table, checks on create / edit / start / request; read by `GET /api/agents` + `pernix agents`.
2. **Start request** (rules + model + engine): `request-start`, `cancel-start-request` commands; pending request on the item; `waiting: foreman` flag; watch line naming `pernix item start <id>`.
3. **Start flow** (`pernix-cli` incl. its own writer + new CLI-only route `POST /api/items/{id}/start`): daemon checks, takes a start lease and plans, CLI spawns `orca orchestration worker-start`, daemon records the receipt. Daemon never spawns it.
4. **Liveness** (`pernix-engine/src/liveness.rs`): joins open assignments to Orca rows on Orca change, fills `Observations`, serves `liveness` on views. Nothing written to items.

Isolated provisional units (Q1, Q4, Q5) were tagged **PROVISIONAL Qn**; all are ruled (Q2, Q7, Q12 by R-2; Q1, Q4, Q5 by R-3). Revision 3 adds parts 5 and 6, specified in "Revision 3" below; FD1-FD14 ruled = recommendations. Revision 3.1 (R-3b) makes effort an open value checked against the Orca catalog and adds the matrix mode reason: "Revision 3.1" below. Revision 3.2 (R-3c, record-only, no requirement changed) corrects Orca 1.4.278 facts (worker-start states and failure shape, socket agents shape, saved-only catalog) and adds task 21: "Revision 3.2" below.

5. **Orca-read matrix** (C1 rev 3, C13, C14): agents and per-model efforts read by the daemon's Orca reader; fallback "agent only", never blocks a start.
6. **In-progress item limit** (C15, C16): the running cap stored, settable, global; `pernix item start` exit 22 at the limit; `--force`.

## Rulings

Foreman, 2026-11-26 (verbatim quote in the task brief). Effect on this design:

| Q | Ruling | Effect |
|---|---|---|
| Q3 | Rec: const in `pernix-rules`, `GET /api/agents` + `pernix agents [--json]` | `matrix.rs` const `MATRIX`; route `On::Both`; CLI command `agents`; parity test covers it. |
| Q6 | O1: compile-only hand-written web change granted (history text + flag label arms only); PROTOCOL stays 2 | New `Op` members `start-requested`, `start-request-cancelled`; new `FlagReason` member `start-requested`; web arms in `web/src/text/history.ts`, `web/src/text/flags.ts` (2 switches), `web/src/item/Header.tsx`. Matrix, stage and request refusals reuse `RuleError::Preconditions` (`AgentSet` / `ModelSet`) and `ActorNotAllowed { action: Start }`: no new `RuleError`, `Action`, `Pre`, `PreFailure` member. `PROTOCOL = 2`. |
| Q8 | No throwaway start, no human probe. Receipt: `ok`, `result.dispatchId` (`ctx_…`), `result.taskId` (`task_…`), `result.state` (`ready`), `result.terminal` (`term_<uuid>`), `error` on failure. Strict shape check on those, tolerate unknown extra fields, synthetic fixtures, manual case. Placement as recommended + `--base-branch` with `new-child` | Writer parses exactly those fields (D3). Argv per D2 from `orca-help/worker-start.txt` (Orca 1.4.267). Fixtures `tests/fixtures/orca/worker-start/`. Manual case MT-START-1 in tasks.md. |
| Q9 | Rec: fixed template, P12 replaces | `pernix-engine/src/prompt.rs` `start_prompt()` (D6). |
| Q10 | Rec (O3): daemon fills agent/model from the open assignment record (authoritative); prompt also tells the worker to set the env | `Core::assignee_identity(handle)` in actor verification (C7); prompt line with `PERNIX_AGENT` / `PERNIX_MODEL`. |
| Q11 | Rec (O1): print receipt + exact record command, leave worker, distinct exit | Exit 21 + printed `pernix item start <id> --dispatch … --task … --handle …` (D8). |
| R-W | msg_ca56c6e6427b: writer in `pernix-cli` (or a crate only it depends on); tripwire asserts the dependency graph plus source scan | Writer = `pernix-cli/src/orca_write.rs`; `pernix-orca` gets no write code and no `write` feature; C12 walks manifests (requirements R8.1, R8.2 amended). |
| Q2 (R-2) | msg_9c97b43c985f, human: "Ideally I want no restrictions. Just claude opus or fable being recommended for orchestration roles"; foreman: no stage gate at all | Stage gate removed: `AgentEntry.stages`, `AgentEntryView.stages`, `stage_allowed` dropped, `P::AgentSet` checks membership only (D1). Display-only marker D13. |
| Q7 (R-2) | msg_9c97b43c985f: rec a2 + b1 confirmed | C3 restart, C5 `attention_events` no longer provisional. |
| Q12 (R-2) | msg_9c97b43c985f: names as proposed | C11 names final (`agents`, `item request-start`, `item cancel-start`, `item start --restart --cause`). Actors of request/cancel stay PROVISIONAL Q4/Q5. |
| R-3 | msg_83b0d0fcdfd6 (human final answers; verbatim in requirements Rulings): Q1 O2 read from Orca; Q2 confirmed, marker on families opus/fable; Q4/Q5 H+FM request and cancel, FM spawns, `waiting: foreman`; new in-progress limit + `--force` | Section "Revision 3": C1 rev 3, C13-C16, D14-D19, FD1-FD14. `REQUEST_BY`/`CANCEL_BY` = H\|FM, `may_spawn` = FM, `start_request_flag` = (`WaitingForeman`, `StartRequested`). D1 superseded. |
| R-3b | msg_7f291753b955 (rev 3 verdict; verbatim in requirements Rulings): FD1-FD14 = recs; NG7 dropped, effort open value validated against the item model's Orca catalog entry; MT-MATRIX-1 exact; mode and why in system status | Section "Revision 3.1": D20-D22, task 20, 10.1/10.2/10.3/17 amended. |
| R-3c | msg_015930ef7f4a (Orca 1.4.278 read-only probe relay, F2-F6, open point d) + msg_b96dc66cb4ac (rev 3.2 record-only, no gate; task 21 adds: an `outcome_unknown` receipt recorded as started puts the attention flag on the item, with a test) | Section "Revision 3.2": D2, D3, FD2, FD3, C13, D22, fixtures, test table corrected; F5, F6 absorbed by 10.1 (as built, 7b2b527); F2, F3, F4, (d), attention -> task 21. No requirement text changed. |
| R-L | msg_ca56c6e6427b: in-memory per-item start lease from check phase; released by record or CLI failure report; expires after kill bound + margin; second check refused, exit 10, no spawn; exit 21 only for spawned-but-record-failed | D12; C8 phases `check` / `record` / `abort`; refusal reuses `RuleError::AssignmentOpen` (requirements R5.3-R5.10). |

## Provisional units (all ruled)

| Q | Ruling | Unit |
|---|---|---|
| Q1 matrix content | R-3: read from Orca (FD1-FD6) | `pernix-rules/src/matrix.rs` `Matrix` + C13, C14 |
| Q4 who spawns | R-3: foreman only | `pernix-rules/src/start.rs` `fn may_spawn(roles) -> bool { roles.contains(Role::FM) }` |
| Q5 request rules | R-3: (a) H and FM, (b) H and FM, (c) `waiting: foreman` | `pernix-rules/src/start.rs` `REQUEST_BY`, `CANCEL_BY` (= H\|FM); `pernix-rules/src/flags.rs` `fn start_request_flag()` |

## Revision 3 (ruling R-3, foreman msg_83b0d0fcdfd6)

Three changes. Tasks 1-9, 11 done; 14, 15 run from their unchanged blocks. New parts wait for the foreman's approval of rev 3; FD1-FD14 below are ruled = recommendations (R-3b).

1. **Orca-read matrix** (R12): the const placeholder is replaced by a matrix the daemon builds from two read-only Orca rows; the task-11 accessors become the swap point (D14).
2. **Request actors** (R-3 Q4/Q5): `REQUEST_BY = H|FM`, `CANCEL_BY = H|FM` (task-3 scaffold values, now ruled), `may_spawn` = FM only, flag `waiting: foreman` / `start-requested` (C2, C4 rec confirmed). Human clarification on Spec assignees: nothing to build; C6 prompt stays neutral (it already says only "Do the work the description asks").
3. **In-progress item limit** (R13): the existing running cap made stored, settable and global, enforced with its own CLI exit code, overridden by `--force` (D17-D19).

### Foreman decisions (ruled: all = rec, foreman msg_7f291753b955)

| FD | Question | Options | Rec | Unit / tasks |
|---|---|---|---|---|
| FD1 | Who reads Orca for the matrix | O1 daemon through the `pernix-orca` reader (new read-only rows, no new spawn kind: the CLI fallback is the reader's existing `orca` child); O2 the CLI spawns `orca` per read | **O1**: rules run in the daemon (UI create/edit/start must check against it); the reader already owns Orca reads, discovery, backoff, shape errors | C13, C14 / 10.1, 10.3 |
| FD2 | Agent source | O1 socket `preflight.installedAgents` (params `{}`) with CLI fallback `orca agent installed --json` (documented, shape seen in probe F1); a socket shape error routes to the CLI through the existing `shape_routes_to_cli_until_reprobe` path; O2 CLI-only row (needs a new "always CLI" route mode); O3 socket only | **O1**: provable today on the CLI path; socket used if it answers. As built (10.1, R-3c, probe F5): the socket answers `{agents:[<bare id string>…], settings?:{disabledTuiAgents?:[id…], defaultTuiAgent?:id\|null}}`; the reader drops disabled ids and sets `is_default` from `defaultTuiAgent` itself (socket rows carry no `name`); object rows on the socket are a shape error -> CLI route; the CLI answers `{agents:[{id,name,default}]}` already mapped and filtered. Zero agents from a reachable Orca = an empty list with `read_at` set (visible state, never silence) | C13 / 10.1 |
| FD3 | Model/effort source | O1 RPC `agentSession.modelCatalog`, one call per installed agent, params `{"agent":"<id>"}` only (the capability-gated `savedOnly`/`relist`/`waitForListing` never sent); no new dependency; fully exercised against the in-repo fake runtime; live reachability with Pernix's token (permission "workspace") unproven -> MT-MATRIX-1; O2 cache file `agent-model-catalog.db` through a SQLite crate (`rusqlite` bundled): **new dependency, needs an explicit question**; shape seen by the foreman (schema_version 3) but no contract; O3 same file through the system `sqlite3 -readonly -json` (no crate; macOS only for sure; a new spawned tool in the daemon); O4 own read-only SQLite page parser (no dependency, ~400 lines, misses WAL frames until checkpoint) | **O1**, with O2 as the follow-up question only if MT-MATRIX-1 shows the RPC refused. Either failure mode is safe: no catalog -> agent only (R12.7). As built (10.1, R-3c, probe F6; supersedes "params `{"agent":"<id>"}` only"): every call sends `{"savedOnly":true,"agent":"<id>"}` (a read without `savedOnly` starts a catalog listing in Orca on every poll; the poll never triggers a listing); `relist`, `waitForListing` never sent. A host that refuses `savedOnly` (capability-gated, older Orca) answers an error -> `CatalogMiss::Refused`; `origin: "unknown"`, `listingInProgress: true` or `complete: false` -> `CatalogMiss::Incomplete`; every miss = no catalog for that agent (fallback agent only), never moves a route or the Orca state | C13 / 10.1 |
| FD4 | Refresh policy | O1 both rows on tier T2b (every 300 s while the socket answers, CLI floor 1800 s), plus at reader start; catalog calls only for agents in the latest installed list; O2 O1 + `pernix agents --refresh` (read-now; new CLI flag) | **O1**: no new flag; model lists change rarely | C13 / 10.1 |
| FD5 | Last-good persistence | O1 save `<data>/agents.json` (tmp + fsync + rename, `roots.rs` `write_atomic`) on every `source: orca` change; load at start as `stale`; O2 memory only (restart while Orca is down -> `unavailable`) | **O1**: same pattern as `<data>/repos` (R12.2 of engine-api) | C14 / 10.3 |
| FD6 | Stored model no longer listed, `source: orca` | O1 start anyway, stored id passed as `--model` (Orca passes unknown ids through, probe F5), warning line; O2 refuse before spawn: `Preconditions` (`ModelSet` failed, primary `ModelMissing`), CLI prints the listed models and `pernix item edit <id> --model <m>`, exit 10; O3 start without `--model` (agent default), warning | **O2**: clear refusal with a one-command fix; never applies in `stale` / `agents-only` / `unavailable`, which start (R12.8), so a broken Orca read never blocks | C1 rev 3 / 10.2, 10.3 |
| FD7 | What counts toward the limit | O1 today's rule (model-rules R5.8: active statuses Specifying..PR, not report-only, not human-assigned); O2 items in Specifying or In Progress with an open agent assignment; O3 any item with an open agent assignment | **O2** (foreman lean): counts the workers `pernix item start` starts; in all options live start leases of other items also count (D18) | C15 / 18 |
| FD8 | Default limit | O1 3; O2 2 (today's per-repo default) | **O1** (foreman lean) | C15 / 18 |
| FD9 | Scope | O1 global per daemon; O2 per repo (today); O3 per project | **O1** (foreman lean): one number for the human and the foreman | C15 / 18 |
| FD10 | Storage | O1 `<data>/settings.json` `{"inProgressLimit":n}`, machine-local, never committed (K16: only item files go to git), atomic write; absent = default; daemon `--cap` flag stays as the default when absent; O2 committed per-repo `.pernix/` config (conflicts with global scope, churns git); O3 daemon flag only (today; not settable at runtime: fails R-3) | **O1** | C15 / 18 |
| FD11 | Who reads / sets | O1 read: everyone; set: H (UI route, CLI) and FM (CLI); refusal `ActorNotAllowed { action: Override }` (existing members; the limit is what `Override` of capacity bypasses); O2 set: any verified actor | **O1**. Setting writes no item history (not an item); daemon log line `limit in-progress <old> -> <new> by <actor>` | C15, C16 / 18, 19 |
| FD12 | `--force` vs `--capacity-override <reason>` | O1 `--force` replaces it (flag removed; tests and docs change; reason lost); O2 `--force` alias with a fixed reason; O3 `--force [--reason <text>]`, default reason `in-progress limit overridden (--force)`; `--capacity-override <reason>` kept as the long form, mutually exclusive with `--force`; both set `StartArgs.capacity_override` (wire unchanged) | **O3**: one concept, existing tests keep their meaning, the audit line keeps a reason. History: existing `Op::Override { of: Capacity, reason }`, event actor = caller (names the caller and that the limit was overridden) | C16 / 19 |
| FD13 | Views expose count + limit | O1 `GET /api/limit` + optional `Board.inProgress?` and `SystemStatus.inProgress?` (`InProgressView { count, limit }`); O2 route only | **O1** (foreman lean), additive | C16 / 19 |
| FD14 | CLI names | O1 `pernix limit [--json]`, `pernix limit set <n>`; O2 `pernix system limit [--set <n>]` | **O1** | C16 / 19 |

### C1 rev 3 Matrix as runtime data — `pernix-rules/src/matrix.rs`, `board.rs` (D14)
```rust
pub enum MatrixSource { Orca, AgentsOnly, Stale, Unavailable }          // wire: kebab-case
pub struct Matrix { pub source: MatrixSource, pub read_at: Option<Millis>, pub reason: Option<Box<str>>,
                    pub agents: Box<[AgentEntry]> }
pub struct AgentEntry { pub name: AgentName, pub label: Box<str>, pub is_default: bool,
                        pub models: Box<[ModelEntry]> }                  // empty = no model choice
pub struct ModelEntry { pub id: ModelName, pub label: Box<str>, pub is_default: bool,
                        pub efforts: Box<[Effort]>, pub recommended: bool }  // id = `worker-start --model`; efforts in Orca order (R-3b, D21)
impl Matrix {
    pub fn agents(&self) -> &[AgentEntry];  pub fn agent(&self, name: &str) -> Option<&AgentEntry>;
    pub fn check(&self, agent, model, effort, at_start: bool) -> Result<(), PreFailure>;
    pub fn unavailable() -> Matrix;          // empty, source Unavailable
}
pub trait Board { /* … */ fn matrix(&self) -> &Matrix; }
```
- Checks: `AgentSet` passes iff agent set and (listed, or `source == Unavailable`). `ModelSet`: agent without models -> pass (no model/effort choice, R12.7); else model set and listed; unlisted model fails `ModelMissing`, except `at_start` with `source != Orca` -> pass (R12.8, FD6). Create/edit always check the model list when the agent has one. Effort (R-3b, D21): fails `ModelMissing` only when `source == Orca`, the model is listed and the effort is not in its `efforts`; never fails in another source.
- Rule change (listed for closeout): T4/T5 "agent and model set" now passes without a model for an agent that offers no model choice (replaces the D1 `default` pseudo-model of opencode/antigravity).
- `const MATRIX` removed from the crate; rules tests get `support::matrix()` (synthetic claude/codex/opencode rows); daemon and CLI tests compare served output with the fake runtime's catalog fixture.

### C13 Catalog rows — `pernix-orca/src/method.rs`, `schema.rs`, `snapshot.rs`, `reader.rs`, `fake/` (FD1-FD4)
- `Method::AgentsInstalled`: socket `preflight.installedAgents` `{}`, tier T2b, CLI `["agent","installed"]`, floor 1800 s. `Method::ModelCatalog`: socket `agentSession.modelCatalog`, fixed params `{"savedOnly":true}` plus dynamic param `agent` added by the client (precedent: `terminal.show` handle; R-3c, FD3 as built), tier T2b, no CLI path; any error (incl. a `savedOnly` refusal), `complete: false`, `listingInProgress: true` or `origin: "unknown"` = no catalog for that agent this round (kept from last round if any). Calls only for agents of the latest installed list, at most 16.
- Table freeze: `Method::COUNT` 10 -> 12, `Method::ALL` 9 -> 11 socket methods; `from_name` still refuses every other name. Changed existing tests: `crates/pernix-orca/tests/allowlist.rs` (table names and count), `crates/pernix-orca/tests/drift.rs` (`dropped` array length), `method.rs` unit tests.
- `Snapshot.catalog: Section<Catalog>`, `Sections::CATALOG = 1 << 9`; `Catalog { agents: Box<[InstalledAgent]>, models: Box<[AgentModels]> }`. `OrcaView.sections` stays 9 entries (TS tuple unchanged); catalog age goes to `SystemStatus.agents?`.
- Strict parsers (R12.1, R12.2): installed agents from CLI `{ok, result:{agents:[{id,name,default}]}}` or socket `{agents:[<id string>…], settings?:{disabledTuiAgents?, defaultTuiAgent?}}` (bare ids; disabled dropped and default applied by the reader; object rows = shape error -> CLI route; R-3c, FD2 as built); models from `{models:[{id, label?, isDefault?, efforts?:[{value, label?}]}], complete?}`; effort `value` kept as a string (1-16 ASCII bytes, else dropped), no `Effort` mapping in the reader (R-3b, D21). Invalid rows -> `RowDrop` counters; unknown top-level shape -> `ProtocolReason` shape error (existing kinds). Agent without a catalog this round keeps its cause `CatalogMiss` (D22).
- Zero alloc (R12.3): rows run only on T2b; responses hashed into the reused buffers (DD4); same hash -> no publish, no change bit.
- Fake: `fake/script.rs` serves both methods from fixture files; fixtures `tests/fixtures/orca/catalog/{installed.json, installed-cli.json, installed-drops.json, installed-empty.json, installed-objects.json, models-claude.json, models-codex.json, models-drops.json, models-incomplete.json, models-listing.json, models-unknown.json, refused.json, bad-shape.json, last-good.json}` (as built, 7b2b527): synthetic ids (`claude`, `codex`, `opencode`; models `claude-opus-5-5`, `opus`, `fable-5-2`, `claude-sonnet-5-5`, `haiku-5-5`, `gpt-6-luna`; efforts incl. `xhigh`, `max`, `ultra` to prove they are kept, one model with no efforts, one 17-byte and one non-string effort to prove the drop, one `X-High` for the engine-side parse drop), no paths, scanned by `pernix-orca/tests/fixtures.rs`.

### C14 Engine matrix — `pernix-engine/src/catalog.rs` (new), `core.rs`, `board.rs`, `status.rs`; `pernix-api/src/start.rs`
- `Core.matrix: Arc<Matrix>`; rebuilt only when a publish changes `CATALOG` or the Orca state changes between up and down (source `stale`). Build: agents from installed list in Orca order; models from that agent's catalog; `recommended` per D16; source per R12.4 (worst over agents: any agent without catalog -> `agents-only`).
- `IndexBoard` / `SnapBoard` carry the matrix (`&Matrix` / `Arc<Matrix>`) for `Board::matrix()`.
- `GET /api/agents` JSON cached per matrix build (was: once at startup). `GET /api/system` gains `agents?: MatrixStatusView { source, readAt, reason }`.
- Last good (FD5): `<data>/agents.json` written on each `source: orca` build whose content changed; loaded at start as `stale`; malformed file -> renamed `.bad-<ms>` (`reads.rs` pattern), `unavailable`.
- Start plan (C8 check phase): `worker_model = Some(model id)` when the agent offers models and the item model is listed (or stale-passed); `pass_effort` when `worker_model` is set and the item effort is in the model's `efforts` (D21), else `effort_note` for the CLI's `effort <e> not passed: <note>` line; agent without models -> `--agent` only; record actor model = item model, else `default`.
- Effort values from the catalog parsed with `Effort::parse`; drops logged (D21). `MatrixStatusView.reason` / `AgentMatrixView.reason` per D22.

### C15 Limit — `pernix-engine/src/limit.rs` (new), `core.rs`, `board.rs`; `pernix-rules/src/board.rs`, `table.rs`, `flags.rs`, `transition.rs`
- `Limit { in_progress: u16 }` load/save `<data>/settings.json` (FD10). `Core::limit() -> InProgressView`, `Core::set_limit(n, actor) -> Result<InProgressView, CoreError>` (actor check FD11, range 1..=99, write then swap). `Ctx.cap` = stored limit at every site that read `cfg.cap` (7 sites in `core.rs`).
- Count (FD7 O2, FD9 O1): `Board::running(&self, repo)` -> `Board::in_progress(&self) -> u16`; `counts_toward_cap(item)` = status Specifying or In Progress and `open_assignment(item).is_some()`; engine count + live leases whose item is not the one being checked (D18).
- `blocked (capacity)` flag at Planned keeps its rule with the new count (global: every Planned item while full). No new flag, `Pre`, `PreFailure`, `Op`.

### C16 Limit route, CLI, `--force` — `pernix-api/src/limit.rs` (new), `routes.rs`; `pernix-cli/src/cli.rs`, `build.rs`, `start.rs`, `exit.rs`, `out.rs`
- `GET /api/limit` -> `InProgressView { count, limit }` (`On::Both`); `PUT /api/limit` body `SetLimit { inProgressLimit }` (`On::Both`; UI = H) -> `InProgressView`. `Board.inProgress?`, `SystemStatus.inProgress?` (FD13).
- `pernix limit [--json]` (plain `in-progress: 2/3`), `pernix limit set <n>` (FD14).
- `pernix item start --force [--reason <text>]` (FD12 O3); help: `Start even when the in-progress item limit is reached. Use only on clear human instruction, an urgent request or a blocker. Recorded in the item history with you as the actor.`
- Exit **22** `Start::LimitReached` (D17).

### Data models and wire (rev 3, additive vs main `445f39f`; PROTOCOL stays 2)
- `AgentMatrixView` + `source: MatrixSource`, `readAt: number | null`, `reason?`. `AgentEntryView`: `name`, `label`, `isDefault`, `models` (drops `efforts`, `passEffort`). `ModelEntryView`: `id` (was `name` + `workerStart`), `label`, `isDefault`, `efforts: Effort[]` (`Effort` = `string` after task 20, R-3b), `recommended`. All three types are new in this spec, no hand-written `web/` file imports them: additive vs main.
- New exported types: `MatrixSource`, `MatrixStatusView`, `InProgressView`, `SetLimit` (4 new files, one commit each task, <= 8). New optional fields: `SystemStatus.agents?`, `SystemStatus.inProgress?`, `Board.inProgress?`.
- No new member in any web-switched union (`Op`, `RuleError`, `Action`, `FlagReason`, `Pre`, `PreFailure`). `Method` names are plain strings on the wire. `PROTOCOL` stays 2: no field removed or retyped vs main.
- No new dependency (FD3 O1). FD3 O2 would add `rusqlite`: explicit question first.

### Decisions (rev 3)
- **D14 Swap point.** Task 11's free functions `matrix::agents()`, `agent()`, `check()` become `Matrix` methods reached through `Board::matrix()` (rules) and `Core::matrix()` (api). Rejected: `Ctx.matrix` (`evaluate`, `moves`, `flags` take `board` + `cap`, not `Ctx`: wider signature change); a process-wide `RwLock<Arc<Matrix>>` behind `agents()` (mutable global in a pure crate; parallel tests race).
- **D15 Efforts per model.** Orca lists efforts per model (haiku none, some without `xhigh`), so `efforts` moves from agent to model; `--effort` is passed only with `--model` and only when listed (Orca refuses unlisted efforts, probe F5).
- **D16 Recommended by family.** `const RECOMMENDED: &[(&str, &[&str])] = &[("claude", &["opus", "fable"])]`. A model is recommended iff its agent matches and a token of its `id` (split on any non-alphanumeric byte, lowercase) equals a family: `claude-opus-5-5`, `opus`, `fable-5-2`, `opus[1m]` -> true; `claude-sonnet-5-5`, `haiku-5-5`, codex ids -> false. No id list; new Opus/Fable versions are marked without a release. Display only (D13 unchanged).
- **D17 Limit exit code.** `pernix item start` (start flow check phase, and record-only form) refused with primary `CapacityFull` -> exit 22, message `In-progress item limit reached (<count>/<limit>): <id> not started. Use --force only on clear human instruction, an urgent request or a blocker.` Other refusals stay 10. Record phase refused `CapacityFull` (limit lowered after the check) -> exit 21 as today, retry command printed with `--force`.
- **D18 Limit and the start lease.** The limit check stays in the check phase (`check_ready` evaluates `Capacity`), and the count includes live leases of other items, so two concurrent starts at limit-1 cannot both pass (R13.9). The record phase re-evaluates with its own lease excluded. `--force` travels in `StartFlowRequest.capacityOverride` for both phases (field exists).
- **D19 Restart and requests.** `Restart` (C3) has no `Capacity` pre: never blocked (R13.8). `RequestStart` ignores capacity (R3.3): never blocked (R13.7).

### Existing tests whose meaning changes (FD7 O2 + FD9 O1)
Kept meaning: at or over the limit, `Start` of an agent assignee is refused `CapacityFull { running, cap }`; override with reason passes and records `override` of `capacity`; human assignee never counted; `blocked (capacity)` at Planned while full. Changed: what is counted (open agent assignment in Specifying / In Progress, not every active status) and scope (global, not per repo). Fixtures to update: `crates/pernix-rules/tests/support/mod.rs` test board (`running` -> `in_progress`), `crates/pernix-rules/tests/preconditions.rs::t4_t5_start`, `::several_failures_listed_with_first_as_primary`, `crates/pernix-rules/tests/flags.rs::blocked_capacity_at_planned`, `::oldest_reason_wins`, `crates/pernix-rules/tests/props.rs` (generators), `crates/pernix-rules/tests/start_request.rs::request_under_full_capacity_recorded`, `crates/pernix-engine/tests/board.rs::snap_board_answers_as_index_board`, `crates/pernix-engine/tests/core.rs` capacity fixtures, `crates/pernix-daemon/tests/board_moves.rs::board_moves_equal_item_moves_per_viewer`, `crates/pernix-daemon/tests/commands.rs::every_command_kind_happy_path_and_rejection`, `crates/pernix-store/tests/index.rs` (`counts_toward_cap`). Each change is listed in worker_done of task 18. Under FD7 O1 / FD9 O2 none of these change.

### Error handling (rev 3)
8. **Catalog unreadable / unknown shape / RPC refused:** that agent offers no model choice; `source: agents-only`; matrix read and system status say "agent only, no model/effort choice"; starts proceed with `--agent` only.
9. **Orca down:** last value kept, `source: stale`, age served; starts proceed (stored models passed as-is).
10. **Limit reached:** exit 22, nothing spawned, lease released at once (check refused before `lease_take`).
11. **Settings file unwritable:** `PUT /api/limit` -> `Store` error, value unchanged; malformed file at start -> renamed `.bad-<ms>`, default used, daemon log line.

### Testing (rev 3)
- Unit: catalog parsers over fixtures (strict shape, drops, effort mapping); family marker table; matrix source states; `Matrix::check` per source and `at_start`; limit load/save/range; count rule; leases in the count.
- Integration: daemon `/api/agents` per source (fake runtime serving, refusing, bad shape, down); `/api/limit` actors and range; views; CLI `pernix agents` fallback line, `pernix limit`, start at limit (exit 22, no spawn), `--force` (history line, actor), concurrent starts on two items, fallback start argv `--agent` only, unlisted model fix text.
- Manual (human only, never an agent): **MT-MATRIX-1** exact commands and output meaning in D22 (rev 3.1). **MT-MATRIX-2** quit Orca: `pernix agents` shows `stale` with age, a Planned item still starts after Orca is back; restart the daemon with Orca quit: `stale` from the last-good file.

| AC | Test |
|---|---|
| R1.1 | `crates/pernix-engine/tests/catalog.rs::matrix_built_from_catalog` (rev 3, replaces `matrix_content_matches_ruling`) |
| R1.8 | `crates/pernix-rules/tests/matrix.rs::recommended_by_family` (+ `recommended_marker_display_only`) |
| R12.1 | `crates/pernix-orca/tests/catalog.rs::installed_agents_strict_shape` |
| R12.2 | `crates/pernix-orca/tests/catalog.rs::model_catalog_strict_shape` |
| R12.3 | `crates/pernix-orca/src/schedule.rs` unit `catalog_rows_ride_t2b`; `crates/pernix-daemon/tests/alloc.rs` (existing) |
| R12.4 | `crates/pernix-engine/tests/catalog.rs::matrix_source_states` |
| R12.5 | `crates/pernix-engine/tests/catalog.rs::last_good_survives_restart` |
| R12.6 | `crates/pernix-daemon/tests/agents.rs::matrix_read_reports_source`, `crates/pernix-cli/tests/agents.rs::agents_fallback_line` |
| R12.7 | `crates/pernix-rules/tests/matrix.rs::no_model_choice_passes_start`, `crates/pernix-cli/tests/item_start.rs::fallback_start_agent_only` |
| R12.8 | `crates/pernix-rules/tests/matrix.rs::unlisted_model_per_source`, `crates/pernix-cli/tests/item_start.rs::unlisted_model_prints_fix` |
| R12.9 | none: MT-MATRIX-1, MT-MATRIX-2 |
| R13.1 | `crates/pernix-engine/tests/limit.rs::limit_default_set_and_restart` |
| R13.2 | `crates/pernix-daemon/tests/limit.rs::limit_route_read_set_actors`, `crates/pernix-cli/tests/limit.rs::limit_read_and_set` |
| R13.3 | `crates/pernix-engine/tests/limit.rs::count_rule` |
| R13.4 | `crates/pernix-cli/tests/item_start.rs::limit_reached_warns_exit_22` |
| R13.5 | `crates/pernix-cli/tests/item_start.rs::force_starts_and_records_override` |
| R13.6 | `crates/pernix-cli/tests/item_start.rs::force_help_text` |
| R13.7 | `crates/pernix-rules/tests/start_request.rs::request_under_full_capacity_recorded` (existing) |
| R13.8 | `crates/pernix-rules/tests/start_request.rs::restart_ignores_limit` |
| R13.9 | `crates/pernix-cli/tests/item_start.rs::concurrent_starts_respect_limit`, `crates/pernix-engine/tests/limit.rs::leases_count_toward_limit` |
| R13.10 | `crates/pernix-daemon/tests/limit.rs::views_carry_count_and_limit` |
| R13.11 | `crates/pernix-cli/tests/parity.rs` (existing, `limit` rows) |
| R12.10 | `crates/pernix-model/tests/wire_roundtrip.rs::effort_open_value`, `crates/pernix-rules/tests/idempotency.rs::effort_fingerprint_unchanged_for_old_values`, `crates/pernix-store/tests/compat.rs::old_effort_values_round_trip_byte_identical` |
| R12.11 | `crates/pernix-engine/tests/catalog.rs::matrix_efforts_exactly_as_listed`; reader part in `crates/pernix-orca/tests/catalog.rs::model_catalog_strict_shape` |
| R12.12 | `crates/pernix-rules/tests/matrix.rs::unlisted_effort_refused_fresh`, `crates/pernix-cli/tests/item_start.rs::unlisted_effort_prints_fix` |
| R12.13 | `crates/pernix-rules/tests/matrix.rs::effort_never_blocks_when_not_fresh`, `crates/pernix-cli/tests/item_start.rs::stale_effort_passed_or_omitted` |
| R12.14 | `crates/pernix-daemon/tests/agents.rs::system_status_reports_matrix_mode`, `crates/pernix-cli/tests/system.rs::system_plain_shows_matrix_mode` |

### Risks (rev 3)
- **RK6** `agentSession.modelCatalog` may refuse Pernix's token (permission "workspace") or change in any Orca release (internal RPC). Effect bounded: agent only (R12.7). MT-MATRIX-1; FD3 O2 as the next question.
- **RK7** Global limit flags every Planned item `blocked (capacity)` while full (today: per repo). Accepted under FD9 O1; noted for W4.
- **RK8** Model ids longer than 32 bytes would be dropped by `ModelName`; the probe's ids fit. A drop is counted in `RowDrop` and visible in the daemon log.


## Revision 3.1 (ruling R-3b, foreman msg_7f291753b955)

NG7 dropped. Efforts offered and accepted for a model are exactly the ones Orca lists for it. New task 20 (type, store, fingerprint, gen-ts, compile-only web); 10.1 (forced, see tasks.md), 10.2, 10.3, 17 amended.

### D20 `Effort` type — `pernix-model/src/item.rs`
Today: `#[derive(Clone, Copy, …, Serialize, Deserialize)]`, `#[serde(rename_all = "kebab-case")] pub enum Effort { Low, Medium, High }`; TS `"low" | "medium" | "high"`.
```rust
/// Effort value Orca lists for a model (ruling R-3b): 1-16 bytes `[a-z0-9-]`.
/// `low`, `medium`, `high` always parse to their named variant, never `Other`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Effort { Low, Medium, High, Other(OtherEffort) }
/// Private field: only `Effort::parse` builds one, so it never holds `low`, `medium` or `high`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OtherEffort(InlineStr<16>);
impl Effort {
    pub fn parse(s: &str) -> Option<Effort>;  // shape check, then named variant or Other
    pub fn as_str(&self) -> &str;
}
// serde by hand: serialize `as_str()`; deserialize `parse`, error "invalid effort: 1-16 bytes of [a-z0-9-]".
// TS by hand: named export kept, generated `web/src/api/Effort.ts` = `export type Effort = string;`
```
- Why an `Other` arm: every existing `Effort::Low/Medium/High` use (rules, store, CLI, ~25 test literals) compiles unchanged, and the old variants keep their fingerprint tags by construction. Rejected: `struct Effort(InlineStr<16>)` with consts (renames every literal; fingerprint needs a string match); `Box<str>` (drops `Copy`, ripples through `Item`, `Op`, `CommandKind`).
- `OtherEffort` never deserializes on its own (the `InlineStr` deserializer validates `N = 16` as a dispatch id). No `TextField` member (TS `TextField` is pinned by `refusal_unions_unchanged`): a bad value is a serde error, so `BadRequest` on a body and usage exit 2 on the CLI (`de::<Effort>`).
- `Copy` kept; `Item`, `Op::Effort`, `CommandKind::EditEffort`, `CreateItem` grow by about 17 B each.

### Stored format and idempotency (old data byte-identical)
| Place | Today | After | Old values |
|---|---|---|---|
| item file token `effort <v>` (`pernix-store/src/item_io.rs`, `text.rs` `names!` `effort_name` / `parse_effort`) | closed table | `effort_name(e) = e.as_str()`, `parse_effort = Effort::parse`; `names!` row removed | same bytes |
| history op `effort {from, to}` (`lines.rs` `D::Effort`) | same table | same fns | same bytes |
| idempotency fingerprint (`pernix-rules/src/idem.rs` `tags!` `Effort { Low = 0, Medium = 1, High = 2 }`), persisted as `fp` in history lines | tag byte | manual impl: `Low` 0, `Medium` 1, `High` 2, `Other(v)` tag 3 + `count` + bytes | same `fp`: a replayed old key still matches (no `IdempotencyConflict`) |
| wire JSON | `"low"`, `"medium"`, `"high"` | `as_str()` | same strings |

### Wire and TS
- gen-ts changes only `web/src/api/Effort.ts` (`"low" | "medium" | "high"` -> `string`); importers (`AgentEntryView`, `CommandKind`, `CreateItem`, `ItemView`, `Op`, later `ModelEntryView`) unchanged; 0 new files.
- `crates/pernix-model/tests/ts.rs::generated_types_additive` fails on it (a union widening to `string` is neither an unchanged token nor "union grows at the end"). Updated, not deleted: a union of string literals may widen to `string` (accepts every old value); everything else unchanged; plus `ts("Effort")` contains `export type Effort = string;`.
- Web typecheck with `Effort = string` gives exactly two errors:
  1. `web/src/text/labels.ts` `effortLabel`: default arm `assertNever(e, …)`; `e` narrows to `string`, not `never` (TS2345).
  2. `web/src/text/labels.test.ts:83` `true satisfies Covers<Effort, typeof efforts>`: `Exclude<string, "low" | "medium" | "high">` is `string`, so `Covers` is `false` (TS1360).
  Checked, not broken: `web/src/text/history.ts` (calls `effortLabel`), `web/src/text/rules.ts` and `web/src/form/text.ts` (switch on command kind / field key `"effort"`, not on `Effort`), `web/src/form/state.ts` (`Effort | ""` = `string`), `web/src/form/SidePanels.tsx` (`EFFORTS: Effort[]` of literals, `e as Effort | ""`), unit tests and e2e fixtures (string literals). Biome lint has no type rules. `Select` shows a value missing from its options by its raw text (`labelOf`), so an item with `xhigh` displays `xhigh`, and saving other fields sends no `edit-effort`.
- Smallest compile-only web change, **beyond the Q6 grant: needs the foreman's approval** (task 20 held until then):
  - **W1** `web/src/text/labels.ts`: `effortLabel(e)` body becomes `return e;` (label = raw value; today's labels already equal the raw values, so no text changes). Bytes go down; no import added.
  - **W2** `web/src/text/labels.test.ts`: the `Covers<Effort, …>` line becomes `true satisfies (string extends Effort ? true : false);` (pins the open set), plus `expect(effortLabel("xhigh")).toBe("xhigh")`; the `efforts` list stays for the non-empty test.
  - Not built: the `SidePanels.tsx` effort picker keeps offering `low`, `medium`, `high` until W4 drives it from `ModelEntryView.efforts` (web seam).

### Compatibility verdict: additive, PROTOCOL stays 2
- Old data under new code: loads, round-trips byte-identical, replays idempotency keys (table above).
- Same-version CLI, daemon and embedded web: compatible (the web ships inside the daemon).
- Forward skew only, same class as this spec's new `Op` members (accepted in "Wire changes"): an old CLI decoding an item or history line that holds a new value (`xhigh`) fails decode; an old `pernix` on another machine reading a committed item file with a new value reports that item unreadable; a new CLI sending `xhigh` to an old daemon gets `BadRequest`. No existing value changes meaning. The `PROTOCOL` check does not catch it; the release bootstrap upgrades CLI and daemon together.

### D21 Effort validation and argv (R12.11-R12.13)
- Catalog: the reader (10.1) keeps effort `value` strings; the engine build (10.3) parses them with `Effort::parse` and drops the rest with a daemon log line `catalog <agent>/<model>: <n> effort values dropped`. `ModelEntry.efforts: Box<[Effort]>`, Orca order, empty = none listed.
- `Matrix::check` effort arm: `source == Orca`, model listed, effort set and not in `efforts` -> `ModelMissing` (create, edit, start). Any other source: the effort never fails. Model checks unchanged (C1 rev 3).
- Start plan: `pass_effort = worker_model.is_some() && efforts.contains(item effort)`. With `source == Orca` an unlisted effort never reaches the plan (refused at check). Effort set but not passed: plan `effort_note` = `not in the last Orca list for <model>` or `<agent> offers no model/effort choice`; the CLI prints `effort <e> not passed: <note>` and continues.
- CLI fix on a `ModelSet` refusal caused by the effort (model listed, effort not): reads `GET /api/agents`, prints `efforts Orca lists for <model>: <v1> <v2> …` (or `none`) and `fix: pernix item edit <id> --effort <v1>` (or `--effort none`), exit 10.

### D22 Matrix mode and why; MT-MATRIX-1 (R12.9, R12.14)
- 10.1 keeps, per agent without a catalog this round, the cause `CatalogMiss`: `Refused { code, message }` (`ErrorKind::Remote`: Orca answered the RPC with an error, incl. an older host refusing the capability-gated `savedOnly`), `Shape` (`Shape` or `Protocol`), `Incomplete` (`complete: false`, `listingInProgress: true` or `origin: "unknown"`: nothing saved yet; R-3c), `Unreachable` (connect, timeout, discovery). Message token-scrubbed and capped by the reader's existing rules.
- Reason (`AgentMatrixView.reason`, `MatrixStatusView.reason`; `null` for `orca`), parts joined with `; `:

  | mode | reason |
  |---|---|
  | `orca` | none |
  | `agents-only` | per agent: `catalog refused by Orca for <agent>: <code> <message>`, `catalog shape unknown for <agent>`, `catalog incomplete for <agent>`, `catalog unreachable for <agent>` |
  | `stale` | `orca unreachable since <UTC time>; last list read <UTC time>`, or `last-good list from <UTC time>, no Orca read yet` |
  | `unavailable` | `nothing read from Orca and no last-good list`, or `last-good list malformed, renamed <file name>` |
- `pernix system` plain: new line `agents  <mode>  read <age> ago[  <reason>]`; `--json`: `agents: { source, readAt, reason }`. `pernix agents` plain: header `source: <mode> (read <age> ago): <reason>` when not `orca`.
- **MT-MATRIX-1** (human only; Orca open; the daemon of this build running; from the foreman's Orca terminal):
  1. `orca agent installed --json`: expect `"ok": true` and `result.agents` listing `claude` (agent list readable).
  2. `pernix system`: wait until the `orca` line says `connected`, then read the `agents` line.
  3. `pernix agents --json`.
  - **RPC reachable:** `"source": "orca"` and `"reason": null`; the `claude` entry has non-empty `models` whose ids and `efforts` match Orca Settings (e.g. `xhigh`, `max` where Orca lists them); `pernix system` shows `agents  orca  read <age> ago`.
  - **Refused:** `"source": "agents-only"` and `reason` contains `catalog refused by Orca for claude:` followed by Orca's error code and message; `pernix agents` prints `claude  agent only, no model/effort choice`. Send the reason to the foreman: FD3 O2 (cache-file read) is the next question.
  - **Refused, `savedOnly` named in the code or message:** this Orca does not support the saved-only read; Pernix never falls back to the listing form. Send the reason to the foreman (Orca upgrade or FD3 O2).
  - **Incomplete (`catalog incomplete for <agent>`):** Orca has no saved catalog yet (`origin: "unknown"`) or is listing (`listingInProgress: true`). Pernix never starts a listing: rerun step 3 after 5 min (T2b); still incomplete -> send the `pernix agents --json` output to the foreman.
  - **Zero agents:** `pernix agents --json` with `"agents": []` and `readAt` set while step 1 lists agents -> send both outputs to the foreman (reachable Orca, nothing enabled or a shape change).
  - **Other:** `catalog shape unknown` -> send the `pernix agents --json` output to the foreman (Orca's answer changed); `stale` or `unavailable` -> the daemon cannot reach Orca: check the `orca` line of `pernix system` first.
- Closeout (task 17) says plainly: "Until the human runs MT-MATRIX-1, the model list may be in agent-only fallback on real Orca (`pernix system` line `agents  agents-only …`): items then start with `--agent` only, with no model or effort choice."

### Existing tests whose meaning changes (R-3b; updated, never deleted)
- `crates/pernix-model/tests/ts.rs::generated_types_additive` (string-literal union may widen to `string`): task 20.
- `web/src/text/labels.test.ts` `Covers<Effort, …>` (W2): task 20.
- `crates/pernix-store/src/text.rs` unit round trip over the `EFFORT` names table (table gone: loop over `low medium high xhigh`): task 20.
- `crates/pernix-cli/src/cli.rs` unit `or_none::<Effort>` (+ `xhigh` parses, `X-High` refused): task 20.
- `crates/pernix-store/tests/roundtrip.rs` `effort()` generator, `crates/pernix-rules/tests/props.rs` effort column (+ one `Other` value): task 20.
- `crates/pernix-rules/tests/matrix.rs::matrix_entries_are_valid_names` (`matches!(e, Low | Medium | High)` -> `Effort::parse(e.as_str()) == Some(e)`), `::effort_outside_agent_refused` (per model, `source: orca`): task 10.2.
- `crates/pernix-orca/tests/catalog.rs::model_catalog_strict_shape` and catalog fixtures (`xhigh`, `max`, `ultra` kept, not dropped): task 10.1.

### Risks (rev 3.1)
- **RK9** An Orca effort value outside `[a-z0-9-]{1,16}` is dropped (logged), so it is not offered. The values seen so far (`low`, `medium`, `high`, `xhigh`, `max`, `ultra`) fit.
- **RK10** Forward skew of new effort values to old binaries (verdict above); accepted like new `Op` members.

## Revision 3.2 (ruling R-3c, foreman msg_015930ef7f4a, msg_b96dc66cb4ac; record-only, no gate)

Source: read-only probe of Orca 1.4.278 (claude-marketplace `.orca-spec-foreman/pernix/research/orca-1.4.278-breaking-probe.md`). Shapes come from that report only; no agent verifies them against live Orca. main is unaffected. No requirement text changed; rev 3.1 text changed only where it stated a wrong Orca fact (listed below).

| Probe | Fact | Absorbed by | Design text |
|---|---|---|---|
| F2 | worker-start concise states `ready`, `starting`, `outcome_unknown` + `turnStart: "unobserved"`; `dispatched` is not an Orca state; failure `{ok:false, result:{state, failedStage, lastError, residualResources, nextCommands}}` | task 21 (fixtures) | D3, Fixtures |
| F3 | `failure()` must read `result.failedStage` / `lastError` / `residualResources` | task 21 | D3 |
| F4 | `--json` without `--full`; `starting`, `outcome_unknown` recorded as started with a warning, never auto-retried | task 21 | D2, D3 |
| F5 | socket `preflight.installedAgents` = bare id strings + `settings{disabledTuiAgents, defaultTuiAgent}` | 10.1 (done, 7b2b527) | FD2, C13 |
| F6 | `agentSession.modelCatalog` without `savedOnly` starts a listing per poll; `origin: "unknown"` / `listingInProgress` when nothing saved | 10.1 (done, 7b2b527) | FD3, C13, D22 (MT-MATRIX-1) |
| d | `--repo` must be the registered repo root | task 21 (test only: `StartPlan.repo_path` = `Slot.path` from Orca `repo.list` via `roots.rs`, already the root) | D2 |
| msg_b96dc66cb4ac | `outcome_unknown` recorded as started puts the attention flag on the item, with a test | task 21 | D3a |

Rev 3.1 text changed (facts only): FD3 "params `{"agent":"<id>"}` only (… `savedOnly` … never sent)" -> saved-only form; C13 socket agents shape, catalog params and miss causes; D22 `Refused` / `Incomplete` causes and MT-MATRIX-1 cases. Task 10.1's block (done) is not edited; its deviations are in the requirement-to-test table ("Rev 3.2 additions").

Chain on shared files: 15 -> 21 -> 12 -> 13 -> 20 -> 10.2 -> 10.3 -> 18 -> 19 -> 17; 6 (done) -> 10.1 (done) -> 10.3.

### Existing tests whose meaning changes (R-3c; updated, never deleted; task 21)
- `crates/pernix-cli/src/orca_write.rs` unit `extra_fields_tolerated_and_other_state_kept` (asserted `state == "dispatched"` over `turn-unobserved.json`): now `outcome_unknown`.
- `crates/pernix-cli/src/orca_write.rs` unit `failure_fields_reported` (over `failed.json`) and `crates/pernix-cli/tests/item_start.rs::worker_start_failure_records_nothing` (asserted the top-level `error` message `agent exited before its first turn`): now the `result.failedStage` / `lastError` line and the residual terminal.

### Risks (rev 3.2)
- **RK11** Older Orca without `savedOnly` gives no catalog (agent only, R12.7) until upgraded; visible as `catalog refused by Orca for <agent>: …` (D22).
- **RK12** The `outcome_unknown` mark lives in daemon memory; after a daemon restart the attention flag comes only from the 5-min no-heartbeat grace.
- **RK13** `lastError` type not shown in the probe: printed as a string, else compact JSON.


## Code Reuse Analysis

### Existing Components to Leverage
- **`CommandKind::Start` / `check_start` / `commit_start`** (`pernix-rules/src/transition.rs`): record phase builds a `Start` from the receipt; preconditions, capacity, duplicate dispatch, `AssignmentOpen` unchanged.
- **`table.rs` `evaluate` + T4/T5 rows**: start check (dry run) and request check evaluate the same row; `P::AgentSet` / `P::ModelSet` gain the matrix test.
- **`flags.rs`** liveness / dispatch / heartbeat arms (R13.5, `HEARTBEAT_GRACE`): already raise `waiting: human` and `attention` once `Observations` are filled.
- **`orca.rs` `Published` + `TermIndex`** (`verify.rs`): liveness index rebuilt with the same change gate (`TERMINALS | RUNS | WORKERS`, + `AGENTS`).
- **`Core::watch_orca`** call site (`pernix-api/src/watch.rs:256`): `Core::observe_orca` called beside it.
- **`verify_claim` / `TermIndex::is_foreman`**: caller role for `may_spawn`; caller terminal row for placement.
- **`pernix-orca/src/cli.rs` `resolve` / `scan_path`**: made public as `pernix_orca::resolve_cli(path, home)` (pure, no spawn) for the CLI writer's normal-build resolution.
- **`pernix-cli/src/spawn.rs`** (the CLI's only `std::process` user, AM3): drain threads and deadline kill reused by a new `run_inherit` (no `env_clear`).
- **`fake-orca`** (`pernix-orca/src/bin/fake-orca.rs`) + `support::fake_orca`: extended (D9), not replaced.
- **`pernix-cli` harness** (`tests/common`): cleared env, `PATH` = fakes only, scratch HOME.
- **`tests/fixtures/orca/` + `pernix-orca/tests/fixtures.rs`**: scans every file under the dir with the recorder's `leaks` rules; new fixtures covered for free.
- **CLI line renderer** (`pernix-cli/src/line.rs`): changes-requested `| read:` suffix pattern reused as `| run:`.
- **Exit table** (`pernix-cli/src/exit.rs`), `Local` codes.
- **Store `state.json` LWW unit** (`item_io.rs`, `lines.rs` `write_state`): one new optional key.

### Integration Points
- **API**: two routes (`GET /api/agents`, `POST /api/items/{id}/start`); command route gains 3 command kinds.
- **Engine**: `Entry` gets observations; `derive()` unchanged signature; view builders add optional fields.
- **Store**: `state.json` key `startRequest`; history ops `start-requested`, `start-request-cancelled`.
- **Orca**: one write verb, in `pernix-cli` only; `pernixd`'s dependency graph cannot reach it (R-W).

## Architecture

```mermaid
graph TD
  subgraph CLI process [pernix CLI, caller's process]
    CMD[item start flow<br/>pernix-cli/src/start.rs] --> W[pernix-cli/src/orca_write.rs<br/>worker_start]
    W -->|spawn, caller env| ORCA[(orca CLI)]
  end
  subgraph pernixd [pernixd: never spawns worker-start]
    R1[GET /api/agents] --> M[pernix-rules::matrix]
    R2[POST /api/items/id/start<br/>On::Cli: check, record, abort] --> CORE[Core + start leases]
    R3[POST /api/items/id/commands<br/>request-start, cancel, restart] --> CORE
    CORE --> RULES[pernix-rules<br/>start.rs, restart.rs, matrix.rs]
    RD[orca reader thread] --> PUB[Published + LiveIndex]
    PUB --> OBS[Core::observe_orca<br/>liveness.rs]
    OBS --> CORE
  end
  CMD -->|1 check: take lease| R2
  CMD -->|3 record receipt or abort: release lease| R2
  UI[web UI W4] --> R3
  CORE --> WATCH[watch lines<br/>start-requested, attention]
```

Start flow:

```mermaid
sequenceDiagram
  participant F as foreman (CLI)
  participant D as pernixd
  participant O as orca CLI
  F->>D: POST /api/items/{id}/start {key, phase: check}
  D->>D: rules check + take lease (180 s)
  D-->>F: StartPlan (lease, argv inputs, prompt) or refusal (lease held / rules: exit 10, no spawn)
  F->>F: write prompt file 0600
  F->>O: orchestration worker-start ... --spec-file f --json (timeout 150 s)
  O-->>F: receipt {ok, result{dispatchId, taskId, state, terminal}}
  F->>F: delete prompt file; strict shape check
  alt spawn failed, timeout, bad receipt
    F->>D: {phase: abort, lease, reason} -> lease released; exit 20
  end
  F->>D: POST /api/items/{id}/start {key=start-<ctx>, phase: record, lease, receipt}
  D->>D: read-now, resolve worktree, Start (or Restart) command
  D-->>F: Applied, lease released (exit 0) | refusal after state change / unreachable -> exit 21 + record command
```

### Modular Design Principles
- One concern per new file: `matrix.rs`, `start.rs`, `restart.rs` (rules); `liveness.rs`, `prompt.rs`, `lease.rs` (engine); `start.rs` (api route); `start.rs`, `orca_write.rs` (cli).
- Provisional decisions confined to the units above.

## Components and Interfaces

### C1 Matrix — `pernix-rules/src/matrix.rs` (new)
- **Purpose:** R1, R2 data and checks.
- **Interfaces:**
  ```rust
  pub struct ModelEntry { pub name: &'static str, pub worker_start: Option<&'static str>,
                         pub recommended: bool }      // D13, display only
  pub struct AgentEntry {
      pub name: &'static str,
      pub models: &'static [ModelEntry],
      pub efforts: &'static [Effort],   // empty = item effort must be None
      pub pass_effort: bool,            // `--effort` passed (Orca: requires `--model`)
  }
  pub const MATRIX: &[AgentEntry];      // PROVISIONAL Q1 (D1)
  pub fn agent(name: &str) -> Option<&'static AgentEntry>;
  pub fn check(agent: Option<&str>, model: Option<&str>, effort: Option<Effort>) -> Result<(), PreFailure>;
  ```
- **Wiring:** `table.rs` `P::AgentSet` passes iff agent set and in `MATRIX` (no stage gate, Q2 R-2); `P::ModelSet` passes iff model set and listed for the agent and effort allowed. `transition.rs` create (T1 has no `AgentSet` pre: values that are set are still checked). `fields.rs` `EditAgentModel` / `EditEffort`: when the new value fails, refuse `RuleError::Preconditions` with `row` = the item type's start row (T4 Spec, T5 One-Off), `checked = {AgentSet, ModelSet}`, `failed` = the failing one, `primary` = `PreFailure::AgentMissing` / `ModelMissing` (existing members, Q6).
- **Reuses:** `Effort`, `PreFailure`. No rule reads `recommended`.

### C2 Start rules — `pernix-rules/src/start.rs` (new)
- **Purpose:** R3 request/cancel; start check (dry run); spawn-caller check.
- **Interfaces:**
  ```rust
  pub const REQUEST_BY: RoleSet = RoleSet::of(Role::H);                  // PROVISIONAL Q5a
  pub const CANCEL_BY: RoleSet = RoleSet::of(Role::H).with(Role::FM);    // PROVISIONAL Q5b
  pub fn may_spawn(roles: RoleSet) -> bool { roles.contains(Role::FM) } // PROVISIONAL Q4
  pub fn check_ready(item, by, ctx, restart: bool) -> Result<StartTarget, RuleError>; // Start minus receipt checks
  pub fn check_request(item, by, ctx) -> Result<RequestPlan, RuleError>;
  pub fn commit_request(item, plan, st);
  pub fn check_cancel(item, by, reason) -> Result<(), RuleError>;
  pub fn commit_cancel(item, reason, st);
  ```
- **Rules:** request: actor in `REQUEST_BY` else `ActorNotAllowed { action: Start }`; Planned + T4/T5 `evaluate` with `assignee = Some(Agent)` and capacity ignored (R3.1, R3.3); or, Q7 b1, Specifying / In Progress with an open assignment = restart request. Refused (R3.2): request already pending or open assignment on a non-restart request -> `AssignmentOpen` (existing; text "Already assigned or requested"); failing precondition -> `Preconditions` from the T4/T5 `evaluate`; wrong status -> `InvalidTransition` (existing). Cancel: actor in `CANCEL_BY`; none pending -> `RuleError::NothingHeld` (existing). Any status change clears a pending request (R3.5, R3.6): one line in `commit_move`, `commit_start`, `commit_restart`.
- **Dependencies:** C1, `table.rs`.

### C3 Restart — `pernix-rules/src/restart.rs` (new) — Q7 b1 (ruled R-2)
- `CommandKind::Restart(RestartArgs { cause: Box<str>, start: AssignmentStart })`. Actors H, FM (`Action::Start`). Status Specifying or In Progress, open assignment required (`NoOpenAssignment` else), `check_reason(cause)`, duplicate dispatch check, matrix check. Commit: end open record `Failed` with cause (`Op::AssignmentEnded`), push new record (`Op::AssignmentStarted`), status unchanged, request cleared. No new `Op`.

### C4 Flags — `pernix-rules/src/flags.rs` (edit)
- `fn start_request_flag(item) -> Option<(FlagKind, FlagReason, Millis)>` returns `(WaitingForeman, StartRequested, req.at)` — PROVISIONAL Q5c. Called from `flags()`.

### C5 Liveness — `pernix-engine/src/liveness.rs` (new)
- **Purpose:** R6, R7.1, Q7 a2.
- **Interfaces:**
  ```rust
  pub struct LiveTracker { rows: HashMap<DispatchId, Track> }   // engine memory only
  struct Track { pane: Option<Box<str>>, pty: Option<Box<str>>, state: LiveState, since: Millis,
                 heartbeat: Option<Millis>, dispatch: Option<(DispatchHealth, Millis)>, raised: u8 }
  impl LiveTracker {
      pub fn update(&mut self, p: &Published, open: &[(ItemId, DispatchId, &Handle)], now: Millis) -> Changed;
      pub fn obs(&self, d: &DispatchId) -> Observations;            // liveness, dispatch, last_heartbeat
      pub fn view(&self, d: &DispatchId, now: Millis) -> Option<LivenessView>;
      pub fn attention_events(&mut self, changed: &Changed) -> impl Iterator<Item = (ItemId, FlagReason, DispatchId)>; // Q7 a2 (R-2)
  }
  ```
- **Join (R6.1):** dispatch id -> `Worker` row; terminal by `worker.terminal_handle`, else remembered pane key / pty id (four-identity resolver order: pane key, pty id, handle), else record actor handle via `TermIndex::row`; terminal `pane_key` -> `Agent` row (`worktree.ps`). Pane key / pty id remembered on first resolve (in memory; restart falls back to handle).
- **Mapping (R6.2, R6.5), D5 table below.**
- **Cost (R6.8, R6.9):** `Core::observe_orca(p)` runs only when the publish changed `TERMINALS | WORKERS | AGENTS`; iterates open assignments (index `open: Vec<(ItemId, DispatchId, Handle)>` kept by `Core` on load/commit); recomputes `Derived` only for items whose `obs` changed. Unchanged tick: not called, zero allocation.
- **No writes (R6.6):** updates `Entry.obs` and `Derived` only; no store call, no history, no commit.

### C6 Prompt — `pernix-engine/src/prompt.rs` (new, Q9; P12 replaces)
```text
You are the assignee of Pernix item {id} ({type}): {title}
Read it:   pernix item show {id}
Watch it:  pernix watch
Prefix every pernix call with: PERNIX_AGENT={agent} PERNIX_MODEL={model}
Do the work the description asks. Record progress through pernix commands, never by editing .pernix/.
```
`pub fn start_prompt(item: &Item) -> String`. Title is item data: written as-is into a file, never into argv.

### C7 Identity fill — `pernix-engine/src/core.rs` + `pernix-api/src/auth.rs` (Q10)
- `Core::assignee_identity(handle: &str) -> Option<(AgentName, ModelName)>` from `open` index (C5). After `verify_claim`, the api `Who` uses it when it returns `Some` (record authoritative), else `X-Pernix-Agent`, else today's `unknown`.

### C8 Routes — `pernix-api/src/routes.rs` + `pernix-api/src/start.rs` (new)
- `GET /api/agents` (`On::Both`) -> `AgentMatrixView` (built once, `Arc<[u8]>` cached JSON).
- `POST /api/items/{id}/start` (`On::Cli`) body `StartFlowRequest { key, capacityOverride?, restartCause?, phase }`:
  - `phase: check`: `may_spawn(roles)` (PROVISIONAL Q4) else `ActorNotAllowed { action: Start }`; caller verified terminal required (`NotVerified` else); `check_ready`; then `Core::lease_take(id, holder = caller handle)` (D12): lease held and not expired -> `RuleError::AssignmentOpen`. Returns `StartPlan` (lease token, D2 inputs, prompt). No item mutation, no idempotency record.
  - `phase: abort { lease, reason }`: CLI failure report (R5.7). `Core::lease_release(id, token or holder)`; unknown or expired lease = no-op. Returns `204`. `reason` (`orca-missing | failed | timeout | bad-receipt | prompt-file`) goes to the daemon log only.
  - `phase: record { lease?, receipt }`: Sets `read_now` + unpark, waits up to 3 s (50 ms steps) for the dispatch's worker row or the receipt terminal in `Published`; worktree path from `Worktree.path` by id, else the part after `::` of the worktree id; unresolved -> `ApiError` `Unavailable` (existing kind). Builds `Start` (or `Restart` when `restartCause` set) with `actor = { handle: receipt.terminal, agent: item.agent, model: item.model, foreman: false }`, key from request, runs `Core::command_leased(id, cmd, actor, lease)`: passes the lease gate when the token matches, or the caller is the lease holder (retry command after exit 21 carries no token), or no live lease exists (expired, or dropped by a daemon restart, R5.10). Lease released after the command, commit or refusal (R5.6). Another holder's live lease -> `AssignmentOpen` -> CLI exit 21. Returns `Applied`.
- Command route: `request-start`, `cancel-start-request` channels UI + CLI; `restart` CLI only (`channels.rs` rows).

### C9 Orca writer — `pernix-cli/src/orca_write.rs` (new; ruling R-W)
- **Purpose:** R4.4-R4.5, R5.1-R5.2, R8.1. Lives in `pernix-cli`; no workspace crate depends on `pernix-cli` through normal dependencies (`pernix-daemon` has it as a dev-dependency only, for svc tests), so `pernixd` cannot contain it.
- **Interfaces:**
  ```rust
  pub struct WorkerStart<'a> { pub agent: &'a str, pub model: Option<&'a str>, pub effort: Option<&'a str>,
      pub from: &'a str, pub repo_path: &'a str, pub placement: Placement, pub base_branch: Option<&'a str>,
      pub name: &'a str, pub task_title: &'a str, pub spec_file: &'a Path }
  pub struct Receipt { pub dispatch: DispatchId, pub task: TaskId, pub state: Box<str>, pub terminal: Handle }
  pub enum StartError { NotFound, Spawn(io::Error), Timeout, Failed { code: Option<i32>, error: Box<str> /* token-scrubbed JSON */ }, BadReceipt(Box<str>) }
  pub fn worker_start(exe: &Path, args: &WorkerStart, timeout: Duration) -> Result<Receipt, StartError>;
  ```
- Spawn through `spawn::run_inherit(exe, args, timeout)`: **no `env_clear`** (inherits caller env, R4.5), stdin null, stdout (cap 16 MiB, as `pernix_orca::cli::MAX_STDOUT`) and stderr drained on threads, killed at deadline.
- Receipt parsed with `serde_json` (already a `pernix-cli` dependency) into a private struct with `#[serde(deny_unknown_fields)]` off (extra fields tolerated); ids parsed with the model parsers (D3).
- Normal-build resolution: `pernix_orca::resolve_cli(PATH, HOME)` (the reader's `resolve`, now public, pure).

### C10 CLI start flow — `pernix-cli/src/start.rs` (new) + `cli.rs` / `build.rs` (edit)
- `pernix item start <id>` (no receipt flags, no `--human`): check (takes lease) -> spawn -> record, or abort on any failure after the check (sequence above). Lease token kept in memory only. `--capacity-override <reason>` kept. `--restart --cause <text>` (Q7 b1, Q12, ruled R-2).
- Receipt flags all given (`--dispatch --task --worktree --handle --agent --model`): record only via command route (today). `--dispatch --task --handle` without `--worktree`: record via start route record phase, no lease token (D8 retry form; accepted as lease holder or when no live lease exists).
- Orca exe (D7): build with feature `fake` -> `PERNIX_TEST_ORCA` only; else `pernix_orca::resolve_cli(PATH, HOME)`. Orca not found after the check -> abort (`orca-missing`), exit 5.
- Check refused `AssignmentOpen`: CLI reads `GET /api/items/{id}`; no open assignment -> prints "Start already in progress for <id> (another `pernix item start` holds it; retry after it finishes or in 3 min)", else "<id> is already assigned". Exit 10 either way.
- `--from` = `ORCA_TERMINAL_HANDLE` of the caller (same value the daemon verified).
- Prompt file: `temp_dir()/pernix-start-<16 hex>.md`, `create_new`, mode 0600 (unix `OpenOptionsExt`), deleted after the child exits (also on error paths).

### C11 CLI commands and lines — `pernix-cli/src/cli.rs`, `out.rs`, `line.rs` (edit) — names ruled (Q12 O1, R-2)
- `pernix agents [--json]` -> `GET /api/agents`; plain: `claude  models: opus-5.5 sonnet-5.5 …  efforts: low medium high  recommended for orchestration: opus-5.5 fable-5.2` (last segment only when the agent has a recommended model).
- `pernix item request-start <id>`; `pernix item cancel-start <id> [--reason <text>]`.
- Watch line suffix for `start-requested`: ` | run: pernix item start <id>` (restart: ` --restart --cause "<text>"`).

### C12 Tripwires
- `pernix-daemon/tests/nospawn.rs`, two new tests (ruling R-W):
  - `daemon_dependency_graph_excludes_writer` (R8.1): starts at `pernix-daemon`, `pernix-api`, `pernix-engine`; reads each `crates/<name>/Cargo.toml`, collects `pernix-*` keys under `[dependencies]`, `[build-dependencies]` and `[target.'…'.dependencies]` (not `[dev-dependencies]`: dev deps never link into `pernixd`); walks breadth-first; fails if `pernix-cli` is reached. Line-based section parse (manifests use one `name = { path = … }` per line); no process, no `cargo metadata`, no new crate. Self-check asserts the walk reaches `pernix-orca`, `pernix-store`, `pernix-model` (proves the parser works).
  - `daemon_sources_never_name_worker_start` (R8.2): scans `src/` of every crate in that closure (incl. `pernix-orca`) for `worker-start`, `worker_start`, `orca_write`. `fake-orca` (in `pernix-orca/src/bin`) stays argv-generic (D9 keys on `--spec-file`, never on the verb), so it passes the scan.
- `pernix-cli/tests/orca_tripwire.rs`: `test_env_resolves_no_orca` (harness `PATH` dirs hold no `orca[.exe]`; test-built `pernix item start` without `PERNIX_TEST_ORCA` exits 5 "orca not found" and fake log stays empty — fake-feature builds never consult `PATH` or `/Applications/Orca.app`, which exists on dev Macs); `orca_source_needs_fake_feature` (pure fn `orca_source(fake: bool, env)` both branches; renames R10.1's `injection_ignored_without_test_feature`).

## Data Models

```rust
// pernix-model/src/item.rs
pub struct Item { /* … */ pub start_request: Option<StartRequest> }
pub struct StartRequest { pub by: ActorRef, pub at: Millis, pub restart: bool } // restart: Q7 b1

// pernix-model/src/command.rs
CommandKind::RequestStart
CommandKind::CancelStartRequest { reason: Option<Box<str>> }
CommandKind::Restart(RestartArgs)                       // Q7 b1
pub struct RestartArgs { pub cause: Box<str>, pub start: AssignmentStart }

// pernix-model/src/history.rs
Op::StartRequested { agent: AgentName, model: ModelName, restart: bool }
Op::StartRequestCancelled { reason: Option<Box<str>> }

// pernix-model/src/flag.rs
FlagReason::StartRequested                              // PROVISIONAL Q5c

// pernix-model/src/wire.rs
pub enum LiveState { Working, Idle, Blocked, Gone, Unknown }
pub struct LivenessView { state: LiveState, since: Millis, heartbeat: Option<Millis>, observed_age_ms: Option<u64> }
pub struct StartRequestView<'a> { by: ActorView<'a>, at: Millis, restart: bool }
pub struct AgentMatrixView<'a> { agents: Vec<AgentEntryView<'a>> }
pub struct AgentEntryView<'a> { name: &'a str, models: Vec<ModelEntryView<'a>>, efforts: Vec<Effort>, pass_effort: bool }   // stages dropped (R-2)
pub struct ModelEntryView<'a> { name: &'a str, worker_start: Option<&'a str>, recommended: bool }                       // D13
// CLI-only route types (no ts export):
pub struct StartFlowRequest { key: IdemKey, capacity_override: Option<Box<str>>, restart_cause: Option<Box<str>>, phase: StartPhase }
pub enum StartPhase { Check, Record { lease: Option<Box<str>>, receipt: StartReceipt }, Abort { lease: Box<str>, reason: StartAbort } }  // serde tag "phase"
pub enum StartAbort { OrcaMissing, Failed, Timeout, BadReceipt, PromptFile }
pub struct StartReceipt { dispatch: DispatchId, task: TaskId, terminal: Handle, state: Box<str> }
pub struct StartPlan { item: ItemId, lease: Box<str>, agent: Box<str>, model: Box<str>, worker_model: Option<Box<str>>, effort: Option<Effort>,
    pass_effort: bool, repo_path: Box<str>, placement: Placement, base_branch: Option<Box<str>>, name: Box<str>,
    task_title: Box<str>, prompt: Box<str>, restart: bool }
pub enum Placement { NewChild, NewTopLevel }
```

Store: `state.json` key `startRequest: {"by":…, "at":…, "restart":…}`; absent = none; written only when set; no backfill (R9.4). History lines `start-requested`, `start-request-cancelled`.

## Decisions

- **D1 Matrix content — superseded by R-3 (matrix read from Orca, C1 rev 3, C13, C14). Kept for history; no task builds this table.**

  | agent | models (display -> `--model`) | recommended | efforts | pass effort |
  |---|---|---|---|---|
  | claude | opus-5.5 -> claude-opus-5-5; sonnet-5.5 -> claude-sonnet-5-5; haiku-5.5 -> claude-haiku-5-5; fable-5.2 -> claude-fable-5-2 | opus-5.5, fable-5.2 | low medium high | yes |
  | codex | gpt-5.6-sol, gpt-5.6-terra, gpt-5.6-luna, gpt-5.5 (same value) | none | low medium high | yes |
  | opencode | default (no `--model`: Orca needs an existing worktree) | none | none | no |
  | antigravity | default (no `--model`) | none | none | no |

  Invariant test: `pass_effort` implies every model has `worker_start` (`--effort requires --model`).
- **D2 `worker-start` argv** (Orca 1.4.267 help):
  `orca orchestration worker-start --spec-file <f> --agent <a> [--model <m>] [--effort <e>] --worktree <new-child|new-top-level> [--base-branch <b>] --repo path:<repo root> --name <id>-<n> --task-title "<id> <title>" --from <caller handle> --timeout-ms 120000 --json`.
  - `--model` only when `worker_model` is `Some`; `--effort` only when `pass_effort` and the item has an effort (and `--model` present).
  - Placement: caller terminal's worktree repo id == item slot's Orca repo id -> `new-child` + `--base-branch <branch of that repo's main worktree, refs/heads/ stripped>`; base branch unknown or other repo -> `new-top-level` (no `--base-branch`).
  - `--name <item id>-<attempt n>` (n = records + 1): unique per attempt, readable in Orca.
  - Concise `--json`, never `--full` (R-3c, probe F4, Orca 1.4.278): with `--full` every non-`ready` state exits 1 (a still-starting worker would read as failed and invite a duplicate start) and the raw result has no top-level `terminal` (the concise view derives it from `effects`). Pinned by task 21 `argv_json_without_full`.
  - `--repo path:<repo root>` = the registered Orca repo root: `Slot.path` from `repo.list` (`roots.rs`, `<data>/repos`), never a worktree path (`orca repo show --repo path:<worktree path>` answers `repo_not_found`; probe d). Pinned by task 21 `repo_is_registered_root_from_worktree`.
- **D3 Receipt shape check.** Exit 0 and top-level `ok: true` and `result` object with string `dispatchId` (parses `DispatchId`, `ctx_` prefix), `taskId` (`TaskId`, `task_`), `state` (any string), `terminal` (`Handle`, `term_`); unknown fields ignored. `state == "ready"`: success. Other `state`: still recorded (the dispatch exists), plus warning line "worker started, first turn not seen yet". Non-zero exit or `ok: false`: failure; print `error`, `stage` / `failedStage`, `effects`, `residualResources` when present.
  - Orca 1.4.278 facts (R-3c, probe F2-F4; supersedes the `dispatched` example): concise success states are `ready` (exit 0), `starting` (exit 0) and `outcome_unknown` with `result.turnStart: "unobserved"` (exit 0); every other state is `ok: false`, exit 1. `starting` and `outcome_unknown` are recorded as started with the warning line and never retried automatically; `outcome_unknown` adds a second line `worker start outcome unknown: the worker may not exist; check orca orchestration worker-list before starting again` and the record puts the attention flag on the item (D3a). Concise failure: `{"ok":false,"result":{"state","failedStage","lastError","residualResources":["terminal term_…"],"nextCommands"}}` (no top-level `error`/`effects`): `failure()` reads `result.failedStage`, `result.lastError` (string; object printed as compact JSON) and `result.residualResources` as well as the top-level keys, and prints `worker-start failed at <failedStage>: <lastError>` plus `residual: <each entry>` (names the residual terminal) instead of raw JSON; raw output only when none of the keys is present.
- **D3a `outcome_unknown` attention (R-3c, msg_b96dc66cb4ac).** The record phase passes `receipt.state` to `Core::start_record`; `outcome_unknown` marks the dispatch in `LiveTracker` (engine memory, like all liveness; nothing stored). For a marked dispatch `LiveTracker::no_heartbeat` raises `Attention` / `NoHeartbeat` at the record time instead of after the 5-min grace, and clears by the existing rule (first heartbeat at or after the start). No new `FlagReason`, no wire or web change. A daemon restart drops the mark; the normal grace rule then still raises it 5 min after the start. `starting` and `ready` are not marked.
- **D4 Timeout.** `--timeout-ms 120000` to Orca; CLI hard kill at **150 s** (Orca's own wait + 30 s). Kill = exit 20 with "worker-start timed out; it may have started: check `orca orchestration worker-list`".
- **D5 Liveness mapping** (Orca strings stay strings; unknown string = no observation):

  | Input | Result |
  |---|---|
  | `Agent.blocked == Some(true)` | `blocked` -> `Liveness::BlockedOnInput` |
  | no terminal resolved on a fresh terminals read (section path not stale, Orca not `Unavailable`) AND worker row absent or `terminalState` ∉ {`active`} | `gone` -> `Liveness::TerminalGone` |
  | heartbeat = max(`Terminal.last_output_at`, `Worker.observed_at`) within 60 s, or `Agent.state == "working"` | `working` -> `Liveness::Working` |
  | alive otherwise | `idle` -> `Liveness::Working` (flags only distinguish blocked / gone) |
  | never read, Orca down at first observation, no terminal handle (chat worker) | `unknown` -> no liveness |
  | Orca `Unavailable` or section stale after a value | keep last value and `since` (R6.3) |
  | `Worker.dispatch_status` `failed` or `outcome` `failed` | `DispatchHealth::Failed` |
  | `dispatch_status` `abandoned` / `lost` | `DispatchHealth::Lost` |
  | other / worker row absent | no dispatch observation (finished workers are released by Orca) |

  `failed`, `abandoned`, `lost`, non-`active` terminal states come from the foreman log (WM §1.1), not fixtures (fixtures hold `dispatched`, `active`, `in_progress`); MT-START-2 checks them. `working` vs `idle` is computed at read time from `heartbeat` (R6.7).
- **D6 Prompt** per C6 (Q9).
- **D7 Test injection.** Env `PERNIX_TEST_ORCA=<abs path>` honoured only in a `pernix` built with `pernix-cli` feature `fake` (the existing test feature; the self dev-dependency turns it on for `cargo test`, `cargo xtask dist` builds without it). Fake builds never read `PATH` or app paths for `orca`.
- **D8 Exit codes** (new, `pernix-cli/src/exit.rs`): **20** `StartFailed` — worker-start failed, timed out or bad receipt; nothing recorded; lease released by abort. **21** `StartedNotRecorded` — only for a spawned worker whose record phase failed (daemon unreachable after retries, or refused after a state change since the check, or D10); board not updated; prints receipt and `pernix item start <id> --dispatch <ctx> --task <task> --handle <term>` (record phase retry; daemon resolves worktree, agent, model). Unchanged: refusal 10, unreachable 3, orca not found 5 (`Local::Local`), usage 2.
- **D9 fake-orca extension.** When argv holds `--spec-file <p>`: copy the file to `fake-orca.spec`, append `\tmode=<octal>` (unix) to the log line, and match rules with `<p>` replaced by `@SPEC`. New rule `exit-after-ms <n>` for the timeout test is not needed: existing `sleep-ms` covers it.
- **D10 Worktree resolution** in the record phase (C8): worker row by dispatch, else terminal row by handle; 3 s bound; unresolved -> lease released, exit 21 with `--worktree <path>` hint.
- **D11b Lease refusal = `RuleError::AssignmentOpen`** (existing; meaning widened to "an assignment is open or being opened"). No new `RuleError` member, web untouched. CLI text per C10. Rejected: `IdempotencyConflict` (different meaning), new variant (web `assertNever` arms beyond the Q6 grant).
- **D12 Start lease** (`pernix-engine/src/lease.rs`, owned by `Core`; ruling R-L).
  ```rust
  pub struct Lease { token: [u8; 8], holder: Handle, until: Millis }
  pub struct Leases { map: HashMap<ItemId, Lease> }   // in memory; empty after daemon start (R5.10)
  Core::lease_take(&mut self, id, holder: &Handle) -> Result<LeaseToken, CoreError>   // live lease -> Rule(AssignmentOpen)
  Core::lease_release(&mut self, id, by: LeaseRef)                                  // token or holder; no-op if absent/expired
  Core::command_leased(&mut self, id, cmd, actor, lease: Option<LeaseToken>, …)     // gate, run, release
  ```
  - Duration **180 s** = CLI kill bound 150 s (D4) + 30 s margin (3 s read-now wait, record retries). `Config.start_lease: Duration` (default 180 s) so engine tests use the fake clock.
  - Expiry lazy: checked against `cfg.clock.now()` on every take / gate / release; expired entries removed then. No timer, no work while idle.
  - Gate: `Core::command` refuses `Start` and `Restart` (commands route, record-only CLI form) with `AssignmentOpen` while another holder's lease is live; `request-start` and other commands are not gated.
  - Token: 8 random bytes (existing entropy source), hex in `StartPlan.lease`; never persisted, never in history.
  - Residual: a daemon restart between check and record drops the lease; a second caller may then start a second worker, and the later record is refused (exit 21). Needs a daemon restart inside a 180 s window; accepted (R5.10 "drops leases safely": no stuck item, no lost record).
- **D13 Orchestration recommendation marker (R-2, R1.8).** `ModelEntry.recommended: bool` -> `ModelEntryView.recommended: boolean` (always present). True for claude `opus-5.5` and `fable-5.2`, false elsewhere. Display only: no rule, check, default, preselect or start argv reads it; served by `GET /api/agents` and `pernix agents` (plain segment per C11, `--json` field).
  - Why per-model bool: the human named models (Opus, Fable), not agents, so it sits on the model entry; one bool needs no new type, enum or union member, so 0 new generated files. Rejected: per-model `roles: Vec<Role>` hint (new role enum = new generated file and union for a single value "orchestration"; no consumer for other roles); per-agent marker (would also mark sonnet and haiku).
  - Wire: `ModelEntryView` gains `recommended`; `AgentEntryView` loses `stages`. Both types are new in this spec (absent on main `445f39f`) and no hand-written `web/` file imports them, so both edits are additive vs main and `PROTOCOL` stays 2.
  - Generated TS: `web/src/api/ModelEntryView.ts` (adds `recommended: boolean`), `web/src/api/AgentEntryView.ts` (drops `stages`, drops the `Status` import). 0 new files, entry chunk unchanged (types only).
  - Q1 coupling (R-3): the marker keys on model families of the Orca-read list (D16), not on fixed ids.
- **D11 Commits of generated TS.** New exported files: `LiveState`, `LivenessView`, `StartRequestView`, `RestartArgs`, `AgentMatrixView`, `AgentEntryView`, `ModelEntryView` (7, + edited `Op`, `FlagReason`, `CommandKind`, `CmdTag`, `ItemView`, `AssignmentView`, `BoardEntry`). Start-route types are not exported (CLI-only). Two commits by task boundary (matrix 3; request/restart/liveness 4), each <= 8. Revision 2 (D13): edits only, 0 new files.

## Wire changes (all additive; PROTOCOL stays 2)

- New command kinds `request-start`, `cancel-start-request`, `restart` (+ `CmdTag` members). Not switched by web.
- New `Op` members `start-requested`, `start-request-cancelled`; new `FlagReason` member `start-requested`: switched by web, covered by granted arms (Q6).
- New optional fields: `ItemView.startRequest?`, `AssignmentView.liveness?` (open record only), `BoardEntry.liveness?: LiveState`.
- Revision 2 (D13): `AgentEntryView.stages` removed, `ModelEntryView.recommended` added; both types new vs main, so still additive.
- New types: listed in D11; start-route types not exported.
- New routes: `GET /api/agents`, `POST /api/items/{id}/start` (CLI listener; phases `check`, `record`, `abort`). Lease and failure report add only CLI-only, non-exported types (`StartPhase`, `StartAbort`, `StartPlan.lease`); nothing new in `web/src/api`.
- Refusals reuse `Preconditions`, `ActorNotAllowed { action: Start }`, `AssignmentOpen` (also the lease refusal, D11b), `NoOpenAssignment`, `NothingHeld`, `DuplicateDispatch`, `NotVerified`, `Unavailable`.
- Old CLI vs new daemon: an old CLI decoding a history line with a new `Op` fails like any version skew; the existing `PROTOCOL` check does not catch it, the release bootstrap upgrades both binaries together. Stated, accepted (same as api-gaps Q3).

### Compile-only web arms (Q6 grant; no other `web/` change)
- `web/src/text/history.ts`: `"start-requested" in op` -> `Start requested by {who} for {agent} · {model}` (restart: `Restart requested …`); `"start-request-cancelled" in op` -> `Start request cancelled` (+ `: {reason}`).
- `web/src/text/flags.ts` (both switches): `case "start-requested":` -> `Start requested`.
- `web/src/item/Header.tsx`: `case "start-requested":` arm beside existing reasons.
- Entry cap (standards: ~17 B left): arms add bytes, no import. Task measures the entry chunk; over 40 960 B -> stop and ask the coordinator with numbers.

## Error Handling

1. **Precheck refused** (status, preconditions, matrix, caller not foreman, start lease held): refusal printed as other commands (lease: "Start already in progress"), exit 10, no spawn, no file written.
2. **`orca` not found:** abort reported (lease released), exit 5, nothing changed.
3. **worker-start non-zero / `ok:false` / bad receipt / timeout:** abort reported (lease released), exit 20, item unchanged, request kept, Orca error fields printed (token-scrubbed). Abort itself unreachable: lease expires after 180 s.
4. **Started, record failed** (daemon unreachable after retries; refusal after a state change since the check, e.g. item edited or moved, or another holder after a daemon restart; worktree unresolved): exit 21, receipt + retry command printed, worker left running (Q11). Concurrent starts no longer reach this path (lease, R5.4).
4b. **CLI killed between check and record:** no abort; lease expires after 180 s; item unchanged (R5.9). If the worker was spawned, it is unrecorded: the foreman sees it in Orca; retry command form `--dispatch --task --handle` records it.
5. **Orca down:** liveness frozen with age; start flow still runs (CLI talks to `orca` directly); record phase may hit D10 -> exit 21.
6. **Handle churn:** resolver follows pane key / pty id; no `gone`.
7. **Dead worker:** flag + one watch line per (dispatch, reason) (Q7 a2, R-2); status kept.

## Web seams (closeout copies into tasks.md, R11)

- `GET /api/agents` -> `AgentMatrixView` (replace `web/src/form/agents.ts` suggestions). `ModelEntryView.recommended`: mark as "recommended for orchestration"; never preselect or filter by it (D13).
- Start button = command `{kind: "request-start"}` on `POST /api/items/{id}/commands`; Cancel = `{kind: "cancel-start-request", reason?}`; Request restart = `request-start` on an item with an open assignment (Q7 b1).
- `ItemView.startRequest?` (`by`, `at`, `restart`) -> "Start requested" banner; `AssignmentView.liveness?` -> Current assignment card; `BoardEntry.liveness?` -> card dot.
- Flag `waiting-foreman` reason `start-requested` (age = `at`).
- Refusal texts the UI shows: `preconditions` with `agent-set` / `model-set` failing = "Agent and model must come from the Pernix agent matrix" (CLI wording; web `pre.ts` keeps "An agent" / "A model" until W4); `actor-not-allowed` action `start` = "Only you can request a start" / "Only the foreman starts workers"; `nothing-held` on cancel = "No start request to cancel"; `assignment-open` = "Already assigned".
- Watch line: `<id> assign <key>/<n> by=<actor> start-requested <agent>·<model> | run: pernix item start <id>`.
- Rev 3: `AgentMatrixView.source` (`orca | agents-only | stale | unavailable`), `readAt`, `reason`; show "agent only, no model/effort choice" for an agent with `models: []`; model picker from `ModelEntryView.id`/`label`, effort picker from that model's `efforts`; `SystemStatus.agents?` for the system page.
- Rev 3 limit: `GET /api/limit` -> `InProgressView { count, limit }`; `PUT /api/limit` body `SetLimit { inProgressLimit }` (1..=99; refusal `actor-not-allowed` action `override` = "Only you or the foreman can change the limit"); `Board.inProgress?`, `SystemStatus.inProgress?`; Start button stays a request (never blocked by the limit).

## Testing Strategy

### Unit
- Rules: matrix invariants and each D1 row; no stage gate (every agent, both start rows); `recommended` read by no rule; request / cancel / restart tables; flag reason; clear-on-status-change.
- Engine: liveness mapping table (D5) row by row with synthetic `Published`; churn; freeze; observations write nothing (store call counter = 0); identity fill.
- CLI writer (`pernix-cli/src/orca_write.rs` unit tests): receipt shape (D3) over fixtures; envelope failure fields; timeout kill.
- Engine leases: take / refuse / release by token or holder / lazy expiry / gate on `Start` and `Restart`, fake clock.

### Integration (scratch HOME, cleared env, fake runtime + `fake-orca`, loopback)
- Daemon tests: `/api/agents`, start route check / record / abort, lease release on record, daemon restart drops leases, read-now wait, worktree resolution, liveness on item view, alloc test with open assignments.
- CLI tests: full start flow through `pernix` + test daemon + `fake-orca` (argv golden, env names logged, spec file mode 0600 and deleted), every failure exit, failure report releases the lease, two concurrent `pernix item start` processes (fake-orca `sleep-ms` holds the first spawn open) -> exactly one `worker-start` line in `fake-orca.log`, the other exit 10; plain and `--json` output, tripwires.

### Manual (human only, written into tasks.md; never run by an agent)
- **MT-START-1:** `pernix item start <id>` on a real Planned item from the foreman terminal; check receipt recorded, Orca worker started in the expected worktree (`new-child` same repo), `--base-branch` honoured.
- **MT-START-2:** kill the worker's terminal; board shows `gone` and `attention` within one Orca tick; check the real Orca `dispatchStatus` / `terminalState` strings against D5.

### Fixtures
- `tests/fixtures/orca/worker-start/{ready,starting,turn-unobserved,failed,bad-shape,extra-fields}.json` (rev 3.2, task 21, shapes of Orca 1.4.278 per probe F2: `ready` and `starting` states; `turn-unobserved` = `state: "outcome_unknown"`, `turnStart: "unobserved"`, exit 0; `failed` = `{"ok":false,"result":{state, failedStage, lastError, residualResources:["terminal term_…"], nextCommands}}`, exit 1; no `dispatched`): synthetic ids (`ctx_000000000001`, `task_000000000001`, `term_00000000-0000-4000-8000-000000000001`), no paths; covered by `pernix-orca/tests/fixtures.rs`.

### Requirement-to-test table

| AC | Test |
|---|---|
| R1.1 | `crates/pernix-rules/tests/matrix.rs::matrix_content_matches_ruling` |
| R1.2 | `crates/pernix-rules/tests/matrix.rs::matrix_entries_are_valid_names` |
| R1.3 | `crates/pernix-rules/tests/matrix.rs::create_and_edit_refuse_pair_outside_matrix` |
| R1.4 | `crates/pernix-rules/tests/matrix.rs::effort_outside_agent_refused` |
| R1.5 | `crates/pernix-rules/tests/matrix.rs::start_refuses_item_outside_matrix` |
| R1.6 | `crates/pernix-store/tests/compat.rs::pre_matrix_items_load_unchanged` |
| R1.7 | `crates/pernix-rules/tests/matrix.rs::every_agent_allowed_every_start_stage` (renamed from `stage_not_allowed_for_agent_refused`, R-2) |
| R1.8 | `crates/pernix-rules/tests/matrix.rs::recommended_marker_display_only` (+ field asserted in `matrix_read_returns_all_entries`, `agents_plain_and_json`) |
| R2.1 | `crates/pernix-daemon/tests/agents.rs::matrix_read_returns_all_entries` |
| R2.2 | `crates/pernix-cli/tests/agents.rs::agents_plain_and_json` |
| R2.3 | `crates/pernix-cli/tests/parity.rs` (existing, `agents` row) |
| R3.1 | `crates/pernix-rules/tests/start_request.rs::request_recorded_with_history` |
| R3.2 | `crates/pernix-rules/tests/start_request.rs::request_refusals` |
| R3.3 | `crates/pernix-rules/tests/start_request.rs::request_under_full_capacity_recorded` |
| R3.4 | `crates/pernix-rules/tests/start_request.rs::cancel_clears_and_refuses_when_none` |
| R3.5 | `crates/pernix-rules/tests/start_request.rs::start_clears_request` |
| R3.6 | `crates/pernix-rules/tests/start_request.rs::leaving_planned_clears_request` |
| R3.7 | `crates/pernix-engine/tests/watch.rs::start_request_line_names_command` (+ golden in `crates/pernix-cli/src/line.rs` tests) |
| R3.8 | `crates/pernix-engine/tests/core.rs::pending_request_in_view_and_flags` |
| R3.9 | `crates/pernix-rules/tests/start_request.rs::request_idempotent` |
| R3.10 | `crates/pernix-cli/tests/parity.rs` (existing, new command rows) |
| R4.1 | `crates/pernix-cli/tests/item_start.rs::receipt_flags_keep_record_only` |
| R4.2 | `crates/pernix-cli/tests/item_start.rs::caller_not_allowed_no_spawn` |
| R4.3 | `crates/pernix-cli/tests/item_start.rs::precheck_refusal_spawns_nothing` |
| R4.4 | `crates/pernix-cli/tests/item_start.rs::worker_start_argv_from_matrix` |
| R4.5 | `crates/pernix-cli/tests/item_start.rs::child_env_inherited_and_timeout` |
| R4.6 | `crates/pernix-cli/tests/item_start.rs::receipt_posted_as_start` |
| R4.7 | `crates/pernix-daemon/tests/start_flow.rs::start_moves_item_and_records_assignment` |
| R4.8 | `crates/pernix-cli/tests/item_start.rs::success_output_plain_and_json` |
| R4.9 | `crates/pernix-cli/tests/item_start.rs::post_retry_same_key_replays` |
| R4.10 | `crates/pernix-cli/tests/item_start.rs::orca_missing_changes_nothing` |
| R5.1 | `crates/pernix-cli/tests/item_start.rs::worker_start_failure_records_nothing` |
| R5.2 | `crates/pernix-cli/tests/item_start.rs::bad_receipt_records_nothing` |
| R5.3 | `crates/pernix-cli/tests/item_start.rs::started_not_recorded_exit` |
| R5.4 | `crates/pernix-cli/tests/item_start.rs::concurrent_starts_one_worker_start` |
| R5.5 | `crates/pernix-engine/tests/core.rs::start_lease_blocks_second_start` |
| R5.6 | `crates/pernix-daemon/tests/start_flow.rs::record_releases_lease` |
| R5.7 | `crates/pernix-cli/tests/item_start.rs::failure_report_releases_lease` |
| R5.8 | `crates/pernix-engine/tests/core.rs::start_lease_expires` |
| R5.9 | `crates/pernix-engine/tests/core.rs::lease_freed_after_holder_crash` |
| R5.10 | `crates/pernix-daemon/tests/start_flow.rs::daemon_restart_drops_leases` |
| R6.1 | `crates/pernix-engine/tests/liveness.rs::join_by_dispatch_and_resolver` |
| R6.2 | `crates/pernix-engine/tests/liveness.rs::states_table` |
| R6.3 | `crates/pernix-engine/tests/liveness.rs::orca_down_freezes_not_gone` |
| R6.4 | `crates/pernix-engine/tests/liveness.rs::handle_churn_not_gone` |
| R6.5 | `crates/pernix-engine/tests/liveness.rs::observations_raise_flags` |
| R6.6 | `crates/pernix-engine/tests/liveness.rs::observations_write_nothing` |
| R6.7 | `crates/pernix-daemon/tests/start_flow.rs::liveness_in_item_view` |
| R6.8 | `crates/pernix-daemon/tests/alloc.rs::unchanged_orca_steps_and_healthz_allocate_nothing` (existing, open-assignment fixture added) |
| R6.9 | `crates/pernix-engine/tests/liveness.rs::join_only_open_assignments` |
| R7.1 | `crates/pernix-engine/tests/liveness.rs::dead_worker_keeps_status` |
| R7.2 | `crates/pernix-rules/tests/start_request.rs::restart_per_ruling` |
| R7.3 | `crates/pernix-rules/tests/transitions.rs` (existing T14 rows) |
| R8.1 | `crates/pernix-daemon/tests/nospawn.rs::daemon_dependency_graph_excludes_writer` |
| R8.2 | `crates/pernix-daemon/tests/nospawn.rs::daemon_sources_never_name_worker_start` |
| R8.3 | `crates/pernix-daemon/tests/nospawn.rs::engine_and_api_spawn_nothing`, `crates/pernix-svc/tests/tripwire.rs` (existing) |
| R9.1 | CI `cargo xtask gen-ts` diff check (existing job) |
| R9.2 | CI `cargo xtask gen-ts` diff check; commit split D11 (review) |
| R9.3 | CI `web` job (typecheck, lint, unit, build, e2e) |
| R9.4 | `crates/pernix-store/tests/compat.rs::request_key_absent_and_round_trip` |
| R9.5 | `crates/pernix-cli/tests/version.rs` (existing protocol check; `PROTOCOL` stays 2) |
| R9.6 | none: dependency list reviewed (no new crate) |
| R9.7 | none: merge procedure |
| R10.1 | `crates/pernix-cli/tests/orca_tripwire.rs::orca_source_needs_fake_feature` (renamed from `injection_ignored_without_test_feature`) |
| R10.2 | `crates/pernix-cli/tests/orca_tripwire.rs::test_env_resolves_no_orca` |
| R10.3 | `crates/pernix-orca/tests/fixtures.rs` (existing scan; new files under `tests/fixtures/orca/worker-start/`) |
| R10.4 | none: harness rule, reviewed in `crates/pernix-cli/tests/common` |
| R10.5 | none: manual cases MT-START-1, MT-START-2 |
| R10.6 | none: gate procedure |
| R11.1 | none: closeout document check |

Rev 3.2 additions (R-3c; task 21 tests, 10.1 deviations as built in 7b2b527; closeout lists each as a deviation):

| AC | Test | Note |
|---|---|---|
| R4.4 | `crates/pernix-cli/src/orca_write.rs` unit `argv_json_without_full` | task 21: argv has `--json`, never `--full` (D2) |
| R4.4 | `crates/pernix-cli/tests/item_start.rs::repo_is_registered_root_from_worktree` | task 21: caller in a child worktree; `--repo path:<registered root>` (D2, probe d) |
| R4.6 | `crates/pernix-cli/tests/item_start.rs::unconfirmed_states_recorded_with_warning` | task 21: `starting`, `outcome_unknown` recorded, warning lines, one worker-start call each (D3) |
| R5.1 | `crates/pernix-cli/tests/item_start.rs::worker_start_failure_records_nothing` (existing, updated for the 1.4.278 failure fixture) + `crates/pernix-cli/src/orca_write.rs` unit `failure_fields_reported` (existing, updated) | task 21: `failedStage`, `lastError`, residual terminal printed (D3) |
| R6.5 | `crates/pernix-engine/tests/liveness.rs::outcome_unknown_start_flags_attention` | task 21: ruling R-3c only (D3a); no R-number added |
| R10.3 | `crates/pernix-orca/tests/fixtures.rs` (existing scan; new `starting.json`, rebuilt `turn-unobserved.json`, `failed.json`) | task 21 |
| R12.1 | `crates/pernix-orca/tests/catalog.rs::installed_agents_strict_shape` | 10.1 deviation: socket rows are bare id strings + `settings` (disabled dropped, default applied, no `name`); socket object rows = shape error -> CLI route; zero agents = empty list with `read_at` |
| R12.2 | `crates/pernix-orca/tests/catalog.rs::model_catalog_strict_shape` | 10.1 deviation: params `{"savedOnly":true,"agent"}` (block said never send `savedOnly`); refusal, `origin: "unknown"`, `listingInProgress: true`, `complete: false` = no catalog (`CatalogMiss`) |
| R12.3 | `crates/pernix-orca/tests/catalog.rs::unchanged_catalog_publishes_nothing` | 10.1: name of the unchanged-answer case |

## Performance

- Unchanged Orca tick: `observe_orca` not called (change gate), 0 allocations (R6.8).
- Changed publish: O(open assignments) lookups, `HashMap` per dispatch; `Derived` recompute only for changed items.
- `/api/agents`: JSON built once at startup.
- Start flow: 1 `orca` spawn, 2 HTTP calls, <= 3 s read-now wait in the record phase.

## Risks

- **RK1** Receipt fields beyond the four ruled ones unknown; strict check + MT-START-1.
- **RK2** D5 Orca strings for failed / lost / dead terminals not in fixtures; unknown strings map to no observation (no false flag); MT-START-2.
- **RK3** Concurrent starts: resolved by the start lease (D12, R5.4); a second worker remains possible only if the daemon restarts between a check and its record (D12 residual).
- **RK4** Web arms may exceed the entry cap; stop and ask (standards).
- **RK5** Resolved by ruling R-W: writer in `pernix-cli`, which no daemon-side crate depends on; dependency-graph tripwire plus source scan (C12).

## Pending product answers

All product questions ruled (R-2, R-3). FD1-FD14 ruled = recommendations (R-3b). Open: foreman approval of web change W1, W2 ("Revision 3.1"); task 20 waits for it.

## Links

- Related specs: model-rules, store, orca-reader, engine-api, cli, watch, api-gaps (R12 compat), ci-recorder (R8), embed-web.
- Research: claude-marketplace `.orca-spec-foreman/pernix/proposal.md` §1.3, §1.8, §4 P11; `research/architecture.md` §7, §8, §15; `research/workflow-model.md` §1.2, §1.3, A4; `orca-help/worker-start.txt`, `task-create.txt` (Orca 1.4.267).
- Designs: screens 01, 07, 08, 09, 12 notes.
