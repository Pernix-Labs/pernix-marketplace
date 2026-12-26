---
status: approved
createdAt: 2026-12-26T05:47:26Z
updatedAt: 2026-12-26T05:50:40Z
approvedAt: 2026-12-26T05:50:40Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Experts for all projects on this computer

**Spec ID:** 2026-12-26-global-experts
**Requirements:** [requirements.md](./requirements.md)
**Base:** [experts design](../2026-12-24-experts/design.md) D4, D7a, Appendix B; [expert-settings design](../2026-12-26-expert-settings/design.md). Only differences stand here.

## Overview

Global expert = same event as project expert (`ProjectEvent` with `ProjectOp::Expert`), kept in `settings.json` instead of `experts.jsonl`. Same fold, field rules, view, form. One lookup in `pernix-rules` decides: project, global here, or on another computer. pernixd serves its result. CLI and web only show it.

```mermaid
flowchart TD
  N[name, item] --> P{live project expert?}
  P -- one --> RP[project]
  P -- two --> AM[refused, as today]
  P -- none --> G{live global expert here?}
  G -- yes --> RG[global]
  G -- no --> E{item's record has a global chat of that name from another computer?}
  E -- yes --> RE[elsewhere, computer name]
  E -- no --> M[no such expert]
```

## Lookup result (for it_6ecb454421)

Type in `crates/pernix-model/src/wire.rs`, TS type generated:

```rust
/// One expert as a name finds it (R3).
#[serde(tag = "scope", rename_all = "kebab-case")]
pub enum ExpertLookup<'a> {
    /// The project's own expert.
    Project(ExpertView<'a>),
    /// This computer's expert for all projects.
    Global(ExpertView<'a>),
    /// Known only from this item's record. Exists on `machine`.
    Elsewhere(ExpertElsewhere<'a>),
}

pub struct ExpertElsewhere<'a> {
    pub name: Cow<'a, str>,
    pub machine: Cow<'a, str>,
    pub agent: RoleAgent,
    pub last_asked: Millis,
}
```

JSON is flat: `{"scope":"project","id":…,"name":…}`, `{"scope":"elsewhere","name":…,"machine":"mac-7f3a",…}`.

Rule, new `crates/pernix-rules/src/expert.rs`, pure:

- `find(name, project: &Fold, global: &Fold, lines: &[ConsultLine], here: Option<MachineName>) -> Result<Found, ExpertMiss>`. `ExpertMiss` stays `Missing | Ambiguous`.
- `all(project, global, lines, here) -> Vec<Found>`: each name once, project, then global, then elsewhere. Exception: two live project experts with one name both show, as today, and hide the global one.
- `lines` = consultation lines of the item. No item: empty, so never `Elsewhere`.

Served by `GET /api/experts` (below). it_6ecb454421 calls the rule in pernixd or reads the route.

## Decisions

- **D1. Storage (R1.1-1.3, R1.6).** Key `experts` in `<data>/settings.json`: array of events, oldest first, every change with `by`, `at`, `reason`. Approved D4 "author and quote" becomes "author and reason" (Q1).
  - Entry = one line of `experts.jsonl` as JSON object. Codec of `crates/pernix-store/src/project.rs:115,228` gets a public pair for one expert event. Event needs a project key: constant `global`. List is folded alone, so a real project named `global` never mixes with it.
- **D2. Unreadable entry (R1.7).** Existing `list()` drops bad entries, next `save` writes the list without them (`settings.rs:243-248`). So `experts` differs: `save` never writes it from parsed events. A write appends new event to the raw array in `Settings.file`, bad entries stay. `experts` not an array: no global experts, writes refused, value stays.
- **D3. Older pernixd (foreman point 2).** v0.0.28 ignores and **keeps** key `experts` on a save: `parse` holds the whole object (`crates/pernix-engine/src/settings.rs:182`), `save` starts from it (`:212`). File is unchanged since v0.0.28. No migration code. Only loss, same for all keys: a file that is no JSON object is copied to `settings.json.bad-<ms>` and replaced (`:72-111`). Global lines in an item's record: v0.0.28 reads them (`ExpertRef::Global` and optional `rev` exist).
- **D4. Same writes (R1.4, R1.5).** `add-expert`, `edit-expert`, `rm-expert` of `ProjectCommand`, checked by same `pernix_rules::project::check` on the global fold. That gives rights, field rules, unique name, repeat of same `Idempotency-Key`. Check-to-event part of `project_command` (`crates/pernix-engine/src/project.rs:655-703`) becomes one helper for both.
- **D5. Same expert as before (R3.7, R4.1).** `ExpertRef::Global` has no id. `rev` of a global `started` line, always `None` so far, now holds id of its last add or edit event. Global history here keeps every event, so `rev` leads to the expert, also after rename, edit or removal.
- **D6. Here or elsewhere (R4.3-4.7).** A global line is from another computer when its `rev` is not in global history here **and** its `machine` is not this clone's name. Machine name alone is no test: it can be changed, and each data clone has its own (F7). `rev` alone is none either: a lost `settings.json` would show this computer as "another".
- **D7. Going on with a chat (R3.7, R4.4).** `expert-start` gets optional `session`, checked before any terminal opens. Name finds the chat's expert: go on. Name finds `Elsewhere`: approved "lives only on" text. Name finds another expert: new refusal `ConsultRefusal::OtherExpert`. `consult::check` compares again for turn > 1, so a raw post can't mix two experts. Holds for project experts too.
- **D8. `show` learns the item by flag (R4.6).** `expert show <name> --item <id>`, optional, as on `list`. Project is then the item's. No guess from the terminal: a foreman or human has no item there. Without `--item`, an expert from elsewhere is unknown, and existing text names `expert list --item`. `copy` takes `--item` too, so its refusal can name the computer (R5.6).
- **D9. Copy is `add-expert` on the project (R5).** Client sends name, description, instructions and agent unit of the global `ExpertView`. No new command or route. History, name clash, rights and field checks come with it. Reader whose view hides instructions (D7a) gets the approved "Only the human or the foreman can change experts…", nothing is sent.
- **D10. Instructions (R6.1).** `GET /api/experts` uses the one filter `reveal_instructions` (`crates/pernix-api/src/project.rs:66`). `Elsewhere` never has any. Global changes appear in no project history and no event text: stream sends a plain resync, as for global role agents (`core.rs`, `set_role_agent_global`).
- **D11. Settings (R2).**
  - "Applies to": projects by name, then "All projects on this computer". First project stays the first choice. No project: global is chosen and usable.
  - Both "Applies to" fields in Settings (role agents, Experts) get same width: 260 px, phone full width. Changed once, in shared rule `.px-set__side .px-field` (`web/src/system/settings.css:346`). At today's 200 px the new option is cut to "All projects on this com…".
  - Global rows get "Copy to project" before Edit. Not "Copy": app uses that for clipboard. Without a project the button is absent.
  - Form line under title: "For all projects on this computer." Prompt box untouched.
- **D12. Chat label (R4.3, R4.8).** `ConsultSessionView` gains optional `from`: computer name, set by pernixd only for D6 elsewhere. Dialog then shows "Expert from mac-7f3a" in place of "Expert". On phone that longer line goes under the name. Row list, title and chats of project experts stay.
- **D13. Bundle (foreman point 3).** Settings growth sits in the lazy `Experts.tsx` and `ExpertForm.tsx` parts. One exception: the chat label is in the lazy `ExpertChats.tsx` part, because only that part draws it. No new import in the entry. Prototype: `check-size` passes, parts grow 709, 792 and 24 B, slack is 1024.

## Code reuse

- **Fold and checks** (`crates/pernix-rules/src/project.rs:159,373`): run on global events as they are.
- **`expert_view`** (`crates/pernix-engine/src/project.rs:170`): view of both kinds, `added` included.
- **`save_settings`** (`crates/pernix-engine/src/core.rs:2679`): atomic write, memory changes only after disk.
- **`expert_start`, `consult_line`** (`crates/pernix-engine/src/consult.rs`): `Global` arm filled in place of today's refusal. A live terminal keeps the definition it started with, as today.
- **CLI** (`crates/pernix-cli/src/expert.rs`): `named`, `find`, `show`, `list`, `send` take the lookup list. `expert_ask.rs` uses the same `named`. Change there stays small: lookup, `session`, `rev` in `ask`. `follow` and `print_end` untouched, it_b2982a8122 changes them.
- **Web**: `Experts.tsx`, `ExpertRow`, `ExpertForm`, `Confirm`, `Overlay`, `Select`. No second list or form.

## Components and interfaces

### pernixd

- `GET /api/experts`, exactly one of `?item=<id>`, `?project=<key>`, `?scope=global` → `ExpertLookup[]`. `item` uses its project and its record.
- `POST /api/experts/commands`, body `ProjectCommand`, header `Idempotency-Key` → summary, as project commands. Any other command kind: 400. Both routes `On::Both`.
- `POST /api/items/{id}/expert-start {name, session?}` → `ExpertStartView`, whose `expert` becomes `ExpertRef`.
- `Settings.experts: Vec<ProjectEvent>` beside the raw array (D2).

### CLI

- `--global` on `add`, `edit`, `rm`, `list`, `show`: global experts only, needs no repo or project. With `--project`: usage error, exit 2.
- `expert copy <name> [--project [<key>]] [--item <id>]`. No key: project of current directory.
- `list`: global line ends its name with "(all projects on this computer)", elsewhere with approved "(only on mac-7f3a)". `--json`: today's fields plus `scope`.
- `show`: line "For: this project" or "For: all projects on this computer". Name also global: approved clash line first, from a second read with `scope=global`. Elsewhere: name, computer, agent, last asked.
- `edit`, `rm` without `--global` on a name that is only global: refused, text names `--global`.
- `log`: `cs_…  PostgreSQL DBA (from mac-7f3a)  asked by …`. `--json` carries `from`.

### Web

- `web/src/system/Experts.tsx`: scope option, global read (again on stream resync, `onResync` in `web/src/live.ts:90`), Copy window.
- `web/src/system/ExpertForm.tsx`: target is a project or global, only line and send route differ.
- `web/src/item/ExpertChats.tsx`: label.

## Data and wire changes

- `settings.json`: key `experts` (D1).
- `consultations.jsonl`: `rev` filled on global `started` lines (D5). No new field.
- `ConsultPost::Started` gains optional `rev`, from `ExpertStartView`. Required for `global`, else 400: it tells pernixd which global expert.
- New: `ExpertLookup`, `ExpertElsewhere`, `ConsultSessionView.from`, `ConsultRefusal::OtherExpert`.
- `PROTOCOL` 12 → 13 in `crates/pernix-api/src/lib.rs` and `crates/pernix-cli/src/conn.rs`: type of `ExpertStartView.expert` changes.
- `docs/architecture/experts.md`: "Project experts only" (`:67`) replaced.

## Screens that change

Rendered headless with Playwright from a scratch prototype on the real web components and the e2e fake server. Each: `-light`, `-dark` (desktop), `-phone`.

1. **Choose:** [light](./P1-choose-light.png), [dark](./P1-choose-dark.png), [phone](./P1-choose-phone.png).
2. **List for all projects:** [light](./P1-list-light.png), [dark](./P1-list-dark.png), [phone](./P1-list-phone.png).
3. **Copy window:** [light](./P2-copy-light.png), [dark](./P2-copy-dark.png), [phone](./P2-copy-phone.png).
4. **New expert, line under title:** [light](./P3-new-light.png), [dark](./P3-new-dark.png), [phone](./P3-new-phone.png).
5. **Chat label:** [light](./P4-chat-light.png), [dark](./P4-chat-dark.png), [phone](./P4-chat-phone.png).

Pictures predate foreman corrections: texts of "New texts" and D11 width count.

Not rendered: refused copy (error line in the window, as in the form), Edit (same line under title).

## New texts

All others from Appendix B.

| Where | Text |
| --- | --- |
| Row button | Copy to project |
| Copy window, title | Copy PostgreSQL DBA to a project |
| Copy window, field | Project |
| Copy window, line | The copy belongs to the project, also on your other computers. The original stays. |
| Copy window, buttons | Cancel, Copy to project |
| Form, line under title | For all projects on this computer. |
| CLI `list`, global mark | (all projects on this computer) |
| CLI `list --global`, none | No experts for all projects on this computer. Only the human or the foreman can add one. |
| CLI `show`, scope line | For: this project / For: all projects on this computer |
| CLI `show`, elsewhere | PostgreSQL DBA lives only on mac-7f3a. |
| CLI name not found with `--global`, or in `copy` | No expert named "Mongo DBA" for all projects on this computer. |
| CLI `edit`, `rm`, name only global | "PostgreSQL DBA" is for all projects on this computer. Add --global to change it. |
| CLI chat with another expert | This chat was with another expert. Leave out --session to start a new one. |
| CLI `copy`, expert elsewhere (`--item`) | PostgreSQL DBA lives only on mac-7f3a. Run the copy there. |
| CLI help, `copy` | Copy an expert for all projects into one project |

## Error handling

| Case | Result |
| --- | --- |
| Name taken among global experts | "Another expert already has this name.", input stays |
| Copy, project has the name | Same text in the window, nothing changed |
| Item agent writes or copies | "Only the human or the foreman can change experts. Ask the foreman." |
| `settings.json` can't be written | Store error, old experts stay in memory and on disk |
| One bad entry in `experts` | Log line, others work, entry stays (D2) |
| `experts` is no array | Log line, no global experts, writes refused |
| Expert removed while Copy or Edit is open | Edit: refused, input stays. Copy: sends what the window showed |
| Global expert removed, chat goes on | "No expert named…", past chat stays |
| Ask of an expert elsewhere | Approved "lives only on…" text, no terminal, no line |
| Group can't load | "Can't load the experts." with Retry |

## Unit tests

- `pernix-rules` `find`, `all`: project wins, global after project removal, two project experts never fall to global, elsewhere, name here beats elsewhere, renamed machine is not elsewhere.
- `consult::check`: global live, removed, turn 2 with another expert.
- `settings.rs`: bad entry survives a save, no array refuses the write.
- Codec: one expert event to JSON and back.
- `ExpertChats`: label only with `from`.

## Integration tests

- Engine: add, edit, remove, restart. Two data dirs, one item record: elsewhere, readable chat, refused ask.
- API: instructions hidden from item agent on `GET /api/experts`, item agent's write 403, other command kind 400.
- CLI with fake Orca: `--global` on each verb, with `--project` refused, copy, copy refused, `show --item`, `log`, follow-up refused before a terminal opens.
- Web e2e on fake server: scope option, no project, New, Copy, update after resync, axe on list and Copy window, desktop and phone.
- QA covers end to end.

## Open questions

None.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: foreman corrections msg_d61f53437009: copy texts, same width for both "Applies to" fields (D11), small change in `expert_ask.rs`. Pictures not rendered again.
