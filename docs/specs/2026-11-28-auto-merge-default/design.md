---
status: approved
createdAt: 2026-11-28T11:57:13Z
updatedAt: 2026-11-28T16:09:51Z
approvedAt: 2026-11-28T12:04:33Z
---

# Design: Auto Merge default (tri-state item value, human-set default)

**Spec ID:** 2026-11-28-auto-merge-default
**Requirements:** [requirements.md](./requirements.md) (approved, 06ae150)

## Overview

Stored `Item.auto_merge` becomes `Option<bool>` (`None` = Use default). One daemon-global default lives in `<data>/settings.json` beside `inProgressLimit`. One function resolves `own ?? default` (Spec only); every rule, view and CLI read uses it. `ItemView.autoMerge` stays `bool`. UI listener alone gets the own value and default (`autoMergeSetting`). Default change: H only, log line, `changedAt`/`changedBy` in the file, a swap of `Derived.other` (flags precomputed under the other default for unset Specs, kept current on every flags write including liveness) with no item read, a resync watermark so a UI cursor below it gets `Resync` on reconnect, and one UI-only `resync` frame. No item file written.

Existing items convert once per item (D3): stored `false` without an `auto-merge` history event on a non-terminal Spec can only be a legacy never-set item and loads as unset. The item's first save by the new daemon drops the key, so the decision is durable. Explicit values the new daemon writes always carry an event (D4). Readable by an older daemon on another clone are One-Offs (always `autoMerge: false`, foreman msg_69d1b9de0bd7) and only those Spec items whose Auto Merge value and history come entirely from an older daemon. Every Spec the new daemon creates or sets is unreadable there (read-side only, R9 probe c5faa6c): a Spec written without an own value, and a create with a value (`transition.rs`) or any set on an unset item (`fields.rs`), which append `auto-merge` `{"from":null}` that the older `lines.rs` (`from: bool`) rejects; append-only history keeps the item `Corrupt` there for good. Hence upgrade `pernix` and `pernixd` together on every clone.

Base: main `9e28699` + 06ae150 (spec docs only).

## Design decisions

- **D1 Stored forms in `item.md` (foreman msg_54a981d7c1ce, O2).** No key = unset (same as `branch`, `head`, `outcome`), `autoMerge: true`, `autoMerge: false`. Only a Spec item without an own value writes no key; a One-Off always writes `autoMerge: false` (foreman msg_69d1b9de0bd7, review r1 F5). `canonical()` in `crates/pernix-store/src/frontmatter.rs` unchanged. A stored `false` is Off when an `auto-merge` history event backs it (D3).
- **D2 History `auto-merge` from/to = `true|false|null`.** `Op::AutoMerge { from: Option<bool>, to: Option<bool> }`. Legacy lines (`bool`) parse unchanged.
- **D3 Legacy rule decided once per item.** Read map: no key -> `None`; `true` -> `Some(true)`; `false` -> `None` when the item is a non-terminal Spec with no `auto-merge` history event (R8.1), else `Some(false)` (R8.2: sealed/terminal and One-Off keep it). Depends on D4: every explicit value the new daemon writes (create with a value, `SetAutoMerge`) carries an `auto-merge` event, so new-daemon Off always has its event, and `false` without event can only be a legacy never-set item. The item's first new-daemon save writes the decided value: never-set -> no key, Off -> `false` with its event. From then on the stored form plus its append-only history decide, and the answer cannot change. Pure function of the item's bytes: idempotent (R8.3), same answer on every clone, no marker, no eager rewrite. Sealed items never save again and their history is frozen, so the same rule gives the same answer each load.
  Cannot misfire after:
  - **Sync / LWW merge.** `item.md` is the LWW unit: the merged file is one side's bytes. `history.jsonl` is union-merged (`merge=union`), append-only, never loses lines, so an event backing a stored `false` on either side survives into the merged history. A new-daemon `false` always has its event (D4). An old-daemon side: its `SetAutoMerge` appends a legacy `auto-merge` event, so its `false` maps to Off; its create or EditType leaves `false` without event, which means never set and maps to unset (R1.5 intent).
  - **EditType.** To Spec the new daemon writes no key (R1.5, requirements DV4): unset by design, not a misfire. To One-Off it stores `Some(false)` and writes `autoMerge: false` (F5). An earlier event in history does not matter, since only a stored `false` reads history.
  - **Migrate.** New daemon writes no key (migrated Specs never set).
  - **History merges.** Merges only add lines. Adding an event can only turn a never-set `false` into Off, which needs a real `auto-merge` command on some clone; no merge removes the event behind an Off.
- **D4 Create with explicit value records it.** `CreateItem.auto_merge: Some(v)` on a Spec appends `AutoMerge { from: None, to: Some(v) }` after `Created`, same command group. D3 depends on it (every new-daemon explicit value carries an event); also audit of who chose it (K12). History shows "Auto Merge on/off" right after "Created" (DQ3 ruling).
- **D5 Resolution in model.** `Item::auto_merge_resolved(&self, default: bool) -> bool { self.ty == ItemType::Spec && self.auto_merge.unwrap_or(default) }`. Allocation-free.
- **D6 Rules get the default through `Board`.** New `fn auto_merge_default(&self) -> bool { false }` on `pernix_rules::Board` (default impl = today). `IndexBoard`, `SnapBoard` (`crates/pernix-engine/src/board.rs`) carry the engine's value. `flags` and `merge_ready` already take `board`: no signature change. Test boards keep the default `false`.
- **D7 One settings file module.** `crates/pernix-engine/src/limit.rs` -> `settings.rs` (rename, one owner of `settings.json`). Keys parsed independently. File format:
  `{"inProgressLimit":3,"autoMergeDefault":{"on":true,"changedAt":1764330000000,"changedBy":"ui"}}`.
  `Settings` keeps the parsed file object, and save overwrites only the keys it owns, so other keys survive (F13). An out-of-range `inProgressLimit` reads as absent with a log line and the file is kept (G10). A file that is not a JSON object keeps today's rename to `.bad-<ms>` (DQ1). Older daemons read `inProgressLimit` only and ignore the rest. After a downgrade the older daemon renames a file without `inProgressLimit`, and its limit set rewrites the file without `autoMergeDefault`, so the default resets to off (EH7).
- **D8 `changedBy` = channel.** Only H may set (RL2), so actor is always the human. `changedBy` holds the `Channel` (`ui` | `cli-human`): card text "Changed <time> in the web app" / "Changed <time> from the CLI".
- **D9 UI-only fields by channel.** `item_view` gains `channel: Channel`. `Channel::Ui` -> `auto_merge_setting: Some(..)` on Spec items, else `None` (skipped in JSON). CLI listener JSON identical to today (R3.3, DV2).
- **D10 Live update = `resync` frame on UI streams, no race with item saves.** `EventLog::resync()` sends `RESYNC_FRAME` on the broadcast only (no ring entry, no pos). UI streams only consume this broadcast; CLI watch builds frames from `EventLog::append` `Meta`, so no watch line (NG5). Web already handles `resync`: `live.ts` rereads the board, `useItem` refetches open items (`web/src/item/useItem.ts` `onResync`). No new event kind, no new web arm.
  Ordering: `Core` sits behind one `Mutex` (`crates/pernix-api/src/lib.rs`, `with_core`). `Core::command` runs check, `repo.save`, `index.put`, `after_write` (derive) and `publish` in one lock hold (`crates/pernix-engine/src/core.rs` command path). `set_auto_merge_default` runs settings write, the settings swap, the `Derived.other` swap, the resync watermark and `resync` in one lock hold. Every derive reads `self.settings` when it builds its `IndexBoard`, never a captured copy. So a command either finishes before the flip (its derive also wrote `Derived.other`, which the flip swaps in) or starts after it (derives with the new value): no stale derive survives. Multi-hold readers: `start` (check phase, spawn, commit phase) commits and derives in its final hold, same rule; a paged board read (`board_begin`/`board_load`, `SnapBoard`) may mix old and new moves across slices, and the following `resync` frame rereads the board.
- **D11 Refusal reuses `Action::SetAutoMerge`.** Default set by non-H -> `HumanOnly { action: SetAutoMerge }` via `Who::human_only` (route) and core check. Web text exists: "change Auto Merge" (`web/src/text/rules.ts`). No new `Action` member (DQ4 ruling).
- **D12 Item control mirrors Auto Approve.** Details shows a Button with the current text; choice menu (`Menu` desktop, `BottomSheet` mobile) lives in the existing lazy `./approvals` chunk as export `AutoMerge`. No new chunk, no entry import.
- **D13 R9 probe first, on base store code.** Task 1 lands only the probe test (store code = `9e28699`). Result goes to C, C tells foreman (R9.3) before any format change lands. Pass -> no bump (D13a). Fail -> SCHEMA 2 (D13b).

## Code Reuse Analysis

### Existing Components to Leverage
- **`limit.rs` load/save, `write_atomic`** (`crates/pernix-engine/src/roots.rs`): settings file I/O, renamed `settings.rs` (D7).
- **`Core::set_limit`**: shape of `set_auto_merge_default` (check, write, swap, log). Instead of a rederive, the default change swaps `Derived.other` and reads no item (D10).
- **`Who::human_only`** (`crates/pernix-api/src/routes.rs`): route actor check, as `PUT /api/repos/push-policy`.
- **`pernix_rules::Board`**: default reaches `flags` and `merge_ready` (D6).
- **`RESYNC_FRAME`** (`crates/pernix-api/src/sse.rs`) + web `onResync`: live refresh (D10).
- **`fields.rs` `spec_only` / `human_only`**: unchanged checks for `SetAutoMerge`.
- **`tests/sync.rs` `read_only` pattern** (`unknown_approval_from_remote_is_read_only`): R9 probe.
- **`on_off`** (`crates/pernix-cli/src/cli.rs`), `LimitArgs` shape, FORMS `group`: CLI forms.
- **Web `approvals.tsx`** (Menu/BottomSheet, pending-key retry), **`system/Limit.tsx`** (card, refusal text, toast), **`ui/Radio.tsx`**, **`ui/Toggle.tsx`**.

### Integration Points
- **Store `item.md`**: key optional, values `true|false` (D1). `merge.rs` field diff compares raw map values: absent vs present = differs, as any field.
- **Store `history.jsonl`**: `D::AutoMerge` fields `Option<bool>` (D2).
- **Daemon data dir**: `<data>/settings.json` (D7).
- **Wire**: `ItemView.auto_merge_setting?`, new routes `GET|PUT /api/settings/auto-merge`. `PROTOCOL` 3 -> 4 (requirements DV3).

## Architecture

```mermaid
graph TD
  subgraph store[pernix-store]
    IO[item_io: autoMerge optional] --> LG[load: legacy false -> None D3]
    HL[lines: auto-merge from/to null]
  end
  subgraph engine[pernix-engine]
    ST[settings.rs: settings.json] --> CORE[Core.auto_merge_default]
    CORE --> BRD[IndexBoard / SnapBoard]
    CORE --> VIEW[item_view: resolved + UI-only setting]
    CORE --> RS[EventLog::resync UI broadcast]
  end
  subgraph rules[pernix-rules]
    BRD --> FL[flags MergePermission]
    BRD --> MR[merge_ready T14]
  end
  LG --> CORE
  API[pernix-api routes] --> CORE
  CLI[pernix settings / item auto-merge / create] --> API
  WEB[web: Details menu, form, System card] --> API
  RS --> WEB
```

Resolution path: store load (`Option<bool>`, legacy mapped) -> `Item::auto_merge_resolved(default)` at the three readers (view, flags, T14). Nothing else reads `auto_merge`.

## Components and Interfaces

### C1 Model (`crates/pernix-model`)
- `item.rs`: `pub auto_merge: Option<bool>` (doc: None = Use default, Spec only). `impl Item { pub fn auto_merge_resolved(&self, default: bool) -> bool }` (D5).
- `history.rs`: `Op::AutoMerge { from: Option<bool>, to: Option<bool> }`.
- `command.rs`: `CommandKind::SetAutoMerge { on: Option<bool> }` (old body `on: bool` decodes; `null` = Use default). `CreateItem.auto_merge: Option<bool>` with `#[serde(default)]`, ts optional (absent or null = unset, R1.1, R1.7).
- `wire.rs`:
  - `ItemView.auto_merge: bool` unchanged (resolved).
  - `ItemView.auto_merge_setting: Option<AutoMergeSetting>`, skip if none, ts optional. `AutoMergeSetting { own: Option<bool>, default: bool }`.
  - `AutoMergeDefault { on: bool, changed_at: Option<Millis>, changed_by: Option<Channel> }` (route view and file shape, D7, D8).
  - `SetAutoMergeDefault { on: bool }` (PUT body), `deny_unknown_fields`.
- Generated: `web/src/api/AutoMergeSetting.ts`, `AutoMergeDefault.ts`, `SetAutoMergeDefault.ts` (3 new), plus changed `ItemView.ts`, `Op`, `CommandKind`, `CreateItem`. Regenerated, never hand-edited (R10.2).

### C2 Rules (`crates/pernix-rules`)
- `board.rs`: `Board::auto_merge_default` default `false` (D6).
- `flags.rs`: `!item.auto_merge_resolved(board.auto_merge_default())` in the MergePermission arm.
- `deps.rs` `merge_ready`: `item.auto_merge_resolved(board.auto_merge_default()) || permission`.
- `transition.rs` create: `auto_merge: if spec { cmd.auto_merge } else { Some(false) }` (F5); when `Some(v)` push `Op::AutoMerge { from: None, to: Some(v) }` after `Created` (D4).
- `fields.rs`: `SetAutoMerge { on }` -> `Op::AutoMerge { from: replace(&mut item.auto_merge, on), to: on }` (records every set, as today). `EditType` changed: to Spec `None`, to One-Off `Some(false)` (F5); push an event only when the old value was `Some` and differs (requirements DV4).
- `idem.rs`: fingerprint tags `Option<bool>` as false 0, true 1, None 2 for create and `SetAutoMerge` (F1: the old `bool` bytes are kept).

### C3 Store (`crates/pernix-store`)
- `item_io.rs` write: `if let Some(b) = item.auto_merge { w.bool("autoMerge", b) }`. Read: key optional, `None` when absent.
- Load (where `Item` is assembled from `item.md` + `history.jsonl`): stored `false` resolved by the D3 map. Only place history is read for it.
- `lines.rs`: `D::AutoMerge { from: Option<bool>, to: Option<bool> }` both directions.
- `merge.rs`, `frontmatter.rs canonical`: no change.
- D13b only: `worktree.rs` `SCHEMA = 2`, `SCHEMA_TOML = "schema = 2\n"`; open of a schema-1 branch stages the new marker in the same commit as the first write (store R1.6 refusal then applies to older daemons).

### C4 Engine (`crates/pernix-engine`)
- `settings.rs` (from `limit.rs`):
  - `pub struct Settings { pub in_progress: Option<u16>, pub auto_merge: Option<AutoMergeDefault>, pub file: Map<String, Value> }`: `file` is the parsed file object (F13).
  - `load(data, now) -> Settings`: not found -> empty. Not a JSON object -> today's rename `.bad-<ms>` + log (DQ1, test kept). `inProgressLimit` present but out of range -> absent, log line, file kept (G10). Missing `inProgressLimit` -> limit default, no rename (DQ5). `autoMergeDefault` bad shape -> `None`, log `pernixd: settings.json autoMergeDefault unreadable, using off`, file unchanged (R2.5).
  - `save(data, &Settings)`: atomic, writes `file` with only the owned keys overwritten (F13).
- `core.rs`:
  - `Core.settings` replaces `Core.limit`; `limit()` = `settings.in_progress.unwrap_or(cfg.cap)`; `auto_merge_default() -> bool` = `settings.auto_merge.map_or(false, |d| d.on)` (R2.1).
  - `pub fn auto_merge_default_view(&self) -> AutoMergeDefault`.
  - `pub fn set_auto_merge_default(&mut self, on: bool, actor: &Actor, channel: Channel) -> Result<AutoMergeDefault, CoreError>`: non-H -> `HumanOnly { action: SetAutoMerge }`; save then swap; log `pernixd: settings auto-merge-default <old> -> <new> by human (<channel>)`; swap `Derived.other` with `Derived.flags` on unset Specs (no item read, D10); raise the resync watermark so a UI cursor below it gets `Resync` on reconnect (G3); `self.log.resync()`. Refusal or write error changes nothing (R2.3).
  - `item_view(.., channel)`; `Core::item(.., channel)`; `write_applied` passes `ctx.channel`. `auto_merge: item.auto_merge_resolved(d)`, `auto_merge_setting: (channel == Ui && spec).then(..)`.
  - `IndexBoard`/`SnapBoard` built with `auto_merge_default`.
- `events.rs`: `pub fn resync(&mut self)` records the resync watermark (`self.resynced = self.next`), then sends `Ev { pos: self.next, frame: RESYNC_FRAME, audience: All }` on `tx` only: no ring entry, `next` unchanged (D10). `since()` returns `Since::Resync` for any cursor `pos < self.resynced` (G3). `RESYNC_FRAME` moves here from `crates/pernix-api/src/sse.rs`, which imports it. `sse::forward` passes it like any `All` frame (checked: no pos use on live frames).
- `migrate.rs`: `auto_merge: (!spec).then_some(false)`: migrated Specs are unset and follow the default (resolved value unchanged while default off), One-Offs store `Some(false)` (F5).

### C5 API (`crates/pernix-api`)
- `routes.rs`: `r("GET", "/api/settings/auto-merge", On::Both)`, `r("PUT", "/api/settings/auto-merge", On::Both)`.
  - GET: any authenticated actor (Q8), `AutoMergeDefault` JSON.
  - PUT: `who.human_only(Action::SetAutoMerge)?`, body `parse::<SetAutoMergeDefault>` (bad -> `BadRequest("on")`, R2.4), `core.set_auto_merge_default(on, &who.actor, who.channel)`.
  - item GET passes `who.channel`.

### C6 CLI (`crates/pernix-cli`)
- `cli.rs` `Create.auto_merge: Option<bool>`, `#[arg(long, num_args = 0..=1, default_missing_value = "on", value_parser = on_off)]`: bare = on, `on|off`, absent = `None` (R7.3). `Create` has no positionals, so `--auto-merge --title x` stays bare.
- `item auto-merge <id> on|off|default`: `Toggle3 { id, on: Option<bool> }`, parser `on_off_default` (R7.2).
- `settings auto-merge [on|off]`: `Settings` subcommand, `AutoMerge { on: Option<bool> }`; FORMS `f(&["settings","auto-merge"], AMD)` and the PUT row with `group: Some("set")` (R7.1). Text out: `Auto Merge default: off (changed 2026-11-28 12:00 in the web app)`; `--json` = route body.
- `build.rs`: map fields; `forms.rs` consts `AUTO_MERGE_DEFAULT`, `AUTO_MERGE_DEFAULT_SET`.
- `tests/unit/pernix-skill.test.mjs` unchanged and green (skill under `src/pernix` untouched, R7.4).

### C7 Web (`web/src`, files per RL10 + DQ2)
- `client/settings.ts` (new, lazy importers only): `autoMergeDefault()`, `setAutoMergeDefault(on)`.
- `item/Details.tsx`: text `mergeText(v)`: own `true` "On", `false` "Off", `null` "Use default (currently On|Off)"; no `autoMergeSetting` (older daemon) -> `v.autoMerge ? "On" : "Off"`. Editable: `Button` opening `approvals.AutoMerge`, prefetch on hover/focus like Auto Approve. Read-only: `<Kv k="Auto Merge">{mergeText(v)}</Kv>` (R5.1, R5.2). `Toggle` import dropped if unused.
- `item/approvals.tsx`: export `AutoMerge` menu: three `menuitemradio` rows On / Off / "Use default (currently Off)", sends `set-auto-merge` with `on: true|false|null`, pending-key retry and `FAILED` text reused.
- `form/state.ts`: `autoMerge: boolean | null`, create initial `null`; create body omits it when `null` (R5.3); edit diff sends `set-auto-merge` only on change. `form/SidePanels.tsx`: `Radio` group On / Off / Use default (currently ..). Create form reads the default via `client/settings.ts` when type is Spec; failed read -> "Use default". `form/text.ts` `mergeHelper` per value.
- `text/history.ts`: `to === null` -> "Auto Merge set to Use default" (R5.6). No internal names (RL9).
- `system/AutoMergeDefault.tsx` (new) in the lazy System route: heading "Auto Merge default", text "Spec items set to Use default merge without waiting for you" / "...wait for your merge grant", On/Off `Radio`, "Changed <time> in the web app|from the CLI", refusal via `ruleText`, failure toast "Couldn't set the Auto Merge default. Try again." (R6.1, R6.2). `system/SystemPage.tsx` places it after the `Limit` card.
- Entry: no new entry import. Bytes measured before and after each web task; growth -> C asks foreman (RL4).

## Data Models

### Stored item (`item.md`)
```
autoMerge: true     # own On
autoMerge: false    # own Off when an auto-merge event backs it, else D3 map
(no key)            # Use default; Spec only, a One-Off always writes false
```

### History line
```
{"ev":"auto-merge","from":null,"to":true,...}   # null = Use default
```

### `<data>/settings.json`
```
{"inProgressLimit":3,"autoMergeDefault":{"on":false,"changedAt":1764330000000,"changedBy":"ui"}}
```

### Wire
```
ItemView.autoMerge: boolean                                  # resolved, every listener
ItemView.autoMergeSetting?: { own: boolean | null, default: boolean }   # UI listener, Spec only
AutoMergeDefault { on: boolean, changedAt?: Millis, changedBy?: Channel }
SetAutoMergeDefault { on: boolean }
CommandKind set-auto-merge { on: boolean | null }
CreateItem.autoMerge?: boolean | null
```

## Error Handling

1. **Non-H sets default (FM, agent, System):** `HumanOnly { action: SetAutoMerge }` 403, nothing written. UI: "Only you can change Auto Merge" from existing rule text.
2. **Bad PUT body:** `BadRequest("on")`, nothing written.
3. **`settings.json` write fails:** `Store(Io { path })`, value unchanged, card shows failure toast, old value kept (R6.2).
4. **`autoMergeDefault` unreadable at start:** default off, log line, file unchanged (R2.5). Whole file not JSON: limit's existing rename rule (DQ1).
5. **Older daemon fetches tri-state items:** read-side only (D13a, R9 probe c5faa6c). Readable by it: One-Offs (always `autoMerge: false`) and only those Spec items whose Auto Merge value and history come entirely from an older daemon. Unreadable: every Spec the new daemon creates or sets, since a Spec without an own value has no `autoMerge` key and a create with a value or a set on an unset item appends an `auto-merge` `{"from":null}` line (D3, D4). Append-only history keeps such an item `Corrupt` there for good, so upgrade `pernix` and `pernixd` together on every clone.
6. **Older daemon answers newer web/CLI:** no `autoMergeSetting` -> web shows On/Off from `autoMerge`; item menu and edit form offer On and Off only (no Use default, which that daemon refuses); settings routes 404 -> card shows "Update pernixd to set the Auto Merge default". A CLI and daemon of different versions refuse at `/healthz` (`PROTOCOL` 4, requirements DV3): `pernix watch` prints `pernix: protocol mismatch: daemon <d>, cli <c>` (`line.rs`), every other command `protocol mismatch: pernix <c>, pernixd <d>` (`http.rs`).
7. **Downgrade after a default was set (stated limit, no code):** older daemon ignores `autoMergeDefault`; if the file lacks `inProgressLimit` it renames it `.bad-<ms>` (DQ5); if it saves the in-progress limit it writes `{"inProgressLimit":n}` only and drops `autoMergeDefault` (`crates/pernix-engine/src/limit.rs` `save`). After re-upgrade the default reads off until the human sets it again.

## Stated limits (for closeout)

- **SL-D1.** The legacy rule (D3) depends on `history.jsonl` being append-only and union-merged. A tool that rewrites or truncates history could turn an Off item into unset.

## Testing Strategy

All Rust tests: scratch HOME and data dirs (`tests/support` `Scratch`), local bare remotes, fakes only, env `unset CLAUDE_CONFIG_DIR` and each `ORCA_*` explicitly, hard timeout, `cargo clean -p` per member before each gate, `caffeinate -i -s`, `pmset -g batt` recorded. Web: pnpm only, fake server (`web/e2e/fake`), headless Chromium.

### Requirement-to-test table

| Req | Test | File |
|---|---|---|
| R1.1 R1.2 | `create_unset_or_explicit`, `create_explicit_records_event` (D4) | `crates/pernix-rules/tests/transitions.rs` |
| R1.3 | `set_auto_merge_tri_state_history` | `crates/pernix-rules/tests/fields.rs` |
| R1.4 | `auto_merge_is_human_only` (existing), `spec_only_rejects_one_off` (existing) | `crates/pernix-rules/tests/fields.rs` |
| R1.5 | `edit_type_resets_to_unset` | `crates/pernix-rules/tests/fields.rs` |
| R1.6 | `auto_merge_three_states_byte_stable` (`true`, `false` with event, no key), `auto_merge_unset_lww_conflict` | `crates/pernix-store/tests/roundtrip.rs`, `merge.rs` unit |
| R1.3 R8.1 (ruling point 1) | `explicit_off_never_loads_unset`: Spec set Off by the new daemon (by `SetAutoMerge` and by create with `autoMerge: false`) loads `Some(false)` after save/load, on clone B after sync A -> remote -> B, and back on A after B edits the title and syncs | `crates/pernix-store/tests/sync.rs` |
| R8.1 R8.3 (ruling point 1) | `legacy_decided_once`: legacy `false` without event loads unset and its first save writes no key, later loads unset; legacy `false` with event loads and saves `false`, later loads Off | `crates/pernix-store/tests/roundtrip.rs` |
| R1.7 | `old_bodies_decode` (bool `on`, bool `autoMerge`) | `crates/pernix-model/tests/wire_roundtrip.rs` |
| R2.1 R2.2 | `auto_merge_default_off_set_and_restart` | `crates/pernix-engine/tests/settings.rs` |
| R2.3 R2.4 | `auto_merge_default_route_actors_and_body` | `crates/pernix-daemon/tests/settings.rs` |
| R2.5 | `auto_merge_default_unreadable_is_off_file_kept`; `limit_default_set_and_restart` (existing, rename kept) | `crates/pernix-engine/tests/settings.rs`, `limit.rs` |
| R2.6 | `default_change_logged_and_stamped` | `crates/pernix-engine/tests/settings.rs` |
| R3.1 R3.2 | `resolved_read_every_combination` (Spec/One-Off x own x default) | `crates/pernix-engine/tests/core.rs` |
| R3.3 | `cli_listener_has_no_setting_key`, `ui_listener_has_setting` | `crates/pernix-daemon/tests/routes.rs` |
| R3.4 R4.1-R4.3 | `merge_permission_follows_resolved`, `t14_follows_resolved_only` | `crates/pernix-rules/tests/flags.rs`, `deps.rs` |
| R3.5 | `default_change_rederives_and_resyncs_ui_only` (flags flip on unset items only, no item file write, resync on UI stream, nothing on watch) | `crates/pernix-daemon/tests/settings.rs` |
| R3.5 (ruling point 2) | `default_flip_during_command_never_stale`: seam `Core.after_save_hook` (feature `seams`, runs in `Core::command` after `repo.save`, before `after_write`) signals `saved` and blocks on `go`; thread B then calls `set_auto_merge_default(true)` (blocks on the core lock); test sends `go`, joins both. Asserts: B returned after the command, the item (unset Spec, approved PR, green CI) has no MergePermission flag, view `autoMerge` true, `merge_ready` passes permission, `item.md` has no key. Reverse order (flip, then command) asserts the same end state. No sleep | `crates/pernix-engine/tests/settings.rs` |
| R3.6 | `sealed_bytes_unchanged_on_default_change` | `crates/pernix-engine/tests/settings.rs` |
| R5.1-R5.4 R5.6 | `mergeText`, Details menu, form tri-state, history text | `web/src/item/approvals.test.tsx`, `web/src/form/state.test.ts`, `web/src/text/history.test.ts` |
| R5.5 R6.1 | `check-size` entry/route numbers before/after | `web/scripts/check-size.mjs` run, journal |
| R5.7 R6.4 | axe states: item menu open, item read-only, System card; light and dark | `web/e2e/axe.spec.ts` |
| R6.1-R6.3 | `auto_merge_default card set, refuse, fail, live` | `web/e2e/settings.spec.ts` (new), `web/src/system/*.test.tsx` |
| R7.1 | `every_cli_route_has_a_form` (existing), `settings_auto_merge_read_and_set` | `crates/pernix-cli/tests/parity.rs`, `settings.rs` (new) |
| R7.2 R7.3 | `item_auto_merge_tri_state`, `create_auto_merge_bare_on_off_absent` | `crates/pernix-cli/tests/commands.rs` |
| R7.4 | skill-vs-CLI (existing, unchanged) | `tests/unit/pernix-skill.test.mjs` |
| R8.1-R8.3 | `legacy_false_without_event_loads_unset`, `legacy_rule_idempotent`, `sealed_and_one_off_not_converted` | `crates/pernix-store/tests/roundtrip.rs` |
| R8.4 | `resolved_identical_before_and_after_conversion` (legacy fixtures: Spec/One-Off, true, false, never-set, history-set, sealed; before = legacy bool, after = `auto_merge_resolved(false)` of new load) | `crates/pernix-store/tests/roundtrip.rs` |
| R9.1 | `newer_auto_merge_from_remote_is_read_only` on base store code (D13); later `tri_state_from_remote_loads` | `crates/pernix-store/tests/sync.rs` |
| R9.2 | D13b only: `schema_two_marker_written_once` | `crates/pernix-store/src/worktree.rs` unit |
| R10.1 R10.2 | ts generation check, `wire_roundtrip` | `crates/pernix-model/tests/wire_roundtrip.rs`, generated diff |
| R11.1 | tripwire, check-pm (existing) | `crates/pernix-svc/tests/tripwire.rs`, `web/scripts/check-pm.test.mjs` |

### R9 probe (task 1)
Fixture via a third clone (raw git, like `push_unknown_approval`): (a) `item.md` with the `autoMerge:` line removed; (b) `history.jsonl` `auto-merge` line with `"from":null`. Three cases as the migrate test (new on B, already synced, diverged). Assert: `load` -> `Corrupt` (item.md or history.jsonl), index lists it, tree equals remote, clean status, no quarantine, no new commit, no push job. Runs on base store code; result + commit sha to C before task 2.

## Resolved questions

Rulings: foreman msg_2ecd36eb315a ("approve. DQ1-DQ5 as recommended").

1. [x] **DQ1 Malformed `settings.json` (not JSON).** Ruling: keep limit's rename for a non-JSON file; bad `autoMergeDefault` in a valid file -> off, file unchanged (C4, Error 4).
2. [x] **DQ2 Web files beyond RL10.** Ruling: allowed as listed: `web/src/item/approvals.tsx` (+ `approvals.css`, `approvals.test.tsx`), `web/e2e/fake/server.ts`, `web/e2e/fake/fixtures.ts`, `web/e2e/approvals.spec.ts`, `web/e2e/form-create.spec.ts`, `web/e2e/fake.spec.ts`, new `web/e2e/settings.spec.ts`, `web/scripts/check-size.mjs` route/chunk caps (entry cap untouched); caps raised only with measured numbers in the closeout.
3. [x] **DQ3 Create records an `auto-merge` event when a value is given.** Ruling: accepted (D4).
4. [x] **DQ4 Default refusal reuses `Action::SetAutoMerge`.** Ruling: accepted (D11).
5. [x] **DQ5 `settings.json` without `inProgressLimit`.** Ruling: accepted; downgrade limits stated in Error handling 7.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-17-store` (R1.6, R2.6, R13), `docs/specs/2026-11-26-assignee-start` (FD9-FD11 settings.json), `docs/specs/2026-11-28-migrate` (closeout read-side-only rule), `docs/specs/2026-11-22-cli` (parity), `docs/specs/2026-11-22-web-shell` (SSE resync).
- Parallel: P77 manuals (`src/pernix`, reads `autoMerge` per item).
