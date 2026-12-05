---
status: approved
createdAt: 2026-11-23T18:36:03Z
updatedAt: 2026-11-23T18:44:19Z
approvedAt: 2026-11-23T18:44:19Z
---

# Requirements: API gaps (Rust data the approved designs need)

**Spec ID:** 2026-11-23-api-gaps
**Author:** architect worker, task_d67756da177d; revision task_f39d39c81c9d

## Introduction

Plan P53, spec A of two (ruling Q1). One PR, `crates/` + `Cargo.toml`/`Cargo.lock` + regenerated `web/src/api/*.ts` (`cargo xtask gen-ts`) only. Adds API data and routes the approved designs need and merged web specs could not get. Each requirement names the web deviation it closes and the web seam that later consumes it. UI switches = later small web spec (threads-docs-ui owns `web/` now). Thread title, unread, finding count, round cap and per-case QA verdicts (former R10, R11) are deferred to spec api-gaps-2 (section at the end), dispatched after this PR merges.

Contracts built on: model-rules (`table.rs` `moves`, lock table R2.3, R6.1 skip reason, R7 dependencies), store (D4 merge, D8 LWW + `LwwLoss`, D9 seal, `state.json`, JSONL line DTOs with `deny_unknown_fields`), orca-reader (`snapshot.rs` `Project { id, name }`, `Repo { remote }`), engine-api (`wire.rs` views, `Core`, routes, `PROTOCOL = 2`, K18 budgets), cli (every route a command, typed `--json`), watch, service (tripwire).

Deviations closed (source -> seam that later consumes the data):

| Req | Deviation | Seam (later web spec) |
|---|---|---|
| R1 | board-ui DV2 project shown as key | `web/src/text/labels.ts` `projectLabel` |
| R2 | board-ui DV3 text filter id + title only | `web/src/board/filters.ts` `matchesText` |
| R3 | board-ui DV11 one CI row, no Open PR / Open run | `web/src/item/pr.ts` `prView` |
| R4 | board-ui DV12 + DV13d restore; plan backlog "item path / reseal have no route"; cli D10 | `web/src/item/seal.ts` `sealView` |
| R5 | board-ui DV15 two-machine notice without machine + field | `web/src/item/lww.ts` `lwwNotice` |
| R6 | board-ui D1 / DS2 moves read per gesture | `web/src/move/flow.ts` `loadTargets` |
| R7 | P50 review F6 bug: T4/T5 reported allowed, command 409 `assignee-required` | `web/src/move/flow.ts` `targetsOf` |
| R8 | item-form DV4 / Q2 locks only after refusal | `web/src/form/locks.ts` `locksOf` |
| R9 | threads-docs-ui C4 / RK7 no Rust test pins attachment headers | none (test only) |
| R13 | item-form DV7 / Q3 create with deps or skips is two steps, partial failure | `web/src/form/submit.ts` `createPlan` |

Deferred to spec api-gaps-2: threads-docs-ui DV3 / D11 / Q2 (thread title), DV1 / D2 / Q5a-d (unread, finding count, round cap, per-case verdicts).

## Alignment with Product Vision

- K2, K9: deps and skips set in the create request.
- K4: moves never report In Progress / Specifying as reachable by `move` without an assignee.
- K7: PR URL, per-job checks, run URL.
- K8: tampered list, show changes, restore sealed version.
- K14: every new route and request field has a CLI command or flag.
- K16: two-machine LWW notice names machine and field.
- K17: project display name for the project filter.
- K18: new board data (moves, search) within measured budgets.
- K2, K5, K6, K13 parts (thread title, unread, review and QA report data): deferred to spec api-gaps-2.
- Ruling 2026-11-17 "Approved": designs 2.1 visual contract. Rulings > designs > proposal.

## Goals

- **G1.** Every R1-R9 and R13 datum or behaviour is served by the daemon and reachable over HTTP and CLI, each pinned by a Rust test.
- **G2.** `web/src/api/*.ts` regenerated, committed, drift check green; web typecheck, lint, unit, build, e2e green with no hand-written `web/` file changed.
- **G3.** Item files written before this spec load and seal-check unchanged; files written by this spec round-trip byte-stable; absent new keys mean today's meaning (Q3).
- **G4.** K18 budgets for board read, search, item read and the new routes stated in design.md and asserted by tests.
- **G5.** `move` / `moves` agree: no target reported allowed that the command refuses for a missing input (R7).

## Non-goals

- **NG1.** Hand-written files under `web/`. threads-docs-ui owns `web/` except `web/src/api`; UI switches = later web spec.
- **NG2.** Release, installers, upgrade notes (P9).
- **NG3.** Starting workers, Start UI, agent/model matrix (P11, W4).
- **NG4.** Daemon network calls or `gh` for PR, CI or checks (Q5). Agents record CI via commands, as today.
- **NG5.** Accept-drift reseal (new seal over tampered bytes): design 03 notes "restoring the sealed version is the only fix" (Q6).
- **NG6.** Store format version marker, version bump or backfill of existing item files (Q3).
- **NG7.** Optional reason on `set-skips` (Q12 no).
- **NG8.** Former R10, R11 (thread title, unread, finding count, round cap, per-case QA verdicts): spec api-gaps-2.

## Requirements

### Requirement 1: Project display name (DV2)

**User Story:** As the human, I want projects shown by their Orca name, so that the filter and labels read like Orca.

#### Acceptance Criteria

1. WHEN `GET /api/system` is served THEN `SystemStatus` SHALL carry, for every project in the Orca projects section, its key and Orca display name.
2. IF a project key used by an item or repo is not in the Orca projects section THEN the response SHALL carry no name for it; the daemon SHALL never invent one.
3. WHEN the Orca projects section changes THEN the next `GET /api/system` SHALL return the new names.
4. WHEN `pernix system --json` runs THEN its output SHALL carry the same names.

### Requirement 2: Description in board text search (DV3)

**User Story:** As the human, I want the board text filter to match descriptions, so that I find items by what they are about.

#### Acceptance Criteria

1. WHEN `GET /api/board/search?text=<t>` (with optional `project`/`repo`, Q4) is served THEN the daemon SHALL return the ids of the items whose id, title or description contains `t`, case-insensitive (Unicode simple case fold), over the same items `GET /api/board` returns for the same `project`/`repo` query.
2. WHEN `GET /api/board` is served THEN its payload SHALL not carry descriptions (Q4).
3. WHEN an item's description changes (command, merge, fetch) THEN the next search SHALL use the new text.
4. IF `t` is empty or over 200 chars THEN the daemon SHALL refuse 422; design.md may fix another bound.
5. IF an item is unreadable (`error` set) THEN it SHALL match on id only.
6. WHEN the search runs on the 300-item fixture THEN it SHALL meet the time and allocation ceiling design.md fixes (K18).
7. WHEN the CLI runs the board command with a text filter THEN it SHALL call the same route.

### Requirement 3: PR URL, per-job checks, run URL (DV11)

**User Story:** As the human, I want the PR card to show each CI job and links to the PR and the run, so that I see what failed and open it.

#### Acceptance Criteria

1. WHEN an item has PR state AND its repo's Orca remote identity is `github.com/<owner>/<repo>` THEN `ItemView` SHALL carry `prUrl` = `https://github.com/<owner>/<repo>/pull/<number>`; otherwise `null` (Q5).
2. WHEN `record-ci` carries per-job checks (name, state `pass` | `fail` | `running`, optional run URL, time) THEN the PR state SHALL keep that list for that head, replacing the previous list, and `ItemView.pr` SHALL return it.
3. WHEN `record-ci` carries a run URL THEN `ItemView.pr` SHALL return it as the run URL.
4. IF `record-ci` carries no checks and no run URL THEN behaviour SHALL equal today's (one CI state), and items recorded before this spec SHALL read with no checks.
5. IF a URL is not `https://` with a host, or exceeds 2 048 bytes, or a check name is empty or over 120 chars, or more than 64 checks are sent THEN the command SHALL be refused 422 and nothing SHALL change.
6. WHEN `record-ci` is replayed with the same idempotency key THEN checks and run URL SHALL be part of the fingerprint (same key, different checks -> 409 as today).
7. WHEN the daemon serves or records PR data THEN it SHALL make no network call and SHALL never invoke `gh` (Q5); a test with a `gh` stub on `PATH` that fails when run SHALL prove it for item read and `record-ci`.
8. WHEN the CLI records CI THEN it SHALL accept repeated check flags and a run URL flag.

### Requirement 4: Tampered files, show changes, restore, item path (DV12, DV13d, backlog)

**User Story:** As the human, I want to see which files of a sealed item changed, what changed, and restore the sealed version, so that history stays trustworthy (K8).

#### Acceptance Criteria

1. WHEN the seal check of a sealed item returns `Mismatch` THEN `ItemView` SHALL carry the differing paths relative to the item dir, each with change `changed` | `added` | `removed`, sorted by path bytes; `[]` when `Match` or unsealed.
2. WHEN a client requests show changes for a tampered item THEN the daemon SHALL return per path: change kind, and for text files a unified diff sealed -> current; for binary or over-cap files size and hash of both sides only. Output bounded (design fixes caps).
3. WHEN the sealed version is needed THEN the daemon SHALL take it from the tree of the commit on the `pernix` branch that added `<item dir>/seal` (Q6 O1); IF that commit cannot be found THEN show changes and restore SHALL be refused 409 with that reason and nothing SHALL change.
4. WHEN the human requests restore of a tampered item THEN the daemon SHALL write the sealed bytes back (restore changed and removed files, delete added ones), commit, re-check the seal to `Match`, clear `tampered`, and emit an item event watchers and the board see; replaced bytes stay reachable in `pernix` branch history.
5. IF the requester fails the identity rule the existing human-only commands use THEN restore SHALL be refused with the refusal those commands return (no new refusal variant, Q2) and nothing SHALL change (Q6).
6. IF the item dir is unclean (any path under it differs between worktree, index and `pernix` HEAD, or the store holds pending writes for it) THEN restore SHALL be refused 409 and nothing SHALL change (Q6); the refusal SHALL name the differing paths relative to the item dir only, and its text, through the existing refusal text path, SHALL say the next step: commit or discard the local edit, then restore.
7. IF the item is not sealed, or its seal check is `Match` THEN restore SHALL be refused 409 and nothing SHALL change.
8. WHEN restore runs THEN it SHALL read, write or delete no path outside the item's own dir; a test SHALL assert every other path of the data worktree byte-identical before and after (Q6).
9. WHEN restore crashes at any store crash point THEN reopen SHALL leave either the tampered or the sealed state, with tampered bytes reachable (no loss).
10. WHEN `pernix item path <id>` runs THEN the CLI SHALL print the item dir path from a new daemon route; IF the item is unknown THEN exit with the not-found code.
11. WHEN the CLI runs show changes and restore THEN it SHALL call the same routes (K14).

### Requirement 5: Machine name and field on LWW (DV15)

**User Story:** As the human, I want the two-machine notice to say which machine's value was kept and for which field, so that I know what to check.

#### Acceptance Criteria

1. WHEN a merge resolves an item by LWW THEN the `lww` history event SHALL record the item fields whose values differ between winner and loser (as existing `Field` names) and the machine name of the winning and of the losing write, each read from that side's LWW unit.
2. WHEN two clones resolve the same pair THEN they SHALL write byte-identical `lww` lines (store D8 dedupe holds).
3. IF a side was written without a machine name (before this spec, or no name set) THEN that side's machine SHALL be `null`.
4. WHEN `ItemView.history` returns an `lww` op THEN it SHALL carry fields and machines.
5. WHEN a clone has no machine name set THEN the daemon SHALL generate once per clone the default `<os>-<4 hex>` (short OS name + 4 hex chars of a random id, for example `mac-7f3a`) and store it in git config `pernix.machine`; it SHALL never read the hostname, the user name or the home path for it (Q7).
   - Amended 2026-12-05 (human ruling, verbatim: "O1", choosing O1 of: "Check on first fetch: before a clone writes its first item, Pernix reads the machine names already on the `pernix` branch and picks a new random name if its own is taken. Names stay short."): a default name SHALL be unique per repo. Git config `pernix.machineBy` SHALL record how the name was chosen: `default` (Pernix's pick, not yet used by a write), `kept` (Pernix's pick, used by a write) or `human` (set by `pernix repo login --machine`); unset is treated as `kept`. WHILE it is `default`, at open, after each fetch and before each `item.md` write, the store SHALL read the machine names that the local copy of the remote `pernix` branch (`refs/remotes/origin/pernix`, however old) records, in the `machine` frontmatter key of each `item.md` and the `wonOn`/`lostOn` of each `history.jsonl` LWW line, and IF its own name is among them THEN pick a new random `<os>-<4 hex>` name (8 tries, then `<os>-<8 hex>`, 8 tries) and rewrite `pernix.machine`; it SHALL not read the same tip twice. The first `item.md` write SHALL set `kept`. A `kept` or `human` name SHALL never change. IF there is no local copy of the remote branch (never fetched, or no `origin`) THEN the name SHALL stay as it is, the write SHALL go ahead, and the check SHALL run again once a fetch brings one; a write SHALL never wait on the network for it (local git only: one `git grep` of the local ref). `pernix.machineBy` SHALL be written before `pernix.machine`.
6. WHEN `pernix repo login` binds a clone THEN it SHALL print the machine name that will be written and the CLI command that changes it, so the human can change it before the first write; a CLI command SHALL set any valid name per clone (git config `pernix.machine`), the hostname included, and a change SHALL apply to later writes only.
7. WHEN `GET /api/system` is served THEN it SHALL show each clone's machine name.
8. WHEN the daemon writes a machine name THEN it SHALL write it only in LWW records (the LWW unit's write marker beside `wrote` and the `lww` history line); never in paths, commit messages, log lines, error reports or any outbound request (Q7).
9. WHEN tests and fixtures need a machine name THEN they SHALL use synthetic names only; no real hostname in committed files.
10. WHEN this spec closes THEN the closeout docs (`docs/architecture/`) SHALL state that the machine name is committed and pushed with item files.
11. WHEN tests generate the default machine name THEN a test SHALL assert it never contains the hostname or the user name of the test host.
12. IF a machine name set by CLI or found in git config is empty, over 64 chars, non-ASCII, or contains spaces, control characters or path separators (`/`, `\`) THEN it SHALL be refused (CLI: refusal, nothing written; config: no name written until fixed), pinned by a validation test.

### Requirement 6: Moves on BoardEntry (D1 / DS2)

**User Story:** As the human, I want drag targets known before I drag, so that the board needs no item read per gesture.

#### Acceptance Criteria

1. WHEN `GET /api/board` is served THEN every readable `BoardEntry` SHALL carry `moves` equal to `ItemView.moves` for the same viewer and the same state.
2. WHEN a change to another item alters an entry's moves (capacity, dependency done, doc approval) THEN the next board read SHALL reflect it.
3. IF an entry is unreadable (`error` set) THEN its `moves` SHALL be absent.
4. WHEN the board is read on the 300-item fixture THEN time and allocations SHALL stay within the new ceilings design.md fixes and the alloc test asserts.

### Requirement 7: BUG, moves vs `assignee-required` (F6)

**User Story:** As any actor, I want `moves` to tell the truth, so that the UI never offers a move the command refuses.

#### Acceptance Criteria

1. WHEN `moves` is computed for Planned -> Specifying (T5) or Planned -> In Progress (T4) THEN the verdict SHALL be `allowed { needs }` with `needs.assignee` true (new `Needs` field, optional in TS, Q8) whenever item facts allow the start, and SHALL never be a plain `allowed` that `move` refuses 409 `assignee-required`.
2. WHEN a property test runs over items, actors and every target THEN for every verdict `allowed { needs }`, the matching command (`move`, or `start` when `needs.assignee`) with exactly the inputs `needs` names SHALL never be refused for a missing input.
3. WHEN R6 serves board moves THEN they SHALL carry the same fix.

### Requirement 8: Locks on ItemView (item-form DV4 / Q2)

**User Story:** As the human, I want locked fields shown before I edit, so that the form does not wait for a refusal.

#### Acceptance Criteria

1. WHEN `GET /api/items/{id}` is served THEN `ItemView` SHALL carry `locks: Field[]`: every field the lock table (model-rules R2.3) refuses for this viewer now.
2. WHEN a property test runs over non-terminal items THEN for every field in `locks` the matching edit command by that viewer SHALL be refused `field-locked`, and for every field not in `locks` it SHALL not be refused `field-locked`.
3. IF the item is Done or Abandoned THEN `locks` SHALL list every field (edits refused `item-terminal` as today).

### Requirement 9: Attachment header test (threads-docs-ui C4)

**User Story:** As a maintainer, I want the attachment response headers pinned, so that a daemon change cannot silently make an upload executable.

#### Acceptance Criteria

1. WHEN Rust tests run THEN one test SHALL serve, through `router()`, one attachment per media type (png, jpeg, gif, webp, markdown, SVG, HTML, other binary) and assert `Content-Type`, `Content-Disposition` (`inline` for png/jpeg/gif/webp/markdown, `attachment` for the rest), `X-Content-Type-Options: nosniff` and `Content-Security-Policy: default-src 'self'`.
2. WHEN `routes.rs` or `headers.rs` changes a header for any of those types THEN that test SHALL fail.

### Requirement 12: Wire, generated types, compatibility

**User Story:** As the foreman, I want this PR to merge alone, so that threads-docs-ui is not blocked or broken.

#### Acceptance Criteria

1. WHEN `cargo xtask gen-ts` runs THEN `web/src/api/*.ts` SHALL equal the committed files.
2. WHEN CI runs on the PR THEN web typecheck, lint, unit, build and e2e SHALL pass with no hand-written `web/` file changed.
3. WHEN wire types change THEN no new member SHALL be added to a union the web switches exhaustively (`Op`, `Action`, `TextField`, `Field`, `Role`, `RuleError`, `Pre`, `PreFailure`, `Status`, `FlagKind`, `Stage`, `Verdict`, `Ci`, `RedCause`, `PrVerdict`, `EndReason`, `Channel`, `ActorView`, `DocKind`, `DocGate`, `Effort`, `Until`, `ItemType`); every new field on a response or request type SHALL be optional in the generated TS (`?:`); new refusals SHALL reuse existing variants (Q2).
4. WHEN a request body omits every new field THEN it SHALL mean what it means today.
5. IF a wire type changes incompatibly THEN `PROTOCOL` SHALL be bumped and design.md SHALL say so; otherwise `PROTOCOL` stays 2, stated explicitly in design.md.
6. WHEN a new key is absent from a stored file THEN it SHALL read as today's meaning; the daemon SHALL neither backfill existing files nor write a format version marker (Q3).
7. WHEN item files written before this spec (fixtures taken from main) load THEN they SHALL parse, round-trip byte-identical, and sealed ones SHALL check `Match` (Q3 test 1).
8. WHEN an item file written by this spec, carrying every new key, is loaded and saved again THEN its bytes SHALL be unchanged (Q3 test 2).
9. WHEN the second of this spec and threads-docs-ui merges THEN it SHALL merge main and rerun `cargo xtask gen-ts`.

### Requirement 13: Deps and skips on CreateItem (item-form DV7 / Q3; ruling Q11)

**User Story:** As the human, I want an item created with its dependencies and skips in one request, so that a create never half succeeds.

#### Acceptance Criteria

1. WHEN `POST /api/items` carries `deps` (target, gate point) and/or `skips` (with a reason when non-empty) THEN the daemon SHALL create the item with them in one command group: `created`, one `dependency-added` per dep, and `skips` with the reason, all existing ops.
2. IF any dep or the skip set would be refused by the rules `add-dependency` or `set-skips` apply for that actor (unknown target, self, cycle, terminal target, missing reason, role) THEN the whole create SHALL be refused with that error and nothing SHALL be created (all or nothing).
3. IF `deps` and `skips` are absent or empty THEN create SHALL behave as today.
4. WHEN create is replayed with the same idempotency key THEN deps, skips and reason SHALL be part of the fingerprint.
5. WHEN `CreateItem` is generated to TS THEN `deps`, `skips` and the reason SHALL be optional fields (Q2).
6. WHEN items are created this way THEN item files SHALL use only existing keys (no store format change).
7. WHEN the CLI creates an item THEN it SHALL accept repeated dependency flags (target + gate point), skip flags and a skip reason flag (K14).

## Non-Functional Requirements

### Code Architecture and Modularity
- Rules stay pure (`pernix-rules`); new derived data (locks, moves fix, create with deps/skips) computed there, not in engine or api.
- Store owns every file format change and the seal diff/restore; engine orchestrates; api maps routes; cli maps commands. No new crate, no new dependency without a design.md reason.

### Performance
- K18: board read with moves, search, item read with locks, show changes: per-op allocations and time ceilings in design.md, asserted by alloc and release perf tests on the 300-item fixture.
- Unchanged Orca tick still allocates 0.

### Security
- URLs accepted only `https://` with host; rendered nowhere by the daemon.
- No network call and no `gh` for PR data (R3.7).
- Restore human-only by the existing identity rule; restore touches only the item's own dir; diff and path routes behind the existing session/CLI auth.
- Machine name written only in LWW records (R5.8).
- Attachment headers pinned (R9).
- No real user name, home path, private repo name, hostname or token-shaped literal in committed files or fixtures.

### Reliability
- Restore crash-safe at every store crash point; tampered bytes never lost.

### Test safety (binding, copied into every task in tasks.md)
- Scratch HOME and scratch data dirs; env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`; never the real `~/.pernix`, never a real service manager (service tripwire green).
- Never the human repos, `~/.gitconfig`, gh auth or SSH keys; no push to a real remote; never the live Orca socket; never invoke real `orca`, `claude`, `agy`, `opencode`; listeners on loopback ephemeral ports only.
- No desktop or browser driving, no visible windows, no command that can raise an OS auth or permission dialog (`sudo`, `osascript`, `security`, `sfltool`).
- Every gate run has a hard timeout. One shared `CARGO_TARGET_DIR` per spec; `cargo clean -p` for workspace members when a worktree reuses stale test binaries. Rust toolchain under `~/.cargo/bin`.
- JavaScript via pnpm only (never npm/npx, never `package-lock.json`; check-pm green). Web stays Preact.
- Stop if free disk drops under 8 GiB; delete own temp files.

### Usability
- CLI `--json` outputs typed by the same wire DTOs; human output one line per new datum.

## Store format changes in spec A (Q3)

Absent key = today's meaning; no backfill; no version marker. A build from before this spec reads a file carrying a new key as `Corrupt` (unreadable, no write, nothing lost); accepted because nothing is released.

- **F1** `state.json` PR checks + run URL; `history.jsonl` `pr-ci` op checks + run URL (R3).
- **F3** `item.md` (LWW unit write marker) machine name; `history.jsonl` `lww` line fields + machines (R5).
- Dropped: F2 (restore quarantine `why`): restore refuses an unclean dir (Q6), so replaced bytes are already in `pernix` history. F4-F6: spec api-gaps-2. F7: out (Q12 no). R13: none.

## Notes for design

- design.md SHALL list every store-format field added, with one example line each (file, key, example).
- design.md SHALL state `PROTOCOL` stays 2 or why it changes (R12.5).
- design.md SHALL name the existing variant each new refusal reuses (R12.3), including restore's non-human refusal (R4.5).
- design.md SHALL state the K18 ceilings R2.6, R6.4 and the performance NFR need, measured on this host.
- R5.8 reading of ruling Q7 "written only in LWW records": the LWW unit (`item.md` + `state.json`, store D8) and the `lww` history line; the winner's and loser's machine can only be named if each side's unit carries it.

## Rulings (foreman, 2026-11-23: "approve with all recommendations, plus conditions")

1. [x] **Q1 Split:** O1. This run = spec A (R1-R9, R12, R13). R10-R11 kept verbatim below for spec api-gaps-2, dispatched after A merges.
2. [x] **Q2 Web compile:** O1. No new member in exhaustively-switched unions; new fields TS-optional; refusals reuse existing variants (R12.3).
3. [x] **Q3 Migration:** O1. Absent key = today's meaning, no backfill, no version marker; test main-era files load and seal `Match`; test a file written by this spec round-trips byte-stable (R12.6-8).
4. [x] **Q4 Search shape:** O3. `GET /api/board/search?text=` returns ids; board read unchanged (R2).
5. [x] **Q5 PR data:** O1 + recorded checks. PR URL from Orca remote; no network call from the daemon for PR data; `gh` never invoked (R3.1, R3.7).
6. [x] **Q6 Restore:** O1, a, c. Sealed version from git; human-only by the identity rule of other human-only commands; refuse on an unclean item dir; never touch files outside the item's own dir; no accept-drift reseal (R4).
7. [x] **Q7 Machine name:** O2 with privacy guards, default corrected (P1). Written only in LWW records (LWW unit write marker on every `item.md` write + `lww` line), never in paths, logs sent anywhere or fixtures; default `<os>-<4 hex>` from a random id generated once per clone and stored in git config `pernix.machine`, never hostname, user name or home path; any name settable by CLI before first write; shown in `/api/system`; tests: default has no hostname or user name, validation refuses control chars and path separators; closeout docs state it is committed and pushed with item files (R5.5-12).
8. [x] **Q8 R7 shape:** O1. `allowed { needs }` with optional `Needs.assignee` (R7.1).
9. [x] **Q9 Unread:** b, c, plus: unread state only in the local data dir, never in repo files, never synced; a test proves no repo file changes when a thread is read. Applies to spec api-gaps-2.
10. [x] **Q10 Per-case data:** O1. Verdict + optional note per case; title stays out. Applies to spec api-gaps-2.
11. [x] **Q11 Deps and skips on CreateItem:** yes, in spec A (R13).
12. [x] **Q12 Optional set-skips reason:** no (NG7).
13. [x] **Q13 Finding count:** O1. Reviewer passes the count on `record-review`. Applies to spec api-gaps-2.

## Deferred to spec api-gaps-2

Text moved verbatim from the approved draft. Spec api-gaps-2 inherits rulings Q2, Q3 and the rulings below; its store format changes under Q3 are F4 (`threads/<th>.jsonl` open line title), F5 (review round finding count), F6 (QA case review per-case verdicts).

### Requirement 10: Thread title (threads-docs-ui DV3 / Q2)

**User Story:** As the human, I want to name a thread when I open it, so that the list reads by topic.

#### Acceptance Criteria

1. WHEN `open-thread` carries a title THEN the thread SHALL store it and `ThreadView` SHALL return it.
2. IF the title is empty after trim, over 120 chars, or has control chars THEN `open-thread` SHALL be refused 422 with the item title's text rule; nothing SHALL change.
3. IF `open-thread` carries no title THEN `ThreadView.title` SHALL be `null` (client keeps its first-line fallback); threads stored before this spec SHALL read with `null`.
4. IF `reply` carries a title THEN it SHALL be refused 422; nothing SHALL change.
5. WHEN `open-thread` is replayed with the same key THEN the title SHALL be part of the fingerprint.
6. WHEN the CLI opens a thread THEN it SHALL accept a title flag.

### Requirement 11: Unread, finding count, round cap, per-case QA verdicts (threads-docs-ui Q5a-d)

**User Story:** As the human, I want unread threads marked and review/QA data the Reports screen shows, so that I see what is new and why an item moved.

#### Acceptance Criteria

1. WHEN a viewer reads an item THEN each `ThreadView` SHALL carry `unread` for that viewer: true IF the thread has a post by another actor newer than the viewer's read mark (scope per Q9).
2. WHEN the viewer marks a thread read (new route + CLI) THEN the mark SHALL move to the thread's newest post, persist in the daemon data dir (never in repo item files), and survive restart.
3. WHEN a viewer posts in a thread THEN the thread SHALL be read for that viewer up to that post.
4. WHEN a mark moves THEN no history event and no watch hit SHALL be produced.
5. WHEN `record-review` carries a finding count THEN the round SHALL store it and `RoundView` SHALL return it; absent -> `null`.
6. WHEN `ItemView` is served THEN `ReviewView` and `QaView` SHALL carry the round cap value the rules apply (`ROUND_CAP`).
7. WHEN `record-case-review` carries per-case verdicts (case path, `Verdict`, optional note) THEN QA state SHALL store them and `QaView` SHALL return them; absent -> today's single verdict only.
8. IF a per-case path is not in the recorded case paths, or appears twice THEN `record-case-review` SHALL be refused 422; nothing SHALL change.
9. WHEN the CLI records a review or case review THEN it SHALL accept the finding count and per-case verdict flags.

### Rulings that apply to spec api-gaps-2

- **Q9 Unread:** viewer = every actor identity (human, each agent handle); first run after upgrade marks every existing thread read up to its newest post. Condition: unread state lives only in the local data dir, never in repo files, never synced; a test proves no repo file changes when a thread is read. Read marks file: atomic write (tmp + rename); damaged file moved aside and reported, as the watch journal is.
- **Q10 Per-case data:** verdict + optional note per case; case title stays out of the API (deviation for docs-reports-ui); folder derivable from the case path.
- **Q13 Finding count:** the reviewer passes the count on `record-review` (CLI flag); the daemon never parses report markdown.
