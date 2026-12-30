---
status: approved
createdAt: 2026-12-29T16:13:48Z
updatedAt: 2026-12-30T23:16:05Z
approvedAt: 2026-12-30T23:16:05Z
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

**Known limits.** Accepted by the foreman: L1 to L4 with the line format, L8 (msg_9c4cea176cf1), L9 and L10 (msg_b118210f4bc9), L11 (msg_0028cefe9a9f), L12 (msg_64e4675d0f14), L13 (msg_fbdab0b53ca0), L14 and the new text of L3 and L11 (code review round 2), L15 (msg_09fb6e0bfdc0).

| No. | What must happen | What the person sees | How to put it right |
|---|---|---|---|
| L1 | A pernixd v0.0.31 web shows the place mark of an expert line in project history | The line is labelled "Imported from plan.md" | Nothing is lost. Update pernix on that computer |
| L2 | Two computers add the same project for one expert id without knowing of each other | A pernixd of v0.0.31 shows an older text, or "removed". A newer pernixd uses both lines | Update both computers to a newer pernixd |
| L3 | A removal or a git off is saved together with an edit, or an edit follows it, while the expert is in git in another project too, and another computer gets the edit from there before it has synced this project. Or another computer edits the expert before it knows of the removal or git off | That computer can write the new text into this project's repo. After its next sync the removal or git off holds again, but the text stays in the repo and its git history. A pernixd of v0.0.31 also shows the expert as live there | A text in a repo can't be taken back. To be safe, remove the project or switch git off first, let the other computers sync, then save the edit. Update a computer with v0.0.31 |
| L4 | A person removes an expert that a pernixd of v0.0.31 shows as live (L3) | It is a real, newer removal. It also ends the local copy | Add the expert again with `pernix expert add` if it is wanted |
| L5 | Two computers switch git off for one project without knowing of each other | Each computer names only one of them, in a row or a refusal. Both have a copy | Check both copies with `pernix expert list --all` on each computer. Remove the copy that is not wanted with `pernix expert rm <expert> --project <key>` |
| L6 | Local copies get many edits | `settings.json` grows with each edit. Measured: 26 MB after 50 edits of 100 KB text in 5 projects | Remove local copies that are not needed with `pernix expert rm`. No other fix now |
| L7 | A removal or git off made on another computer, or a removal made here whose local line failed to store, while one repo of the project that has that line can't be read here | No hold applies without that local line, so a newer text can reach the other repos. A removal made here whose local write failed still says `done` and prints no key | Removal from another computer: repair copies it when the unreadable repo opens, and a text already in a repo stays. Removal made here: check `settings.json` in the data folder (log line `pernixd: local expert copies not saved`) |
| L8 | Orca lists fewer repos of a project than it has, and does not say so | Pernix counts only the listed repos. A text can reach the other repos, and no hold applies | Make Orca list every repo of the project again. Pernix reads Orca's list at Orca's next read. `pernix repo sync <repo>` does not read the list |
| L9 | A new expert reaches one repo of a project, and that repo is closed when the command is repeated with its key | Pernix can't see the first expert, and creates a second one with the same name. Both show once the repo is open | Remove one of them by id: `pernix expert rm <id> --project <key>` |
| L10 | A computer adds an expert again with a local copy, while another computer's `on` line for it is older than that add, and the command is repeated with its key | Repeating the command switches git off in that project. No text leaks: the `off` line has none | Add the expert to git again: `pernix expert edit <expert> --project <key> --git on` |
| L11 | A save holds only adds where the expert already is, or git choices that are already so. It changes nothing and leaves no record of its key. The same command is sent again after another computer removed the expert or switched git off | No live copy is left on this computer there: an add counts as new, so the expert is in the project again, with git on also in git, with its text. A git choice is refused as `not-in-project`. This computer still has a live local copy there: an add changes nothing, but git on counts as new and puts the expert in git again, with its text. The CLI names a key only for an incomplete save | Remove it again with `pernix expert rm <expert> --project <key>`, or switch git off again with `pernix expert edit <expert> --project <key> --git off`. Committed text can't be fully taken back |
| L12 | One save takes an expert out of its last project and adds it to another, and the add fails | The expert is in no list until the same command is repeated with the printed key. Its text is still in the stored data | Repeat the same command with the printed `--key`, and the id in place of the name |
| L13 | A whole removal runs with `--json` while a listed project can't be read | The output does not name the projects that can't be read. An expert that is there stays there | See them with `pernix expert list --all --json` |
| L14 | A save reaches only some projects. In another project it had nothing to change, and a repo of that project closes before the command is repeated with its key | The whole repeat can be refused with the reason of the closed repo, because nothing records that this project was done. The projects that are not finished wait too | Open the repo, then repeat the same command with the printed `--key`, and the id in place of the name |
| L15 | The newest text of an expert is only in repos that this computer can't read now. Then git is switched on for a copy that is behind, the expert is added with git on, or an edit does not name every field. For example: one save renames and edits the expert and adds alpha with git on, while a repo of gamma is closed, so gamma waits. Then the repo of alpha closes, the repo of gamma opens, and git is switched on for gamma | Pernix does not know the newer text. It writes the older one into the project's repo and answers `done`. That text can't be taken back. When the closed repo opens, the newest text follows, unless its name is taken in the project. An edit keeps the older text in the fields it does not name, and wins as a whole: these fields then go to every copy, in git too, and the newer ones stay only in the history | Before any of the three, open the repos of all projects that `pernix expert list --all` names under "Can't read the experts of", and check the text with `pernix expert show <id>` |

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
- For an expert whose place is local, off or removed, lines with text are not copied to another repo (R2.5). Lines without text are.

It copies repo lines only.

**Hold (repair and sync).** A closed or unreadable repo has no lines in the fold. The missing lines may hold the `off` line of this computer. Expert X is held in project P when both are true:

1. Not all repos of P can be read. Can be read = Orca lists the repo for P, it has a slot with an open repo, and its project data is not `unreadable`. A repo without a slot can't be read. A list of repos that Orca marks as cut off, that is empty, or in which the reader had to drop a repo or project id counts as "not all can be read" too (reason `repo-list-incomplete`). An Orca folder (`Slot.folder`) does not count, it never had lines. A checkout that is gone counts as closed.
2. The newest place line of X for P in the local store is newer, by `(at, id, k)`, than the newest place line of X seen in the repos of P. Place line = add, `on`, `off` or removal line, not a plain edit. The local line is "here" (git off on this computer) or a removal (the local copy was removed, or the expert was removed from git here, D5). Both say that the expert left git here.

| While held | |
| --- | --- |
| Held back | Repair and sync write no line with text of X to any repo of P, old text included |
| Still goes | Lines of X without text, all other experts, rulings, charter, context, role agents. X in other projects. Local copies of X |
| Ends | With the trigger that makes the last repo readable: it opens, or its data is read again. Both end in `repair_all`. No timer |

- Then the fold sees all lines. An `off` line in the last repo: local, and repair brings that line to the other repos. No such line: in git, sync writes the newest text at once.
- **Added here with git off, without knowing of git on (R7.7):** the same lines, no `off` line anywhere. All repos readable: never held, rule 1 of D2 says in git and sync writes at once. A repo closed: held until it opens, when the local add is the newer one. When the `on` line is newer it is never held. The same for a git off that failed in every repo.
- **Removed from git here:** the local removal line is the same line as in the repo (`id`, `at`, `k`). When all repos can be read it changes nothing in the fold, and the history shows one row, because the same line counts once. While the repo that has it is closed: held. Added again, here or on another computer, with git on: the `on` line is newer, so not held. With git off here: the local "here" line is newer than the removal, so local. An older add that did not know of the removal: held while a repo is closed, then removed.
- A project whose repos can all be read is never held. A project with one repo can be held too, while that repo can't be read.
- **What the person sees:** the copy is behind, so its state in D9 is `later`, with the reason code of the repo that can't be read (`repo-opening`, `repo-closed`, `data-unreadable`, or `repo-list-incomplete` when no listed repo is the cause; several: a repo still opening goes first). `list` prints it: `alpha: in git, gets the last change later: repo <repo> …`. A copy that is not behind is `in-step`.
- **Code:** one function `held(key, x)` in `expert_sync.rs`, with the place lines from `mark_of` and `expert_def`. `plan` returns None for a held copy in git. `repair` adds held experts to those whose text it skips. `all_readable` is condition 1, for names too. It does not count folders.

**`sync_experts`**, new, after repair and after each expert write. For each expert with a live copy:

1. Newest text version over all lines known here, in any project, repo or local, removed or off ones included (R6.1), and over the global lines while the expert is both (D7). At an equal version the unmarked line is the source. A marked line is the source only when no unmarked line has that version.
2. For each live copy that is behind: if the project's names can't be read and the text changes the name, skip. If the name is taken there, skip (R8.3). Else write the edit line.
3. The line is the original edit for the other `project`: same id, `k`, time, author and text, no `origin` (R6.11). It always names its expert (`expert: X`), also when the source is the add line, so it is never read as a place choice. If only a marked line has the text, it is built from the mark, with `k` = the `rev` text, so every computer writes the same bytes.
4. Repeat until nothing changes. A freed name can let another copy follow. The number of copies bounds it.

It writes only where the place is in git or local, so it never adds a project, never carries a removal and never writes to a repo for a local copy (R4.4, R7.3). A held copy gets nothing. A failed write is logged, the copy stays and is `later`. The next trigger of R5.6 tries again. No timer.

An edit that a computer carries without knowing of git off is a plain edit line there. D2 never reads it as a place choice (R6.9).

## D5. One save

`POST /api/experts/save`, header `Idempotency-Key`, both listeners, human or foreman (`ExpertsWho`).

```rust
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ExpertSave {
    Save {
        expert: Option<ProjectEventId>,      // none = new
        name, description, instructions, agent, reason: Option<…>, // none = keep, but a reason: none = no reason
        projects: Vec<ProjectChange>,
    },
    /// `project` none = everywhere this computer knows it.
    Remove { expert: ProjectEventId, project: Option<ProjectKey>, reason: Option<Box<str>> },
}
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ProjectChange {
    Add { project: ProjectKey, git: Option<bool> }, // none = DEFAULT_GIT
    Remove { project: ProjectKey },
    Git { project: ProjectKey, git: bool },
}
pub const DEFAULT_GIT: bool = false; // R2.2, the only place
```

`Add` and `Git` are separate so that a git choice never adds a project (`not-in-project`). `Remove` of the outer enum may take the last project (R4.6), `ProjectChange::Remove` may not (R4.7). The same project twice in one save: 400 `projects`. Unknown fields are refused, in `ProjectChange` too, so a mistyped `git` never counts as none.

**Reason.** It belongs to one change (foreman, msg_4fbc392902d4). A save without a reason has none, it does not keep the old one. A place line that repeats a text keeps the reason of that text, and the history view hides it there.

**Checks, all before the first write:** rights, fields, agent, names in every project concerned, writability of every project added, removed or switched, a valid Pernix name of this computer for each git off, then `no-project` and `not-in-project`. Names count live copies in git and local ones, never a global expert. A refusal lists every project concerned.

- **Closed repo.** An existing expert, a project that Orca lists, and this computer does not see the expert in git there: it is absent, or there is only a local copy. Then a removal, a git off or an add with git off needs all repos of that project to be readable (D4, condition 1), with or without an edit. Else a closed repo may hold a newer `on` line, and the save is refused before the first write: `not-writable` with the reason of that repo. One closed repo of several is enough. Not concerned:
  - A new expert: no repo can know its id. An add with git off needs one open repo.
  - An open repo shows the expert in git: an add with git off counts as already there, `git` ignored (a held copy: see below). A git off or a removal follows the rules for a copy in git.
  - An edit without a place choice for that project, projects that are not here (R5.8), whole removal (R5.2, see "Removing everywhere"), and a project where a first try with the same key stored its place line. Exception: a project where nothing had to change, see "Same key again".
- Adding where the expert already is, or removing where it is not: `done`, nothing written, `git` ignored. For a removal, and for an add with git off where only a local copy is seen, "Closed repo" goes first.
- `Git` with the value the project already has: `done`, no place line, no text about git, no check that the project can be written. For git off, "Closed repo" goes first. `did` is `unchanged`, or `edited` when the save also has an edit.
- **Git on** writes the newest text this computer can see, not the older one of a copy that is behind (R3.1). The same for an add with git on (R4.1). A newer text that is only in repos this computer can't read now is not known here (L15).
  - The names of the project can't be read: it writes all the same, like an add with git on.
  - The name of the newest text is taken there, also by a second expert of the same name (R8.5): `name-taken`, nothing is written, until one of the two is renamed. The refusal names the other expert with its id (D6).
- `Git` where the expert is not live here: `not-in-project`, for `true` and `false`. For git off, "Closed repo" goes first. This holds too when the place is off because another computer has the copy. `Add` is the way: with git on it puts the expert in git, and the other computer's local copy becomes the copy in git. With git off it makes a local copy here beside the other one and writes nothing to the repo.
- Git off needs `Slot::machine()` of the project's first repo, because the `off` line names it. None (unset or not valid): `not-writable` with reason `computer-name-missing`, nothing is written (R3.11). A git off that changes nothing needs no name.
- Removing everywhere: known projects must be writable (R5.2). Copies of projects that are not here (R5.8) are only local, so they go without that check. A project that Orca lists, where only a local copy was seen and not all repos can be read (D4, condition 1), is not refused while another repo of the project takes writes. With no such repo the whole removal is refused as `not-writable` (R5.2). When it is not refused, its result keeps `removed` and `done`, and has the reason of that repo, because the expert may be in git there. `complete` does not change.
- An expert without a live copy can be added again by its id.
- A copy that is held (D4) looks as if it is in git, but a closed repo may say otherwise. So a place choice for it is always written, never `unchanged`: add with git on, or git on, writes an `on` line. Add with git off is a git off.
- An edit of a copy that is held (D4) goes to the local store, not to a repo: `later`, with the reason of the repo that can't be read. When all repos can be read, it is the text of the local copy, or sync brings it to git.

**Writes.** The edit is one event, with one id and time for all projects. Per project at most one line is written per store: a place line with text already holds the edit. Exception: an edit in one save with a git off, below.

| Step | Writes | If it fails |
| --- | --- | --- |
| 1 | Local store, one write: edits of local copies, new local copies, local removals, the local copy for each git off | those projects are `failed`, edits `later` (see "Nothing saved"), reason `local-store`. Nothing of them reaches a repo (R3.9) |
| 2 | Each project's repos: edit, `on`, `off` or removal line | that project is `failed` or `later`. The others go on (R12.7) |
| 3 | Global expert ended, or it gets the edit while it stays (D7) | the global one stays as it was |

**Removal from git, local line.** After step 2, in one local write: for each project where at least one repo took the removal line, the same line also goes to the local store, for the hold of D4. A plain removal, no new line type.

- After the repos, not before: when no repo took it, nothing is stored here, and the expert stays in git with no trace of the removal.
- If this write fails, the removal is still `done`. It is logged (L7).
- Whole removal: the same for each project in git. A project that is not on this computer has only a local copy, its removal is in step 1.
- Same key: the line is found by its key. The retry writes it where it is missing, in a repo or here, with the same id.

Then `sync_experts`, and `event: project` for each changed project.

**An edit with a git off or a removal: leave first.** Who can read a text is the person's choice, and a text in a repo can't be taken back (foreman). A save that switches git off or removes a project, and has an edit, runs in two parts:

| Part | Order of writes | If it fails |
| --- | --- | --- |
| A, no new text | 1. Local store, one write: the local copy for each git off, with the text **as it is now**, and removals of local copies. 2. Repos: each `off` line and each removal line. All are tried. 3. The local line of each removal from git | that project is `failed`. Part B does not start unless every `off` and every removal line is in **every** git repo of its project, and every local removal is stored |
| B, the edit | Steps 1 to 3 above, with a new, later line time: local copies first, those just switched off included. Then edits, adds and git on in the repos. Then the global expert | as above |

- Adds and git on are in part B, because their line holds the text. With the old text they would put an earlier version into a repo (R4.1).
- A save without an edit, or whose git offs and removals change nothing, has no part A. Removing the whole expert has no edit and does not change.
- **Several repos.** A git off or a removal in git is `done` when one repo took its line, as today, with `held` and `repos`. The edit waits until all have it. So for these projects every git repo must be open and writable before the first write, else `not-writable` with that repo's reason. An Orca folder does not count.
- **Why this computer writes the new text to no repo of these projects after that** (another computer that has not synced yet still can, L3): each repo holds its own `off` or removal line, newer than every place line known at the save. So also a fold that sees only some repos says off, local or removed, never in git. After a git off the hold of D4 protects later edits too. The same after a removal from git, by its local line. Only a newer place choice of a person puts the expert in git again (R6.8).
- **Sync, fetch or another computer between the parts.** One save is one call on the core, so nothing runs in between. After a failure or a stop they can run before the retry. The new text is in no store, so nothing can carry it. Repair brings a missing `off` or removal line to the other repos, but does not write the edit. An edit of another computer is followed as always. The retry then writes the edit with a newer time on top of it: fields this save does not name keep that newer text (R12.2).

**Nothing saved (R5.4).** The save is refused as `nothing-saved`, with the reason for each project, when both hold: no project is `done`, and the text of its edit, if it has one, is in no store. This is one rule for edit, adding, removing, git choice and whole removal. A global expert whose adds all fail gets no edit in its global lines either. In all other cases the answer has one result per project. An edit is `later` only when its text is in some store, because only then sync can finish it. Else it is `failed`.

The answer when a git off, a removal or part B fails. "Leaving" = a git off or a removal:

| Case | Answer | Results |
| --- | --- | --- |
| Git off alone for the only project, or with an edit, fails | `nothing-saved`, exit 18 | the reason of that project |
| Every leaving fails, nothing else is `done` | `nothing-saved`, exit 18 | the reason of each. The other projects: `place-first` |
| One leaving fails, another one is `done` | `complete: false`, `editSaved: false`, exit 54 | done ones `done`. Failed ones `failed`, `git: true` (`git: false` for a local copy that was not removed). Each project that only waited for the edit: `failed`, `place-first`, with `did` = `edited`, `added` or `git-on` |
| A leaving is in 1 of 2 repos | the same, also when nothing else is in the save | that project `done`, `held: 1`, `repos: 2`, with the reason of the other repo. Waiting ones as above |
| Every leaving done, then the edit reaches no store | the same | leaving ones `done` with the reason, the others `failed` with theirs |
| Every leaving done, the edit is in some store | `editSaved: true`, `complete` by the results | as in every save |

A local copy that was stored for a git off stays after the failure. It has the old text and no effect (rule 1 of D2). It is not taken back: a write that failed can still have reached the file, and then the local copy is the only live one.

**A copy is never lost (R12.9).** Git off: the local copy is stored first, but rule 1 of D2 keeps the project in git until the `off` line is in the repo. Both lines have the same id, so a retry finds what is missing. Git on: the repo line is written, the local lines stay unused. A stop between any two steps leaves each project in its old or its new state.

With an edit in the same save there is one more state: **git off with the old text**. Place and text are each old or new, never half. After a stop between part A and part B every git off and removal is done and the edit is stored nowhere. The same key finishes it. If nobody repeats it, the edit is lost, the git offs and removals stay, and all copies keep the old text. pernixd can't finish it by itself, because it does not have the text.

**Same key again (R12.8).** Every line of a save has the request's key as `k`. The retry looks for lines with that key:

- the edit: found in any project or local, used again, not written anew. Different fields: `idempotency-conflict`.
- a project where nothing had to change leaves no trace of the save. The repeat checks it again and can be refused until its repo opens (L14).
- a place choice: found in that project, done. A different choice: `idempotency-conflict`. A later change by somebody else is not undone.
- git off with only the local line: the `off` line is written with its id. The same for each repo that does not have it yet, and for a removal line.
- **an edit with a git off or a removal:** the edit is saved when a line with this key has new text: a plain edit, or an `on` line whose mark has the line's own time. The local copy of part A has an older time in its mark, so it does not count. No such line: the edit is still missing, also when all git offs and removals are done. The retry finishes part A first, then part B with the fields of the request. A stored edit is not there to compare with, so they are taken as sent.
- **the edit is still missing:** `idempotency-conflict`, nothing is written, when one of these holds for a project where the save already has a place line. The new text must not go to a repo that this save wanted to leave. The person looks and saves again.
  - That place line is an add or a git on: such a line has the text of its save, so the first save had no edit.
  - A newer place line in the repos puts the expert in git again.
  - The save removes a local copy, all repos of the project can be read, and the newest place line in the repos still puts the expert in git.
- the edit is missing, the save has no place line in a project that it leaves, and somebody chose a place there after the first try: `idempotency-conflict` when the expert is in git there.
- the edit is missing, and the save has a removal or git off: every git repo of that project must be open and writable, as at the first try, else `not-writable`, nothing is written. A closed repo may lack the line.
- somebody chose a place in a project after the first try, and the save has no place line there: that project keeps the newer choice. A repeat never undoes it.
- a new expert: its id comes from the add line with that key.
- the command line, when the expert was named by its name: the first try can have renamed or removed it, so the name may find nothing. The repeat needs the id in place of the name (D10).

Lines carried by sync have the same key, so the edit is found in any copy.

**Answer:**

```rust
pub struct ExpertSaved {
    pub expert: ProjectEventId,
    pub complete: bool,                 // every project done and the edit not missing (R12.6)
    pub edit_saved: Option<bool>,       // none = no edit in this save. false = its text is in no store
    pub projects: Vec<ProjectSaved>,
}
pub struct ProjectSaved {
    pub project: ProjectKey,
    pub did: Did,                       // edited | added | removed | git-on | git-off | unchanged
    pub code: SaveCode,                 // done | later | failed
    pub reason: Option<ReasonView>,     // { code, repo?, text }. Also on a done git off or removal the edit waits for, and on a done whole removal that saw only a local copy
    pub git: Option<bool>,              // none after a removal
    pub text_in_repo: bool,
    pub held: u32, pub repos: u32,      // R12.10
    pub computer: Option<Box<str>>,     // the name in the `off` line this save stored, none when no repo stored it
}
```

## D6. Codes

Refusals: new `ErrorKind::ExpertSave` with an own enum of codes, `ExpertSaveCode`, detail `{ code, projects: [{ project, reason? }] }`.

| Refusal | HTTP | CLI exit | CLI text |
| --- | --- | --- | --- |
| `name-taken` | 409 | 10 | Another expert is already named "<name>" in <projects>. Nothing was saved. It also gives the id of that expert, and the name when the change has none |
| `not-writable` | 503 | 18 | <project> can't be changed now: <reason>. Nothing was saved. |
| `no-project` | 409 | 10 | New: Choose at least one project. Last one: This is the expert's last project on this computer. To remove the expert, run: pernix expert rm <id> --all-projects |
| `nothing-saved` | 503 | 18 | Nothing was saved. Then one line per project with its reason, then: Run the same command again with --key <key>. For every kind of change (D5) |
| `no-new-global` | 409 | 10 | New experts belong to projects. Choose them with --add-project <project>. |
| `not-in-project` | 409 | 10 | The expert is no longer in <project>. Nothing was saved. Add it with --add-project <project>. |

**Old routes.** On `POST /api/project/commands` a taken name, an unknown expert and a project that takes no writes keep the errors of today, so that the form and the commands of today understand them. `expert-save` appears there only for `not-writable` and `nothing-saved` in the other cases, and on `POST /api/experts/commands` for `no-new-global`.

Reason codes, one enum `ExpertReason` for refusals, results, states and lists. No state code is added to those of R12.12.

| Reason | When | CLI text |
| --- | --- | --- |
| `project-not-here` | Orca here does not list the project | the project is not on this computer |
| `no-repo` | the project has no repo Pernix can use here | the project has no repo that Pernix can use here |
| `repo-opening` | first fetch still runs | repo <repo> is still opening. Try again in a moment |
| `repo-closed` | needs a login, no git, can't be read, not open | the text of today with its next step (`core.rs:325`) |
| `computer-name-missing` | git off, and this computer has no valid Pernix name in the repo (R3.11) | repo <repo> has no valid name for this computer (git setting pernix.machine). Set one with: pernix repo login <repo> --login <login> --machine <name> |
| `repo-list-incomplete` | Orca's list of repos is cut off or empty, or the reader dropped an id (D4) | Orca's list of repos is incomplete. Pernix waits for the full list. |
| `repo-read-only` | data from a newer Pernix | repo <repo> was written by a newer Pernix. Update Pernix on this computer |
| `data-unreadable` | project data can't be read | the project data in repo <repo> can't be read |
| `names-unreadable` | a local copy waits with a new name | the names of the other experts in the project can't be read now |
| `name-taken` | the text's name is taken there | another expert there is already named "<name>". In a refusal also its id |
| `local-store` | `settings.json` can't be read or written | Pernix can't save on this computer. Check settings.json in its data folder |
| `place-first` | the edit, add or git on waits for a git off or a removal of the same save (D5) | waits until git is off in <projects>. For a removal: waits until the expert is removed from <projects>. Both are joined with "and" |
| `write-failed` | a repo refused the write | repo <repo> could not be written. Pernix's log has the details |

The check for the name is in the save, not in `write_refusal`: other writes work without a name.

`write_members` and `write_refusal` return the code beside today's text. Several repos in one project: the choice of today (`project.rs:516-532`), so a repo still opening goes first.

`failed` ends with "Run the same command again with --key <key>.", or with the form for a name (D10). `later` ends with "Pernix finishes this by itself." The CLI prints the key it used when a save is not complete.

## D7. Global experts

- **Ask, list, edit, remove** stay on `/api/experts/commands` (R10.3).
- **New ones (R10.8).** `add-expert` on that route is refused with `no-new-global`, except from the web listener (`Channel::Ui`). One condition.
- **Into projects (R10.5, R10.6).** `Save` with the id of a live global expert and one or more `Add`. The add lines have the global id X. Its text is the current one with the edit of that save. When every added project is `done`, a removal line ends the global one in `experts`. It is safe:
  - After a stop the expert is both global and in some projects. Project lookup goes first today, so it works. The same key finishes it.
  - Assignments find it by id. The global history keeps every version, so old chats still lead to X.
  - One thing breaks today: going on with a chat compares scope and id (`crates/pernix-engine/src/consult.rs:801-808,920`, `crates/pernix-rules/src/consult.rs:66`). After the move that would say `other-expert`. It compares the id only.
  - An item in a project that was not chosen shows "Removed from this computer", as today.
- While an expert is both, an edit also goes to the global lines. An edit over `/api/experts/commands` takes the fields it does not name from the newest text, wherever that is.
- Removing the whole expert while it is both ends the global one too, as the last step, when every project is `done`.
- `expert copy` sends a save of a new expert with git **on** and prints the text of R3.3 (R10.9). Its removal is planned with it_56b7d99f8d.

## D8. Items, and other computers

- **Records (R2.6).** An assignment stores `computer` when the live expert is global **or local**. Chats need no change: they always store the computer. Instructions and "Ask it about" are never stored. The one condition is in `line_of`, `crates/pernix-engine/src/item_experts.rs:386`.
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
    pub unreadable: Vec<UnreadableProject>, // { project, reason }, one per repo that can't be read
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
- `left` exists only for listed experts. After an expert's last project here is removed, no list names it, and only the output of the remove command says that its text is in the repo (R3.10), from `text_in_repo` of D5.
- `unreadable` has one entry per repo that is closed, opening or has unreadable data, with its project and reason code. A project with one good repo and one bad one is in it too.
- A held copy (D4) that is behind is `later`, with the reason code of the repo that can't be read.
- Nothing is said about projects this computer does not know (R5.7).
- Instructions only through `reveal_instructions`.
- `GET /api/experts` stays. Its project rows gain `copies`. A project's rows, here and in `GET /api/project`, hold the text of that project's own copy, which can be behind the newest text.
- **Events (R14.7):** `event: project` for each project whose lines changed, local and synced ones included. A global change keeps the plain `resync`. An open list reads again on both.
- `read_keys` (`project.rs:423`) maps id to one project today, so one edit arriving in two projects sends one event. It becomes a set of (id, project).

`PROTOCOL` 17 (main took 16 for it_885cf49669; `crates/pernix-api/src/lib.rs:59`, `crates/pernix-cli/src/conn.rs:13`).

## D10. CLI

`<expert>` is a name or an id (`pe_…`). In `edit`, `rm` and `show` an id that exists goes first.

```text
pernix expert add <name> --about … --persona … [--project <key>] [--add-project <key>]... [--git [<key>=]<on|off>]...
pernix expert edit <expert> [--project <key> | --global] [fields] [--add-project <key>]... [--rm-project <key>]... [--git [<key>=]<on|off>]...
pernix expert rm <expert> [--project <key> | --all-projects | --global] [--reason <text>]
pernix expert list [--project <key> | --all | --global | --item <id>]
pernix expert show <expert> [--project <key> | --global | --item <id>]
```

- `--project`, or the project of the current directory, says which expert a name means. On `add` without `--add-project` it is the expert's project. With an id, `edit`, `show` and `rm --all-projects` need no project.
- An id is accepted wherever a name is (R13.4), so also by `assign`, `change --to` and `ask`: there a name that matches wins, else the id among the same rows. An id gives no more rights or reach than the name.
- When `edit` names `--model` or `--effort` without `--agent`, the parts of the agent unit (agent, model, effort) it does not name come from the newest text by id, also for an expert named by its name and with `--global`.
- `edit <id> --add-project <project>` also works for an expert that was removed from its last project (R4.1, D5): the CLI sends the save without a lookup, and pernixd decides. Without `--add-project` such an id is unknown, exit 16.
- `--git on` without a key is for that project. With `--add-project` in the same call, `--git <key>=…` sets the choice of the added one.
- `edit --global <name> --add-project alpha --git alpha=on` turns a global expert into one of chosen projects.
- `rm` without a flag removes from the current project only, and says so. `--all-projects` removes the whole expert.
- `add --global`: refused (`no-new-global`).
- Two experts with one name: the refusal lists both ids and says to use one (R8.6).
- `list` and `show` print the id of each expert (R13.2). `list --item` and `show --item` do not.
- `list` and `show` of a project read `GET /api/experts/all` too, for the copies and places.
- `show` names the scope: `For: its projects` for an expert found by its id that is not global. `list --all` ends with `Can't read the experts of:` and one line per entry of `unreadable`.
- `list` and `show`: one line per project under the expert: `alpha: in git`, `beta: only on this computer`, `gamma: in git, gets the last change later: <reason>`, `delta: in git, not updated: another expert there is already named "DBA"`, `old-app: only on this computer, the project is not here now`, `epsilon: only on mac-7f3a` (git off there, named by another computer), `text still in the repo of zeta`. `show` adds author and time of each copy.
- `--json` on stdout: a save prints the body of D5 and `list --all` the body of D9, both unchanged. `list` and `show` of a project keep the shape of today and add `global`, `copies` and `left`. The key of an incomplete save goes to stderr. A refusal prints the error body of pernixd on stdout, its text stays on stderr.
- **Exit:** 0 when `complete`. New `Expert::Partial` = **54** when the save reached only some projects. 18 when it reached none (`nothing-saved`, D5). Other refusals as in D6, unknown id 16.

Each project prints one line, for example `alpha: saved`, `beta: saved in 1 of 2 repos; the rest get it at the next sync`, `gamma: gets it later: <reason>. Pernix finishes this by itself.` An incomplete save starts with `Saved only in some projects.` on stderr.

With `editSaved: false` that first line is `Saved only in part. The edit was not saved.` Then, for example: `alpha: still in git: <reason>.`, `beta: only on this computer now`, `delta: not removed: <reason>.`, `gamma: not changed: waits until git is off in alpha and until the expert is removed from delta.` For 1 of 2 repos: `alpha: only on this computer now, saved in 1 of 2 repos: <reason>.` or `delta: removed in 1 of 2 repos: <reason>.` Last: `Run the same command again with --key <key>.` When `edit` or `rm` named the expert by its name, the last line of every incomplete save is `Run the same command again with --key <key> and <id> in place of the name.` With an id, and for `add`, it stays as it is. With `nothing-saved` the sentence is `Nothing was saved.`

**Texts**, printed after the results from `did`, `git` and `text_in_repo`, and in the help of the flag that causes them. Exactly those of R2.9, R3.3, R3.7. Others:

- **Git off (R3.6):** "New changes stay on this computer. The repo of <project> now names it: <computer>. The text saved so far stays in the repo, and everyone who can read the repo can still read it. Your other computers can no longer use this expert in <project>." Then the second sentence of R2.9. <computer> is the name in the `off` line.
- **Whole removal (R4.5):** "A project that is not on this computer keeps its copy." When a listed project can't be read and the result does not name it, one more sentence names all of them: "Can't read the experts of beta now. If the expert is there, it stays there." The names come from `unreadable` of `GET /api/experts/all`, read before the save. Text only: exit and data unchanged, not with `--json` (L13; foreman, msg_fbdab0b53ca0).
- **Whole removal, only a local copy seen and a repo closed (D5):** the line of that project is "beta: removed on this computer. <reason text>. If the expert is in git there, it comes back." Exit code 0. The sentence "Can't read the experts of beta now." does not follow for the same project, because the result names it.
- **Global into projects (R10.7):** "Projects you did not choose can no longer use this expert."

R2.9 is printed when a local expert is assigned too.

## D11. Web files of today

Only so that they keep working. No layout change.

- `POST /api/project/commands` keeps `add-expert`, `edit-expert` and `rm-expert`. They call D5: add in this project, edit of all copies, removal from this project. `AddExpert` gains `git?: boolean`, absent = `DEFAULT_GIT`. Errors: D6, "Old routes". The answer stays `ProjectWriteResult`, and its `summary` names each project that is not done, so the toast tells it.
- `web/src/system/ExpertForm.tsx:232` and `Experts.tsx` (`CopyWindow`) send `git: true` for a project (R2.3).
- `ExpertForm.tsx`: an edit sends only the fields that differ from those the form was opened with, agent, model and effort as one unit when one of them differs, and nothing when nothing differs (R12.2), because the row of a project can show the older text of a copy that is behind. So somebody who changes only the effort also sends the agent and model that the form showed.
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
| Every project fails, any kind of change | `nothing-saved`, exit 18, when the edit is in no store (D5) |
| An edit with a git off or a removal, one of them fails | the edit is saved nowhere. `nothing-saved`, exit 18, or `complete: false`, exit 54, when another one was done (D5) |
| The same, only some repos of a project took the `off` or removal line | that project `done`, the edit waits for the same key, exit 54 (D5) |
| Stop between part A and the edit | git offs and removals done, old text. The same key writes the edit, nothing else does (D5) |
| Git off here, then a repo of the project can't be read | its text is held back from the other repos until all can be read, state `later` with the reason (D4) |
| No valid Pernix name on this computer | git off refused before the first write: `not-writable`, `computer-name-missing` (D5, D6) |
| Clock far ahead on one computer | later lines are 1 ms newer each. Order stays right |
| Only a local copy seen, a repo of the project closed | edit without a place choice there: `done`, unless it changes the name (R5.3). Git off, add with git off or removal there: `not-writable`, nothing written. Whole removal: `done` with the reason of that repo while another repo of the project takes writes, else `not-writable` (D5) |
| Git on for a copy that is behind | the newest text this computer can see is written (L15), or `name-taken` and nothing (D5) |
| Git off while another computer edits | off holds. The text reaches the local copy by sync |
| pernixd stops during a save | D5. Edits that are stored finish by sync, all else by the same key |

## Tests

No clock, sleep or timeout: `TestClock` is set by the test. Existing tests are extended where they cover the case.

| Group | Test |
| --- | --- |
| R6, R7.7, R10.1 | `crates/pernix-rules/tests/project.rs`: one table of line sets with expected place and text, each folded in every order (sets of at most 6 lines). Holds A1-B4, L2, the cases of the D2 table (two blind git offs seen from both computers and from a third one), blind choices, equal times, bad `origin` |
| R11.1, R11.2, R11.5 | `crates/pernix-store/tests/project.rs`: stored lines in `fixtures/expert-places.jsonl`, beside a ruling. The writer gives these bytes, each line has only the keys of a fixed v0.0.31 list, all are read, the ruling too. No build of the old version (foreman) |
| R1, R4, R5.5, R7.2-7.4, R7.6, R8.3-8.4, R11.3-11.4 | `crates/pernix-engine/tests/project.rs`: two cores and two projects, one edit reaches git and local copies, a taken name waits and then follows, a removal stays in its project. R7.6: the settings write is denied during a fetch, the old copy is still served, and after the next trigger with writing allowed it has the new text |
| R2.5, R3, R7.3 | same file: after git off and an edit no repo file has the new text, a second repo does not get the old text, git on writes only the current text |
| R2.5, R3.4, R5.5, R7.7 (hold, D4), rework of task 7 | same file, `text_stays_out_of_git_while_a_repo_cannot_be_read`, red before the change. Repos `ra`, `rb` in `proj`: experts X (text v1) and Y added through the core. By hand: a local "here" line for X (`on` mark of v1, later than the add line), then a local edit v2, later still. A third, empty repo `rc` joins `proj`. Two runs. **Run 1:** `ra` also has the `off` line, same id and time as the "here" line. Restart with the checkout of `ra` moved away, so its slot is closed. This restart uses `Core::open` itself, because `env.core` asserts that every slot is open. **Run 2:** no `off` line anywhere, `ra` has a broken line in `experts.jsonl`, so it is open and `unreadable`. **Expect in both, while `ra` can't be read:** `rb` has v1 and no v2 (sync), `rc` has no line with text of X (repair), `rc` has Y, a new ruling reaches `rb` and `rc`. **Then `ra` is repaired and the core opened again:** run 1: no repo has v2, `rb` and `rc` have the `off` line, `rc` has no text of X. Run 2: all three repos have v2 at once. Files: `crates/pernix-engine/src/expert_sync.rs`, `src/project.rs` (`repair`), `tests/project.rs` |
| R2.7, R11.6, R5.8 | `crates/pernix-engine/tests/settings.rs`: a bad entry survives a write and the others are served, an unknown project keeps its copy |
| R2.5, R4.4 (removal and hold), task 9 | same file, `removal_in_one_repo_keeps_text_out_of_the_other`: X in git in `proj` (`ra`, `rb`) and local in `other`. Removal from `proj` with the write to `rb` denied: `done`, `held: 1`, `repos: 2`. Allow the write, restart with `ra` closed (as in the row above), edit X in `other`: `rb` does not get the new text. Two ends. **1:** `ra` back: removed in `proj`, `rb` has the removal line and no new text, the history has one removal row. **2:** add X to `proj` with git on while `ra` is closed, then `ra` back: in git, both repos have the newest text |
| R2.5, R3.4, R5.1 (closed repo, D5) | `crates/pernix-engine/tests/project.rs`: one table test, F1 and F2 of code review round 1 red before the change. X is in git in the project by an `on` line that only the closed repo has, and this computer sees X as absent or only local. Rows: removal, git off, add with git off, a second closed repo, a repo that is still opening (`repo-opening`), each with and without an edit. Expect `not-writable` with the reason of that repo, nothing written. After the repo opens, the new text is in no repo of the project |
| R3.1, R8.1, R8.5 (git on, D5) | same file: one table test, red before the change. A local copy is behind, git on. Rows: the names can't be read: only the newest text is in the repo. The name is taken: `name-taken` with the id of the other expert, nothing written |
| R4.5 (whole removal, D5) | same file: only a local copy seen, one repo closed: `removed`, `done`, with the reason of that repo. Red before the change |
| R12.8 (repeat by name, D10) | `crates/pernix-cli/tests/expert.rs`, over the test daemon: an edit by name that also removes the current project, the write to the other one denied. The last line has the key and the id, and the command in that form exits 0 |
| R12.7-12.9, R3.9 | `crates/pernix-engine/tests/project.rs`: a write is denied at each step (`deny`, as in `partial_fan_out_held_count_then_repair`), reopen, old or new state, same key finishes without a second line. One more, `edit_waits_for_git_off_and_removal`: alpha in git, beta local, git off for alpha with an edit, the `off` write denied. The same for a removal of alpha with an edit (one table, two rows; at the end alpha is removed instead of local). `nothing-saved`, no repo file and no `settings.json` has the new text, also after a reopen with writing still denied. Writing allowed, same key: alpha local, every live copy has the new text, still no repo file has it |
| R12.1-12.6, R5.1-5.4, R8.1, R14 | `crates/pernix-daemon/tests/project.rs`: one table of saves with codes and projects, a git choice that changes nothing (all repos can be read) and one for a copy on another computer included, one read of `/all` as human and as agent |
| R10.5, R10.6 | same file: global into two projects, one denied, then finished. Chat goes on, assignment stays |
| R9 | `crates/pernix-daemon/tests/item_experts.rs`: rows and refusal for a local expert, seen from another computer, before and after git off and on. R9.4: start lines there do not name it. R9.5: its old chat is readable in full and says from which computer it is |
| R13, texts | `crates/pernix-cli/tests/expert.rs`: flags to body, exit 54, each text once, list lines. Existing `add --global` tests change to the refusal |
| R2.3 | existing `web/e2e/experts.spec.ts`: the body has `git: true`. `History.test.tsx`: two labels |
| R12.2 (web form, D11) | `web/src/system/expertFields.test.ts`: only the description changed gives only the description, only the effort changed gives the whole agent unit, nothing changed gives no field |
| R12.2 (CLI, D10) | `crates/pernix-cli/tests/expert.rs`, over the test daemon: the copy in beta is behind (`name-taken`) with an older model. An edit by name with `--project beta` and only `--effort` keeps the newest model in every project |
| R12.2 (two computers) | `crates/pernix-engine/tests/project.rs`: computer B's copy in gamma is behind (`name-taken`) with a private text, computer A replaced that text and added beta with git on. An edit on B through the old route for gamma that names only the description keeps the newest name and instructions on both computers, and the repo of beta never has the private text |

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
| R3.1-3.5, R3.9-3.11 | D1, D2, D5, D6, D9 |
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
| R12.1-12.13 | D5, D6, D9, D10 |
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

## Changelog

- 2026-12-29: first draft, with the foreman's approval of the line format (msg_598788b6a80d).
- 2026-12-29: review: git off never ends a local copy (D2), git choice that changes nothing or is for a copy elsewhere (D5), size of the local store measured (D3), limits L5 and L6.
- 2026-12-29: fits the revised requirements: git off text (D10), `nothing-saved` for every kind of change and the failed git off with an edit (D5, D6), git off without a valid Pernix name (D5, D6), last project removed (D9), th_938354be7d answered "yes to both" (D7, D8). From the build: source and expert of a carried line (D4). Tests of R7.6, R9.4, R9.5 named.
- 2026-12-29: foreman (msg_e96f3878bd54): git off first, the edit only after every git off is in every repo of its project, else it is saved nowhere (D5, D6, D10, error handling, one test).
- 2026-12-29: foreman (msg_730cec8dd991): text is held back while a repo can't be read and a newer local line exists (D4, D5, D9, red test for the rework of task 7). A removal holds the edit back like a git off, reason code `place-first` (D5, D6, D10).
- 2026-12-29: foreman (msg_b9fc9d9a7b4f): a removal from git also stores its line locally, so that the hold covers it (D4, D5, one test). A place choice for a held copy is always written (D5). Limit L7.
- 2026-12-30: brought in line with the build of tasks 1 to 19: hold and incomplete repo list (D4), reason, `computer`, unknown fields, same key (D5), two reason codes, `ExpertSaveCode` and errors of the old routes (D6), global end and old route (D7), protocol 17 (D9), CLI output, ids, and the sentence of a whole removal (D10), limits L1 to L13 as one table (D1).
- 2026-12-30: code review round 1, F1 and F2: where this computer does not see an existing expert in git, a removal, a git off or an add with git off needs all repos of the project to be readable. Else `not-writable` (D5, error handling, one test).
- 2026-12-30: code review round 2: git on writes the newest text or is refused as `name-taken` with the id of the other expert, a repeat by name needs the id, a project without a change leaves no trace of the key, whole removal gives the reason of a repo that can't be read (D5, D6, D10, error handling, three tests). Limits L3 and L11 replaced, L14 new, L12 names the id.
- 2026-12-30: check of the round 2 fixes: git on and an add with git on write the newest text this computer can see, limit L15 new (foreman, msg_09fb6e0bfdc0). A whole removal is not refused for a repo that can't be read only while another repo of the project takes writes (D1, D5, error handling).
- 2026-12-30: code review round 3, P1: a client sends only what the person changed, the web form by comparing fields, the command line by taking the rest of the agent unit from the newest text (D9, D10, D11, three tests). pernixd stays.
