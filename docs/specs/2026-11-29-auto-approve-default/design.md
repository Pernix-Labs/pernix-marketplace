---
status: approved
createdAt: 2026-11-29T01:21:05Z
updatedAt: 2026-11-29T01:25:59Z
approvedAt: 2026-11-29T01:25:59Z
---

# Design: Auto Approve default (tri-state item value, human-set default)

**Spec ID:** 2026-11-29-auto-approve-default
**Requirements:** [requirements.md](./requirements.md) (approved, fd11f09)

## Overview

Stored `Item.auto_approve` becomes `Option<DocSet>` (`None` = Use default). One daemon-global default (`bool`: On = all three docs, Off = none, initial On) lives in `<data>/settings.json` key `autoApproveDefault` beside `autoMergeDefault`. One function resolves `own ?? default` (Spec only); flags, `may_approve` and every view use it. `ItemView.autoApprove` stays `Array<DocKind>`. UI listener alone gets own value and default (`autoApproveSetting`). Default change: H only, log line, `changedAt`/`changedBy`, swap of precomputed flag sets (no item read), resync watermark and one UI `resync` frame, as Auto Merge D10.

Existing items convert once per item (D3): a stored all-three set on a non-terminal Spec whose latest `auto-approve` event is absent or part of a type change loads unset. Initial default On, so no resolved value changes (R9.4). Non-human create with an explicit `autoApprove` or `autoMerge` value is refused (R1.3, R13.1). `PROTOCOL` 4 -> 5.

Every Auto Merge decision (auto-merge-default design D1-D13) is reused one to one; this design states only what Auto Approve adds or changes. Base: main `7a300eb` + fd11f09 (spec docs only).

## Design decisions

- **D1 Stored forms in `item.md`.** No key = unset (Spec only). `autoApprove: [..]` = own set, `[]` = own none. A One-Off always writes `autoApprove: []` (R1.6, today). `canonical()` unchanged. A stored all-three set is own only when D3 says so.
- **D2 History `auto-approve` from/to = list | `null`.** `Op::AutoApprove { from: Option<DocSet>, to: Option<DocSet> }`. Legacy list lines parse unchanged.
- **D3 Legacy rule, decided once per item** (`crates/pernix-store/src/item_io.rs`, beside `legacy_auto_merge`). `legacy_auto_approve(item)`: IF `auto_approve == Some(DocSet::ALL)` AND Spec AND not terminal AND (no `Op::AutoApprove` event OR the latest `Op::AutoApprove` event shares its `key` with an `Op::Type` event) THEN `None`. Latest, not any: a human set followed by a retype back to Spec is a retype value, not a human choice (DF5). Pure function of the item's bytes: idempotent (R9.3), same answer on every clone; sealed items are terminal (R9.2). First new-daemon save writes the decided form. Sound because every value the new daemon writes for a Spec either has no key (unset) or carries a non-type-change event (D4, `SetAutoApprove`).
  - **Sync / LWW merge:** `item.md` is one side's bytes, `history.jsonl` union-merged and append-only, as Auto Merge D3. An older daemon's create or retype on another clone writes all three without a backing event, so it loads unset and follows the default (closes the RL3 path, R4.1).
  - **Explicit all-three create by an older daemon or before upgrade:** no event, converts to unset (SL5).
- **D4 Create with explicit value records it.** H create, Spec, `auto_approve: Some(s)` appends `Op::AutoApprove { from: None, to: Some(s) }` after `Created` and after the existing Auto Merge event, same key (D3 depends on it; K12). Appending last keeps existing history indexes in tests.
- **D5 Resolution in model.** `Item::auto_approve_resolved(&self, default: bool) -> DocSet` = `NONE` for One-Off, else `own.unwrap_or(if default { ALL } else { NONE })`. `Item::approve_follows_default(&self) -> bool` = Spec and `None`. Allocation-free.
- **D6 Rules get the default through `Board`, required method.** `fn auto_approve_default(&self) -> bool;` with no default impl: initial On is the permissive direction, so a missed override must not compile. Implemented by `IndexBoard`, `SnapBoard` (`crates/pernix-engine/src/board.rs`), test boards `Empty` (`crates/pernix-rules/src/table.rs`), `VecBoard` (`crates/pernix-rules/tests/support/mod.rs`), `IndexBoard` (`crates/pernix-store/tests/index.rs`); test boards return `true` (today).
- **D7 One settings module** (`crates/pernix-engine/src/settings.rs`, Q4 O1). `Settings` gains `auto_approve: Option<AutoApproveDefault>` and `auto_approve_bad: bool`. `load`: `autoApproveDefault` absent -> `None`, `bad = false`; present but unreadable -> `None`, `bad = true`, log `pernixd: settings.json autoApproveDefault unreadable, using off`, file kept (R2.5). `save` writes the key only when `Some` (owned-key save, F13): the unreadable bytes survive a limit or Auto Merge save (R2.7). File:
  `{"inProgressLimit":3,"autoMergeDefault":{..},"autoApproveDefault":{"on":true,"changedAt":1764380000000,"changedBy":"ui"}}`.
- **D8 Effective default.** `Core::auto_approve_default()` = `Some(d) -> d.on`, `None && !bad -> true` (initial On, R2.1), `None && bad -> false` (R2.5, DF9). `changedBy` = `Channel` (`ui` | `cli-human`), as Auto Merge D8.
- **D9 UI-only fields by channel.** `item_view` adds `auto_approve_setting: (channel == Ui && Spec).then(AutoApproveSetting { own, default })`, skipped in JSON otherwise; CLI listener JSON keeps today's keys (R3.3).
- **D10 Flag sets for two defaults, no item read.** `Derived` keeps `flags` and `other` (Auto Merge flipped) and gains `other_approve` (Auto Approve flipped) and `other_both` (both flipped). `flag_sets` computes each only when the item follows that default (`follows_default`, `approve_follows_default`, both for `other_both`). Flip Auto Merge: swap `flags`<->`other`, `other_approve`<->`other_both`. Flip Auto Approve: swap `flags`<->`other_approve`, `other`<->`other_both`. A pair swaps only when both sides are present. `FlagSet` keeps one flag per kind (oldest reason wins, `crates/pernix-model/src/flag.rs:64`), so a cheaper rewrite of the doc-approval kind of an existing set is not possible. Cost: at most 4 `flags()` calls per derive for a Spec following both defaults (2 today). Ordering, resync watermark, UI-only `resync` frame: Auto Merge D10 unchanged.
  Proof (foreman msg_3217dafcb2ae): (a) the #39 Auto Merge flip tests run unchanged and stay green: `default_flip_during_command_never_stale`, `default_change_reads_no_item_file`, `same_default_is_a_no_op`, `sealed_bytes_unchanged_on_default_change`, `default_change_logged_and_stamped` (`crates/pernix-engine/tests/settings.rs`), `default_change_rederives_and_resyncs_ui_only` (`crates/pernix-daemon/tests/settings.rs`); (b) new `both_defaults_flip_in_one_hold_match_fresh_derive`: on one `&mut Core` with no command between the calls (what one `with_core` hold gives the daemon), flip Auto Merge then Auto Approve, and in a second run Auto Approve then Auto Merge; after each flip and at the end, every item's `flags`, `other`, `other_approve`, `other_both` equal a fresh `flag_sets` under the current defaults (fixtures: Spec following both, only one, neither; One-Off; pending docs and a green-CI PR).
- **D11 Refusals reuse existing actions.** Default set by non-H, non-H create with `autoApprove`: `HumanOnly { action: SetAutoApprove }`. Non-H create with `autoMerge`: `HumanOnly { action: SetAutoMerge }`. Web text exists (`web/src/text/rules.ts` `set-auto-approve`, `set-auto-merge`). No new `Action`.
- **D12 Create refusal in the check phase** (`crates/pernix-rules/src/transition.rs` create check, beside `Pre::HumanQuote`): `!human && spec && cmd.auto_approve.is_some()` -> R1.3; `!human && spec && cmd.auto_merge.is_some()` -> R13.1. Before any mint, so nothing is created (R1.3, R13.1). One-Off: explicit values stay ignored as today (stored `[]`, `false`). `human` = actor has role H; the foreman (role FM, an agent) is non-H and is refused like any agent. The manuals' foreman create lines pass neither flag (requirements Introduction), so a foreman create without either value succeeds and stores both unset (test `fm_create_without_values_stores_unset`).
- **D13 Approved-doc lock on resolved entries (Q6 O1).** `SetAutoApprove { set }` check: `before = auto_approve_resolved(d)`, `after = set.unwrap_or(default set)`; refuse `FieldLocked { AutoApprove(doc) }` for the first approved doc whose entry differs. A default change runs no lock check (R5.2).
- **D14 Retype and migrate store no own value.** `EditType` commit: to Spec `auto_approve = None`, to One-Off `Some(NONE)`; event `AutoApprove { from, to }` only when `from != to` (R1.6). Migrate (`crates/pernix-engine/src/migrate.rs:352`): `if spec { None } else { Some(DocSet::NONE) }` (R4.4). Auto Merge retype and migrate already store unset / `false` (`fields.rs`, `migrate.rs`); R13.3, R13.4 add tests only.
- **D15 Item control in the existing `./approvals` chunk** (Q5 O1). Menu groups: one `menuitemradio` row "Use default (currently On|Off)", then three doc `menuitemcheckbox` rows. Picking a doc while unset starts from the resolved set. Desktop sends on close, mobile sheet on Save (today's DS6 behaviour). Sends `set-auto-approve` with `set: [..] | null`.
- **D16 Form: Radio then the existing Select.** `Radio` "Use default (currently On|Off)" / "Choose documents"; the existing multi `Select` shows only for "Choose documents", seeded with the resolved set when chosen. Create and retype One-Off -> Spec start at Use default (R6.3; Auto Merge G1 class: `fromView` maps a One-Off to `null`).
- **D17 System card shares the Auto Merge card component.** `web/src/system/AutoMergeDefault.tsx` exports one `DefaultCard` parametrised by title, texts, read and set; Auto Merge card renders it with today's texts (no behaviour change, its tests unchanged), Auto Approve card is a second instance placed after it in `SystemPage.tsx`. No new file, no new chunk.
- **D18 R10 probe first, on base store code** (Q2 O1). Task 1 lands only the probe test against store code at `7a300eb`. Result to C, C to foreman before any format change. Pass -> no `SCHEMA` bump. Red -> journal and report, never merged; `SCHEMA` 2 lands with the format task (R10.2).
- **D19 `PROTOCOL` 4 -> 5** (Q1 O1). `crates/pernix-api/src/lib.rs:46`, `crates/pernix-cli/src/conn.rs:12`. Tests: `protocol_is_5`, `protocol_4_and_5_refuse_each_other` (`crates/pernix-cli/src/http.rs`), `protocol_4_daemon_refused` (`crates/pernix-cli/tests/transport.rs`). `docs/architecture/watch-doorbell.md:58` and `docs/architecture/store.md` "Upgrade" updated in the same task.

## Code Reuse Analysis

### Existing Components to Leverage
- **`settings.rs` load/save, `write_atomic`**: second key, same parse and owned-key save (D7).
- **`Core::set_auto_merge_default`**: shape of `set_auto_approve_default` (check, no-op on same value, save then swap, log, flag swap, resync).
- **`legacy_auto_merge`** (`item_io.rs:638`): shape of `legacy_auto_approve` (D3).
- **`Item::auto_merge_resolved` / `follows_default`**: shape of D5.
- **`Derived.other` + `flag_sets`** (`derived.rs:69`): widened to the 2x2 set (D10).
- **`Who::human_only`** (`crates/pernix-api/src/routes.rs`), `r("GET"|"PUT", "/api/settings/auto-merge", On::Both)`: route pair `/api/settings/auto-approve`.
- **`EventLog::resync`, resync watermark**: unchanged.
- **CLI** `Settings` subcommand, `on_off`, `on_off_default`, `de_set::<DocSet>`, FORMS `group: Some("set")`: CLI forms.
- **Web** `approvals.tsx` (Menu, BottomSheet, pending-key `save`, `FAILED`), `system/AutoMergeDefault.tsx` (card), `client/settings.ts`, `form/text.ts` `mergeOptions`, `ui/Radio.tsx`, `ui/Select.tsx`.
- **Tests:** `tests/sync.rs` `push_newer_auto_merge` / `tri_state_from_remote_loads` (probe), `roundtrip.rs` `auto_merge_fixture` (legacy fixtures), engine `tests/settings.rs` seam `seam_after_save` (race), `web/e2e/settings.spec.ts`, `web/e2e/axe.spec.ts`.

### Integration Points
- **Store `item.md`**: `autoApprove` optional (D1). `merge.rs` `Field::AutoApprove(d)` compare: `has` returns `Option<bool>`, `None` when the key is absent, so unset vs `[]` differs on every doc (R1.7, DF16).
- **Store `history.jsonl`**: `D::AutoApprove { from: Option<Vec<S>>, to: Option<Vec<S>> }` (D2).
- **Daemon data dir**: `<data>/settings.json` key `autoApproveDefault` (D7).
- **Wire**: `ItemView.autoApproveSetting?`; routes `GET|PUT /api/settings/auto-approve`; `PROTOCOL` 5 (D19).
- **Generated types allowlist** (`crates/pernix-model/tests/ts.rs` `PROTOCOL_3_REMOVED`): add the `Op.ts` `auto-approve` from/to and `CommandKind.ts` `set` widenings to `| null`.
- **Architecture docs**: `docs/architecture/store.md` (legacy rule, routes, upgrade), `docs/architecture/watch-doorbell.md:58` (PROTOCOL 5).

## Architecture

```mermaid
graph TD
  subgraph store[pernix-store]
    IO[item_io: autoApprove optional] --> LG[load: legacy all-three -> None D3]
    HL[lines: auto-approve from/to null]
    MG[merge: absent key differs D16]
  end
  subgraph engine[pernix-engine]
    ST[settings.rs: autoApproveDefault] --> CORE[Core.auto_approve_default]
    CORE --> BRD[IndexBoard / SnapBoard]
    CORE --> VIEW[item_view: resolved + UI-only setting]
    CORE --> DER[Derived: flags, other, other_approve, other_both]
    CORE --> RS[EventLog::resync UI only]
    MIG[migrate: Spec None]
  end
  subgraph rules[pernix-rules]
    BRD --> FL[flags: WaitingForeman vs WaitingHuman]
    BRD --> MA[may_approve: FM ApproveDoc, RequestChanges]
    BRD --> LK[SetAutoApprove lock on resolved D13]
    CR[create: non-H explicit value refused D12]
  end
  LG --> CORE
  API[pernix-api /api/settings/auto-approve] --> CORE
  CLI[pernix settings auto-approve / item auto-approve / create] --> API
  WEB[web: approvals menu, form, System card] --> API
  RS --> WEB
```

Resolution path: store load (`Option<DocSet>`, legacy mapped) -> `Item::auto_approve_resolved(default)` at view, flags, `may_approve`, lock check. Nothing else reads `auto_approve`.

## Components and Interfaces

### C1 Model (`crates/pernix-model`)
- `item.rs`: `pub auto_approve: Option<DocSet>` (None = Use default, Spec only); D5 functions.
- `history.rs`: `Op::AutoApprove { from: Option<DocSet>, to: Option<DocSet> }`.
- `command.rs`: `SetAutoApprove { #[serde(deserialize_with = "Option::deserialize")] set: Option<DocSet> }` (missing `set` refused, `null` = Use default, R1.8). `CreateItem.auto_approve` doc: None = Use default (type unchanged).
- `wire.rs`: `ItemView.auto_approve: DocSet` unchanged (resolved). `ItemView.auto_approve_setting: Option<AutoApproveSetting>` (skip if none, ts optional), `AutoApproveSetting { own: Option<DocSet>, default: bool }`. `AutoApproveDefault { on: bool, changed_at: Option<Millis>, changed_by: Option<Channel> }`, `SetAutoApproveDefault { on: bool }` `deny_unknown_fields`.
- Generated: 3 new (`AutoApproveSetting.ts`, `AutoApproveDefault.ts`, `SetAutoApproveDefault.ts`), changed `ItemView.ts`, `Op.ts`, `CommandKind.ts`, `CreateItem.ts` (doc only). Regenerated, never hand-edited (R11.2).

### C2 Rules (`crates/pernix-rules`)
- `board.rs`: required `fn auto_approve_default(&self) -> bool` (D6).
- `flags.rs:66`: `item.auto_approve_resolved(board.auto_approve_default()).contains(*doc)`.
- `docs.rs` `may_approve(item, doc, by, action, default: bool)`; callers in `docs.rs` `approver` and `notes.rs:87` pass `ctx.board.auto_approve_default()`.
- `transition.rs` create: D12 refusals in check; commit `auto_approve: if spec { cmd.auto_approve } else { Some(DocSet::NONE) }`, D4 event.
- `fields.rs`: `SetAutoApprove` check D13, commit `Op::AutoApprove { from: replace(&mut item.auto_approve, set), to: set }`; `EditType` D14; `locks()` unchanged (approved docs).
- `idem.rs`: `SetAutoApprove`: `Some(s)` -> `h.tag(11).put(s)` (today's bytes); `None` -> `h.tag(11).tag(u8::MAX)` (no `DocSet` encodes it). `CreateItem` unchanged (already `Option<DocSet>`). Pinned in `pinned_fingerprints`.

### C3 Store (`crates/pernix-store`)
- `item_io.rs` write: `if let Some(s) = item.auto_approve { w.list("autoApprove", ..) }`; read: key optional; `legacy_auto_approve` after `legacy_auto_merge` (D3).
- `lines.rs`: `D::AutoApprove` from/to `Option<Vec<S>>`, both directions.
- `merge.rs`: D16 compare.
- `frontmatter.rs`: unchanged. `SCHEMA` 2 only if the probe is red (D18).

### C4 Engine (`crates/pernix-engine`)
- `settings.rs`: D7.
- `core.rs`:
  - `auto_approve_default()` (D8), `auto_approve_default_view() -> AutoApproveDefault` (unstored: `on: !bad`, no stamps).
  - `set_auto_approve_default(&mut self, on, actor, channel) -> Result<AutoApproveDefault, CoreError>`: non-H -> `HumanOnly { SetAutoApprove }`; stored same value -> no-op; save then swap; if effective value changed: log `pernixd: settings auto-approve-default <old> -> <new> by human (<channel>)`, D10 Auto Approve swap over `self.derived`, `self.log.resync()`. Refusal or write error changes nothing.
  - Every `IndexBoard { .. }` literal (9 sites) gains `auto_approve_default: self.auto_approve_default()`.
  - `item_view`: `auto_approve: item.auto_approve_resolved(d)`, D9 setting.
- `board.rs`: `IndexBoard.auto_approve_default`, `SnapBoard.auto_approve_default` copied in `SnapBoard::new`.
- `derived.rs`: `Derived.other_approve`, `other_both`; `flag_sets` returns the four (D10); liveness path (`core.rs:2520`) assigns all four.
- `migrate.rs`: D14.

### C5 API (`crates/pernix-api`)
- `routes.rs`: `r("GET", "/api/settings/auto-approve", On::Both)`, `r("PUT", "/api/settings/auto-approve", On::Both)`. GET: any authenticated actor. PUT: `who.human_only(Action::SetAutoApprove)?`, body `parse::<SetAutoApproveDefault>` (bad -> `BadRequest("on")`, R2.4), `core.set_auto_approve_default`.
- `lib.rs`: `PROTOCOL = 5` (D19).

### C6 CLI (`crates/pernix-cli`)
- `cli.rs`: `Settings::AutoApprove { on: Option<bool> }` (`on_off`), doc `GET|PUT /api/settings/auto-approve`. `AutoApprove { id, docs: Option<DocSet> }` with parser `de_set_or_default` (`a,b,c` | `none` | `default`). `Create.auto_approve` unchanged (absent = Use default, doc text updated).
- `build.rs`: `SetAutoApprove { set: a.docs }`; settings read/set like Auto Merge.
- `forms.rs`: `AUTO_APPROVE_DEFAULT`, `AUTO_APPROVE_DEFAULT_SET`, `f(&["settings","auto-approve"], ..)`, PUT row `group: Some("set")`. Route counter: `ROUTES.len()` is asserted in two tests, both 40 -> 42: `stop_route_covered_by_daemon_stop_svc_row` (`crates/pernix-cli/tests/parity.rs:74`) and `routes_table_matches_router_source` (`crates/pernix-api/src/routes.rs:1347`). The earlier "36 -> 38" was #39's counter copied from its closeout, stale on base `7a300eb`.
- Text out: `Auto Approve default: on (changed <out::utc> in the web app)`; `--json` = route body.
- `conn.rs`: `PROTOCOL = 5`.
- Manuals and skill untouched; `tests/unit/pernix-skill.test.mjs`, `tests/unit/pernix-manuals.test.mjs` green (R8.4).

### C7 Web (files per RL9)
- `client/settings.ts`: `autoApproveDefault()`, `setAutoApproveDefault(on, key)` (same module, lazy importers only).
- `item/Details.tsx`: `approveText(v)`: own -> doc labels or "None"; unset -> "Use default (currently On|Off)"; no `autoApproveSetting` (older daemon) -> today's list text. Editable: today's Button opens `approvals.AutoApprove`; read-only: `<Kv k="Auto Approve">{approveText(v)}</Kv>` (R6.1, R6.2).
- `item/approvals.tsx`: `AutoApprove` per D15; `changed()` returns `{ set: DocKind[] | null } | null` (null = no change); no Use default row without `autoApproveSetting` (R6.5).
- `form/state.ts`: `autoApprove: DocKind[] | null`; create initial `null`; `fromView`: One-Off -> `null`, Spec -> `autoApproveSetting ? own : autoApprove`; `createPlan` sends `autoApprove: v.autoApprove` for Spec (`null` = Use default), `null` for One-Off (today); edit diff sends `set-auto-approve` only on change, `same()` compares `null` distinct from `[]`. Older daemon (settings 404): no Use default, create starts at all three and sends them (Auto Merge DV-G6 analogue).
- `form/SidePanels.tsx`: D16; reads the default via `client/settings.ts` for a Spec (failed read -> "Use default"). `form/text.ts`: `approveOptions(d)` and helper texts "Follows the Auto Approve default on the System page." / "The foreman approves the chosen documents." / "Only you approve these documents."
- `text/history.ts:126`: `to === null` -> "Auto Approve set to Use default"; `from`/`to` lists as today (R6.6).
- `system/AutoMergeDefault.tsx`: D17 `DefaultCard`; Auto Approve texts: heading "Auto Approve default", "Spec items set to Use default let the foreman approve their requirements, design and tasks." / "Spec items set to Use default wait for you to approve each document.", "Couldn't set the Auto Approve default. Try again.", "Update pernixd to set the Auto Approve default". `system/SystemPage.tsx`: second card after the Auto Merge card.
- `e2e/fake/server.ts`, fixtures: `autoApproveSetting`, settings route.

### Web bytes (RL4, entry 40 923 of 40 960 B)

| Piece | Chunk | Entry delta |
|---|---|---|
| `approveText` in `item/Details.tsx` | `src/item/ItemPage.tsx` (lazy) | 0 |
| Item menu (D15) | `src/item/approvals.tsx` (lazy `./approvals`) | 0 |
| Form Radio + texts (D16) | `src/form/FormPage.tsx` (lazy) | 0 |
| `client/settings.ts` exports | already shared by FormPage and SystemPage graphs | 0 |
| System card (D17) | `SystemPage` (lazy `/system`) | 0 |
| History text | chunk of `text/history.ts` today | 0 |

Target entry delta 0 B: no new file, no new chunk, no new import in an entry-loaded module, so the entry's dep lists keep their names. Bytes measured with `web/scripts/check-size.mjs` before and after each web commit; any entry growth stops the task until the coordinator asks the foreman with numbers. Route and chunk caps raised only to measured values (`/items/:id`, `/items/new`, `/items/:id/edit`, `/system`, `ItemPage`, `approvals`, `FormPage`).

## Data Models

### Stored item (`item.md`)
```
autoApprove: [requirements, design, tasks]   # own; all three is own only when D3 says so
autoApprove: []                              # own none; always on a One-Off
(no key)                                     # Use default; Spec only
```

### History line
```
{"ev":"auto-approve","from":null,"to":["requirements"],...}   # null = Use default
```

### `<data>/settings.json`
```
{"inProgressLimit":3,"autoMergeDefault":{"on":false,...},"autoApproveDefault":{"on":true,"changedAt":1764380000000,"changedBy":"ui"}}
```

### Wire
```
ItemView.autoApprove: Array<DocKind>                                        # resolved, every listener
ItemView.autoApproveSetting?: { own: Array<DocKind> | null, default: boolean }  # UI listener, Spec only
AutoApproveDefault { on: boolean, changedAt?: Millis, changedBy?: Channel }
SetAutoApproveDefault { on: boolean }
CommandKind set-auto-approve { set: Array<DocKind> | null }
CreateItem.autoApprove: Array<DocKind> | null                               # null = Use default (Spec)
```

## Error Handling

1. **Non-H sets default:** `HumanOnly { SetAutoApprove }` 403, nothing written; card shows existing rule text.
2. **Non-H create with explicit `autoApprove` / `autoMerge` on a Spec (foreman, other agent, System):** `HumanOnly { SetAutoApprove | SetAutoMerge }`, nothing minted (D12). The foreman sees the refusal line from `pernix item create`; its manual lines never pass either flag, and without them the create succeeds with both unset.
3. **Bad PUT body:** `BadRequest("on")`, nothing written.
4. **`settings.json` write fails:** `Store(Io { path })`, value unchanged, card toast, old value kept (R7.2).
5. **`autoApproveDefault` unreadable:** off, log line, file kept; a later save of another key keeps the bytes (D7, D8).
6. **H sets an item value that changes an approved doc's resolved entry:** `FieldLocked { AutoApprove(doc) }` (D13).
7. **Older daemon fetches new items:** read-side only if the probe passes (D18); else `SCHEMA` 2.
8. **Older daemon answers newer web:** no `autoApproveSetting` -> list text, no Use default row; settings 404 -> card "Update pernixd to set the Auto Approve default". Mixed CLI and daemon refuse at `/healthz` (`PROTOCOL` 5).
9. **Downgrade to #39 daemon:** it keeps the unowned `autoApproveDefault` key on save (F13) and resolves Auto Approve from the stored item value; items saved unset by the new daemon are `Corrupt` there (SL4).

## Safety paths (R4, R13)

| Path | Stored Auto Approve | Stored Auto Merge | Test |
|---|---|---|---|
| Web create form, Spec, untouched | unset | unset | `form/state.test.ts` `Spec Auto Approve: Use default sends null`; e2e `form-create.spec.ts` `Create Spec: Auto Approve Use default stores unset` |
| Web edit retype One-Off -> Spec | unset | unset | `state.test.ts` `One-Off retyped to Spec starts Auto Approve at Use default`; e2e `form-edit.spec.ts` same name |
| CLI `item create` without flag / with value | unset / value (H) | unset / value (H) | `crates/pernix-cli/tests/commands.rs` `create_auto_approve_value_none_absent` |
| CLI `item edit --type spec` | unset | unset | `commands.rs` `edit_type_to_spec_stores_unset` |
| API create, H / agent / System | value or unset / refused if explicit | same | `crates/pernix-rules/tests/transitions.rs` `create_explicit_values_human_only`; `crates/pernix-daemon/tests/routes.rs` `create_explicit_auto_values_refused_for_agent` |
| Create by the foreman (FM), Spec, explicit value / neither value | refused `HumanOnly { SetAutoApprove }` / unset | refused `HumanOnly { SetAutoMerge }` / unset | `crates/pernix-rules/tests/transitions.rs` `fm_create_explicit_values_refused`, `fm_create_without_values_stores_unset` |
| API `edit-type` by FM | unset (Spec), `[]` (One-Off) | unset, `false` | `crates/pernix-rules/tests/fields.rs` `fm_edit_type_stores_no_own_value` |
| Migrate | unset (Spec), `[]` | unset, `false` | `crates/pernix-engine/tests/migrate.rs` `migrate_stores_no_own_auto_values` |
| Sync of older-daemon create / retype | loads unset (D3) | loads unset (Auto Merge D3) | `crates/pernix-store/tests/roundtrip.rs` `older_daemon_all_three_loads_unset` |

## Testing Strategy

All Rust tests: scratch HOME and data dirs (`tests/support` `Scratch`), local bare remotes, fakes only, env with `unset CLAUDE_CONFIG_DIR` and each `ORCA_*` explicitly, hard timeout, `cargo clean -p` per member before each gate, `caffeinate -i -s`, `pmset -g batt` recorded, shared `CARGO_TARGET_DIR` per spec. Web: pnpm only, fake server (`web/e2e/fake`), headless Chromium. No live Orca, `gh`, `claude`, `agy`, `opencode` (R12).

### Requirement-to-test table

| Req | Test | File |
|---|---|---|
| R1.1 | `create_unset_or_explicit_auto_approve`; `create_auto_approve_value_none_absent` (CLI); `Spec Auto Approve: Use default sends null` (web) | `crates/pernix-rules/tests/transitions.rs`; `crates/pernix-cli/tests/commands.rs`; `web/src/form/state.test.ts` |
| R1.2 | `create_explicit_auto_approve_records_event` (D4) | `crates/pernix-rules/tests/transitions.rs` |
| R1.3 R13.1 R13.2 | `create_explicit_values_human_only` (agent, System refused for each field; H accepted; absent accepted for all); `fm_create_explicit_values_refused` (FM, each field, `true`/`false` and set/`[]`); `fm_create_without_values_stores_unset` (FM Spec create with neither value succeeds, both stored unset); `create_explicit_auto_values_refused_for_agent` (route) | `crates/pernix-rules/tests/transitions.rs`; `crates/pernix-daemon/tests/routes.rs` |
| R1.4 | `set_auto_approve_tri_state_history` | `crates/pernix-rules/tests/fields.rs` |
| R1.5 | `auto_approve_is_human_only`, `one_off_has_no_auto_fields` (existing) | `crates/pernix-rules/tests/fields.rs` |
| R1.6 | `edit_type_resets_auto_approve_to_unset` | `crates/pernix-rules/tests/fields.rs` |
| R1.7 | `auto_approve_states_byte_stable` (unset, `[]`, one, all three); `auto_approve_unset_lww_conflict` | `crates/pernix-store/tests/roundtrip.rs`; `crates/pernix-store/src/merge.rs` (unit) |
| R1.8 | `old_auto_approve_bodies_decode` (list `set`, list `autoApprove`, `null`, missing `set` refused) | `crates/pernix-model/tests/wire_roundtrip.rs` |
| R2.1 R2.2 | `auto_approve_default_on_set_and_restart` | `crates/pernix-engine/tests/settings.rs` |
| R2.3 R2.4 | `auto_approve_default_route_actors_and_body` | `crates/pernix-daemon/tests/settings.rs` |
| R2.5 R2.7 | `auto_approve_default_unreadable_is_off_file_kept` (also: limit and Auto Merge saves keep the bad bytes); `save_keeps_unowned_keys` (extended) | `crates/pernix-engine/tests/settings.rs` |
| R2.6 | `approve_default_change_logged_and_stamped`, `same_approve_default_is_a_no_op`; `approve_default_change_logged` | `crates/pernix-engine/tests/settings.rs`; `crates/pernix-daemon/tests/logs.rs` |
| R3.1 R3.2 | `approve_resolved_every_combination` (Spec/One-Off x own x default) | `crates/pernix-engine/tests/settings.rs` |
| R3.3 | `cli_listener_has_no_approve_setting_key`, `ui_listener_has_approve_setting` | `crates/pernix-daemon/tests/routes.rs` |
| R3.4 R4.3 | `doc_flag_follows_resolved` (flags); `fm_approve_follows_resolved` (ApproveDoc and RequestChanges) | `crates/pernix-rules/tests/flags.rs`; `crates/pernix-rules/tests/docs.rs` |
| R3.5 | `approve_default_change_swaps_flags_and_resyncs_ui_only`; `approve_default_change_reads_no_item_file`; `flag_sets_two_defaults_match_fresh_derive` (every flip sequence over both defaults equals a fresh `flags()`); `both_defaults_flip_in_one_hold_match_fresh_derive` (one core-lock hold, both orders, D10 proof b) | `crates/pernix-daemon/tests/settings.rs`; `crates/pernix-engine/tests/settings.rs` |
| R3.5 R3.7 (D10 proof a, unchanged and green) | #39 `default_flip_during_command_never_stale`, `default_change_reads_no_item_file`, `same_default_is_a_no_op`, `sealed_bytes_unchanged_on_default_change`, `default_change_logged_and_stamped`; `default_change_rederives_and_resyncs_ui_only` | `crates/pernix-engine/tests/settings.rs`; `crates/pernix-daemon/tests/settings.rs` |
| R3.6 | `sealed_bytes_unchanged_on_approve_default_change` | `crates/pernix-engine/tests/settings.rs` |
| R3.7 | `approve_default_flip_during_command_never_stale` (seam `seam_after_save`, FM `ApproveDoc --via auto-approve`, both orders, no sleep) | `crates/pernix-engine/tests/settings.rs` |
| R4.1 R4.2 R4.4 R13.3 R13.4 | Safety paths table above | as listed |
| R5.1 R5.2 | `approved_doc_lock_on_resolved`, `approve_default_change_ignores_lock` | `crates/pernix-rules/tests/fields.rs`; `crates/pernix-engine/tests/settings.rs` |
| R6.1-R6.6 | `approveText`, Auto Approve menu rows and sends, older-daemon rows; form tri-state; history text | `web/src/item/approvals.test.tsx`; `web/src/form/state.test.ts`; `web/src/text/history.test.ts`; `web/e2e/approvals.spec.ts` |
| R6.7 R7.1 | `check-size` entry/chunk numbers before and after, journal | `web/scripts/check-size.mjs` run |
| R6.8 R7.4 | `axe: Spec item Auto Approve menu open ${scheme}`, `... read-only ${scheme}`, `axe: create form Auto Approve group ${scheme}`, `axe: System Auto Approve default card ${scheme}` | `web/e2e/axe.spec.ts` |
| R7.1-R7.3 | `approve card: set On/Off, refuse, fail, live item update` | `web/e2e/settings.spec.ts`; `web/src/system/AutoMergeDefault.test.tsx` |
| R8.1 | `every_cli_route_has_a_form`; `stop_route_covered_by_daemon_stop_svc_row` and `routes_table_matches_router_source` (`ROUTES.len()` 40 -> 42, `crates/pernix-api/src/routes.rs`); `settings_auto_approve_read_and_set` | `crates/pernix-cli/tests/parity.rs`; `crates/pernix-cli/tests/settings.rs` |
| R8.2 R8.3 | `item_auto_approve_set_none_default`; `create_auto_approve_value_none_absent` | `crates/pernix-cli/tests/commands.rs` |
| R8.4 | existing, unedited | `tests/unit/pernix-skill.test.mjs`, `tests/unit/pernix-manuals.test.mjs` |
| R9.1-R9.3 | `legacy_all_three_without_event_loads_unset`, `legacy_retype_event_does_not_back`, `legacy_approve_rule_idempotent`, `sealed_and_terminal_not_converted`, `legacy_approve_decided_once` | `crates/pernix-store/tests/roundtrip.rs` |
| R9.4 | `approve_resolved_identical_before_and_after_conversion` (fixtures: Spec/One-Off; all three, `[]`, one doc; never set; H-set; FM-retyped; sealed; terminal; default On) | `crates/pernix-store/tests/roundtrip.rs` |
| R10.1 | `newer_auto_approve_from_remote_is_read_only` on base store code (task 1); later renamed `approve_tri_state_from_remote_loads` | `crates/pernix-store/tests/sync.rs` |
| R10.2 | red probe only: `schema_two_marker_written_once` | `crates/pernix-store/src/worktree.rs` (unit) |
| R11.1 | `protocol_is_5`; `protocol_4_and_5_refuse_each_other`; `protocol_4_daemon_refused`; `auto_approve_default_wire` | `crates/pernix-api/src/lib.rs`; `crates/pernix-cli/src/http.rs`; `crates/pernix-cli/tests/transport.rs`; `crates/pernix-model/tests/wire_roundtrip.rs` |
| R11.2 | `no_drift`, `generated_types_additive` (allowlist) | `crates/pernix-model/tests/ts.rs` |
| R12.1 | tripwire, check-pm (existing) | `crates/pernix-svc/tests/tripwire.rs`, `web/scripts/check-pm.test.mjs` |

### R10 probe (task 1)
Mirror of Auto Merge probe c5faa6c: fixtures via a third clone (raw git): (a) `item.md` with the `autoApprove:` line removed; (b) `history.jsonl` `auto-approve` line with `"from":null`. Cases new on B, already synced, diverged. Assert: `load` -> `Corrupt`, index lists it, tree equals remote, clean status, no quarantine, no new commit, no push job. Runs on base store code; result and sha to C before the format task.

## Open questions

None.

## Links

- Requirements: [requirements.md](./requirements.md)
- Mirrored spec: `docs/specs/2026-11-28-auto-merge-default` (design D1-D13, req-test.md).
- Related specs: `docs/specs/2026-11-17-model-rules` (R2.2, lock table), `docs/specs/2026-11-17-store` (R1.6), `docs/specs/2026-11-26-assignee-start` (settings.json), `docs/specs/2026-11-28-migrate`, `docs/specs/2026-11-22-cli` (parity), `docs/specs/2026-11-22-web-shell` (SSE resync).
- Architecture docs: `docs/architecture/store.md`, `docs/architecture/watch-doorbell.md`.
