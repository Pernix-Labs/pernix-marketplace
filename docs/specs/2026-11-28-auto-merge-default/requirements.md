---
status: approved
createdAt: 2026-11-28T11:44:53Z
updatedAt: 2026-11-28T15:48:57Z
approvedAt: 2026-11-28T11:49:30Z
---

# Requirements: Auto Merge default (tri-state item value, human-set default)

**Spec ID:** 2026-11-28-auto-merge-default
**Author:** architect worker, task_2bdf88f233a0

## Introduction

Plan P79. Human 2026-11-28 (th_eca0a652d6), verbatim: "auto-merge is a toggle on each individual item yes, but I also want to have control over the \"default\" for new items when this field is not specified. I should be able to set the default from the UI." and "when auto-merge is not specified on an item, the default is not set either. the field stays null/empty. I am talking about how it is stored in our storage layer. not how the agent sees it. when the agents requests to read an item they do see the default as a fallback (item.autoMerge ?? defaults.autoMerge). the agent is unaware of the default, they just check each item individually. what this allows me to do is override the default for specific items without affecting others as well as it allows me to change the default after items have been created".

Stored item Auto Merge becomes tri-state (unset, on, off). One stored default, human-only, set from web UI. Every read returns resolved `own ?? default` as `autoMerge: bool`, name and type unchanged.

Today (main `9e28699`):
- `Item.auto_merge: bool` (`crates/pernix-model/src/item.rs`), `ItemView.auto_merge: bool` (`crates/pernix-model/src/wire.rs`; brief said pernix-api, actual file is pernix-model). No null, no default.
- `CreateItem.auto_merge: bool` (`crates/pernix-model/src/command.rs`); create stores `spec && cmd.auto_merge` (`crates/pernix-rules/src/transition.rs`). CLI `pernix item create --auto-merge` is a bare bool flag, absent = `false` (`crates/pernix-cli/src/cli.rs`), so every CLI-created item stores explicit `false`.
- `CommandKind::SetAutoMerge { on: bool }`: Spec only (`SpecOnly`), H only (`HumanOnly`) (`crates/pernix-rules/src/fields.rs`). CLI `pernix item auto-merge <id> on|off`. `EditType` resets to `false`, history `AutoMerge { from: true, to: false }`.
- History `Op::AutoMerge { from: bool, to: bool }` (`crates/pernix-model/src/history.rs`, `crates/pernix-store/src/lines.rs`).
- Store `item.md` frontmatter `autoMerge: true|false`, key required (`crates/pernix-store/src/item_io.rs`); unknown key or bad scalar -> `Corrupt` (store R2.6). LWW merge compares `autoMerge` per field (`crates/pernix-store/src/merge.rs`). `pernix.toml` `schema = 1` (`crates/pernix-store/src/worktree.rs`); `> 1` -> `SchemaTooNew` on writes, reads continue (store R1.6).
- Rule readers: flag `WaitingHuman/MergePermission` when `!item.auto_merge` (`crates/pernix-rules/src/flags.rs`); T14 `Pre::MergePermission` = `item.auto_merge || pr.permission` (`crates/pernix-rules/src/deps.rs`).
- Daemon-global setting precedent: in-progress limit, `<data>/settings.json` `{"inProgressLimit":n}`, machine-local, never committed, `GET|PUT /api/limit`, System page card `web/src/system/Limit.tsx` (assignee-start FD9-FD11).
- Web: item detail toggle `web/src/item/Details.tsx`, create/edit form `web/src/form/SidePanels.tsx` + `web/src/form/state.ts` (default `false`).
- Route parity test `crates/pernix-cli/tests/parity.rs`: every non-UI-only route needs a CLI form.

Source keys: **K** = charter (foreman plan.md), **PR** = proposal.md, **WM** = research/workflow-model.md.

## Alignment with Product Vision

- K11 + P41 ruling Q7 b: Auto Merge toggle beside Auto Approve, per Spec item. Kept; default only fills unset.
- K12: every change of an item's stored value stays in item history.
- K14: everything the UI does, the CLI does (R7).
- K8: sealed items never rewritten (R3.6, R8).
- K18: resolution allocation-free on the read path.

## Rulings and deviations

### Binding rulings

- **RL1 (human 2026-11-28, th_eca0a652d6):** "the indipendent review and reqs check have nothing to do with the auto merge switch / the foreman must always follow these rules before presenting a PR as \"ready\" / [...] if auto-merge is on the foreman can merge witohut waiting for me. if not, PR waits for my grant or merge" (R4).
- **RL2 (foreman brief):** default changed by H only, same rule as `SetAutoMerge` today.
- **RL3 (foreman brief):** agents and CLI read resolved bool, name `autoMerge`, type bool. Plugin spec M2 (P77) reads `autoMerge` per item.
- **RL4 (foreman brief):** web entry bundle ~120 B under 40 960 B cap. Default control in lazy chunk. Entry gains nothing beyond dep-list names; any entry growth -> coordinator asks foreman with measured bytes first.
- **RL5 (foreman brief):** LIVE ORCA FORBIDDEN. No test calls real `orca`, `gh`, `claude`, `agy`, `opencode`, touches real repos, `~/.pernix` or foreman state. Scratch HOME and data dirs, fakes only.
- **RL6 (foreman brief):** older daemon on synced branch treats what it cannot parse read-side only (migrate closeout rule), else bump store `SCHEMA` (R9).
- **RL7 (human):** pnpm only, Preact kept, never trade function for bundle size. `record-ci` roles unchanged.
- **RL8 (foreman msg_6c817e47989e):** requirements approved with rulings Q1-Q11 (see Resolved questions).
- **RL9 (standing UI text rule):** no internal state names in UI text. Item control reads On / Off / Use default and shows what the default currently resolves to in plain words.
- **RL10 (Q9 ruling):** this spec may edit `web/src/item/Details.tsx`, `web/src/form/` (state, SidePanels, text), `web/src/text/history.ts`, `web/src/system/`, `web/src/client/`, `web/e2e/axe.spec.ts`. Never hand-edit `web/src/api` (regenerate).

### Deviations

- **DV1.** Brief locates `ItemView` in `crates/pernix-api` wire.rs. Actual: `crates/pernix-model/src/wire.rs`. No product effect.
- **DV2.** K14 parity gap (Q8 ruling): the CLI listener carries only resolved `autoMerge`; the item's own value and the default are UI-listener item fields, so a CLI item read cannot show whether an item is unset. Human: "the agent is unaware of the default, they just check each item individually". The CLI reads the default itself through `pernix settings auto-merge` (R7.1).
- **DV3.** R10.1 amended: `PROTOCOL` 3 -> 4 (foreman msg_69d1b9de0bd7, review r1 F2): a mixed-version CLI and daemon otherwise pass the handshake and then break (older CLI fails to decode auto-merge history with `null`; newer CLI sends `autoMerge`/`on` `null` an older daemon refuses); now they refuse with the protocol mismatch line.
- **DV4.** R1.5 amended by foreman msg_69d1b9de0bd7 (F5): EditType to One-Off stores false (`autoMerge: false`), to Spec stores unset; an event only when the stored value changes.

## Goals

- **G1.** Stored Spec item Auto Merge has three states (unset, on, off); create without a value stores unset.
- **G2.** One stored default, initial off, set by H from web UI and CLI; any other actor refused.
- **G3.** Every item read (CLI and UI listener) returns `autoMerge: bool` = `own ?? default`; every rule using Auto Merge uses the resolved value.
- **G4.** Changing the default changes the resolved value of every unset item at once and of no item with its own value; no item file written.
- **G5.** Web item detail and create/edit form set On, Off or Use default and show what default resolves to; System page sets the default.
- **G6.** Existing stores and older daemons keep working per Q3, Q4.

## Non-goals

- **NG1.** Plugin manuals and skills under `src/pernix`. Owned by P77 (M2), reads `autoMerge` per item.
- **NG2.** Auto Approve default or any Auto Approve change. Not asked; closeout question for the human (Q2).
- **NG3.** Any other setting.
- **NG4.** Changes to review, QA, CI, verdict or grant-merge gates. RL1: Auto Merge only decides who merges after them.
- **NG5.** Watch notifications for default changes (Q11 ruling). A change takes effect for an agent at its next item read (SL2).

## Requirements

### Requirement 1: Tri-state stored item value

**User Story:** As the human, I want an item to store Auto Merge only when I set it, so that unset items follow the default.

#### Acceptance Criteria

1. WHEN a Spec item is created without an Auto Merge value (web form left at Use default, CLI without flag, API body without or with null `autoMerge`) THEN the store SHALL write it unset and SHALL NOT write the default's value.
2. WHEN a Spec item is created with `autoMerge` true or false THEN the store SHALL write that value.
3. WHEN H sets an item to On, Off or Use default THEN the stored value SHALL be on, off or unset, and history SHALL record one `auto-merge` event with from and to each one of on, off, unset.
4. IF the actor is not H THEN set SHALL be refused `HumanOnly { action: SetAutoMerge }`; IF the item is One-Off THEN `SpecOnly { action: SetAutoMerge }`; nothing SHALL change on refusal (today's rules).
5. WHEN `EditType` changes the type THEN the stored value SHALL become unset, and history SHALL record the old value only when it was set. Amended by DV4.
6. WHEN an item with each of the three states is saved, loaded and saved again THEN files SHALL be byte-identical; LWW merge SHALL detect concurrent changes of the stored value as a field conflict as today, unset counted as a value.
7. WHEN an old client sends `SetAutoMerge { on: bool }` or `CreateItem` with bool `autoMerge` THEN the daemon SHALL accept it with today's meaning.

### Requirement 2: Stored default

**User Story:** As the human, I want one default for Auto Merge that only I can change, so that I control unset items without touching each one.

#### Acceptance Criteria

1. IF no default is stored THEN the default SHALL be off (today's behaviour).
2. WHEN H sets the default to on or off (UI route or CLI) THEN it SHALL be stored at once, served on the next read and survive daemon restart; stored daemon-global in `<data>/settings.json` beside `inProgressLimit`, machine-local, never committed (Q1).
3. IF the actor is not H (foreman, other agent, System) THEN set SHALL be refused with a human-only refusal naming the action, and nothing SHALL change.
4. IF the set body is anything other than on or off THEN it SHALL be refused `BadRequest`, nothing changed.
5. WHEN the stored default is unreadable THEN the daemon SHALL use off, keep the file unchanged and report it the way the in-progress limit reports its settings file.
6. WHEN the default changes THEN the daemon SHALL log `settings auto-merge-default <old> -> <new> by <actor>` and store `changedBy`/`changedAt` with the default, and the System card SHALL show them (Q5); no item history SHALL be written.

### Requirement 3: Resolved read

**User Story:** As an agent, I want `autoMerge` to stay one bool per item, so that I check each item without knowing a default exists.

#### Acceptance Criteria

1. WHEN any actor reads an item over the CLI or UI listener THEN `autoMerge` SHALL be `own ?? default`, name and type unchanged.
2. IF the item is One-Off THEN `autoMerge` SHALL be false (Q6: Auto Merge and its default stay Spec-only).
3. WHEN the CLI listener serves an item THEN its JSON SHALL carry no own-value or default key (Q8, DV2); the UI listener SHALL carry the own value and the default as optional fields.
4. WHEN rules compute the `WaitingHuman/MergePermission` flag or T14 `Pre::MergePermission` THEN they SHALL use the resolved value.
5. WHEN H changes the default THEN every unset item SHALL resolve to the new value on the next read and its flags SHALL recompute; items with their own value SHALL be unchanged; no item file SHALL be written; open web views SHALL update through the event stream without reload.
6. IF an item is sealed THEN its files SHALL stay byte-identical whatever the default (K8); its read value follows R3.1.

### Requirement 4: Merge ruling kept (RL1)

**User Story:** As the human, I want Auto Merge to decide only who merges, so that review and requirement checks always happen first.

#### Acceptance Criteria

1. WHEN the resolved value is on AND review, QA, CI and verdict preconditions of T14 pass THEN the foreman SHALL be allowed to merge without a grant.
2. WHEN the resolved value is off THEN T14 SHALL require merge permission (grant) as today, and the merge-permission flag SHALL show.
3. WHEN the resolved value changes THEN no other precondition, gate or flag than merge permission SHALL change.

### Requirement 5: Web item control

**User Story:** As the human, I want to set an item to On, Off or Use default and see what the default gives, so that I override only the items I choose.

#### Acceptance Criteria

1. WHEN H views a writable Spec item THEN item detail SHALL offer On, Off and Use default, SHALL state in plain words what the default currently resolves to (e.g. `Use default (currently Off)`), and SHALL send the matching command (RL9).
2. WHEN the item is not writable or the viewer cannot set it THEN item detail SHALL show On, Off or Use default with the current resolved default in plain words, read-only.
3. WHEN the create or edit form opens for a Spec THEN Auto Merge SHALL start at Use default; submitting it unchanged SHALL create unset or send no command.
4. IF the item is One-Off THEN the control SHALL stay hidden (today).
5. WHEN the item control changes THEN entry chunk bytes SHALL be measured; any growth SHALL wait for the coordinator's foreman ruling (RL4).
6. WHEN history shows an `auto-merge` event with unset on either side THEN the text SHALL name it Use default; no UI text SHALL show an internal state name (`unset`, `null`, `own`) (RL9).
7. WHEN `web/e2e/axe.spec.ts` runs THEN it SHALL scan the item control in every state (settable and read-only) in light and dark, and stay green.

### Requirement 6: Web default control

**User Story:** As the human, I want to set the default from the UI, so that I change it without the CLI.

#### Acceptance Criteria

1. WHEN H opens the System page THEN a card next to the in-progress limit card SHALL show the current default and let H set On or Off (Q10), loaded in a lazy chunk, entry gaining at most dep-list names (RL4); entry bytes SHALL be measured and any growth asked before it lands.
2. WHEN the set is refused or fails THEN the card SHALL show the refusal text and keep the old value.
3. WHEN the set succeeds THEN open item views of unset items SHALL show the new resolved value without reload.
4. WHEN `web/e2e/axe.spec.ts` (WCAG 2.1 A/AA) runs THEN it SHALL scan the default card in light and dark and stay green.

### Requirement 7: CLI parity (K14)

**User Story:** As the human, I want the CLI to do what the UI does, so that K14 holds.

#### Acceptance Criteria

1. WHEN the default route is added THEN `pernix settings auto-merge` SHALL read the default and `pernix settings auto-merge on|off` SHALL set it, H only (others refused per R2.3), and `crates/pernix-cli/tests/parity.rs` SHALL pass.
2. WHEN `pernix item auto-merge <id> on|off|default` runs THEN it SHALL store on, off or unset, H only (R1.4).
3. WHEN `pernix item create` runs with bare `--auto-merge` (no value) THEN the item SHALL be created on (today's meaning, Q7); with `--auto-merge on` or `--auto-merge off` THEN on or off; without the flag THEN unset.
4. WHEN `tests/unit/pernix-skill.test.mjs` (skill-vs-CLI) runs THEN it SHALL stay green with no edit to the skill under `src/pernix`.

### Requirement 8: Existing stored items

**User Story:** As the human, I want items created before this change to follow the default unless I set them, so that changing the default reaches them (Q3).

#### Acceptance Criteria

1. WHEN the daemon opens a store with items in today's format THEN non-terminal Spec items with `autoMerge: false` and no `auto-merge` history event SHALL become unset; every other item SHALL keep its value (Q3 O2). No history event SHALL be written for the conversion.
2. IF an item is sealed THEN it SHALL NOT be converted (K8).
3. WHEN conversion runs twice THEN the second run SHALL change nothing.
4. WHEN conversion runs with the default off THEN resolved `autoMerge` of every fixture item (Spec and One-Off, on, off, never-set, history-set, sealed) SHALL be identical before and after, proven by one test (Q3).

### Requirement 9: Older daemon on the synced branch (RL6)

**User Story:** As the human, I want an older `pernixd` on another clone never to damage items it cannot parse, so that upgrading is safe.

#### Acceptance Criteria

1. WHEN an older `pernixd` (main `9e28699`) fetches or merges items with unset Auto Merge or tri-state history THEN it SHALL treat them read-side only: no rewrite, quarantine, commit, push or seal because of them; a diverged merge SHALL keep the remote item dir byte for byte. Proven by a test against today's store code.
2. IF R9.1 cannot be proven THEN store `SCHEMA` SHALL bump to 2 so older daemons refuse writes (store R1.6) (Q4).
3. WHEN the R9.1 test result is known THEN the coordinator SHALL tell the foreman which outcome holds (no bump or `SCHEMA` 2) before the fix lands.

### Requirement 10: Wire and generated types

**User Story:** As a client author, I want old and new clients to keep decoding, so that nothing breaks across versions.

#### Acceptance Criteria

1. WHEN wire types change THEN `PROTOCOL` SHALL stay (amended by DV3: 3 -> 4), every new response field SHALL be optional, no field removed or renamed, `ItemView.autoMerge` SHALL stay `boolean`.
2. WHEN generated `web/src/api/*.ts` change THEN they SHALL be regenerated from Rust in the same commit, never hand-edited, at most 8 new files per commit.

### Requirement 11: Test safety

**User Story:** As the human, I want every test isolated, so that nothing touches my machine.

#### Acceptance Criteria

1. WHEN any test or gate runs THEN it SHALL use scratch HOME and data dirs, fakes for every external binary, loopback ephemeral ports, a hard timeout; `crates/pernix-svc/tests/tripwire.rs` and the check-pm test SHALL stay green.

## Non-Functional Requirements

### Code Architecture and Modularity
- Resolution in one function used by every read and rule site; rules stay pure (default passed in context like `Ctx.cap`).
- Default storage beside existing daemon settings, no new store crate surface beyond the tri-state field.

### Performance
- Resolution allocation-free, O(1) per read; default held in memory, not read from disk per request (K18).
- Default change: no item file I/O; flag recompute over unset items only.

### Security
- Set default H only, checked in the daemon, never in the UI alone.
- Request bodies validated at the route.

### Reliability
- Default write atomic (write then rename), like `settings.json` today.
- Unreadable settings never block item reads (R2.5).

### Usability
- Use default always shows what it resolves to.
- Texts follow existing `web/src/text/` tone.

## Stated limits

- **SL1 (Q1).** The default is machine-local. Another machine's daemon resolves unset items with its own default.
- **SL2 (Q11).** No watch event on a default change. It takes effect for an agent at its next item read; the foreman manual (P77) reads `autoMerge` at verdict time.

## Closeout

- **What the human should know:** SL1, SL2; R9 outcome: no `SCHEMA` bump (R9 probe c5faa6c proves an older daemon read-side only).
  - **Older daemon on another clone:** readable by an older daemon are One-Offs and only those Spec items whose Auto Merge value and history come entirely from an older daemon. Every Spec the new daemon creates or sets is unreadable there (read-side only, R9 probe c5faa6c): created without a value, set to Use default, type-edited to Spec, migrated, legacy open Specs after their first new-daemon save, and also a create with a value or any set on an unset item, which append an `auto-merge` event with `"from":null` that the older `lines.rs` (`from: bool`) rejects. History is append-only, so such an item stays `Corrupt` there for good. Hence upgrade `pernix` and `pernixd` together on every clone; a mixed CLI and daemon refuse with the protocol mismatch line (DV3).
  - **Downgrade:** the older daemon renames a `settings.json` without `inProgressLimit` to `.bad-<ms>`, and its in-progress limit set rewrites the file without `autoMergeDefault`, so the default resets to off until the human sets it again (design EH7).
  - **Limit (legacy round trip):** a legacy Spec created On by an old daemon, then type-edited to One-Off and back by an old daemon, keeps an `auto-merge` true -> false event, so it loads as Off, not Use default. Safe direction: the foreman asks before merging.
  - **Pre-existing (G16):** the web never checks the `/healthz` protocol, so a tab opened before the upgrade keeps the old bundle until reload; its create form posts `autoMerge: false`, which pins new Specs Off.
  - **Entry bundle:** 40889 of 40960 B (71 B remain). The growth driver is the dep-list part of the entry (foreman msg_32a6c64e5e7c). The foreman rules on the entry cap before the next web spec.
  - **Pre-existing e2e flakes seen:** `drag.spec.ts:581` (3/20 on 0c3f82d), `perf.spec.ts:163` B5.
- **Question for the human (Q2):** do you want an Auto Approve default as well? Foreman puts it to the human at merge.

## Resolved questions

Rulings: foreman msg_6c817e47989e.

1. [x] **Q1 Where the default lives.** Ruling: daemon-global, `<data>/settings.json`. Limit recorded as SL1 (R2.2).
2. [x] **Q2 Auto Approve default.** Ruling: not here; closeout question for the human (NG2, Closeout).
3. [x] **Q3 Migration of existing items.** Ruling: O2, no conversion history event; resolved-unchanged test over every fixture item (R8.1, R8.4).
4. [x] **Q4 Older daemon compatibility.** Ruling: test against main `9e28699` store code proves read-side only, else `SCHEMA` 2; coordinator tells foreman which before the fix lands (R9).
5. [x] **Q5 Audit of default changes.** Ruling: O1, log line plus `changedBy`/`changedAt` on the card (R2.6).
6. [x] **Q6 One-Off items.** Ruling: Spec-only; One-Off resolves false (R3.2).
7. [x] **Q7 CLI forms.** Ruling changed: bare `pernix item create --auto-merge` keeps meaning on, values on|off, absent = unset; `pernix item auto-merge <id> on|off|default`, `pernix settings auto-merge [on|off]`, H only where they write; skill-vs-CLI test green without skill edits (R7).
8. [x] **Q8 What agents see.** Ruling: CLI listener carries only resolved `autoMerge`; own value and default are UI-listener fields; K14 gap recorded as DV2 (R3.3).
9. [x] **Q9 Web file overlap.** Ruling: no web spec in flight; listed web files may be edited, `web/src/api` only regenerated; axe scan covers new control and card in light and dark (RL10, R5.7, R6.4).
10. [x] **Q10 Placement.** Ruling: System page card next to the in-progress limit (R6.1).
11. [x] **Q11 Watch on default change.** Ruling: no watch event; next-read limit recorded as SL2 (NG5).
