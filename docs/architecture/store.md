# Store

## Machine name

Each data clone has a machine name that marks which clone wrote an item, so the two-machine LWW notice can name the kept and the lost side.

- **Stored:** git config `pernix.machine`, local to the clone (`git config --local`). Never in global or system config.
- **Default:** `<os>-<4 hex>`, for example `mac-7f3a`. `<os>` is `mac`, `linux` or `win`. The hex comes from a random id the daemon generates once per clone when the key is unset. Never the hostname, user name or home path.
- **Valid names:** 1-64 chars of ASCII letters, digits, `.`, `_` and `-`, starting with a letter or digit. An invalid config value is reported and no name is written until it is fixed.
- **Written into:** the `machine` key of `item.md` (after `wrote`) on every item write, the `wonOn`/`lostOn` keys of `lww` history lines, and the `m` key of each assignment in `assignments.jsonl` ([home computer](quiet-items.md#home-computer)). These files are committed on the `pernix` branch, so **the machine name is committed and pushed with item files** to every remote the clone pushes to.
- **Never written into:** paths, commit messages, log lines, error reports or outbound requests.
- **Change it:** `pernix repo login <repo> --login <login> --machine <name>`. `repo login` prints the current name and this command. A change applies to later writes only. Existing files keep the old name.

## A repo that does not open

- **Passes by itself** (`StoreError::passes`): git timed out, git is busy, another process holds the store lock. The daemon opens the repo again after 5 s, then doubles the pause up to 5 min. The state stays `unreadable` and its reason says that Pernix tries again by itself.
- **Lasting:** any other error. No new try by itself. The reason names the step that fixes it, then `pernix repo sync <repo>`.
- **At once:** `pernix repo sync <repo>` and "Try again" on the System page start a try now, for both kinds. Asked during a running try, one more follows if that one fails.
- **A cut setup:** the data folder is built under a temporary name and gets its own name last (`register` and `revive` in `crates/pernix-store/src/worktree.rs`). So a killed git leaves no half folder, and the next open goes on. A data folder that exists was complete once: if its `pernix.toml` is missing, that is lasting and a try changes nothing in it.
- **Off the core lock:** a try runs on its own `pernix-open` thread, first fetch included, one per repo at a time (`Core::open_jobs`, `OpenJob::run`). Only the fold (`Core::fold_open`) takes the lock. A result for a repo that was removed or replaced meanwhile is dropped.
- **Writes:** `Repo::check` runs the refusals first and writes nothing. What only a fetch or the data folder shows, such as a foreign branch on origin, is found after that.
- **Login:** a try binds as the failed open would have: the stored login, else the one of `repo login`, else the owner match with the push held.
- **Still under the core lock:** the first open at start or after Orca adds a repo, `repo login`, and the end of a normal first fetch. Each git command there can take up to 30 s.
- **At start:** the listeners answer before the first open. `/healthz` and `POST /api/daemon/stop` never wait for it, because `pernix daemon install` gives the new daemon 15 s to answer. `GET /api/help/me` never waits either: it needs no repo, and `pernix` asks it before the commands that act without the service ([help chats](help-chats.md)). Every other API request waits until all repos had their first open (`App.loaded`). A stop during the open answers the waiting requests with 503 `stopping`.

## Index behind the branch

The index of the data folder holds the writes not committed yet, and a commit writes it whole. An index that lacks something the branch has would so remove it. Every open, commit and merge first compares both (`crates/pernix-store/src/rejoin.rs`).

- **Behind:** the index lacks a file of the branch, has a `.jsonl` that does not start with the branch's lines, or an `item.md` whose `rev` is not higher. A Pernix write does none of these: it adds files, appends lines and raises `rev`. The exception is a seal restore, which may delete. It is recognised because the index then holds exactly the tree that sealed the item. Any other difference in an item that the branch sealed is behind too.
- **Causes:** a lost or restored index, a branch ref moved or deleted by hand, a killed merge whose intent is gone.
- **Join:** the index is merged into the branch tip with the rules of a fetch. A version the branch held before gives way to the branch, a new write stays, and two edits of one item go by last writer wins with an `lww` history line. Writes that are on disk and no longer in the index are taken when the item loads and its `item.md` is the one in the index or has a greater (`wrote`, `rev`). A sealed item is taken from disk only when its files match its seal. Lines of `quarantine.jsonl` and quarantine blobs are taken too. The report is `IndexJoined`.
- **Sealed items:** a sealed item that differed between index and branch ends with exactly the files of the joined index. Other bytes go to quarantine. Its folder is named in `pernix/join-intent` of the common git dir before the index changes, and the record goes once the scan has put the files right, so a kill in between is finished at the next open. An old or foreign record only sends files that differ from the index to quarantine.
- **Cut save:** the save intent is finished before the join, because a cut join leaves older files on disk than in the index. Only a seal restore deletes files, so any other missing file under an intent is put back from the index. A file that cannot be a write on top of the index, such as older files beside an old intent, goes to quarantine with its item and is reported.
- **Data folder gone:** its index stays in the admin dir of the git worktree, with the writes not committed yet. The repair checks its files out into `.~pxdata` beside the data folder, writes the `.git` file and gives the folder its name last. A cut before that leaves the index as it was, and the next open starts again. Nothing reads `.~pxdata`, and the next open removes it. If something else has taken the folder's name meanwhile, the repair stops and leaves it alone.
- **Removed by hand:** an item staged as deleted with git, and not committed, comes back.
- **Broken index:** git says that the content of the index is bad. Pernix moves the file to `pernix/index.broken-<n>` in the common git dir and never deletes it. The next step is the join for a lost index. This happens at the open, and at a commit or merge when the index breaks while the repo is open. The report is `IndexBroken` and names the kept file. A cut after the move leaves a lost index, which the next open joins, but without the `IndexBroken` report. The index of the user's checkout is never touched. A pack index (`.idx`), a lock, a timeout and an index that git may not open are not this case.
- **Limit, broken index and no data folder:** the repo stays closed (`IndexBrokenFolderGone`) and nothing is moved. The writes not committed yet are then only git objects that this index names. `git gc` refuses to run while the broken index is there, and could delete them once it is moved. With the data folder put back, the next open repairs the index.
- **Limit, broken index and a missing file:** the new index takes uncommitted writes from the files on disk. A write whose file was missing there too is then only a git object, which a later `git gc` can delete.
- **Not joined:** an object that the check or the repair needs and git cannot give back (missing, empty or unreadable), keeps the repo closed, with the git error as the reason. No index entry leaves and no file is moved. Once the object is back, the next open has every item.
- **Which objects:** with the data folder deleted, the repair needs every object in the index. With the folder there, the check reads the `.jsonl` files, `item.md` and `state.json` that differ between index and branch, in both versions. So the object of an uncommitted write to one of these closes the repo, and so does the old branch version of a file with an uncommitted edit. The object of any file that is missing or changed on disk closes it too, because the scan puts the index version back. With a changed file, that refused open has already copied the change to quarantine. Any other object does not stop the open, and the commit or the push can then fail. An object that never comes back keeps the board closed, even when the file is still on disk.
- **Find the file:** the reason can name only the object: `<oid> missing`. git also says `missing` for an object file that is empty or unreadable. `git ls-files -s` in the data folder lists the object of each file. An object that is not in the list is the version on the branch: `git ls-tree -r pernix`.
- **Way out for an uncommitted write:** when its file is still in the data folder, run `git hash-object -w <file>` there. That is enough for a missing object. An empty or unreadable object file must be moved away first, because git does not write over it. For the old branch version this does not help, because the file on disk is the newer edit: that object file has to come back from a copy.
- **Limit:** when index and branch agree, a file only on disk is a foreign edit and goes to quarantine. After a `git reset`, that includes a write not committed yet: a new item leaves the board and an edit gives way to the committed version. The `ForeignEdit` report names the item, the quarantine folder and `quarantine.jsonl`, which lists the blob of each file. Pernix does not put the item back by itself. An item that was sealed and not committed stays in its folder instead, is reported as `Tampered` and is in no commit.
- **Limit, tampered sealed item:** suppose a commit not made by Pernix changed the files of a sealed item, and the index is from before that commit. This index looks the same as a seal restore. The next commit then puts the sealed files back without a report or a quarantine copy. The item ends as it was sealed, and the changed bytes stay only in the history of the branch.

## Item types

From [p119-types-cases](../specs/2026-12-06-p119-types-cases/design.md) (P1, R1, R2, R4).

- **Stored in `item.md`:** key `type` is `spec`, `task` or `spike`. Writers always write these names.
- **`needsQa`:** Task only. `true` = QA declared yes, `false` = no (the QA skip bit follows it), no key = undeclared. A Task starts only once declared. Never written on a Spec or Spike.
- **`spike`:** Spike only, an object `{report, accepted: {by, at, noFollowUp}}`. `report` is the current `spike-report` attachment; a new report clears `accepted`. No key on a Spec or Task.
- **Follow-up link:** the follow-up item's `relates_to` holds the Spike id. `Index.related` is a sorted `(target, source)` side table, rebuilt with the index and updated on item write; `Index::Entry` stays at 112 B.
- **Legacy `one-off` (R1.9, R1.10):** a stored `one-off` loads through `legacy_one_off(skips, status)` (`crates/pernix-store/src/text.rs`): all skips -> Spike; Draft or Planned -> Task, undeclared; else Task with `needsQa` = QA not skipped. A legacy Spike gets an empty `spike` object. History `type` lines with `one-off` load as `task`. The next write stores the new name. No client may send `one-off`.

## Docs

From [p119-types-cases](../specs/2026-12-06-p119-types-cases/design.md) (P2, R3.1, R3.7).

- **Stored in `state.json`:** `docs` holds the slots the type allows: four entries on a Spec (`requirements`, `design`, `test-cases`, `tasks`), one on a Task (`test-cases`), none on a Spike. A `test-cases` entry carries `cases`, the case ids of its current version. An approved entry with an open decision carries `outdated` (`by`, `at`).
- **Legacy shape:** a Spec with three entries loads with `test-cases` `missing`; the next write stores four. Any other count, or a kind out of place, is `Corruption::Name`.
- **History:** `qa-cases` and `qa-case-review` lines and attachments of those kinds still load. No new ones are written.

## Auto Merge

From [auto-merge-default](../specs/2026-11-28-auto-merge-default/design.md) (D1-D3, D7).

- **Stored in `item.md`:** optional key `autoMerge`. `true` is On, `false` is Off, no key is Use default (the item follows `<data>/settings.json` `autoMergeDefault`). An item without an own value, Spec or Task, writes no key. A Spike has no Auto Merge.
- **History:** `auto-merge` lines carry `from` and `to` as `true`, `false` or `null` (`null` = Use default). Older lines with `bool` values parse unchanged.
- **Legacy rule (D3):** a stored `false` on a non-terminal item, Spec or Task, with no `auto-merge` history event loads as Use default. Every other stored `false` is Off, including sealed or terminal items. The item's first save by the new daemon writes the decided form. The rule is a pure function of the item's bytes, so every clone gets the same answer.
- **Limit (SL-D1):** the legacy rule depends on `history.jsonl` being append-only and union-merged. A tool that rewrites or truncates history can turn an Off item into Use default.
- **Routes:** `GET`/`PUT /api/limit` (in-progress limit), `GET`/`PUT /api/settings/auto-merge` (Auto Merge default, set by the human only) and `GET`/`PUT /api/settings/cards-per-column` (cards per column, set by the human, or by the foreman with the human's words as `quote`; each change with a quote is kept in `cardsPerColumnChanges` with value, time and actor). These values live in `<data>/settings.json`. No item file is written when the default changes.

## Human go

- **Stored in `item.md`:** key `humanGo`. `true` from creation in Planned or a move Draft -> Planned, `false` again after a move back to Draft (T17). A Draft written up to v0.0.16 can still carry `true`. It loads unchanged.
- **Ever approved:** `ever_go` (`crates/pernix-rules/src/table.rs`) is true when `humanGo` is `true`, or `history.jsonl` has a `created` line with status `planned` or a `status` line with `to` `planned`. Two rules ask it: the waiting-for-human marker on a Draft the human created, and T18, where the foreman without the human's quote may abandon only an item it created that was never approved.
- **Limit:** both rules depend on the item's full history. History cleanup must keep the `created` line and every `status` line to `planned`. Without them a human-created Draft that was moved back loses its marker, and the foreman can abandon a Draft the human approved before without a quote.

## Auto Approve

From [auto-approve-default](../specs/2026-11-29-auto-approve-default/design.md) (D1-D3, D7, D8).

- **Stored in `item.md`:** optional key `autoApprove`. A list is the item's own set (`[]` = none), no key is Use default (the item follows `<data>/settings.json` `autoApproveDefault`: On = all four docs on a Spec and `test-cases` on a Task, Off = none). A Task's own set is `[test-cases]` or `[]`. A Spike always writes `autoApprove: []`.
- **History:** `auto-approve` lines carry `from` and `to` as a list or `null` (`null` = Use default). Older list lines parse unchanged.
- **Legacy rule (D3):** a stored all-three set on a non-terminal Spec loads as Use default when it has no `auto-approve` history event, its latest `auto-approve` event shares its key with a `type` event, or that event does not set all three (the latest `auto-approve` event not part of a type change must set all three). The legacy set is `DocSet::LEGACY_ALL` (the three docs before `test-cases`); a kept own set does not gain `test-cases` (R3.7). Every other stored set is the item's own, including sealed or terminal items, Tasks and Spikes. The item's first save by the new daemon writes the decided form. The rule is a pure function of the item's bytes, so every clone gets the same answer.
- **Default:** no stored `autoApproveDefault` is On (today's behaviour). An unreadable one is Off, the file stays as it is and later saves of other keys keep its bytes. A `settings.json` that is not a JSON object is copied to `settings.json.bad-<ms>` (daemon log line) and overwritten with the Off marker `{"autoApproveDefault":{"on":false}}`. If that write fails the bad file stays, so restarts keep reading Off. A file that cannot be read stays as it is and reads Off, with nothing written.
- **Routes:** `GET`/`PUT /api/settings/auto-approve` (Auto Approve default, set by the human only), beside `/api/settings/auto-merge` in `<data>/settings.json`. No item file is written when the default changes.

## Priority, size and category

Three optional keys in `item.md`, after `machine` and last in `KEYS` (`crates/pernix-store/src/frontmatter.rs:34`), 25 -> 28 keys:

- `priority`: `low`, `medium`, `high` or `urgent`.
- `size`: `tiny`, `small`, `medium` or `large`.
- `category`: `feature`, `bug`, `nfr` or `chore`.

They stand after `machine` because an older reader stops at the first key it does not know. The stamp of a two-sided edit reads `rev` and `wrote` before that key, so a newer remote edit keeps its time. With the keys after `effort`, an older `pernixd` reads the minimum stamp and drops the newer remote edit.

Each change adds one history line:

- `{…,"op":"priority","from":"medium","to":"high","quote":"…"}`
- `{…,"op":"size","from":"small","to":"large"}`
- `{…,"op":"category","from":"bug","to":"chore"}`

`from` and `quote` are absent when `None`. `OP_NAMES` 59 -> 62.

Only the human and the foreman set them. The daemon refuses a create by the foreman without a category, for any type (`CategoryRequired`, R3.6), and a Spec or Spike by the foreman without a size (`SizeNotAllowed`, R3.3). The human and any other agent may create without them (R3.4, R3.7).

A priority is human-set (R2.3, `priority_human_set`) when the newest priority history line whose `to` is the current value is by the human or carries a quote. Newest means by event time, not by place in the file, because a merge appends the other clone's lines. A create without priority writes no line and does not count. A foreman's create line has no quote, so it does not count either. A quoted edit is recorded also when the value stays the same. The human never needs `--quote`. The foreman needs it only to change a human-set priority, else the command exits 10 `HumanWordRequired`.

No key when the value is `None`. Load fills no default: a missing `priority` stays unset. A stored `medium` with no priority line to `medium` in the history loads unset too (the old create wrote it with no line), and the index reads it the same way. The start sweep and the board read a missing `priority` as `medium`. A missing `size` reads as tiny on a Task (R5.2, `Item::size_resolved`) and as last on a Spec or Spike. The board sorts missing values the same way as the start sweep (R5.4).

## Own model names

Own-model agents (OpenCode, Codex, Antigravity, `crates/pernix-model/src/own_model.rs`) take names the agent's own pattern accepts, listed by Orca or not. A name outside the old shape `[a-z0-9.-]{1,32}` is stored as a token: `px-` + 29 base32 chars of its SHA-256, computed in `crates/pernix-model/src/models.rs`. In memory, on the wire and on screen the name is used; every stored field holds the token: `item.md` `model:`, history lines, DAG picks, actors, role agents, experts, consultations, and `settings.json` `roleAgents`, `aiHelp`, `experts` and `localExperts`. The names behind the tokens are kept in:

- `<login>/project/models.jsonl`, one `{"name":..}` line per name, append-only, merged by line union. A repo's writes add the line in the same journal write as the token.
- `settings.json` `modelNames`: every wide name any global entry used. Never shrinks.
- `settings.json` `ownModels`: the saved names per agent, in order of adding. Removing a name deletes it from here only.

`Repo::open` and settings load intern every name. A token whose dictionary line has not synced yet shows as the token, and a start refuses it: "model name not known on this computer yet". Saved names are served by `GET`/`POST`/`DELETE /api/settings/models`.

Older pernixd: it reads a token as an ordinary narrow name, shows the `px-` code in place of the name and never marks the item `Corrupt`. It reads neither `models.jsonl` nor the two settings keys, and keeps them on save. Proof: `crates/pernix-store/tests/models.rs`. The store `SCHEMA` stays 1; the protocol bump is in [upgrade](#upgrade) and [watch doorbell](watch-doorbell.md#protocol).

## Upgrade

Upgrade `pernix` and `pernixd` together on every clone that shares the repo's `pernix` branch. The store schema stays 1, so an older daemon does not stop at `SchemaTooNew`. It cannot parse an item without the `autoMerge` key or a `null` history value and treats such an item read-side only: `load` fails `Corrupt`, the board still lists it, and the daemon rewrites, quarantines, commits, pushes and seals nothing because of it. A diverged merge keeps the remote's item dir byte for byte. Readable there are only those items whose Auto Merge value and history come entirely from an older daemon. Every item the new daemon creates or sets is unreadable there: a create with a value or a set on an unset item appends an `auto-merge` event with `"from":null`, which the older `lines.rs` rejects, and append-only history keeps that item `Corrupt` there for good. A CLI and daemon of different versions refuse at `/healthz` (`PROTOCOL` 19). Proof: the R9 probe c5faa6c on the older store code. The new daemon loads both forms: `tri_state_from_remote_loads` (`crates/pernix-store/tests/sync.rs`).

Priority, size and category (`PROTOCOL` 9, R10.1 to R10.3) are written from the first release, with no read-only release before them. Items without the new keys stay usable on an older `pernixd` (R10.1), and an item with them loads with its values after the upgrade, without repair (R10.2). Different CLI and daemon versions refuse each other (R10.3), so no given value is dropped silently. An older `pernixd` shows an item with one of the new keys as unreadable. An older `pernixd` never changes an item by itself. But when the same item is edited on an older and on an upgraded clone between two syncs and the older edit is the last, the item loses its new priority, size and category. The history keeps them, and setting them again repairs it.

Auto Approve follows the same rule (auto-approve-default SL4, R10). An older daemon cannot parse a Spec item without the `autoApprove` key or an `auto-approve` history line with `null`, so every Spec the new daemon creates unset or sets is `Corrupt` there and read-side only, as above. A daemon from before this change keeps the unowned `autoApproveDefault` key on save. Proof: the R10 probe 44e44f06 on the older store code. The new daemon loads both forms: `approve_tri_state_from_remote_loads` (`crates/pernix-store/tests/sync.rs`).

## Protecting the pernix branch

From [p119-types-cases](../specs/2026-12-06-p119-types-cases/design.md) (R9, Q6).

Only `pernixd` writes the `pernix` branch. Each repo should carry a GitHub ruleset that blocks force pushes and deletion of `pernix`. Fast-forward pushes stay allowed, so the daemon keeps syncing. Ruleset fields (`ruleset.json`), with no bypass actors:

```json
{
  "name": "pernix branch",
  "target": "branch",
  "enforcement": "active",
  "conditions": { "ref_name": { "include": ["refs/heads/pernix"], "exclude": [] } },
  "rules": [{ "type": "deletion" }, { "type": "non_fast_forward" }],
  "bypass_actors": []
}
```

A human with admin rights on the repo creates it once. Example only, no agent runs it:

```sh
gh api repos/<owner>/<repo>/rulesets --method POST --input ruleset.json
```

Pernix's local guard (`no-hand-edits`, a pre-tool hook in every harness) refuses agent commands that write to `.pernix/` or push to `pernix` directly. A Bash `git push` stage, with or without `-C <dir>`, is refused when a word is `pernix`, `+pernix`, `refs/heads/pernix`, a refspec ending `:pernix` or `:refs/heads/pernix`, `--all` or `--mirror`. Reason: `pushes to the pernix branch go through pernixd`. The guard is a seat belt, not a security boundary: a command built at run time, a script or an alias passes. The daemon's own pushes do not pass through the hook. The ruleset is the protection on GitHub.

## Local expert copies

From [2026-12-29-expert-projects](../specs/2026-12-29-expert-projects/design.md) (D3).

- **Stored in `<data>/settings.json`:** key `localExperts`, an array of expert lines, oldest first. Each line uses the codec of project lines (`expert_to_json` and `expert_from_json`), and its project is the real project name.
- **Damaged entry:** kept in the raw array, skipped and logged with its index and reason, never its text. A value that is not an array gives no local copies, refuses writes with `local-store`, and stays as it is.
- **Writes:** one save writes all its local lines in one `save_settings`. Every change of any setting writes the whole file, so the file grows with each edit of a local copy ([experts](experts.md#known-limits), L6).
- **Older pernixd:** v0.0.31 never reads the key and keeps it on save.
