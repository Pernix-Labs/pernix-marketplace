---
status: approved
createdAt: 2026-12-29T16:13:48Z
updatedAt: 2026-12-29T16:17:34Z
approvedAt: 2026-12-29T16:18:35Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: One expert in several projects

**Spec ID:** 2026-12-29-expert-projects
**Requirements:** [requirements.md](./requirements.md)

## Overview

One expert has one id in every project. Each project keeps its own lines, as today. Two separate questions are answered from these lines:

- **Place**, per project: is the expert here, and is it in git? Only the newest place choice for that project decides.
- **Text**, over all projects: the newest edit wins as a whole.

A place choice is marked in the existing line key `origin`. v0.0.31 reads that key and carries it on, so no new key and no new file in the repo is needed. Local copies are the same kind of lines, kept in `settings.json`. One pass, `sync_experts`, brings copies up to date. One route saves a change over several projects.

```mermaid
flowchart LR
  R[repo lines of the project] --> F[fold]
  L[local lines, settings.json] --> F
  F --> P[place of each project]
  F --> T[text of each copy]
  T --> N[newest text over all projects]
  P --> S[sync_experts]
  N --> S
  S -->|place in git| R
  S -->|place local| L
```

## Code reuse

- **Line format and codec** (`crates/pernix-store/src/project.rs:30,115,228,421,431`): unchanged. `origin` is already read and written for every op.
- **Fold and checks** (`crates/pernix-rules/src/project.rs:160,377`): the expert part of `fold` changes, `expert_shape`, `own_model_set` and `name_free` stay.
- **Global store pattern** (`crates/pernix-engine/src/settings.rs:267,426`): raw array kept, bad entries stay. Reused for local copies.
- **Repo writes** (`crates/pernix-engine/src/project.rs:512,539,573`): `write_members`, `write_refusal`, `append_to`.
- **Triggers** (`project.rs:429-485`): start, repo open, fetch merge and Orca change all end in `repair_all`. `sync_experts` runs there.
- **Views** (`project.rs:173`, `item_experts.rs:27`, `crates/pernix-rules/src/expert.rs`): kept, fed by the new fold.

## D1. Lines

| Change | Shape v0.0.31 sees | `origin` |
| --- | --- | --- |
| New expert | add: id X, no `expert`, full text | none |
| Project added, first time | add: id X, current text | `{"place":"on","rev":"pe_…","at":"…","by":"…"}` |
| Project added again, or git on after off | edit: `expert` X, current text | the same |
| Git off | removal: `expert` X, no text | `{"place":"off","machine":"m-7f3a"}` |
| Removed | removal | none |
| Edit, also one carried from another project | edit | none |

- `rev`, `at` and `by` name the edit whose text the line repeats. The line's own `id`, `at` and `by` are those of the person's place choice.
- `machine` is Pernix's own name of this computer (`Slot::machine()` of the first repo written), never the hostname (foreman, Q2).
- **Plain line rule (foreman's condition).** `origin` counts only when it parses as this JSON, all its fields are valid and it fits the shape (`on` needs text, `off` needs a removal). Else the line counts as if it had no `origin`. It is never an error. Unknown JSON keys inside are ignored.
- The mark is typed in the model: `ExpertMark::{On { rev, at, by }, Off { machine }}`, new `crates/pernix-model/src/expert_mark.rs`, with `parse` and `Display`.

**Local lines** have the same shapes, in the local store (D3). The store they are in says that they are local. An add line, or a text line with an `on` mark, means "here, local". A plain edit is an edit, a plain removal a removal. No `off` lines there.

### Evidence from step 1

Source of tag v0.0.31 in scratch, one test file driving the old engine over real git repos. The new rules were a prototype in that file.

```text
$ git archive v0.0.31 | tar -x -C <scratch>/old
$ nice -n 15 cargo test --offline -j4 -p pernix-engine --test exp -- --nocapture --test-threads=1
test result: ok. 6 passed; 0 failed
A1 project added later                        old live "v1"          new on
A2 removed, old edits later without knowing   old live "v2-unaware"  new removed
A3 a person adds it again                     old live               new on
A4 old edits, knowing                         old live "v3"          new on, "v3"
A5 old removes                                old removed            new removed
B1 git off                                    old removed            new off, machine m-7f3a
B2 unaware edit, as a third computer carries  old live "v2-carried"  new off, text "v2-carried"
B3 old edits what it still shows              old live "v3"          new off, text "v3"
B4 git on again                               old live "v3"          new on
C1, C2 old edit and removal, clock 5 s behind no effect in old and new (R11.7)
E1 old pernixd copied an `on` and an `off` line to a second repo, byte for byte equal
Z1 control, new key "place"                   old: unreadable=["pernix"] rulings=[]
```

In A1 to B4 the old code kept the ruling of the repo and reported nothing unreadable. Not tested: two physical computers, the released binary, Windows, local copies.

**Known limits** (L1 to L4: approved by the foreman)

- **L1.** The old web history labels marked lines "Imported from plan.md" (`crates/pernix-engine/src/project.rs:1009`, `web/src/project/text.ts:86`).
- **L2.** Two computers add the same project without knowing of each other: two add lines with id X. The old fold takes the first in the file, so it can show an older text or "removed". The new fold uses both.
- **L3.** After an unaware edit an older pernixd shows the expert although it is removed or git is off (R11.5). The new text is then in the repo.
- **L4.** If somebody removes that shown expert there, it is a real, newer removal. It also ends the local copy. A person can add it again.
- **L5.** Two computers switched git off without knowing of each other: other computers name only one of them (D8).
- **L6.** Local copies make `settings.json` larger with each edit (D3).

## D2. Fold

`fold(repo_events, local_events, key)` replaces `fold(events, key)`. The second list makes every caller decide, and keeps local text out of the code that writes repos.

**Order.** The new fold reads all lines first and orders after. Lines are the same when `id` is the same. Exception: add lines are the same only when `k` and `at` are the same too (L2).

**Text version.** `(at, id)` of the edit. For a marked line `(mark.at, mark.rev)`. For a plain add line its own.

**Place** of X in project P. Place lines are compared by `(at, id, k)`. L is the newest one in the local store.

1. The newest place line in the repos is `on`: **in git**, whatever L says.
2. L is "here" and newer than every `on`, add and removal line of X in the repos of P: **local**. An `off` line ends only the copy in git, never a local copy.
3. Else the newest of the repo lines and a local removal decides: **off** or **removed**. None: not in this project.

An off place carries `computers`: those of all `off` lines newer than every `on`, add and removal line, newest first, without this computer's own name. Usually one.

| Case | Result here |
| --- | --- |
| This computer switched git off | local |
| Two computers switched git off without knowing of each other | local on both (R3.4) |
| Then a third computer | off. The row names one computer, see D8 |
| Git off here, on again, then off on another computer | off. The `on` line is newer than the old local lines, so they do not come back |
| Added here with git off, without knowing of git on | in git (R7.7) |
| The same, then git off on another computer | local if the add here is newer than the `on` line, else off (R6.8) |
| Git off here, a removal that did not know of it | the newer one wins (R6.8). A newer removal ends the local copy on every computer (L4) |
| Stop after the local copy was stored, before the `off` line | in git. Another computer then switches git off: local, as this person chose |

Checked with a small model of these rules, 16 cases. The first draft gave "off" in row 2.

`ExpertState` (`crates/pernix-rules/src/project.rs:38`) gets `place` and `def_ev` = the line with the newest text among the lines of that place (repo lines for in git, local lines for local). `live()` = in git or local. New methods: `rev()`, `changed()` (author and time of the text) and `text_in_repo()` = any repo line of X in P has text. `Fold::expert_rev(id, rev)` finds a definition by version.

**Time of a new line** (R6.2): `max(now, newest at of any line of X known here, all projects + 1 ms)`. One rule for edits and place choices. It also makes an older pernixd order them correctly. R6.3: on equal times the id decides.

**Experts of today** (R10.1): their lines have no `origin`, so all are plain. One that lives only through an edit after a removal counts as removed, as ruled.

## D3. Local copies

- Key `localExperts` in `<data>/settings.json`: array of events, oldest first, codec `expert_to_json` / `expert_from_json`. `project` is the real project name.
- **Restart:** loaded with the settings, before the first `repair_all`.
- **Damaged entry (R2.7):** kept in the raw array, skipped, logged with index and reason and never its text. As `experts` today (`settings.rs:264-290`). A `localExperts` that is no array: no local copies, writes to it refused with `local-store`, value stays.
- **Downgrade (R11.6):** v0.0.31 keeps unknown keys. It loads the whole object into `Settings.file` and `save` starts from it (`held`). It never reads this key.
- **Atomic:** one save writes all its local lines in one `save_settings`.
- **Unknown project (R5.8):** the lines stay. The view marks the copy `here: false`.
- Shared limit: a `settings.json` that is not JSON at all is moved to `settings.json.bad-<ms>`, as today for global experts.
- **Size (L6).** Each edit stores the full text once per local project, and every change of any setting writes the whole file. Measured with the settings code of this branch, release build (load, and clone plus `remember_names` plus `save`):

  | 50 edits | File | Load | One settings change |
  | --- | --- | --- | --- |
  | 4 KB text, 1 project | 0.2 MB | 0.3 ms | 6 ms |
  | 4 KB text, 5 projects | 1.1 MB | 1 ms | 9 ms |
  | 100 KB text, 1 project (= global today) | 5.2 MB | 3 ms | 21 ms |
  | 100 KB text, 5 projects | 26 MB | 13 ms | 86 ms |

  4 KB as typical is an assumption. Decoding the entries is not in these times, and memory holds the text more than once. Accepted as a known limit: the file is written only when a person changes something or an edit arrives for a local copy, and the last row needs 50 edits of the largest text allowed. If it grows, one entry per edit with a list of projects brings the 5-project rows down to the 1-project rows. Not now: a damaged entry would then hit all local copies of that edit.

## D4. Repair and sync

**Repair inside one project** (`project.rs:556`) stays, with two changes:

- "Has this line" looks at project, id, `k` and `at`, not at the id alone.
- For an expert whose place is local or off, lines with text are not copied to another repo (R2.5). Lines without text are.

It reads repo lines only.

**`sync_experts`**, new, after repair and after each expert write. For each expert with a live copy:

1. Newest text version over all lines known here, in any project, repo or local, removed or off ones included (R6.1).
2. For each live copy that is behind: if the project's names can't be read and the text changes the name, skip. If the name is taken there, skip (R8.3). Else write the edit line.
3. The line is the original edit with only `project` changed: same id, `k`, time and author, no `origin` (R6.11). If only a marked line has the text, it is built from the mark, with `k` = the `rev` text, so every computer writes the same bytes.
4. Repeat until nothing changes. A freed name can let another copy follow. The number of copies bounds it.

It writes only where the place is in git or local, so it never adds a project, never carries a removal and never writes to a repo for a local copy (R4.4, R7.3). A failed write is logged, the copy stays and is `later`. The next trigger of R5.6 tries again. No timer.

An edit that a computer carries without knowing of git off is a plain edit line there. D2 never reads it as a place choice (R6.9).

## D5. One save

`POST /api/experts/save`, header `Idempotency-Key`, both listeners, human or foreman (`ExpertsWho`).

```rust
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ExpertSave {
    Save {
        expert: Option<ProjectEventId>,      // none = new
        name, description, instructions, agent, reason: Option<…>, // none = keep
        projects: Vec<ProjectChange>,
    },
    /// `project` none = everywhere this computer knows it.
    Remove { expert: ProjectEventId, project: Option<ProjectKey>, reason: Option<Box<str>> },
}
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum ProjectChange {
    Add { project: ProjectKey, git: Option<bool> }, // none = DEFAULT_GIT
    Remove { project: ProjectKey },
    Git { project: ProjectKey, git: bool },
}
pub const DEFAULT_GIT: bool = false; // R2.2, the only place
```

`Add` and `Git` are separate so that a git choice never adds a project (`not-in-project`). `Remove` of the outer enum may take the last project (R4.6), `ProjectChange::Remove` may not (R4.7). The same project twice in one save: 400 `projects`.

**Checks, all before the first write:** rights, fields, agent, names in every project concerned, writability of every project added, removed or switched, then `no-project` and `not-in-project`. Names count live copies in git and local ones, never a global expert. A refusal lists every project concerned.

- Adding where the expert already is, or removing where it is not: `done`, nothing written, `git` ignored.
- `Git` with the value the project already has: `done`, no place line, no text about git, no check that the project can be written. `did` is `unchanged`, or `edited` when the save also has an edit.
- `Git` where the expert is not live here: `not-in-project`, for `true` and `false`. This holds too when the place is off because another computer has the copy. `Add` is the way: with git on it puts the expert in git, and the other computer's local copy becomes the copy in git. With git off it makes a local copy here beside the other one and writes nothing to the repo.
- Removing everywhere: known projects must be writable (R5.2). Copies of projects that are not here (R5.8) are only local, so they go without that check.
- An expert without a live copy can be added again by its id.

**Writes.** The edit is one event, with one id and time for all projects. Per project at most one line is written per store: a place line with text already holds the edit.

| Step | Writes | If it fails |
| --- | --- | --- |
| 1 | Local store, one write: edits of local copies, new local copies, local removals, the local copy for each git off | those projects are `failed`, edits `later`, reason `local-store`. Nothing of them reaches a repo (R3.9) |
| 2 | Each project's repos: edit, `on`, `off` or removal line | that project is `failed` or `later`. The others go on (R12.7) |
| 3 | Global expert ended (D7) | the global one stays |

Then `sync_experts`, and `event: project` for each changed project.

**A copy is never lost (R12.9).** Git off: the local copy is stored first, but rule 1 of D2 keeps the project in git until the `off` line is in the repo. Both lines have the same id, so a retry finds what is missing. Git on: the repo line is written, the local lines stay unused. A stop between any two steps leaves each project in its old or its new state.

**Same key again (R12.8).** Every line of a save has the request's key as `k`. The retry looks for lines with that key:

- the edit: found in any project or local, used again, not written anew. Different fields: `idempotency-conflict`.
- a place choice: found in that project, done. A different choice: `idempotency-conflict`. A later change by somebody else is not undone.
- git off with only the local line: the `off` line is written with its id.
- a new expert: its id comes from the add line with that key.

Lines carried by sync have the same key, so the edit is found in any copy.

**Answer:**

```rust
pub struct ExpertSaved {
    pub expert: ProjectEventId,
    pub complete: bool,                 // false = reached only some projects (R12.6)
    pub projects: Vec<ProjectSaved>,
}
pub struct ProjectSaved {
    pub project: ProjectKey,
    pub did: Did,                       // edited | added | removed | git-on | git-off | unchanged
    pub code: SaveCode,                 // done | later | failed
    pub reason: Option<ReasonView>,     // { code, repo?, text }
    pub git: Option<bool>,              // none after a removal
    pub text_in_repo: bool,
    pub held: u32, pub repos: u32,      // R12.10
}
```

## D6. Codes

Refusals: new `ErrorKind::ExpertSave`, detail `{ code, projects: [{ project, reason? }] }`.

| Refusal | HTTP | CLI exit | CLI text |
| --- | --- | --- | --- |
| `name-taken` | 409 | 10 | Another expert is already named "<name>" in <projects>. Nothing was saved. |
| `not-writable` | 503 | 18 | <project> can't be changed now: <reason>. Nothing was saved. |
| `no-project` | 409 | 10 | New: Choose at least one project. Last one: This is the expert's last project on this computer. To remove the expert, run: pernix expert rm <id> --all-projects |
| `nothing-saved` | 503 | 18 | Nothing was saved. Then one line per project with its reason. |
| `no-new-global` | 409 | 10 | New experts belong to projects. Choose them with --add-project <project>. |
| `not-in-project` | 409 | 10 | The expert is no longer in <project>. Nothing was saved. Add it with --add-project <project>. |

Reason codes, one enum `ExpertReason` for refusals, results, states and lists. No state code is added to those of R12.12.

| Reason | When | CLI text |
| --- | --- | --- |
| `project-not-here` | Orca here does not list the project | the project is not on this computer |
| `no-repo` | the project has no repo Pernix can use here | the project has no repo that Pernix can use here |
| `repo-opening` | first fetch still runs | repo <repo> is still opening. Try again in a moment |
| `repo-closed` | needs a login, no git, can't be read, not open | the text of today with its next step (`core.rs:325`) |
| `repo-read-only` | data from a newer Pernix | repo <repo> was written by a newer Pernix. Update Pernix on this computer |
| `data-unreadable` | project data can't be read | the project data in repo <repo> can't be read |
| `names-unreadable` | a local copy waits with a new name | the names of the other experts in the project can't be read now |
| `name-taken` | the text's name is taken there | another expert there is already named "<name>" |
| `local-store` | `settings.json` can't be read or written | Pernix can't save on this computer. Check settings.json in its data folder |
| `write-failed` | a repo refused the write | repo <repo> could not be written. Pernix's log has the details |

`write_members` and `write_refusal` return the code beside today's text. Several repos in one project: the choice of today (`project.rs:516-532`), so a repo still opening goes first.

`failed` ends with "Run the same command again with --key <key>." `later` ends with "Pernix finishes this by itself." The CLI prints the key it used when a save is not complete.

## D7. Global experts

- **Ask, list, edit, remove** stay on `/api/experts/commands` (R10.3).
- **New ones (R10.8).** `add-expert` on that route is refused with `no-new-global`, except from the web listener (`Channel::Ui`). One condition. *Waits for th_938354be7d: another answer deletes it.*
- **Into projects (R10.5, R10.6).** `Save` with the id of a live global expert and one or more `Add`. The add lines have the global id X. Its text is the current one with the edit of that save. When every added project is `done`, a removal line ends the global one in `experts`. It is safe:
  - After a stop the expert is both global and in some projects. Project lookup goes first today, so it works. The same key finishes it.
  - Assignments find it by id. The global history keeps every version, so old chats still lead to X.
  - One thing breaks today: going on with a chat compares scope and id (`crates/pernix-engine/src/consult.rs:801-808,920`, `crates/pernix-rules/src/consult.rs:66`). After the move that would say `other-expert`. It compares the id only.
  - An item in a project that was not chosen shows "Removed from this computer", as today.
- While an expert is both, an edit also goes to the global lines.
- `expert copy` sends a save of a new expert with git **on** and prints the text of R3.3 (R10.9). Its removal is planned with it_56b7d99f8d.

## D8. Items, and other computers

- **Records (R2.6).** An assignment stores `computer` when the live expert is global **or local**. Chats need no change: they always store the computer. Instructions and "Ask it about" are never stored. *Waits for th_938354be7d: the one condition is in `line_of`, `crates/pernix-engine/src/item_experts.rs:386`.*
- **Row** (`row_state`, by id). In git or local: `here`. Off: `only-on`, with the item record's computer when it is one of `computers`, else the newest of them. Removed: `removed-project`. Not in the project's lines: global, as today, else `only-on` with the stored computer. Off with no computer left (it was this one, and its local copy is gone): `removed-project`.
- **Two computers switched git off:** a row and the refusal of an ask name one of them, although both have a copy. The row has room for one name, and a local removal there is never known here. Known limit L5.
- **After git off** the mark names the computer, so R9.7 holds also for an expert that was never used.
- **Another project does not count (R9.6):** the lookup folds only the item's project.
- **Asking (R9.3).** `expert::all` lists as "elsewhere" today only global experts with a chat on the item. New sources: project chats whose id is not here, assigned rows that are `only-on`, and `off` marks. So a refusal can name the computer also before the first chat. `ExpertElsewhere.lastAsked` becomes optional. The CLI text: `<name> lives only on <computer>. Ask from that computer, or switch git on for <project> there: pernix expert edit "<name>" --project <project> --git on`. For a global expert it names `--global --add-project <project> --git on`.
- **Chats (R9.5):** `from_elsewhere` also covers project chats, so `ConsultSessionView.from` and the label of today work.
- **Start lines (R9.4):** only `here` rows, as today.

## D9. API for the form and the list

`GET /api/experts/all`, both listeners:

```rust
pub struct ExpertsAll<'a> {
    pub experts: Vec<ExpertEverywhere<'a>>,
    pub projects: Vec<ProjectOffer>,        // { project, reason? }: a reason = can't be chosen
    pub unreadable: Vec<UnreadableProject>, // { project, repo?, reason }
    pub default_git: bool,
    pub facts: ExpertFacts,
}
pub struct ExpertEverywhere<'a> {
    #[serde(flatten)] pub expert: ExpertView<'a>, // newest text, "Added by" from its first add line
    pub global: bool,
    pub copies: Vec<CopyView<'a>>,
    pub left: Vec<LeftView<'a>>,            // { project, place: off|removed, computer?, textInRepo }
}
pub struct CopyView<'a> {
    pub project: &'a str, pub here: bool, pub git: bool,
    pub state: CopyState,                   // in-step | later | name-taken
    pub reason: Option<ReasonView>,
    pub by: ActorView<'a>, pub at: Millis,  // last change of its text (R7.5)
    pub text_in_repo: bool,
}
pub struct ExpertFacts {
    pub item_records: [ItemRecord; 5],      // name, agent, computer, questions, answers (R14.6)
    pub git_off_records: [ItemRecord; 1],   // computer (foreman, Q2)
    pub computer: Option<Box<str>>,         // this computer's Pernix name
}
```

- An expert is listed while it has a live copy here or is a live global one (R4.6).
- `unreadable` lists each project with a repo that is closed, opening or has unreadable data, with its reason code. A project with one good repo and one bad one is in it too.
- Nothing is said about projects this computer does not know (R5.7).
- Instructions only through `reveal_instructions`.
- `GET /api/experts` stays. Its project rows gain `copies`.
- **Events (R14.7):** `event: project` for each project whose lines changed, local and synced ones included. A global change keeps the plain `resync`. An open list reads again on both.
- `read_keys` (`project.rs:423`) maps id to one project today, so one edit arriving in two projects sends one event. It becomes a set of (id, project).

`PROTOCOL` 15 → 16 (`crates/pernix-api/src/lib.rs:59`, `crates/pernix-cli/src/conn.rs:13`).

## D10. CLI

`<expert>` is a name or an id (`pe_…`). An id that exists goes first.

```text
pernix expert add <name> --about … --persona … [--project <key>] [--add-project <key>]... [--git [<key>=]<on|off>]...
pernix expert edit <expert> [--project <key> | --global] [fields] [--add-project <key>]... [--rm-project <key>]... [--git [<key>=]<on|off>]...
pernix expert rm <expert> [--project <key> | --all-projects | --global] [--reason <text>]
pernix expert list [--project <key> | --all | --global | --item <id>]
pernix expert show <expert> [--project <key> | --global | --item <id>]
```

- `--project`, or the project of the current directory, says which expert a name means. On `add` without `--add-project` it is the expert's project. With an id, `edit`, `show` and `rm --all-projects` need no project.
- `--git on` without a key is for that project. With `--add-project` in the same call, `--git <key>=…` sets the choice of the added one.
- `edit --global <name> --add-project alpha --git alpha=on` turns a global expert into one of chosen projects.
- `rm` without a flag removes from the current project only, and says so. `--all-projects` removes the whole expert.
- `add --global`: refused (`no-new-global`).
- Two experts with one name: the refusal lists both ids and says to use one (R8.6).
- `list` and `show`: one line per project under the expert: `alpha: in git`, `beta: only on this computer`, `gamma: in git, gets the last change later: <reason>`, `delta: in git, not updated: another expert there is already named "DBA"`, `old-app: only on this computer, the project is not here now`, `text still in the repo of zeta`. `show` adds author and time of each copy.
- `--json`: the bodies of D5 and D9 unchanged.
- **Exit:** 0 when `complete`. New `Expert::Partial` = **54** when the save reached only some projects. Refusals as in D6, unknown expert 16.

Each project prints one line, for example `alpha: saved`, `beta: saved in 1 of 2 repos; the rest get it at the next sync`, `gamma: gets it later: <reason>. Pernix finishes this by itself.` An incomplete save starts with `Saved only in some projects.` on stderr.

**Texts**, printed after the results from `did`, `git` and `text_in_repo`, and in the help of the flag that causes them. Exactly those of R2.9, R3.3, R3.7. Others:

- **Git off, the foreman's change to R3.6** (names the computer): "New changes stay on this computer. The repo of <project> now says that this expert is on <computer>, the name Pernix uses for this computer. The text saved so far stays in the repo of <project> and in its git history. Everyone who can read the repo, or has a copy of it, can still read it. Your other computers can no longer use this expert in <project>." Then the second sentence of R2.9.
- **Whole removal (R4.5):** "A project that is not on this computer keeps its copy."
- **Global into projects (R10.7):** "Projects you did not choose can no longer use this expert."

R2.9 is printed when a local expert is assigned too.

## D11. Web files of today

Only so that they keep working. No layout change.

- `POST /api/project/commands` keeps `add-expert`, `edit-expert` and `rm-expert`. They call D5: add in this project, edit of all copies, removal from this project. `AddExpert` gains `git?: boolean`, absent = `DEFAULT_GIT`. The answer stays `ProjectWriteResult`, and its `summary` names each project that is not done, so the toast tells it.
- `web/src/system/ExpertForm.tsx:232` and `Experts.tsx` (`CopyWindow`) send `git: true` for a project (R2.3).
- `web/src/project/text.ts:72`: two new history kinds, else the type check fails. `expert-git-on`: "Added expert <name> to git". `expert-git-off`: "Stopped saving expert <name> in git". No text says that something was deleted (R3.8).
- `web/src/project/History.tsx`: list key id plus time (L2).
- `web/src/item/*`: no change. `only-on` with its computer exists.
- Generated `web/src/api/*.ts`, `web/e2e/fake/server.ts`, `fixtures.ts`.

## D12. Code that takes an expert id as belonging to one project

| Where | Assumes | Change |
| --- | --- | --- |
| `crates/pernix-rules/src/project.rs:162-165` `fold` `by_id` | one line per id | D2 |
| `crates/pernix-rules/src/project.rs:212-231` | add line comes first in time | two steps |
| `crates/pernix-engine/src/project.rs:37`, `:561`, `:606` `ids`, `repair`, `held` | id alone | project, id, `k`, `at` |
| `…/project.rs:423` `read_keys` | one project per id | set |
| `…/project.rs:614` `fresh_project_id` | ids of repos and global | also local ids |
| `…/project.rs:921,925` history cursor, `by_id` | id is unique | first match. With L2 a page can repeat one row |
| `…/project.rs:1009` history kind | `origin` means imported | only for lines that are not about experts |
| `…/project.rs:692` `checked_event` | key found in one project | D5 for experts |
| `crates/pernix-engine/src/consult.rs:692,824,898,1165` | `rev` is the id of a line in this project | `expert_rev`, and local lines |
| `crates/pernix-rules/src/consult.rs:57,66,127` | scope and id are one identity | id only |
| `crates/pernix-rules/src/expert.rs:24` `from_elsewhere` | only global experts are elsewhere | D8 |
| `crates/pernix-engine/src/item_experts.rs:27,59,79,386,506,571,613` | project = in git | D8, and local lines |
| `crates/pernix-cli/src/expert.rs` `edit`, `rm` | a change is for one project | D10 |
| `web/src/system/Experts.tsx`, `ExpertForm.tsx` | "For <project>." while an edit changes all | it_56b7d99f8d replaces them. Until then the toast names the projects |

No change needed: `ExpertAssign.tsx`, `ExpertChats.tsx`, `MissingNote.tsx`, `prompt.rs`, `watch.rs`. They use ids inside one item.

## Error handling

| Case | Result |
| --- | --- |
| `origin` is not our JSON | plain line (D1) |
| Removal or `off` line whose add line is in no repo here | kept as removed or off, without text |
| All copies fail on an edit | `nothing-saved`. If the edit is stored nowhere, sync has nothing to finish |
| Clock far ahead on one computer | later lines are 1 ms newer each. Order stays right |
| Local copy, project's repo closed | edit `done`, unless it changes the name (R5.3) |
| Git off while another computer edits | off holds. The text reaches the local copy by sync |
| pernixd stops during a save | D5. Edits finish by sync, places by the same key |

## Tests

No clock, sleep or timeout: `TestClock` is set by the test. Existing tests are extended where they cover the case.

| Group | Test |
| --- | --- |
| R6, R7.7, R10.1 | `crates/pernix-rules/tests/project.rs`: one table of line sets with expected place and text, each folded in every order (sets of at most 6 lines). Holds A1-B4, L2, the cases of the D2 table (two blind git offs seen from both computers and from a third one), blind choices, equal times, bad `origin` |
| R11.1, R11.2, R11.5 | `crates/pernix-store/tests/project.rs`: stored lines in `fixtures/expert-places.jsonl`, beside a ruling. The writer gives these bytes, each line has only the keys of a fixed v0.0.31 list, all are read, the ruling too. No build of the old version (foreman) |
| R1, R4, R5.5, R7.2-7.4, R8.3-8.4, R11.3-11.4 | `crates/pernix-engine/tests/project.rs`: two cores and two projects, one edit reaches git and local copies, a taken name waits and then follows, a removal stays in its project |
| R2.5, R3, R7.3 | same file: after git off and an edit no repo file has the new text, a second repo does not get the old text, git on writes only the current text |
| R2.7, R11.6, R5.8 | `crates/pernix-engine/tests/settings.rs`: a bad entry survives a write and the others are served, an unknown project keeps its copy |
| R12.7-12.9, R3.9 | `crates/pernix-engine/tests/project.rs`: a write is denied at each step (`deny`, as in `partial_fan_out_held_count_then_repair`), reopen, old or new state, same key finishes without a second line |
| R12.1-12.6, R5.1-5.4, R8.1, R14 | `crates/pernix-daemon/tests/project.rs`: one table of saves with codes and projects, a git choice that changes nothing and one for a copy on another computer included, one read of `/all` as human and as agent |
| R10.5, R10.6 | same file: global into two projects, one denied, then finished. Chat goes on, assignment stays |
| R9 | `crates/pernix-daemon/tests/item_experts.rs`: rows and refusal for a local expert, seen from another computer, before and after git off and on |
| R13, texts | `crates/pernix-cli/tests/expert.rs`: flags to body, exit 54, each text once, list lines. Existing `add --global` tests change to the refusal |
| R2.3 | existing `web/e2e/experts.spec.ts`: the body has `git: true`. `History.test.tsx`: two labels |

## Requirements map

| Requirement | Section |
| --- | --- |
| R1.1-1.4 | D1, D2, D4, D5, D9 |
| R1.5, R1.6, R1.8 | D5 (remove and add new), D4 (never adds), D5 (rights) |
| R1.7 | D2 (history of repo and local lines), D11 |
| R2.1-2.4 | D2, D5, D11 |
| R2.5 | D4 |
| R2.6, R2.9 | D8, D10 |
| R2.7, R2.8 | D3, D9 |
| R3.1-3.5, R3.9, R3.10 | D1, D2, D5 |
| R3.3, R3.6-3.8 | D10, D11 |
| R4.1-4.7 | D1, D4, D5, D9, D10 |
| R5.1-5.4 | D5, D6 |
| R5.5, R5.6 | D4 |
| R5.7, R5.8 | D3, D5, D9 |
| R6.1-6.11 | D1, D2, D4 |
| R7.1-7.7 | D2, D4, D9 (R7.5) |
| R8.1-8.6 | D4, D5, D10 |
| R9.1-9.9 | D1, D8 |
| R10.1-10.9 | D2, D7 |
| R11.1-11.7 | D1, D3, known limits |
| R12.1-12.12 | D5, D6, D9, D10 |
| R13.1-13.7 | D10 |
| R14.1-14.7 | D5, D9 |

## Documents

- `docs/architecture/experts.md`: storage, places, sync, save route, CLI. "Lookup", "Elsewhere", "Row state" and "Compatibility" are replaced. It says today that older pernixd never reads `experts.jsonl`, which is not true for v0.0.31.
- `docs/architecture/project-store.md`: `origin` on expert lines, repair rule, command table.
- `docs/architecture/store.md`: key `localExperts`.
- `src/pernix/skills/pernix/experts.md` and the exit code list of the skill: new flags, exit 54, no new global experts, the "lives only on" line.
- **No ADR.** The repo has no `docs/adr`. The reason for `origin` stands here and in `experts.md`.

## Cost, and points in the requirements

No requirement costs a lot for a rare case. The two largest rare parts: a global expert into projects (R10.5, R10.6), about 150 lines with tests, and "elsewhere" before the first chat (R9.3), about 60 lines. Both are estimates.

- **P1.** R5.1 and R5.8 together: a kept copy of a project that is not here can't be removed by itself, only with the whole expert. Designed as written.
- **P2.** R3.6 has no computer name in its text. D10 has the new text.

## Changelog

- 2026-12-29: first draft, with the foreman's approval of the line format (msg_598788b6a80d).
- 2026-12-29: review: git off never ends a local copy (D2), git choice that changes nothing or is for a copy elsewhere (D5), size of the local store measured (D3), limits L5 and L6.
