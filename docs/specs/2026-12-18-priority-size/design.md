---
status: approved
createdAt: 2026-12-18T19:46:00Z
updatedAt: 2026-12-19T08:31:51Z
approvedAt: 2026-12-19T08:32:13Z
---

# Design: Priority, size and category on items

**Spec ID:** 2026-12-18-priority-size
**Requirements:** [requirements.md](./requirements.md)
**Item:** it_f18cf41106

Code read at `38fd16da`. `R2.3` = requirement 2, point 3.

## Overview

Three optional scalars on `Item`, three optional keys in `item.md`, three history ops, three edit commands. All follow path of `effort` through every layer. Human-set mark is not stored: it is read from history, as for role agents. Board sorts in `order.ts`, daemon does not sort.

Category is size without its rules: any type, no resolved value, no part in type change or order. It forces two additions, nothing else designed for priority and size changes:

- **`RuleError::CategoryRequired`.** `SizeNotAllowed { ty }` names sizes of a type and cannot name `--category`.
- **More cuts in foreman manual**, since its text grows again.

Three points need care:

1. New `item.md` keys go **after `machine`**, not beside `effort`. Elsewhere an older `pernixd` drops them in a merge (see Older `pernixd`).
2. `PROTOCOL` goes 8 -> 9. Without it an older daemon drops given values silently.
3. Foreman manual has no room. Text is shortened first.

## Code reuse

- **`effort` path** (`crates/pernix-model/src/item.rs:34`, `crates/pernix-rules/src/fields.rs:58`): pattern for field, command, op, history line, CLI flag, form field.
- **Human-set rule** (`crates/pernix-model/src/role_agent.rs:172`, `crates/pernix-rules/src/role_agent.rs:36`): same idea, same refusal `HumanWordRequired`. Functions are per role and gated by `ROLE_AGENT_WRITES`, so priority gets its own short check.
- **`allow`, `H_FM`, `check_quote`, `Stamp::push`** (`crates/pernix-rules/src/fields.rs`): used as is.
- **Event on create for a given value** (`Op::AutoMerge`, `crates/pernix-rules/src/transition.rs:164`): pattern for given priority.
- **`put_added`** (`crates/pernix-rules/src/idem.rs:242`): new optional fields leave stored fingerprints unchanged.
- **`names!`** (`crates/pernix-store/src/text.rs`): names of all three enums.
- **`columns`, `byKey`** (`web/src/board/order.ts:18`): extended.
- **`px-type` chip, `px-card__flags` row, `Select`, `px-form__pair`, `Kv`**: no new component, no new CSS.

## Components and interfaces

### Model (R1, R5.2, R5.3)

`crates/pernix-model/src/status.rs`, beside `ItemType`:

```rust
pub enum Priority { Low, Medium, High, Urgent }   // kebab-case serde, TS export
pub enum Size { Tiny, Small, Medium, Large }
pub enum Category { Feature, Bug, Nfr, Chore }    // feature, bug, nfr, chore; any type (R1.7)

impl ItemType {
    /// Task: tiny. Spec: small, medium, large. Spike: all four.
    pub const fn sizes(self) -> &'static [Size]
}
```

`crates/pernix-model/src/item.rs`:

```rust
pub priority: Option<Priority>,   // None = item from before this change
pub size: Option<Size>,           // stored value
pub category: Option<Category>,   // None = not set, on every type

/// Stored size; a Task without one is Tiny (R5.2).
pub fn size_resolved(&self) -> Option<Size>
/// Last priority event that set the current value is the human's or carries a quote (R2.3).
pub fn priority_human_set(&self) -> bool
```

`priority_human_set`: newest `Op::Priority` in history with `to == self.priority`, then `actor == Human || quote.is_some()`. No such event -> `false`. `to ==` matters after a merge: history is union of both sides, so its last line can belong to the value that lost.

### Commands (R2, R3, R4)

| Command | Fields | Checks, in order |
| --- | --- | --- |
| `CreateItem` | + `priority?`, `size?`, `category?` | any given by other than H, FM -> `ActorNotAllowed`. Size not in `ty.sizes()` -> `SizeNotAllowed`. FM (not H), not Task, no size -> `SizeNotAllowed`. FM (not H), any type, no category -> `CategoryRequired` (R3.6) |
| `EditPriority` | `priority`, `quote?` | `allow(H_FM)`, `check_quote`, then not H, no quote, `priority_human_set()` -> `HumanWordRequired` |
| `EditSize` | `size` | `allow(H_FM)`, size in `item.ty.sizes()` |
| `EditCategory` | `category` | `allow(H_FM)` only: no type rule, no quote (R1.7, R2.5) |
| `EditType` | + `size?` | today's checks, then size rule below |

- `priority`, `size` and `category` are not `Option` in edit commands, so no clear (R1.5).
- None of the three edits calls `planning_only`: editable in all statuses but Done and Abandoned (R2.2). Terminal guard is `crates/pernix-rules/src/lib.rs:93`.
- Same priority again without quote on a human-set value is refused too. Accepting it would record an unquoted agent line and end the protection.
- With quote, event is pushed also when value stays (R2.3, R2.6).
- No start or Planned precondition reads any of the three (R3.5).

**Create.** `item.priority = given.unwrap_or(Medium)`. Event `Op::Priority { from: None, to, quote: None }` only when given. So default carries no event and never counts as human-set (R3.1), and foreman's create `--quote` never reaches it (R2.3). `item.size = Tiny` for Task, else given. `item.category` = given. No size or category event on create.

`crates/pernix-engine/src/migrate.rs:335` builds `Item` directly, not through `create`: all three stay unset there, no refusal.

**Type change**, one rule for R4.1 to R4.3:

```rust
let size = match ty {
    ItemType::Task => Some(given.unwrap_or(Size::Tiny)),
    _ => given.or(item.size_resolved()),
};
if size.is_some_and(|s| !ty.sizes().contains(&s)) { return Err(SizeNotAllowed { ty }) }
```

| From -> to, no size given | Result |
| --- | --- |
| any -> Task | `tiny` |
| Task -> Spec, `tiny` Spike -> Spec | resolved `tiny` not allowed -> refused |
| Spike small, medium, large or unset -> Spec | stays |
| any -> Spike | stays; old Task stores its `tiny` |

`check` runs before `commit`, so refusal changes neither. `commit` pushes `Op::Type`, then `Op::Size` when value differs. Same key, one save (R4.5). Priority and category untouched, category never asked for (R4.4, R4.6): `EditType` does not name them.

**New enum members**, appended at end (additive rule of `crates/pernix-model/tests/ts.rs`):

- `Action` and `CmdTag`: `EditPriority`, `EditSize`, `EditCategory`.
- `Field`: `Priority`, `Size`, `Category`; `Field::ALL` 19 -> 22. `locks()` lists them only on terminal items.
- `RuleError::SizeNotAllowed { ty }`. Text: `size of a spec must be small, medium or large: pass --size`. Covers R1.4, R3.3, R4.2.
- `RuleError::CategoryRequired`. Text: `the foreman names a category, feature, bug, nfr or chore: pass --category`. Covers R3.6.
- `HumanWordRequired` text says "this agent" (`crates/pernix-model/src/error.rs:275`, `web/src/text/rules.ts:363`): becomes "this value".

Fingerprints: tags 55 (`EditPriority`), 56 (`EditSize`), 57 (`EditCategory`). `CreateItem` (one `put_added` for all three) and `EditType` use `put_added`.

### History and events (R2.6, NG5)

```rust
Op::Priority { from: Option<Priority>, to: Priority, quote: Option<Box<str>> }
Op::Size { from: Option<Size>, to: Size }
Op::Category { from: Option<Category>, to: Category }
```

All fit `Event` <= 128 B. `kind()` maps all three to existing `EventKind::Field` (`crates/pernix-engine/src/kind.rs`), as `effort`. No new watch line kind.

Web history text (`web/src/text/history.ts`): `Priority: Medium → High: “<quote>”`, `Size: Small → Large`, `Category: Bug → Chore`. Missing `from` -> `Not set`.

### API and wire

- `ItemView` and `BoardEntry`: `priority?: Priority`, `size?: Size`, `category?: Category`, absent when unset. `category` is stored value. `size` is `size_resolved()`, so web and CLI have no Task special case (R5.2).
- Index `Entry` (`crates/pernix-store/src/index.rs:46`) gets all three `Option`s, 1 B each. It is 112 B today and stays 112 B: checked with a replica of its fields, with and without the three. Test at `:603` guards cap. Filled in scan, in `put` (`:467`), and `None` for unreadable entry (`:201`).
- No new route, no server sort.

### CLI (R7)

- `item create`: `--priority <p>`, `--size <s>`, `--category <c>`.
- `item edit`: `--priority <p>`, `--size <s>`, `--category <c>`, `--quote <text>` (clap `requires = "priority"`).
- `--type` with `--size` -> one `EditType { ty, size }`. `--size` alone -> `EditSize`. `--category` -> `EditCategory`, always its own command. Order: title, description, agent/model, effort, type or size, category, priority.
- `item list` text: `<priority>/<size>/<category>` after age, `-` for missing: `high/small/bug`, `-/tiny/-`. `item show` text: line `priority high  size small  category bug`. `--json` passes daemon body, all three included.
- `forms.rs`: groups `priority`, `size`, `category` of `item edit`.

### Board order (R5.4, R6)

`web/src/board/order.ts`:

```ts
const PRIORITY = { urgent: 0, high: 1, medium: 2, low: 3 } satisfies Record<Priority, number>;
const SIZE = { tiny: 0, small: 1, medium: 2, large: 3 } satisfies Record<Size, number>;
/** Draft and Planned only; 0 elsewhere keeps today's order. Missing: medium, after large. */
const rank = (e: BoardEntry) =>
  e.status === "draft" || e.status === "planned"
    ? PRIORITY[e.priority ?? "medium"] * 5 + (e.size ? SIZE[e.size] : 4)
    : 0;
```

- `byKey`: `rank`, then `statusSince`, then id.
- Live re-sort (R6.4): `columns(entries, prev?, before = entries)`. `before` = entries of last render. Column keeps slots when ids are same **and** every card's `rank` equals its `rank` in `before`. `BoardPage.tsx:308` keeps `shown` in `slots` beside `cols`.
- Category is not in `rank`: its change keeps slots, in every column (R6.6).
- Type reaches order only through size, so `rank` covers it.
- Full sort on each render was rejected: a dropped card has old `statusSince` until daemon answers (`web/src/move/optimistic.ts` overlays status only) and would jump a second time.
- Any client: each event already triggers a board read (`web/src/live.ts`).
- Filter and phone use same `columns` result (R6.5).

### Card (R8.1, R8.3, R8.4)

- Three `px-type` chips, `Bug`, `Priority High`, `Size Small`, first in `px-card__flags`. Row wraps, so at 272 px column and at 390 px nothing in id, type or flags is cut. Row shows when card has flags or any of the three.
- Priority and size show field name, since both have Medium. Category shows its word alone: no other field has these words, and chips then usually fit one line. Missing one has no chip. No colour, no icon.
- `cardName`: `Category Bug`, `Priority High`, `Size Small` after title, before flags, same order as visible text.
- `priorityLabel`, `sizeLabel`, `categoryLabel` (`nfr` -> `NFR`) in `web/src/text/labels.ts`. No new module in entry graph; growth stays inside 1 024 B slack.

### Item page (R5.3, R8.2)

`web/src/item/Details.tsx`: `Kv` rows Category, Priority and Size after Type, on phone and wide screen. Missing -> `Not set`. Read only (R8.5).

### Form (R8.5 to R8.8)

`MainPanel.tsx`, under Type: one `px-form__pair` with three `Select`s: Priority, Size, Category. Pair sits side by side at 390 px, one column on wide screen (`form.css:116`, `:180`), as Agent and Model.

- `FormValues`: `priority: Priority | ""`, `size: Size | ""`, `category: Category | ""`.
- **Category:** same four options for every type. `""` shows `Not set`, also on create of a Task, and is not sent (R3.7, R8.7). Type radio does not touch it.
- **Create, priority:** value `""` means untouched and shows Medium. `createPlan` sends `priority` only when user picked one, so untouched form follows R3.1. Picking Medium sends it and counts as human-set.
- **Edit, missing value:** placeholder `Not set`. Options hold four values only, no clear.
- **Size options:** `SIZES[type]` in `state.ts`. Task: `Tiny`, read only.
- **Type radio:** sets type and size together. Edit form, saved type of item picked again -> saved size again, before any other rule here. Else size allowed in new type stays; to Task -> `tiny`; else `""`.
- **Task to Spec:** size is blank with helper `Choose a size.`. Save without one: `edit-type` is first command, daemon refuses, `size-not-allowed` maps to Size field in `errors.ts`. Nothing is saved.
- **`diff`:** type changed -> one `edit-type`, with `size` when it differs from view. Else size changed -> `edit-size`. Category changed -> `edit-category`, also beside `edit-type`. Priority changed -> `edit-priority`, `quote: null`. Untouched values equal view, so nothing is sent (R8.8).
- `KEYS`, `fieldKeyLabel`, `noteFor`, `errors.ts` get all three keys.

### Foreman manual and skill (R9)

Sources in `src/pernix`, then `scripts/build.mjs`.

`pernix-foreman.src.md`:

- Both create bullets of Board state become these three (R9.1, R9.2, R9.7):

```text
- Create: `pernix item create --type <type> --size <size> --category <category> --title <title> --project <project> --repo <repo> --description-file <f> --agent <agent> --model <model>` plus `--status draft` (proposal) or `--status planned --quote "<verbatim>"` (the human's words that asked for it).
- Size is your estimate: a Task always tiny, a Spec never. Category: `feature` new or changed for the user, `bug` works wrongly, `nfr` speed, security, accessibility, reliability, `chore` upkeep no user notices. Item without one: `pernix item edit <id> --size <size> --category <category>`.
- Priority comes from the human's words, else medium: after the create, `pernix item edit <id> --priority <priority> --quote "<verbatim>"`. One the human set changes only that way.
```

- Start sweep (R9.3, R9.4). "Dependencies first" goes: an item with `blocked` flag is not taken at all.

```text
- Start sweep: `pernix item list --json`; take Planned items with no `blocked` flag whose start the human approved; order `priority` (urgent first, none = medium), `size` (tiny first, none last), oldest `statusSince`, unless the human named an order; `pernix item start <id>` each.
```

- Threads bullet (line 91): its full Draft Task command -> `a Draft Task ([Board state](#board-state), Create)`. It is the only other create command there, and lacked `--category`.
- Cuts, each said elsewhere or only descriptive:
  - line 119 "The board holds every item, spawn and plan fact."
  - line 126 "`--until merge` gates only the item's own merge, not its start." Line 172 says it.
  - line 135 "Non-item events are not recorded."
  - line 183 "`autoApprove` can change with no watch line."

**Size.** Measured by running `scripts/build.mjs` on a scratch copy of `38fd16da` with these edits: largest emit (agy) 28 189 -> 28 303 B, +114 B. Over today's cap of 28 195 B by 108 B, so this waits for it_ed724e9415. That item raises cap to 29 200 B and estimates its own text at 29 030 B: together about 29 144 B, about 56 B free. If merged text is larger than its estimate, shorten more; cap is foreman's ruling (R9.6).

`skills/pernix/SKILL.src.md`, Items. Emitted 13 246 -> 14 146 B, cap 16 384 B:

- Create line, before `--relates-to`: "The foreman adds `--category <category>`, and `--size <size>` for a Spec or Spike." Other agents must not pass them (R2.1).
- Spike section, follow-up create: "as the foreman with `--size` and `--category`".
- New lines:

```text
- Size: `--size <tiny|small|medium|large>` on create or edit. Task `tiny` only, Spec `small`, `medium` or `large`, Spike any. Another size, a Spec or Spike created by the foreman without one, or a Task changed to Spec without one: exit 10 `SizeNotAllowed`. Change both at once: `pernix item edit <id> --type spec --size <size>`.
- Category: `--category <feature|bug|nfr|chore>` on create or edit, any type. Any item created by the foreman without one: exit 10 `CategoryRequired`.
- Priority: `--priority <low|medium|high|urgent>` on create or edit, medium when not given. One the human set: `pernix item edit <id> --priority <priority> --quote "<verbatim>"`, without the quote exit 10 `HumanWordRequired`. Only the human and the foreman set size, category and priority.
```

Other texts with `item create`: `web/src/board/BoardPage.tsx:395` names no flags, `docs/test-cases/product/MT-SVC-6-push-under-launchd.md:28` is run by a human. Both stay.

Coordinator skill is unchanged: a coordinator may create without a size or category (R3.4, R3.7) and has no create command in its text.

## Data and wire changes

### `item.md`

Keys `priority`, `size` and `category`, plain tokens, last in `KEYS` (`crates/pernix-store/src/frontmatter.rs:34`), 25 -> 28 (`Reader.seen` is `u32`, so they fit):

```text
rev: 2
wrote: 2026-12-18T19:40:00.000Z
machine: mac-7f3a
priority: high
size: small
category: bug
---
```

No key when `None`. No default is filled in at load. `lww_diff` (`crates/pernix-store/src/merge.rs`) maps all three new `Field`s to their keys.

### `history.jsonl`

`{…,"op":"priority","from":"medium","to":"high","quote":"…"}`, `{…,"op":"size","from":"small","to":"large"}`, `{…,"op":"category","from":"bug","to":"chore"}`. `from` and `quote` absent when `None`. `OP_NAMES` 59 -> 62.

### Old and sealed items (R5.1)

| Claim | Proof in code |
| --- | --- |
| Old items load unchanged | Keys are optional in `read_md` (`crates/pernix-store/src/item_io.rs:342` shows same for `effort`). Reader checks order, not presence of optional keys (`frontmatter.rs:223` and below) |
| Load writes nothing | `load_dir` only reads. Existing test `main_era_files_load` (`crates/pernix-store/tests/compat.rs:114`) loads old fixtures and re-renders them byte for byte |
| Next save of another field adds no key | Writer emits a key only for `Some`, as `effort` |
| Sealed items keep bytes and seal | `apply` refuses every command on a terminal item (`crates/pernix-rules/src/lib.rs:93`). Same test checks `Match` on sealed fixture |

### `PROTOCOL` and `SCHEMA` (R10.3)

- **`PROTOCOL` 8 -> 9** (`crates/pernix-api/src/lib.rs:53`, `crates/pernix-cli/src/conn.rs:12`, test `lib.rs:1025`, `docs/architecture/watch-doorbell.md:60`). Reason: command bodies ignore unknown keys (`CreateItem`, `crates/pernix-model/src/command.rs:36`, has no `deny_unknown_fields`). Older daemon with same protocol would accept create and drop `priority` or `category`, or run `edit-type` and drop `size`. New history line alone would not need a bump: it is store format.
- **`SCHEMA` stays 1.** `SchemaTooNew` refuses every write in the repo, against "other items SHALL stay usable" (R10.1).

### Older `pernixd` (R10.1, R10.2)

```mermaid
flowchart TD
  S[older pernixd syncs item with new keys] --> Q{item.md or state.json also edited on this clone since last sync?}
  Q -- no --> T[takes remote files byte for byte]
  Q -- yes --> W{whose `wrote` is later?}
  W -- remote --> T
  W -- this clone --> L[own item.md stays, remote one goes verbatim into an `lww` history line]
  T --> U[unreadable: listed with error, never saved]
  U --> N[upgrade: loads with values]
```

- **Unreadable:** index scan and load fail with `UnknownKey` (`frontmatter.rs:223`). Scan keeps item as error entry (`index.rs:201`). A history line with an unknown `op` fails too (`lines.rs:1047`).
- **Never written:** save loads item dir first and fails (`repo.rs:603`). Other items are separate dirs and load.
- **Every created item is unreadable there**, since each gets a priority.
- **Why keys go last.** In a two-sided edit, `stamp` reads `rev` and `wrote` and stops at first unreadable line (`merge.rs:121`, `:127`). Probe on unchanged store code in a scratch copy (with `priority` and `size`; `category` beside them changes nothing, reader stops at first unknown key), remote edit one hour newer than local one:

| Place of new keys | Stamp an older `pernixd` reads | Newer remote item |
| --- | --- | --- |
| after `effort` | minimum, rev 0 | **dropped** |
| after `machine` | real `wrote`, rev 3 | kept |

Reader gives `UnknownKey` in both, so item is unreadable either way.

- **Known limit** (Q1 ruled O1, foreman msg_e66028b8516c; holds for category, msg_41d408bba59a; a read-only release first would not remove it). `store.md` and PR release notes carry this same text:

> An older `pernixd` never changes an item by itself. But when the same item is edited on an older and on an upgraded clone between two syncs and the older edit is the last, the item loses its new priority, size and category. The history keeps them, and setting them again repairs it.

### `docs/architecture/store.md` (R10.4)

- New section "Priority, size and category": all keys, why they are last, all history lines, human-set rule, missing values.
- Upgrade: one paragraph with R10.1 to R10.3, `PROTOCOL` 9, and the known limit above, word for word. "`PROTOCOL` 8" there is updated.

PR release notes carry R10.6, with the same known-limit text. Values are written at once, no read-only release (R10.5).

## Error handling

| Case | Result |
| --- | --- |
| Size not allowed for type, on create or edit | `SizeNotAllowed`, exit 10, names allowed sizes, nothing changed |
| Foreman creates Spec or Spike without size | `SizeNotAllowed`, exit 10, names allowed sizes, nothing created |
| Foreman creates any item, Task included, without category | `CategoryRequired`, exit 10, names `--category`, nothing created |
| Task or tiny Spike to Spec without size | `SizeNotAllowed`, exit 10, names allowed sizes, type and size stay. Form shows it at Size |
| Foreman sets human-set priority without quote | `HumanWordRequired`, exit 10 |
| Other agent sets any of the three, also on create | `ActorNotAllowed`, exit 10 |
| Done or Abandoned item | `ItemTerminal`, exit 10 |
| Unknown value, or `--quote` without `--priority` | CLI exit 2 |
| CLI and daemon of different versions | exit 4 |

## Overlap with open items

Implementation starts after both are merged. Line numbers here move then.

| Item | Shared files |
| --- | --- |
| it_a04f907789 (PR #196, diff read) | `crates/pernix-engine/src/core.rs`, `crates/pernix-model/src/wire.rs`, `crates/pernix-model/tests/ts.rs`, `web/src/item/Details.tsx`, `web/src/api/index.ts`, `web/e2e/fake/fixtures.ts`, `web/e2e/fake/server.ts`. `web/scripts/size-limits.mjs` only if build names a part |
| it_ed724e9415 (design read, no code yet) | `src/pernix/agents/pernix-foreman.src.md`, `src/pernix/skills/pernix/SKILL.src.md`, their emitted copies, `tests/unit/pernix-manuals.test.mjs`, `tests/unit/pernix-skill.test.mjs`, `crates/pernix-engine/src/core.rs`, `crates/pernix-cli/src/out.rs` |

Neither changes `item.md`, history or `PROTOCOL`. No design conflict. it_ed724e9415 decides free bytes of foreman manual.

## Unit tests

New, none depends on time:

- `crates/pernix-rules/tests/priority_size.rs`:
  - Size table: type x size on create, edit and retype, with and without size. Refusal leaves item equal. Foreman without size refused, human accepted.
  - Category: foreman create without it refused for all three types, human and other agent accepted; retype keeps it, unset included; foreman changes one the human set without quote.
  - Human-set: default on create, given on create, edit, quote with same value, create `--quote`, two-sided history whose last line lost.
- `crates/pernix-store/tests/compat.rs`: item with all three values and ops writes pinned literal text and round-trips. Literal pins keys after `machine`.
- `crates/pernix-cli/src/build.rs`: `--type spec --size small` gives one command.
- `web/src/board/order.test.ts`: order with missing values; priority change re-sorts Planned; `statusSince` and category change keep slots.
- `web/src/form/state.test.ts`: untouched create sends none of the three; retype sends one command with size; edit of an item without values sends none; saved Medium Spec, Task, Spec again -> size is Medium and `diff` is empty (Save sends no command). For this last one `retype` moves from `MainPanel.tsx` to `state.ts`, as a pure function.

Existing tests that need an edit:

- Command and form lists: `crates/pernix-daemon/tests/commands.rs`, `build.rs` samples, `props.rs`, `roundtrip.rs`.
- Literals of `Item`, `CreateItem`, `BoardEntry`, `ItemView`, and `EditType` patterns.
- Fixtures where foreman creates an item: add category for every type, size for Spec and Spike. Found by `fm()` search: `crates/pernix-rules/tests/preconditions.rs:1216`, `transitions.rs:629`, `:849`, `:857`, `:870`. Set them per call, not in shared `create_args` (`tests/support/mod.rs:555`): other agents are refused when they pass one. Creates by the human (default of daemon, engine and CLI helpers) need nothing. Foreman creates through actor variables or pools show up as `CategoryRequired` in the first run.
- `tests/unit/pernix-manuals.test.mjs`: pins of create bullets (`:377`, `:991`), start order (`:531`), cut sentences (`:1543` and those of `--until merge` and "Non-item events"), role table rows (`:1225`, `:1226`, `:1255`), `EditType { ty }` pattern (`:1217`).
- `cargo xtask gen-ts`: adds `Priority.ts`, `Size.ts`, `Category.ts`.
- `tests/unit/pernix-skill.test.mjs:205`: enum placeholders of the three flags.

## Integration tests

- `crates/pernix-daemon/tests/commands.rs`: new commands join its existing walk over all commands.
- One Playwright check on existing phone and desktop projects: card with long flags shows id, type, all three chips and flags without overflow.

QA covers the rest with the test-cases doc.

## Changelog

- 2026-12-18: first draft.
- 2026-12-18: Q1 ruled O1, known limit of older `pernixd` stated, open questions removed.
- 2026-12-18: category added as third field on the paths of size (foreman msg_41d408bba59a). New `CategoryRequired`, more manual cuts, counts rechecked.
- 2026-12-19: edit form gives saved size back when saved type is picked again, with one unit test (foreman ruling msg_3381762454b7, O1).
