---
status: approved
createdAt: 2026-11-22T07:34:39Z
updatedAt: 2026-12-05T00:00:00Z
approvedAt: 2026-11-22T07:39:20Z
---

# Requirements: CLI

**Spec ID:** 2026-11-22-cli
**Author:** architect worker, task_8f3ff2940eb7

## Introduction

Breakdown row P6 of Pernix (`proposal.md` §4). Fills `crates/pernix-cli`: the `pernix` binary. Every P5 route is a command, default human output, `--json` = typed wire body. Talks to `pernixd` over the owner-only CLI listener (unix socket / named pipe) with the CLI token. Sends the Orca terminal claim from `ORCA_*` env when present. Resolves GitHub logins with `gh` in its own process and sends them (P5 ruling Q1 b). Route-parity test enforces K14. One PR, merges and passes tests alone.

## Alignment with Product Vision

- K14, K1: everything the UI does, the CLI does; agents use the board through it. Parity by test, not by convention.
- K2-K13: every transition, field edit, gate, thread and record command reachable; rules stay daemon-side.
- K17: board list filters by project and/or repo.
- K18: CLI runs on every agent call; startup and one-round-trip allocations measured and asserted.
- K23: markdown in from files/stdin; rendered output only from the daemon, byte-identical to UI.
- K24: image and file uploads on posts, items, docs; downloads.
- K25, ruling H3: `pernix item notes <id> <file>` prints notes with line numbers; `pernix item note` adds them; Request Changes.
- P5 rulings: Q1 b (CLI resolves login, daemon never spawns `gh`), Q2 a (claim-less CLI classified by peer; `cli-human` vs refused).
- Designs: 04 docs, 05 threads, 07 create/edit (`--description-file`, `--attach`), 12 System status ("the CLI reports the same"), 13 first open (`pernix open`, `pernix session revoke`), 14 annotation (CLI section), sheet C error page (`pernix daemon status`).
- Merged contracts: P1 D1 (CLI links `pernix-model` only, never `pernix-api`), D4 (spawn rule); P3 NG4 (`pernix repo init`, `pernix sync` deferred to P6); P5 design: route table, error mapping, `X-Pernix-Token`, `X-Pernix-Terminal`, `X-Pernix-Agent`, `Idempotency-Key`, `Via` consistency, data dir files.

## Goals

- **G1.** Every P5 route except the two UI-only routes (R4.3) and every `CmdTag` has a `pernix` command; a test fails on any gap either way.
- **G2.** Every command prints human text by default and, with `--json`, the daemon's response body bytes unchanged.
- **G3.** CLI reaches only the CLI listener, authenticates with the CLI token, and carries the terminal claim exactly when run inside an Orca terminal.
- **G4.** Logins resolved in the caller's process via `gh`; daemon receives them through the P5 login routes.
- **G5.** Exit status is a fixed table over P5 `ErrorKind` plus local failures.
- **G6.** CLI hot path (one command round trip) meets a measured startup and allocation budget stated in design.md, asserted by tests.
- **G7.** Tests run against an in-process daemon with scratch dirs, fake Orca runtime and fake `gh`; no real service touched.

## Non-goals

- **NG1.** `pernix watch`, CLI event stream, Orca mail, auto-watch. P7.
- **NG2.** Daemon auto-start, service install, data-dir platform paths, restart on protocol mismatch. P8.
- **NG3.** Release packaging, bootstrap, `PERNIX_BIN`. P9.
- **NG4.** `pernix item start` running `orca orchestration worker-start`. P11. P6 `item start` only records a `Start` command from given inputs.
- **NG5.** Spec engine commands (`spec materialize`, tasks parse), `pernix migrate`, `init`, `doctor`, `project charter`. P12, P13, M-specs. No P5 route.
- **NG6.** `web/` and the web CI job. W1 owns them.
- **NG7.** New daemon behaviour. P6 changes merged crates only as listed under Amendments.
- **NG8.** Client-side markdown rendering. Daemon is the only renderer (K23, P5 R8.2).

## Definitions

- **Route table.** P5 design Routes table as shipped in `pernix-api` `router()`.
- **CLI listener.** `<data>/run/pernixd.sock` (unix) or the pipe named in `<data>/run/pipe` (Windows); P5 design Daemon.
- **Data dir.** `--data-dir P`, else `$HOME/.pernix` (`%USERPROFILE%\.pernix`), equal to `pernix_engine::DataDir::from_home()`.
- **Claim.** `X-Pernix-Terminal: <handle> <paneKey> <worktreeId>` from `ORCA_TERMINAL_HANDLE`, `ORCA_PANE_KEY`, `ORCA_WORKTREE_ID`.
- **Composite command.** One invocation that makes more than one request (e.g. upload then command, item read then notes read).
- **File ref.** `<file>` argument naming an attachment: an attachment id `at_<10 hex>`, or a file name resolved to the newest attachment of that name on the item.

## Command map

Names fixed here; flag shapes in design.md.

| Route | Command |
|---|---|
| `GET /healthz` | `pernix daemon status` |
| `POST /api/session/token` | `pernix open [--no-browser]` |
| `DELETE /api/session` | `pernix session revoke` |
| `GET /api/board` | `pernix item list [--project P] [--repo R]` |
| `POST /api/items` | `pernix item create` |
| `GET /api/items/{id}` | `pernix item show <id>` |
| `POST /api/items/{id}/commands` | every `CmdTag` row below |
| `POST /api/items/{id}/uploads` | `pernix item upload <id> <path>` |
| `GET /api/items/{id}/attachments/{at}` | `pernix item download <id> <file> [-o path]` |
| `GET .../attachments/{at}/rendered` | `pernix item render <id> <file>` |
| `GET .../attachments/{at}/notes` | `pernix item notes <id> <file>` |
| `POST /api/render` | `pernix render <path> [--item id]` |
| `GET /api/system` | `pernix system` |
| `POST /api/repos/push-policy` | `pernix repo push <repo> on\|off` |
| `POST /api/repos/sync` | `pernix repo sync <repo>` |
| `POST /api/orca/read-now` | `pernix orca read-now` |
| `POST /api/repos/login` | `pernix repo login <repo> [--login L]` |
| `PUT /api/logins` | `pernix logins set [L...]` |
| `POST /api/session` | none: UI-only (token exchange, P5 R5.7) |
| `GET /api/events` | none: UI-only in P5; CLI stream is P7 |

| `CmdTag` | Command |
|---|---|
| `Create` | `pernix item create` |
| `Move` | `pernix item move <id> --to <status>` |
| `Start` | `pernix item start <id>` |
| `Override` | `pernix item override <id>` |
| `EditTitle`, `EditDescription`, `EditAgentModel`, `EditEffort`, `EditType` | `pernix item edit <id>` with `--title`, `--description-file`, `--agent/--model`, `--effort`, `--type` |
| `AddDependency`, `RemoveDependency` | `pernix item dep add\|rm <id> <target>` |
| `SetSkips` | `pernix item skips <id>` |
| `SetAutoApprove` | `pernix item auto-approve <id> <docs>` |
| `SetAutoMerge` | `pernix item auto-merge <id> on\|off` |
| `GrantMerge`, `RevokeMerge` | `pernix pr grant-merge\|revoke-merge <id>` |
| `AddAttachment` | `pernix item attach <id> <path>` |
| `UploadDoc`, `SubmitDoc`, `ApproveDoc` | `pernix doc upload\|submit\|approve <id> <doc>` |
| `AddNote`, `EditNote`, `DeleteNote` | `pernix item note <id> <file> --lines A-B`, `--edit <note>`, `--delete <note>` |
| `RequestChanges` | `pernix item request-changes <id> <file>` |
| `OpenThread`, `Reply`, `ResolveThread`, `ReopenThread` | `pernix thread open <id>`, `reply\|resolve\|reopen <id> <thread>` |
| `RecordBranch`, `RecordPush`, `RecordPr` | `pernix item branch <id> <name>`, `pernix item pushed <id> <sha> [--pr <n>]` (amended 2026-12-05, v0.0.4 e2e E8) |
| `RecordDispatch` | `pernix item dispatched <id> --dispatch --task --worktree --handle --agent [--model]` (added 2026-12-05, v0.0.4 e2e E5) |
| `RecordReview` | `pernix review record <id> <report>` |
| `RecordQaCases`, `RecordCaseReview`, `RecordRun`, `WaiveCase` | `pernix qa cases\|case-review\|run\|waive <id>`; `waive --run` takes the 0-based run index (first run = 0, said in `--help`) or the run's report attachment id (amended 2026-12-06, v0.0.6 e2e PF24) |
| `RecordCi`, `RecordConflict`, `RecordMerged`, `RecordVerdict` | `pernix pr ci\|conflict\|merged\|verdict <id>` |
| `RecordCleanup`, `EndAssignment`, `Pause`, `Resume`, `RecordRuling` | `pernix item cleanup\|end\|pause\|resume\|ruling <id>` |

## Requirements

### Requirement 1: Transport, discovery, auth

**User Story:** As an agent or the human, I want `pernix` to find and authenticate to the local daemon with no setup, so that every call just works on this OS user.

#### Acceptance Criteria

1. WHEN any command other than `--version`/`help` runs THEN the CLI SHALL connect to the CLI listener of the data dir: unix socket `<data>/run/pernixd.sock`, Windows pipe named by `<data>/run/pipe`. It SHALL NEVER connect to the UI listener or any TCP address.
2. WHEN a request is sent THEN it SHALL carry `X-Pernix-Token` read from `<data>/cli.token`. The token SHALL NEVER appear on stdout, stderr, in `--json` output, `Debug` output or a child process's argv or env.
3. IF the socket/pipe or token file is missing, the connection is refused, or no response arrives within the timeout design.md fixes THEN the CLI SHALL exit `unreachable` (R15) with one stderr line naming the listener path and `pernix daemon status`. It SHALL NOT start a daemon (NG2).
4. WHEN `pernix daemon status` runs THEN it SHALL call `/healthz` and print app, version, protocol, pid, boot and `ui` state; daemon down SHALL print the R1.3 line with exit `unreachable`.
5. WHEN the daemon answers with `protocol` other than the one the CLI was built for, or `app != "pernix"`, THEN the CLI SHALL exit `protocol` with one line naming both versions, and SHALL NOT have sent any mutating request. design.md states the check mechanism and its cost.
6. WHEN `--data-dir P` is given THEN discovery SHALL use `P`; otherwise the default data dir. A test SHALL assert the default equals `pernix_engine::DataDir::from_home()` (dev-dependency only).

### Requirement 2: Actor claim

**User Story:** As an agent in an Orca terminal, I want my calls tied to my terminal, so that history shows me, not the human.

#### Acceptance Criteria

1. WHEN `ORCA_TERMINAL_HANDLE`, `ORCA_PANE_KEY` and `ORCA_WORKTREE_ID` are all set and non-empty THEN every request SHALL carry the claim header built from them, and `X-Pernix-Agent: <agent> <model>` from `PERNIX_AGENT` and `PERNIX_MODEL` (set by the launcher) when both are set and non-empty; otherwise that header SHALL be omitted. No flag sets either value (D7).
2. IF any of the three is unset or empty THEN the CLI SHALL send no claim header; the daemon classifies the peer (P5 R4.7-R4.10). The CLI SHALL NOT refuse locally and SHALL NOT offer a flag that sets or strips the claim.
3. WHEN the daemon returns `not-verified` THEN the CLI SHALL print the reason, the handle when named, and the data age in seconds when present, and exit `not-verified`.
4. The CLI SHALL NOT read the Orca runtime socket, run `orca`, or verify anything itself; verification is daemon-side.

### Requirement 3: Idempotency

**User Story:** As an agent on a flaky turn, I want to rerun a command safely, so that a lost response never duplicates an item, post or move.

#### Acceptance Criteria

1. WHEN a mutating request is sent THEN it SHALL carry `Idempotency-Key`: a fresh random key per invocation (valid P2 `IdemKey`), or the value of `--key K`.
2. WHEN a composite command sends several mutations THEN step `n` SHALL use a key derived deterministically from the base key and `n`, so a rerun with the same `--key` replays done steps and runs the rest.
3. IF the transport fails after a mutating request was sent THEN the stderr line SHALL name the key and the rerun form (`--key K`), exit `unreachable`.
4. WHEN the daemon answers `replayed: true` THEN human output SHALL say the result is a replay; exit `0`.

### Requirement 4: Route parity (K14)

**User Story:** As the human, I want CI to fail when the UI gains something the CLI lacks, so that K14 holds without review effort.

#### Acceptance Criteria

1. WHEN tests run THEN a parity test SHALL fail, naming the route, if a route of the route table has no CLI command and is not one of the R4.3 exemptions.
2. WHEN tests run THEN the parity test SHALL fail, naming the tag, if a `CmdTag` has no CLI invocation form, or one form maps to two tags.
3. Exemptions SHALL be exactly `POST /api/session` (UI-only exchange) and `GET /api/events` (UI-only SSE in P5; P7 removes it). Each exemption SHALL carry its reason in the test data.
4. WHEN tests run THEN the parity test SHALL fail, naming the command, if a CLI command declares a route not in the route table. Local-only forms (`--version`, `help`) SHALL be listed as such.
5. The route list SHALL come from the daemon's own route data (`pernix-api`, dev-dependency), not a copy kept in the CLI (Amendment AM2). The tag list SHALL come from `CmdTag`.
6. WHEN the parity test enumerates commands THEN it SHALL also run each `CmdTag` form once against the test daemon and assert the request reached the commands route with that tag (R16.3).

### Requirement 5: Items: create, show, list, edit, move

**User Story:** As the foreman and the human, I want to create, find, read and change items from a terminal, so that board work needs no browser.

#### Acceptance Criteria

1. WHEN `pernix item create` runs THEN it SHALL send one `CreateItem` with type, status (Draft or Planned), title, description (`--description-file F`, `-` = stdin), project, repo, agent, model, effort, auto-approve, auto-merge, relates-to and quote from flags; missing required fields SHALL be a usage error before any request.
2. WHEN `item create --attach F` (repeatable) runs THEN after create the CLI SHALL upload each file and send `AddAttachment` per file (composite, R3.2); IF a later step fails THEN stderr SHALL name the created item id, exit with that step's code.
3. WHEN `pernix item list` runs THEN it SHALL call `GET /api/board` with `--project` and/or `--repo` (K17) and print one line per entry: id, type, status, status age, title, assignee/agent/model, flags with age, `writable`; entries with `error` SHALL show it.
4. WHEN `pernix item show <id>` runs THEN it SHALL print fields, description source, dependencies, attachments (one list with origin thread/post), threads with posts, docs and gates, review/QA/PR state, assignments, history ordered as served, flags, and the caller's moves with `needs`.
5. WHEN `pernix item move <id> --to <status>` runs THEN it SHALL send `Move` with `--reason`, `--quote`, `--superseded-by`, `--pr` when given.
6. WHEN `pernix item edit <id>` runs with several field flags THEN it SHALL send one command per flag group in the order of the Command map row, stopping at the first error (composite, R3.2).
7. WHEN rules reject THEN human output SHALL print the `RuleError` and each `PreconditionReport` failure on its own line.
8. WHEN `pernix item start <id>` runs THEN it SHALL send `Start` with `--human`, or the receipt fields (dispatch, task, worktree, agent actor) and `--capacity-override`; it SHALL NOT run `orca` (NG4).

### Requirement 6: Every other command kind

**User Story:** As the foreman, reviewers, QA and PR agents, I want every record command in the CLI, so that the whole workflow runs from terminals.

#### Acceptance Criteria

1. WHEN any `CmdTag` row of the Command map runs THEN the CLI SHALL send exactly that `CommandKind` to `POST /api/items/{id}/commands` with fields from flags, validated by the P2 parsers (`IdemKey`, ids, `GitSha`, `ModelName`, `LineRange`, ...) before sending; parse failure SHALL be a usage error naming the flag.
2. WHEN a command takes a report or file (`review record`, `qa cases`, `qa case-review`, `qa run`, `doc upload`, `item attach`) THEN the CLI SHALL upload the file first and reference the staged hash (composite, R3.2). WHEN `qa cases` runs and the item has a head THEN the CLI SHALL first require every `--path` in that head (`git cat-file -e <head>:<path>` in the current directory), else exit 2 naming the path. Amended 2026-12-05 (v0.0.4 e2e PF10).
3. WHEN `pernix doc approve <id> <doc>` runs THEN `hash` SHALL be the doc's current hash from `GET /api/items/{id}` unless `--hash` is given, and `via` SHALL be `cli` when no claim is sent, else the required `--via verbal|auto-approve` (P5 `Via` consistency); `--quote` passes through.

### Requirement 7: Threads and comments (K13, K23, K24)

**User Story:** As the human and agents, I want to comment and reply with markdown and images, so that discussion sits on the item.

#### Acceptance Criteria

1. WHEN `pernix thread open <id>` runs THEN it SHALL send `OpenThread` with body from `--body-file F` (`-` = stdin) or `--body S`, `--needs-reply`, `--cite <item>` (repeatable), `--image F` (repeatable).
2. WHEN `pernix thread reply <id> <thread>` runs THEN it SHALL send `Reply` with the same post inputs.
3. WHEN `--image F` is given THEN the CLI SHALL upload `F` first with its media type from magic bytes (PNG, JPEG, GIF, WebP), and put the staged hash, size, media and file name in `NewPost.images`. Other files and SVG SHALL be a usage error before upload.
4. WHEN `pernix thread resolve|reopen <id> <thread>` runs THEN it SHALL send `ResolveThread` (`--note`) or `ReopenThread`.
5. WHEN body text is read THEN it SHALL be sent as given (UTF-8, no rewriting); over the P2 body limit SHALL fail locally with `too-large` before sending.

### Requirement 8: Attachments upload and download (K24)

**User Story:** As agents and the human, I want to attach and fetch files and images, so that evidence and docs move between terminal and board.

#### Acceptance Criteria

1. WHEN `pernix item upload <id> <path>` runs THEN it SHALL stream the file to the uploads route with `Content-Type` from magic bytes (four image types), `text/markdown` for `.md`, else a generic type design.md fixes, and print the staged hash, size, lines and media.
2. IF the file exceeds `IMAGE_MAX` (images) or `FILE_MAX` (others) THEN the CLI SHALL exit `too-large` before sending any byte.
3. WHEN uploading THEN the CLI SHALL stream from the file without holding the whole file in memory.
4. WHEN `pernix item download <id> <file>` runs THEN it SHALL write the served bytes unchanged to `-o path` or stdout, resolving a file name per File ref.
5. WHEN `pernix item attach <id> <path>` runs THEN it SHALL upload then send `AddAttachment` and print the new attachment id.
6. IF a file name matches no attachment THEN the CLI SHALL exit `not-found` naming it; WHEN it matches several versions THEN the newest SHALL be used and `--version <at>` SHALL select another.

### Requirement 9: Notes and Request Changes (K25, H3)

**User Story:** As an agent watching an item, I want to read the human's notes with the exact line numbers, so that I fix exactly what was flagged.

#### Acceptance Criteria

1. WHEN `pernix item notes <id> <file>` runs THEN it SHALL resolve the File ref (markdown attachment) and call the notes route, then print per note: `<file>:<from>[-<to>]`, the excerpt, author, time, state and the note body source, in note-number order (design 14 "design.md:3, design.md:7-9").
2. WHEN `--json` is given THEN it SHALL print the `wire::Notes` body unchanged (line range, excerpt, author, time per note).
3. WHEN `pernix item note <id> <file> --lines A-B --body-file F` runs THEN it SHALL send `AddNote` on the resolved attachment id; `--edit <note> --body-file F` SHALL send `EditNote`; `--delete <note>` SHALL send `DeleteNote`.
4. WHEN `pernix item request-changes <id> <file>` runs THEN it SHALL send `RequestChanges` on the resolved attachment and print submission id, note count, the doc gate change when the target is a Spec doc, and the read command `pernix item notes <id> <file>`.
5. WHEN notes of an older version are wanted THEN `--version <at>` SHALL select it (P5 R10.5).

### Requirement 10: Markdown output (K23)

**User Story:** As the human, I want any rendered markdown the CLI shows to be exactly what the UI shows, so that there is one truth.

#### Acceptance Criteria

1. The CLI SHALL contain no markdown renderer and SHALL NOT depend on `pulldown-cmark`.
2. WHEN the CLI prints rendered markdown (`pernix render`, `pernix item render`, `--html` on `item show` and `item notes`, any `*_html` field in `--json`) THEN the bytes SHALL be the daemon's, unchanged.
3. WHEN tests run THEN a test SHALL assert, for the P5 sanitizer corpus and a line-span fixture, that `pernix render` / `pernix item render` stdout equals the `html` field the UI listener returns for the same source, byte for byte.
4. WHEN human output shows a description, post or note without `--html` THEN it SHALL print the markdown source (D9).

### Requirement 11: Repos, sync, Orca, system status

**User Story:** As the human, I want System status and its actions in the terminal, so that I can check sync without the UI ("the CLI reports the same", design 12).

#### Acceptance Criteria

1. WHEN `pernix system` runs THEN it SHALL print every `wire::SystemStatus` field: daemon block, Orca state with versions, reasons, CLI-routed methods with floors, last good read, terminal and project counts, per-section read path and data age; sync block; one row per repo with name, project, login, last push, last fetch, item count, state, and the manual command for `*-needs-credentials`.
2. WHEN `pernix repo push <repo> on|off` runs THEN it SHALL call the push-policy route and print the effective policy.
3. WHEN `pernix repo sync <repo>` or `pernix orca read-now` runs THEN it SHALL call its route and print that the work was queued (202).
4. WHEN `<repo>` is given THEN it SHALL be the Orca repo id as `pernix system` prints it.
   - Amended 2026-12-04 (human ruling, verbatim: "1. Yes accept repo name 2. Yes bind repo automatically when exactly one of your logins owns it on GH. `pernix repo login` still overrides that."): `<repo>` and every `--repo` SHALL also accept the repo's name as `pernix system` prints it, when exactly one repo has that name. A shared name SHALL be refused with the matching ids; an unknown one stays not-found.
   - Amended 2026-12-05: a name with characters a repo key cannot hold SHALL be refused with a hint to use the repo id.

### Requirement 12: Login bind (ruling Q1 b)

**User Story:** As the human with two GitHub accounts, I want `pernix` to bind each clone to the right login, so that `needs-login` repos join the board.

#### Acceptance Criteria

1. WHEN `pernix repo login <repo> --login L` runs THEN it SHALL send `L` to `POST /api/repos/login` without running `gh`.
2. WHEN `pernix repo login <repo>` runs without `--login` THEN the CLI SHALL resolve the login in its own process by storage research §5 order: (2) a gh account whose login equals the clone's local `user.name`; (3) the gh account with push access to the clone's GitHub remote, both read from the clone at `RepoRow.path` (AM4, D8), checked per account with that account's token passed to `gh` only through the child env, never `gh auth switch`; (4) the active gh account. Then send it. Step 1 (`pernix.user` set) is the daemon's: a bound clone keeps its login and the response says so (P5 R6.7), except an automatically bound one, which `pernix repo login` replaces (2026-12-05 amendment of R3.3).
3. WHEN `pernix logins set L...` runs THEN it SHALL send the list to `PUT /api/logins`; with no arguments it SHALL send every gh account login on `github.com`.
   - Amended 2026-12-04 (human ruling, verbatim: "1. Yes accept repo name 2. Yes bind repo automatically when exactly one of your logins owns it on GH. `pernix repo login` still overrides that."): after the save the daemon binds each unbound clone whose GitHub owner exactly one own login matches (P5 R2.4 amendment). `pernix repo login` still binds any other login first. An automatic bind never changes a bound clone; who may replace a bound login is in the 2026-12-05 amendment below.
   - Amended 2026-12-05 (human ruling, verbatim: "Bind automatically but do not push. Push only on manual `pernix repo login` or `pernix repo push` or when the first item is created for that repo."): the automatic bind does not push until `pernix repo login`, `pernix repo push <repo> on` or the first item created in that repo (P5 R2.4 amendment). `pernix repo login` replaces an automatically bound login (`pernix.bind=auto`); an automatic bind never changes a bound clone; a login bound by `pernix repo login` is never replaced, and a later `pernix repo login` on it keeps that login and returns it. `pernix repo push <repo> off` stops pushing in every case.
4. IF `gh` is not on PATH, not logged in, or fails THEN the CLI SHALL exit `local` with one line naming the `--login` form; nothing SHALL be sent.
5. WHEN `gh` runs THEN it SHALL run non-interactively (`GH_PROMPT_DISABLED=1`, no TTY stdin) with a timeout design.md fixes; its tokens SHALL NEVER be printed, logged or sent to the daemon.
6. The daemon SHALL NOT run `gh` (unchanged P5 R2.3); a test SHALL prove the login reached the daemon from a fake `gh` on the CLI process's PATH; the P5 `nospawn` test stays green.

### Requirement 13: Session (design 13)

**User Story:** As the human, I want `pernix open` to get me into the UI and `pernix session revoke` to end every session, so that UI access stays in my hands.

#### Acceptance Criteria

1. WHEN `pernix open` runs THEN it SHALL mint a token (`POST /api/session/token`), print the URL on stdout, and open it in the default browser unless `--no-browser` is given or no opener exists; a failed opener SHALL NOT fail the command.
2. WHEN `pernix session revoke` runs THEN it SHALL call `DELETE /api/session` and print the number revoked.
3. The open URL SHALL appear only on stdout of `pernix open`; never in stderr, errors or `Debug`.
4. WHEN tests run THEN the real URL opener SHALL NEVER run (it opens a visible window): every `pernix open` test puts a fake opener first on a scratch PATH and asserts it received the URL; `--no-browser` cases assert the fake was not invoked.

### Requirement 14: Output

**User Story:** As an agent, I want stable JSON; as the human, readable text, so that both parse and read the same results.

#### Acceptance Criteria

1. WHEN `--json` is given THEN stdout SHALL hold exactly the final response body of the command followed by one LF, success or `wire::Error`; composite commands SHALL print the final request's body. Byte routes (`item download`) SHALL reject `--json` as a usage error.
2. WHEN `--json` is given THEN the body SHALL be a `pernix-model::wire` type; a test SHALL decode each command's `--json` output into its wire type and re-encode it to equal bytes (Amendment AM1).
3. WHEN `--json` is absent THEN stdout SHALL hold human text decoded from the same wire types; errors SHALL go to stderr as one line `<kind>: <message>` plus detail lines.
4. WHEN a failure is local (usage, unreachable, protocol, local I/O, `gh`) THEN stdout SHALL be empty, even with `--json`, and stderr SHALL hold one line.
5. Human output SHALL use no colour or terminal control codes; times SHALL be ages (`12m`, `6h`, `3d`) or UTC ISO 8601 as design.md fixes per field.

### Requirement 15: Exit codes

**User Story:** As a script or agent, I want exit codes that name the failure class, so that I branch without parsing text.

#### Acceptance Criteria

1. WHEN a command ends THEN its exit code SHALL be fixed by this table; one code per P5 `ErrorKind`.

| Code | Name | Cause |
|---|---|---|
| 0 | ok | success, replay included |
| 1 | internal | response not decodable, unexpected status |
| 2 | usage | bad arguments, invalid id or value (P1 test keeps 2) |
| 3 | unreachable | no listener, refused, timeout, transport loss |
| 4 | protocol | `protocol` or `app` mismatch |
| 5 | local | local file read/write, `gh` missing or failing |
| 10 | rule | `ErrorKind::Rule` |
| 11 | store | `ErrorKind::Store` |
| 12 | auth | `ErrorKind::Auth` (bad CLI token) |
| 13 | not-verified | `ErrorKind::NotVerified` |
| 14 | channel-not-allowed | `ErrorKind::ChannelNotAllowed` |
| 15 | bad-request | `ErrorKind::BadRequest` |
| 16 | not-found | `ErrorKind::NotFound` |
| 17 | too-large | `ErrorKind::TooLarge`, local size pre-check |
| 18 | unavailable | `ErrorKind::Unavailable` |

Amended 2026-12-06 (v0.0.6 e2e R2-1): a broken stdout pipe while printing a successful response is `ok` (0) with nothing on stderr; the command already ran. → `pernix-cli/src/out.rs::tests::broken_pipe_is_quiet`

2. WHEN tests run THEN a table test SHALL map every `ErrorKind` to its code (exhaustive `match`; a new variant fails to compile).

### Requirement 16: Performance (K18)

**User Story:** As the human, I want each agent call to cost near nothing, so that hundreds of calls a day go unnoticed.

#### Acceptance Criteria

1. WHEN design.md is written THEN it SHALL state, for the hot path (process start, argument parse, token read, connect, protocol check, request write, response read, output write) of `pernix item show <id> --json` and `pernix item move`, the allocations per step with a justification, and a measured budget for startup (`pernix --version`) and one round trip on this host.
2. WHEN tests run THEN a counting-allocator test SHALL assert the stated allocation count of one `--json` round trip through the CLI library against the test daemon, independent of body size beyond buffer growth design.md states.
3. WHEN a release-build perf test runs THEN it SHALL print startup and round-trip wall time (median of N runs) and assert the ceilings design.md fixes; debug builds assert 10x.
4. The `pernix` binary SHALL NOT link `pernix-api`, `pernix-engine`, `pernix-store`, `pernix-rules`, axum or a markdown renderer (P1 D1); each new dependency SHALL be justified in design.md against startup and size, pinned `=x.y.z`, `default-features = false`, with a reason line.

### Requirement 17: Tests and hygiene

**User Story:** As a developer of later specs, I want the CLI tested end to end without any real service, so that CI is safe.

#### Acceptance Criteria

1. WHEN integration tests run THEN they SHALL run the built `pernix` binary against an in-process daemon (`pernix_api::start` with test `Opts`, dev-dependency) with scratch data dir, scratch `HOME`/`USERPROFILE`, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (claim cases set fake values), P4 fake runtime, scratch git repos with local bare remotes, UI listener `127.0.0.1:0`.
2. WHEN a test needs a claim-less caller THEN the daemon SHALL use the P5 injected process table (`Opts.procs`), so the verdict (`cli-human` or refused) does not depend on the host running the suite inside an Orca terminal.
3. WHEN tests cover the CLI THEN they SHALL include: every Command map row happy path and one rejection with its exit code; parity (R4); `--json` round trip (R14.2); claim sent from env and verified against fake terminals, partial env sends none; `not-verified` output with data age; idempotent rerun with `--key`, composite rerun; uploads at and over limits, image magic bytes, SVG refused; download bytes equal; notes output line format and Request Changes; markdown byte equality (R10.3); login bind via fake `gh` for steps 2-4, `--login` without `gh`, `gh` missing; `pernix open --no-browser`; unreachable and protocol-mismatch exits; token never in output.
4. WHEN tests run THEN no test SHALL run the real `gh`, `orca`, `claude`, `agy`, `opencode` or a browser opener, connect to the live Orca socket, touch real repos, `~/.gitconfig`, gh auth, keychain or SSH keys, push to a real remote, or raise a dialog. A fake `gh` SHALL sit on a scratch PATH.
5. WHEN CI runs THEN these tests SHALL run on the macOS, Linux and Windows cargo legs (named-pipe path on Windows).
6. WHEN committed files are added THEN they SHALL hold no real user name, home path, private repo name or token-shaped literal.

## Non-Functional Requirements

### Code Architecture and Modularity
- `pernix-cli` L4: links `pernix-model` (wire, commands, parsers) normally; `pernix-orca`, `pernix-svc` edges stay (P1 table) unused by P6 code paths unless design.md needs them.
- `src/lib.rs` (client, commands, output) + thin `src/main.rs`, so alloc and parity tests call the library.
- One table maps command forms to route and `CmdTag`; parity and dispatch both read it.
- Pure parts testable without I/O: argument parse to request, exit-code map, File ref resolution, claim build, key derivation, human formatters.
- Process spawning in one module of `pernix-cli` for exactly `gh`, `git config --get` (login steps 2-3) and the platform URL opener (`pernix open`); Amendment AM3.

### Performance
- R16. No async runtime unless design.md shows it beats blocking I/O on startup and allocations for one round trip.
- Large bodies streamed (uploads, downloads); `--json` writes the body without decode.

### Security
- CLI listener only; CLI token and open URL never leak (R1.2, R13.3); `gh` tokens only in a child's env (R12.5).
- No claim override flag (R2.2): no CLI flag lets a caller act as another actor.
- No command that raises an OS auth dialog; `gh` non-interactive.

### Reliability
- Every mutation idempotent on rerun (R3). Composite commands report the completed prefix.
- Daemon down, Orca down, `gh` down each give one typed exit code and one line.

### Usability
- Names follow designs and ruling H3. `--help` per command lists its flags and its route. Errors word the P2/P3 variant.

## Decisions

Derived from binding inputs, no product change:

- **D1. `--json` = daemon body bytes.** Stable and typed by construction (wire types are the daemon's serializers); byte-identical rendered markdown for free (R10.2, R14.1).
- **D2. No client-side claim logic.** The CLI only copies env into the header; P5 verifies and classifies (R2).
- **D3. File refs by name resolve to the newest version.** Matches design 14 (`pernix item notes <id> design.md`); `--version` covers old notes (P5 R10.5).
- **D4. `item start` records only.** P11 adds the `worker-start` run in the caller (NG4).
- **D5. Local failures never print JSON.** Agents branch on exit code; stdout under `--json` is always a wire body or empty (R14.4).
- **D6. `pernix open` opens the browser.** Design 13 "prints and opens"; `--no-browser` for terminals without one and for tests.

Foreman rulings, requirements approval 2026-11-22:

- **D7 (Q1 a). Agent and model from env.** `PERNIX_AGENT` and `PERNIX_MODEL`, set by the launcher (P11 `worker-start` prompt, M-spec hooks); unset -> `X-Pernix-Agent` omitted, daemon records `unknown` model (P5 R4.5). No flags (R2.1).
- **D8 (Q2 a). Clone path in System status.** `RepoRow.path` added (AM4) so login steps 2-3 read the right clone (R12.2).
- **D9 (Q3). Markdown source by default.** Human output prints markdown source; daemon HTML, byte-identical to the UI, via `--html`, `--json`, `pernix render`, `pernix item render` (R10.4).
- **D10 (Q4). `pernix item path` and reseal out of P6.** No P5 route. Backlog: "item path / reseal have no route". `pernix repo init` = `pernix repo login`, `pernix sync` = `pernix repo sync`.

## Amendments to merged crates (minimal; coordinator lists them in the verdict ask)

- **AM1 `pernix-model::wire`:** `Deserialize` on every response type the CLI decodes (R14.2, R14.3). Borrowed fields serde cannot borrow (`&'a Op`, `&'a RuleError`, ...) may become owned or `Cow`; generated TS SHALL stay byte-equal (P5 drift test), so `web/` is untouched.
- **AM2 `pernix-api`:** route table as data (`method`, path, listener set) used by `router()` and read by the parity test (R4.5). No route change.
- **AM3 P1 D4 spawn rule:** `pernix-cli` may spawn exactly `gh`, `git config --get` and the URL opener, nothing else. Each is behind a test proving nothing else is spawned (source grep for spawn sites plus fake-binary invocation records). The URL opener never runs in tests: a fake opener on PATH stands in (R13.4).
- **AM4 `wire::RepoRow.path`:** main checkout path, additive, `protocol` unchanged. Under `web/` only the generated `web/src/api/RepoRow.ts` changes, written by `cargo xtask gen-ts`; nothing else under `web/` is touched. W1 runs in parallel: whichever of the two PRs merges second rebases and regenerates.
