---
status: approved
createdAt: 2026-11-29T01:11:39Z
updatedAt: 2026-11-29T01:17:17Z
approvedAt: 2026-11-29T01:17:17Z
---

# Requirements: Auto Approve default (tri-state item value, human-set default)

**Spec ID:** 2026-11-29-auto-approve-default
**Author:** architect worker, task_3670681d7964

## Introduction

Plan P81. Human ruling 2026-11-28 on "do you also want a default for Auto Approve?": "O1" = "Yes: the same design as Auto Merge. A second card on the System page, items get On, Off or \"Use default\", agents still read one resolved value."

Mirror of `docs/specs/2026-11-28-auto-merge-default` (PR #39): stored item Auto Approve gains unset, one human-only daemon-global default fills it, every read returns resolved `own ?? default` under today's name and type. Every decision, code path and test of that spec is reused one to one except the differences DF1-DF16.

Today (main `7a300eb`):
- `Item.auto_approve: DocSet` (`crates/pernix-model/src/item.rs:39`), subset of Requirements, Design, Tasks (K11). `ItemView.auto_approve: DocSet` (`crates/pernix-model/src/wire.rs:594`), JSON `autoApprove: Array<DocKind>`.
- `CreateItem.auto_approve: Option<DocSet>`, None = type default (`crates/pernix-model/src/command.rs:48`). Create stores `cmd.auto_approve.unwrap_or(DocSet::ALL)` on a Spec, `NONE` on a One-Off (`crates/pernix-rules/src/transition.rs:150`). No history event, no actor check on an explicit value.
- Create default ALL is a human ruling: model-rules R2.2, proposal Q8 (a) "all three on".
- `SetAutoApprove { set: DocSet }`: Spec only, H only, per-doc lock once that doc is approved (`FieldLocked { AutoApprove(doc) }`, `crates/pernix-rules/src/fields.rs:79`). `EditType` (H or FM, `fields.rs:61`) to Spec writes ALL, to One-Off NONE, with an `auto-approve` event when changed (`fields.rs:172`).
- Migrate stores ALL on every Spec (`crates/pernix-engine/src/migrate.rs:352`).
- Readers: flag `WaitingForeman` vs `WaitingHuman` per `pending-review` doc (`crates/pernix-rules/src/flags.rs:66`); `may_approve` for FM `ApproveDoc --via auto-approve` and `RequestChanges` (`crates/pernix-rules/src/docs.rs:191`).
- History `Op::AutoApprove { from: DocSet, to: DocSet }` (`crates/pernix-model/src/history.rs:98`, `crates/pernix-store/src/lines.rs:547`, lists).
- Store `item.md` `autoApprove: [requirements, design, tasks]`, key required (`crates/pernix-store/src/item_io.rs:407`). LWW merge compares per doc (`crates/pernix-store/src/merge.rs:164`).
- CLI: `pernix item create --auto-approve <a,b,c|none>` (value required, absent = type default, `crates/pernix-cli/src/cli.rs:584`); `pernix item auto-approve <id> <set>` (`cli.rs:764`).
- Settings precedent: `crates/pernix-engine/src/settings.rs` owns `<data>/settings.json` `{"inProgressLimit":n,"autoMergeDefault":{on,changedAt,changedBy}}`, owned-key save. Routes `GET|PUT /api/settings/auto-merge` (`crates/pernix-api/src/routes.rs:207`). Card `web/src/system/AutoMergeDefault.tsx`.
- Flags precompute: `Derived.other` holds flags under the flipped Auto Merge default only (`crates/pernix-engine/src/derived.rs:69`).
- Web: item control `web/src/item/approvals.tsx` `AutoApprove` (per-doc Menu / BottomSheet), `web/src/item/Details.tsx`; form `web/src/form/state.ts` (`autoApprove: DocKind[]`, initial ALL), `web/src/form/SidePanels.tsx`. Entry 40 923 of 40 960 B (37 B left).
- `PROTOCOL = 4` (`crates/pernix-api/src/lib.rs:46`, `crates/pernix-cli/src/conn.rs:12`).
- Manuals read `autoApprove` per item: "The doc is in the item's Auto Approve set -> `pernix doc approve <id> <doc> --via auto-approve`" (`src/pernix/agents/pernix-foreman.src.md:167`), checked by `tests/unit/pernix-manuals.test.mjs` `auto approve rule`, `foreman never edits human settings`.
- No manual or skill create line passes `--auto-approve` or `--auto-merge` (`src/pernix/agents/pernix-foreman.src.md:91`, `:121`, `:122`; `src/pernix/skills/pernix/SKILL.src.md:31`; generated copies under `pernix/` match). So R1.3 and R13.1 refuse nothing the manuals tell an agent to do.

Source keys: **K** = charter (foreman plan.md), **PR** = proposal.md, **WM** = research/workflow-model.md.

## Alignment with Product Vision

- K11, WM:70-71: Auto Approve is a per-item set; in the set the foreman may approve that doc, else only H. Only H edits it ("Otherwise the foreman can grant itself the gate", WM R3). Kept for item value and default.
- K12: every change of an item's stored value stays in item history.
- K14: everything the UI does, the CLI does (R8).
- K8: sealed items never rewritten (R3.6, R9.2).
- K18: resolution allocation-free on the read path.

## Rulings

- **RL1 (human 2026-11-28):** "O1" = same design as Auto Merge, second System card, item On / Off / Use default, agents read one resolved value.
- **RL2 (foreman brief, mirrored Auto Merge rulings):** stored item value tri-state (key absent = unset, a stored value is own when a history event backs it, legacy rule decided at load, authoritative after first save); default daemon-global in `<data>/settings.json`, human-only, `changedAt`/`changedBy`, System card; every agent and CLI read returns the resolved value under today's name and type; CLI listener carries only the resolved value, UI listener adds own value and default; bare existing CLI flag keeps meaning on; One-Off keeps storing its no-meaning value; no watch event on default change; a default change does no item file I/O.
- **RL3 (foreman brief, safety):** no path may make an item resolve to on for a doc unless H set the item or the default. Every create and retype path (web, CLI, API, migrate) has a requirement and a test (R4).
- **RL4 (foreman brief):** entry chunk 40 923 of 40 960 B. New card and control in existing lazy chunks; bytes measured; any entry growth -> coordinator asks foreman with bytes before it lands. Never trade function for size.
- **RL5 (foreman brief):** LIVE ORCA FORBIDDEN. No test, gate or check calls real `orca`, `gh`, `claude`, `agy`, `opencode`, touches real repos, `~/.pernix` or foreman state.
- **RL6 (standing):** pnpm only, Preact kept, no internal state names in UI text.
- **RL7 (proposal Q8 (a), model-rules R2.2):** a Spec created without explicit values gets all three docs in Auto Approve. Kept as the initial default (Q3 ruling); for RL3 the initial On stands for this human ruling until H sets the default.
- **RL8 (foreman msg_090b8629391e):** requirements approved with rulings Q1-Q8 (see Resolved questions); DF7 and R1.3 confirmed; DF14 accepted as a limit (SL2).
- **RL9 (Q7 ruling):** no web spec is in flight. This spec may edit `web/src/item/Details.tsx`, `web/src/item/approvals.tsx` (+ css, test), `web/src/form/` (state, SidePanels, text, tests), `web/src/text/history.ts`, `web/src/system/`, `web/src/client/settings.ts`, `web/e2e/axe.spec.ts`, `web/e2e/fake/`, `web/e2e/settings.spec.ts`, `web/e2e/approvals.spec.ts`, `web/e2e/form-create.spec.ts`, `web/e2e/form-edit.spec.ts`, `web/scripts/check-size.mjs` route caps (entry cap untouched). Never hand-edit `web/src/api` (regenerate).

### Deviations

- **DV1 (Q8 ruling, foreman msg_090b8629391e).** Deviation from "no Auto Merge change": a non-human create with an explicit `autoMerge` value is refused `HumanOnly`, as for `autoApprove` (R13). Reason, human 2026-11-28: once ready, the foreman merges only when Auto Merge is on or the human granted the merge; an item value only the human may set. Same create path and rule. Nothing else about Auto Merge changes.

## Differences from Auto Merge

- **DF1 Value type.** Auto Approve is a `DocSet` (subset of three docs), not a bool. Stored: unset or a set (`[]` .. all three). Resolved: `autoApprove: Array<DocKind>`, name and type unchanged.
- **DF2 Create default is all three on (RL7)**, Auto Merge's was off. "Initial default = today's behaviour" (Auto Merge R2.1) gives on. Q3 ruling: initial On, migration mirrors Auto Merge O2 (R2.1, R9).
- **DF3 Default grain.** Item value is per doc; the ruling names one On/Off card. Default is one bool mapped to all three docs or none (Q5).
- **DF4 Per-doc lock.** An Auto Approve entry locks once its doc is approved (`fields.rs:79`). Auto Merge has no lock. Interaction with Use default and a default change: Q6.
- **DF5 Legacy marker.** Never-set legacy Spec stores all three docs (not `false`). An `auto-approve` event in a type-change group does not back a value: today `EditType` to Spec writes all three with an event and FM may retype (`fields.rs:61`, `:172`), so that event is not a human choice (R9.1).
- **DF6 Retype and migrate write on today.** `EditType` to Spec (`fields.rs:172`) and migrate (`migrate.rs:352`) store all three docs; new: unset (R1.6, R4.1).
- **DF7 Create has no actor check on an explicit value** (`transition.rs:150`): FM can create a Spec with its own Auto Approve set today. New: non-H explicit value refused (R1.3). Auto Merge has the same gap, fixed here (Q8 ruling, R13, DV1).
- **DF8 Readers.** Flag `WaitingForeman`/`WaitingHuman` per pending doc and `may_approve` (FM `ApproveDoc`, `RequestChanges`), instead of the merge-permission flag and T14.
- **DF9 Unreadable default reads off**, whatever the initial default (R2.5): the human may have stored off; off routes docs to H.
- **DF10 Flag precompute.** `Derived.other` covers only a flipped Auto Merge default. A second default must keep flags right for both defaults with no item file I/O (R3.5). Design decides how.
- **DF11 CLI create flag takes a value** (`de_set::<DocSet>`, no bare form), so "bare flag keeps on" has no case here; every value keeps its meaning, absent changes from all three to unset (R8.3). `pernix item auto-approve <id>` gains `default`.
- **DF12 PROTOCOL evidence differs:** a newer CLI's create against an older daemon silently stores all three docs (Q1).
- **DF13 Web control.** Today a per-doc checkbox menu (`approvals.tsx` `AutoApprove`) and a per-doc form field with initial all three (`state.ts:118`); Auto Merge was a toggle.
- **DF14 Foreman wake.** A default flip to On does not wake the foreman for docs already pending; Auto Merge was read at verdict time. Accepted as a limit (SL2, RL8).
- **DF15 Web ownership.** The brief named threads-docs-ui as owner of `web/`; Q7 ruling: no web spec is in flight, listed files editable (RL9).
- **DF16 LWW merge.** Per-doc compare (`merge.rs:164`) reads an absent key as no doc, so unset vs `[]` would not conflict (R1.7).

## Goals

- **G1.** Stored Spec Auto Approve has unset or a set; create without a value stores unset.
- **G2.** One stored default, H only, from web UI and CLI; any other actor refused.
- **G3.** Every item read (CLI and UI listener) returns `autoApprove: Array<DocKind>` = `own ?? default`; every rule using Auto Approve uses the resolved value.
- **G4.** A default change moves every unset item at once and no item with its own value; no item file I/O.
- **G5.** Web item detail and create/edit form set Use default or a set and show what the default resolves to; System page sets the default.
- **G6.** No create, retype, migrate or sync path makes a doc resolve to on unless H set the item or the default (RL3).
- **G7.** Existing stores and older daemons keep working per Q2, Q3.
- **G8.** A non-human create with an explicit Auto Approve or Auto Merge value is refused (R1.3, R13).

## Non-goals

- **NG1.** Any change to Auto Merge behaviour, its routes or card, except DV1: the create refusal of a non-human explicit `autoMerge` value (Q8 ruling, foreman msg_090b8629391e, R13).
- **NG2.** Plugin manuals and skills under `src/pernix` and `pernix/`. Manuals read `autoApprove` per item, unchanged.
- **NG3.** Project page UI and any other setting.
- **NG4.** Doc review rules: FM still reads a doc before approving (WM:73). Auto Approve decides only who may approve.
- **NG5.** Watch event on a default change (RL2).
- **NG6.** A generic settings framework (Q4).

## Requirements

### Requirement 1: Tri-state stored item value

**User Story:** As the human, I want an item to store Auto Approve only when I set it, so that unset items follow the default.

#### Acceptance Criteria

1. WHEN a Spec is created without an Auto Approve value (web form left at Use default, CLI without `--auto-approve`, API body without or with null `autoApprove`) THEN the store SHALL write it unset and SHALL NOT write the default's value.
2. WHEN H creates a Spec with an explicit set THEN the store SHALL write that set and history SHALL record one `auto-approve` event from unset to that set right after `Created`, in the same command group (Auto Merge D4).
3. IF an actor other than H (FM, other agent, System) creates a Spec with an explicit `autoApprove` set (empty included) THEN create SHALL be refused `HumanOnly { action: SetAutoApprove }` and nothing SHALL be minted (DF7).
4. WHEN H sets an item to Use default or a set THEN the stored value SHALL be unset or that set, and history SHALL record one `auto-approve` event whose from and to are each a set or unset.
5. IF the actor is not H THEN set SHALL be refused `HumanOnly { action: SetAutoApprove }`; IF the item is One-Off THEN `SpecOnly { action: SetAutoApprove }`; nothing SHALL change on refusal (today).
6. WHEN `EditType` changes the type THEN to Spec the stored value SHALL become unset, to One-Off the empty set (`autoApprove: []`, today's One-Off form); history SHALL record an event only when the stored value changes (Auto Merge DV4).
7. WHEN an item in each state (unset, `[]`, one doc, all three) is saved, loaded and saved again THEN files SHALL be byte-identical; LWW merge SHALL detect concurrent changes of the stored value as a field conflict, unset counted as a value distinct from `[]` (DF16).
8. WHEN an old client sends `SetAutoApprove { set: [..] }` or `CreateItem` with a list THEN the daemon SHALL accept it with today's meaning; `set: null` SHALL mean Use default and a missing `set` SHALL be refused (Auto Merge DV-F4).

### Requirement 2: Stored default

**User Story:** As the human, I want one default for Auto Approve that only I can change, so that I control unset items without touching each one.

#### Acceptance Criteria

1. IF no default is stored THEN the default SHALL be On = all three docs (today's behaviour, model-rules R2.2, Q3 ruling).
2. WHEN H sets the default to on or off (UI route or CLI) THEN it SHALL be stored at once, served on the next read and survive daemon restart, in `<data>/settings.json` key `autoApproveDefault` beside `inProgressLimit` and `autoMergeDefault`, machine-local, never committed (Q4).
3. IF the actor is not H THEN set SHALL be refused `HumanOnly { action: SetAutoApprove }` and nothing SHALL change.
4. IF the set body is anything other than on or off THEN it SHALL be refused `BadRequest`, nothing changed.
5. WHEN the stored `autoApproveDefault` is unreadable THEN the daemon SHALL use off, keep the file unchanged and log `pernixd: settings.json autoApproveDefault unreadable, using off` (DF9).
6. WHEN the default changes THEN the daemon SHALL log `settings auto-approve-default <old> -> <new> by <actor>` and store `changedBy`/`changedAt`, the System card SHALL show them, and no item history SHALL be written; setting the current value SHALL be a no-op (Auto Merge DV-F6).
7. WHEN either default or the in-progress limit is saved THEN the other keys SHALL keep their values.

### Requirement 3: Resolved read

**User Story:** As an agent, I want `autoApprove` to stay one list per item, so that I check each item without knowing a default exists.

#### Acceptance Criteria

1. WHEN any actor reads an item over the CLI or UI listener THEN `autoApprove` SHALL be the own set, else the default's set (on = `[requirements, design, tasks]`, off = `[]`), name and type unchanged.
2. IF the item is One-Off THEN `autoApprove` SHALL be `[]` (today).
3. WHEN the CLI listener serves an item THEN its JSON SHALL carry no own-value or default key; the UI listener SHALL carry the own value and the default as optional fields (Auto Merge DV2).
4. WHEN rules compute the pending-doc flag (`WaitingForeman` vs `WaitingHuman`) or `may_approve` (FM `ApproveDoc`, `RequestChanges`) THEN they SHALL use the resolved set.
5. WHEN H changes the default THEN every unset item SHALL resolve to the new set on the next read and its flags SHALL recompute; items with their own value SHALL be unchanged; no item file SHALL be read or written; open web views SHALL update through the event stream without reload.
6. IF an item is sealed THEN its files SHALL stay byte-identical whatever the default (K8).
7. WHEN FM approves or requests changes on a doc while H changes the default THEN the check SHALL use the value from before or after the change, never a mix, and an FM approval checked after a change to off SHALL be refused `HumanOnly` (Auto Merge race test, seam, no sleep).

### Requirement 4: No on without the human (RL3)

**User Story:** As the human, I want the foreman to approve a doc only when I chose that, so that no path grants it the gate by itself.

#### Acceptance Criteria

1. WHEN an item is made a Spec by any path (web create form, web edit form retype One-Off -> Spec, CLI `pernix item create`, CLI `pernix item edit --type spec`, API create body, API `edit-type`, migrate, load of an item synced from an older daemon) THEN its resolved set SHALL contain a doc only if H stored it on the item or the default is on. Each path SHALL have its own test asserting stored value, resolved value and, for web paths, the shown value.
2. WHEN the web create or edit form shows Auto Approve THEN the shown choice SHALL equal what submit stores and what the daemon then resolves (Auto Merge review G1 class).
3. WHEN FM approves a doc `--via auto-approve` and the doc is not in the resolved set THEN it SHALL be refused `HumanOnly` (today, resolved).
4. WHEN migrate creates a Spec THEN it SHALL store unset; a One-Off SHALL store `[]`.

### Requirement 5: Approved-doc lock (Q6)

**User Story:** As the human, I want an approved doc's Auto Approve entry to stay locked, so that the approval record stays explained.

#### Acceptance Criteria

1. WHEN H sets an item value (a set or Use default) and the resolved entry of an approved doc would change THEN it SHALL be refused `FieldLocked { field: AutoApprove(doc) }`, nothing changed.
2. WHEN H changes the default THEN it SHALL NOT be refused for any item; an approved doc of an unset item SHALL follow the new default, which matters only after that doc is reset (re-upload or changes requested).

### Requirement 6: Web item control

**User Story:** As the human, I want to set an item to Use default or my own docs and see what the default gives, so that I override only the items I choose.

#### Acceptance Criteria

1. WHEN H views a writable Spec item THEN item detail SHALL offer Use default and the per-doc choice (Q5), SHALL state in plain words what the default currently gives (e.g. `Use default (currently On)`, `Use default (currently Off)`), and SHALL send the matching command.
2. WHEN the item is not writable or the viewer cannot set it THEN item detail SHALL show the own docs or Use default with what the default gives in plain words, read-only.
3. WHEN the create form opens for a Spec, or the edit form retypes a One-Off to Spec, THEN Auto Approve SHALL start at Use default; submitting it unchanged SHALL create unset or send no `set-auto-approve`.
4. IF the item is One-Off THEN the control SHALL stay hidden (today).
5. WHEN the daemon gives no own value or default (older daemon, settings route 404) THEN the control and form SHALL offer the per-doc choice only, without Use default (Auto Merge DV-F7, DV-G6).
6. WHEN history shows an `auto-approve` event with unset on either side THEN the text SHALL name it Use default; no UI text SHALL show an internal state name (`unset`, `null`, `own`).
7. WHEN the item control changes THEN it SHALL live in the existing lazy `./approvals` chunk; entry bytes SHALL be measured and any growth SHALL wait for the foreman ruling via the coordinator (RL4).
8. WHEN `web/e2e/axe.spec.ts` runs THEN it SHALL scan the item control (menu open, read-only) and the form group in light and dark, and stay green.

### Requirement 7: Web default card

**User Story:** As the human, I want to set the default from the UI, so that I change it without the CLI.

#### Acceptance Criteria

1. WHEN H opens the System page THEN a second card after the Auto Merge default card SHALL show the current default, what it means in plain words, who changed it when, and let H set On or Off, loaded in the existing lazy System chunk (RL4).
2. WHEN the set is refused or fails THEN the card SHALL show the refusal text or a failure toast and keep the old value.
3. WHEN the set succeeds THEN open item views of unset items SHALL show the new resolved docs without reload.
4. WHEN `web/e2e/axe.spec.ts` runs THEN it SHALL scan the card in light and dark and stay green.

### Requirement 8: CLI parity (K14)

**User Story:** As the human, I want the CLI to do what the UI does, so that K14 holds.

#### Acceptance Criteria

1. WHEN the default route is added THEN `pernix settings auto-approve` SHALL read the default and `pernix settings auto-approve on|off` SHALL set it, H only, and `crates/pernix-cli/tests/parity.rs` SHALL pass.
2. WHEN `pernix item auto-approve <id> <a,b,c>|none|default` runs THEN it SHALL store that set, `[]` or unset, H only.
3. WHEN `pernix item create` runs with `--auto-approve <a,b,c>` or `--auto-approve none` THEN the item SHALL store that set or `[]` (today's meaning); without the flag THEN unset (DF11).
4. WHEN `tests/unit/pernix-skill.test.mjs` and `tests/unit/pernix-manuals.test.mjs` run THEN they SHALL stay green with no edit under `src/pernix` or `pernix/` (no manual or skill create line passes `--auto-approve` or `--auto-merge`, Introduction).

### Requirement 9: Existing stored items (Q3)

**User Story:** As the human, I want items created before this change to follow the default unless I set them, so that changing the default reaches them.

#### Acceptance Criteria

1. WHEN the daemon loads an item in today's format THEN a non-terminal Spec storing all three docs with no backing `auto-approve` event SHALL load unset; an event backs the value only when it is not in a type-change group (DF5); every other item SHALL keep its stored set. No history event SHALL be written; the item's first save SHALL write the decided form.
2. IF an item is sealed or terminal THEN it SHALL NOT be converted (K8).
3. WHEN the rule runs twice THEN the second run SHALL change nothing.
4. WHEN the rule runs with the default at its initial value THEN one test SHALL compare the resolved set of every fixture item (Spec and One-Off; all three, `[]`, one doc; never set; H-set; FM-retyped; sealed; terminal) before and after, and every one SHALL be identical (Q3 ruling).

### Requirement 10: Older daemon on the synced branch (Q2)

**User Story:** As the human, I want an older `pernixd` on another clone never to damage items it cannot parse, so that upgrading is safe.

#### Acceptance Criteria

1. WHEN an older `pernixd` (main `7a300eb`) fetches or merges items with no `autoApprove` key or an `auto-approve` history line with `null` THEN it SHALL treat them read-side only: no rewrite, quarantine, commit, push or seal; a diverged merge SHALL keep the remote item dir byte for byte. Proven by a probe test against base store code, first task, before any format change.
2. IF R10.1 cannot be proven THEN store `SCHEMA` SHALL bump to 2 so older daemons refuse writes (store R1.6).
3. WHEN the probe result is known THEN the coordinator SHALL tell the foreman which outcome holds before the format task lands; a red probe SHALL never merge and no `#[ignore]` SHALL reach main.

### Requirement 11: Wire and generated types

**User Story:** As a client author, I want old and new clients to keep decoding or refuse cleanly, so that nothing breaks silently across versions.

#### Acceptance Criteria

1. WHEN wire types change THEN `PROTOCOL` SHALL move 4 -> 5 (Q1 ruling), and a CLI and daemon of protocol 4 and 5 SHALL refuse each other with the mismatch line in both directions, tested as in #39; every new response field SHALL be optional, no field removed or renamed, `ItemView.autoApprove` SHALL stay `Array<DocKind>`.
2. WHEN generated `web/src/api/*.ts` change THEN they SHALL be regenerated from Rust in the same commit, never hand-edited, at most 8 new files per commit.

### Requirement 12: Test safety

**User Story:** As the human, I want every test isolated, so that nothing touches my machine.

#### Acceptance Criteria

1. WHEN any test or gate runs THEN it SHALL use scratch HOME and data dirs, env without `CLAUDE_CONFIG_DIR` and `ORCA_*`, fakes for every external binary (never real `orca`, `gh`, `claude`, `agy`, `opencode`), loopback ephemeral ports and a hard timeout; `crates/pernix-svc/tests/tripwire.rs` and `web/scripts/check-pm.test.mjs` SHALL stay green.

### Requirement 13: Who may set Auto Merge at create, retype and migrate (DV1)

**User Story:** As the human, I want only me to give an item its Auto Merge value, so that the foreman merges without a grant only when I chose that.

#### Acceptance Criteria

1. IF an actor other than H (FM, other agent, System) creates a Spec with an explicit `autoMerge` value (true or false) THEN create SHALL be refused `HumanOnly { action: SetAutoMerge }` and nothing SHALL be minted; tested in rules and over the API route for an agent and System.
2. WHEN H creates a Spec with or without `autoMerge`, or any actor creates one without it (absent or null) THEN the result SHALL be today's: explicit value stored with its event, absent stored unset.
3. WHEN FM retypes an item with `EditType` THEN its stored Auto Merge SHALL become unset (to Spec) or `false` (to One-Off), never an own `true`; tested for FM in both directions.
4. WHEN migrate creates items THEN a Spec SHALL store Auto Merge unset and a One-Off `false`, never an own `true`; tested over a migrate fixture.

## Non-Functional Requirements

### Code Architecture and Modularity
- One resolution function used by every read and rule site, beside `Item::auto_merge_resolved`; rules stay pure (default through `pernix_rules::Board`, as `auto_merge_default`).
- Default storage in the existing `settings.rs`; no new store crate surface beyond the tri-state field.

### Performance
- Resolution allocation-free, O(1) per read; default held in memory (K18).
- Default change: no item file I/O (R3.5).

### Security
- Set default and item value H only, checked in the daemon, never in the UI alone; create with an explicit Auto Approve or Auto Merge value H only (R1.3, R13.1).
- Request bodies validated at the route.

### Reliability
- Default write atomic (existing `write_atomic`).
- Unreadable settings never block item reads and read off (R2.5).

### Usability
- Use default always shows what it gives, in plain words.
- Texts follow existing `web/src/text/` tone.

## Stated limits

- **SL1.** The default is machine-local; another machine's daemon resolves unset items with its own default.
- **SL2 (DF14, accepted RL8).** No watch event and no foreman wake on a default change. A doc already pending when H flips the default to On stays waiting until the foreman's next read of that item; a flip to Off takes effect at once, since every FM approval is checked at command time (R3.7).
- **SL3.** A web tab opened before the upgrade keeps the old bundle until reload; its create form posts all three docs explicitly, so the item stores its own set (Auto Merge G16 class).
- **SL4.** If R10.1 holds as for Auto Merge: Specs the new daemon creates or sets are unreadable on an older daemon's clone; upgrade `pernix` and `pernixd` together on every clone.
- **SL5 (Q3 ruling).** A Spec the human explicitly created with all three docs has no history event today, so it converts to unset like a never-set Spec and follows a later default change. The default starts On; the foreman tells the human at merge what Off does.

## Resolved questions

Rulings: foreman msg_090b8629391e.

1. [x] **Q1 PROTOCOL 4 -> 5?** Ruling: O1, `PROTOCOL` 4 -> 5 with both-direction mismatch tests as in #39 (R11.1). Evidence for the bump, on a mixed CLI and daemon that both speak 4:
   - Newer CLI, older daemon (main `7a300eb`): `pernix item create` without `--auto-approve` sends no `autoApprove` (`crates/pernix-cli/src/build.rs:762`); the older daemon stores `unwrap_or(DocSet::ALL)` (`transition.rs:151`), so Use default silently becomes all three docs (breaks RL3, no error).
   - Newer CLI, older daemon: `pernix item auto-approve <id> default` sends `set: null`; `SetAutoApprove { set: DocSet }` (`command.rs:118`) fails to decode, 400.
   - Older CLI, newer daemon: `pernix item show` decodes typed `ItemView` history (`crates/pernix-cli/src/out.rs:549`); an `auto-approve` line with `from: null` fails `Op::AutoApprove { from: DocSet }`. `pernix watch` is not affected: `line.rs` decodes only `start-requested` from an op.
2. [x] **Q2 Older-daemon probe.** Ruling: O1, probe first on base `7a300eb` store code; result to the foreman before any format lands; no `#[ignore]` reaches main (R10). Fixtures via a third clone (raw git): (a) `item.md` without the `autoApprove:` line (base `item_io.rs:407`); (b) `history.jsonl` `auto-approve` line with `"from":null` (base `lines.rs:547`). Cases new on B, already synced, diverged.
3. [x] **Q3 Initial default and migration.** Ruling: O1, initial default On (all three docs), today's behaviour (model-rules R2.2), so no item's resolved value changes at upgrade; the brief's "initial off" is withdrawn. Conversion mirrors Auto Merge O2 (R9.1); identity test over every fixture item (R9.4). Limit SL5. The foreman tells the human at merge that the default starts On and what Off does.
4. [x] **Q4 One shared settings mechanism.** Ruling: O1, extend `settings.rs`: key `autoApproveDefault` (shape of `autoMergeDefault`), one `Settings` field, route pair `GET|PUT /api/settings/auto-approve`, one CLI subcommand (R2.2, R8.1). No generic registry (NG6).
5. [x] **Q5 Default grain and item control.** Ruling: O1, default is one bool: On = all three docs, Off = none; item own value stays any subset; item menu and form offer Use default (currently On|Off) plus the three doc rows (R3.1, R6.1).
6. [x] **Q6 Approved-doc lock with Use default.** Ruling: O1, R5 as written: an item edit compares resolved entries and refuses a change on an approved doc; a default change is never refused.
7. [x] **Q7 Web files.** Ruling: O1, no web spec is in flight; the files in RL9 may be edited; never hand-edit `web/src/api`.
8. [x] **Q8 Auto Merge create gap.** Ruling: O2 narrowed: fixed here (R13, DV1). A non-human create with an explicit `autoMerge` value is refused `HumanOnly` like `autoApprove` (R1.3); absent stays unset; nothing else about Auto Merge changes. Retype and migrate checked for who may set (R13.2, R13.3).
