---
status: approved
createdAt: 2026-11-21T15:34:29Z
updatedAt: 2026-12-05T00:00:00Z
approvedAt: 2026-11-21T15:41:22Z
---

# Requirements: Engine and API

**Spec ID:** 2026-11-21-engine-api
**Author:** architect worker, task_aabed398d666

## Introduction

Breakdown row P5 of Pernix (`proposal.md` §4). Fills `crates/pernix-engine`, `crates/pernix-api`, `crates/pernix-daemon` and `web/src/api/`. Delivers: command path (typed command -> `pernix_rules` -> `pernix_store` -> history), in-memory event log with SSE, actor verification against `pernix-orca` snapshots, two listeners (TCP loopback + cookie for UI, owner-only socket/pipe for CLI), one-time token and session auth, `/healthz`, server-side markdown (K23), image and file attachments (K24), annotation notes and Request Changes routes (K25), generated TS types with drift test, daemon loop (store commit/fetch/merge/push, Orca reader thread), System status data (screen 12), `Board` over the store index, own-login set. One PR, merges and passes tests alone.

## Alignment with Product Vision

- Charter K1, K14: one API for UI and CLI; every UI write is a route the CLI (P6) can call.
- K2-K13: every state change goes through P2 rules, so transition, lock, gate and immutability rules hold for every client.
- K12: history on every mutation. K15: events carry actor and stable identity so P7 watch can self-exclude and replay.
- K16, ruling Q3 a: one merged board for the human's own logins. Ruling Q9 b (Q8-Q16 recommended): push only where owner == login or `pernix.push`. Ruling "no account login planned": one-time token + cookie, loopback only. Ruling Q1 a: no LAN bind.
- K18: hot-path allocation budgets measured and tested (event append, board read, SSE fan-out).
- K23-K25: one renderer for descriptions, posts, notes and markdown attachments; images on posts and items; notes on line ranges and Request Changes.
- `proposal.md` §1.6-§1.9; `research/architecture.md` §2-§5, §9, §11 (D2 one router two listeners, D3 push-only live updates, D5 Rust markdown, D6 Orca read split, D9 targets).
- Designs (approved 2026-11-17, design system 2.1): 00 shell (connection states), 03 detail, 04 docs, 05 threads, 07 edit (image paste), 12 System status, 13 First open and session, 14 Markdown annotation. Notes text in `design/screens/*/build/*.py`.
- Merged contracts: P1 `docs/specs/2026-11-17-platform-skeleton/design.md` (crate layers, D1 CLI never links api, D4 spawn rule, pins), P2 `2026-11-17-model-rules/design.md` (`apply`, `create`, `Board`, `Ctx`, `Command`, `RuleError`, `moves`, `flags`), P3 `2026-11-17-store/design.md` (`Repo`, `Index`, `Due`, jobs, D5/D17 seq, D14 Board in P5, DC2 push, DC3 own logins), P4 `2026-11-17-orca-reader/design.md` (`Reader`, `tick`, `next_due`, `OrcaState`, `ages`, CLI floors).

## Goals

- **G1.** Every state change from any client is one typed P2 command, checked by `pernix_rules`, saved by `pernix_store`, recorded in the item's history, then published as an event. Rejected or unpersisted commands change nothing.
- **G2.** Every caller is a verified actor: human via UI session or plain CLI, agent via a terminal handle verified against the current Orca snapshot, foreman derived from Orca runs, never claimed.
- **G3.** UI and CLI reach one router over two listeners with the auth of architecture §4/§5 and design 13. No route reachable from another host or another OS user.
- **G4.** Daemon loop keeps every repo's data branch committed, fetched, merged and pushed on the P3 schedule, never raises an OS or credential dialog, and runs the Orca reader on its own thread.
- **G5.** Markdown, images and annotation notes are served with one rendered output for UI and CLI, sanitized, with source line spans.
- **G6.** System status (screen 12) and `/healthz` have every field the design shows that P5 owns, including `OrcaState` and data age.
- **G7.** `web/src/api/` holds TS types generated from the Rust API types; a test fails on drift.
- **G8.** Hot paths meet measured allocation budgets stated in design.md, asserted by tests.

## Non-goals

- **NG1.** `pernix` CLI commands, `--json` output, K14 route-parity test. P6. P5 routes are the surface P6 maps.
- **NG2.** `pernix watch`, durable watcher cursors, subscriptions, auto-watch, self-exclusion, Orca mail lines, `~/.pernix/state.db`. P7. P5 events carry what P7 needs (R3).
- **NG3.** Service install, login start, single instance across installs, binary swap, platform data paths beyond a configurable data dir. P8.
- **NG4.** Release, embedding the built SPA, ETag, compression. P9, P10. P5 serves API only (and the security headers every response carries).
- **NG5.** Any page UI, SSE client, `/open` page, annotation editor. W1-W4.
- **NG6.** Start requests, `worker-start`, agent matrix, liveness join, Observations for liveness and dispatch. P11. P5 fills `Observations.seal` only.
- **NG7.** Footprint footer, watchdog, soak. P14. Screen 12 footprint fields are absent until P14.
- **NG8.** `notify` file watching of `.pernix/`. P7 per P3 design (integration points). P5 sees foreign edits through store commit and merge reports.
- **NG9.** System-actor commands (CI, merge, cleanup observation). Later specs. P5 exposes no route that acts as `System`.

## Definitions

- **Command path.** Decode -> verify actor -> load item -> `pernix_rules::apply` / `create` -> `Repo::save` / `create` -> `Index::put` -> event append -> respond.
- **Event.** In-memory record of one history event (own command or arrived by merge): item, identity, `at`, actor, kind, summary, detail. **Event identity.** (item id, idem key `k`, index within that key's group in file order), P3 D5/D17. **Log position.** Daemon-process-local monotonic counter, scoped by a boot id; never an identity.
- **UI listener.** TCP on `127.0.0.1`, default port 4417 (design 13), cookie session. **CLI listener.** Unix socket (0600 file in 0700 dir) on macOS/Linux, named pipe with owner-only DACL on Windows.
- **Open token.** One-use secret minted over the CLI listener (`pernix open`, P6), exchanged on the UI listener for a session cookie.
- **Own logins.** GitHub logins the engine treats as the human (P3 DC3).
- **Channel.** How the actor reached the daemon: `ui`, `cli-human`, `cli-terminal`, or `system` for store-made events (R4.12).
- **Peer.** The client process on the other end of a CLI-listener connection, identified by the pid the OS reports (R4.7).
- **Data age.** Per Orca section, ms since its last good read (`Reader::ages`).

## Requirements

### Requirement 1: Command path

**User Story:** As the human and as agents, I want every change applied through the rules and recorded, so that no client can bypass a transition, lock or gate.

#### Acceptance Criteria

1. WHEN a mutating request arrives THEN the engine SHALL decode it into exactly one P2 `Command` or `CreateItem`, verify the actor (R4), and call `pernix_rules::apply` or `create` with a `Ctx` holding the engine clock, fresh entropy, the `Board` (R2) and the running cap (default 2, configurable).
2. IF rules return `IdCollision` THEN the engine SHALL retry with fresh entropy, a bounded number of times design.md fixes, then return the error.
3. WHEN rules accept THEN the engine SHALL persist through `Repo::create` or `Repo::save` before responding, update the index with `Index::put`, then append the new history events to the event log (R3). No event SHALL be published before the save returns `Ok`.
4. IF rules reject THEN the response SHALL carry the typed `RuleError` (with `PreconditionReport` when present) and the item, index and event log SHALL be unchanged.
5. IF the save fails (`Sealed`, `NotOwnItem`, `Locked`, `TooLarge`, `IdentityUnset`, `Io`, ...) THEN the in-memory item SHALL equal the last persisted state, no event SHALL be published, and the response SHALL carry the typed `StoreError`.
6. WHEN a mutating request arrives THEN it SHALL carry an idempotency key (1-36 `[A-Za-z0-9_-]`, P2 `IdemKey`); IF it is missing or invalid THEN the request SHALL be rejected before rules run. WHEN the same key and same command repeat THEN the response SHALL equal the original outcome with no new event (P2 D9); same key with another command SHALL return `IdempotencyConflict`.
7. WHEN commands target items of one repo THEN the engine SHALL apply them one at a time in arrival order; commands on different repos MAY run concurrently. Store and git work SHALL run off the async runtime (P3 D2).
8. WHEN rules return `Applied { replayed: true }` THEN no save and no event SHALL happen.
9. WHEN any command succeeds THEN its new history lines SHALL be durable on disk (store index journal, P3 D3) before the response; commit and push follow the schedule (R12).

### Requirement 2: Board, index and own logins

**User Story:** As the human, I want one board over all my repos and both my logins, so that every item I own is listed and writable from any clone.

#### Acceptance Criteria

1. WHEN rules need a board THEN the engine SHALL implement `pernix_rules::Board` over `pernix_store::Index` across every open repo: dense indices, id lookup, `Summary`, borrowed `deps`, and `running(repo)` counted with the same predicate as `pernix_rules::counts_toward_cap` from index entry fields (P3 D14).
2. WHEN a repo opens THEN the engine SHALL pass the own-login set as `RepoOpts.own_logins` and, when `pernix.user` is unset, the login bound through R6.7 as `RepoOpts.login` (ruling Q1 b). The own-login set SHALL be the union of `pernix.user` of every open clone and the logins received through R6.7, persisted in the data dir (local, never committed).
3. WHEN a login must be resolved THEN the P6 CLI SHALL resolve it in the caller's process (storage research §5) and send it through R6.7. The engine SHALL NOT run `gh`, read gh config or spawn any process to resolve a login (P3 R7.8, P1 D4).
4. IF a repo returns `UserUnset` THEN it SHALL stay off the board and show `needs-login` in System status (R15). WHEN a login is then bound through R6.7 THEN the engine SHALL reopen the repo with it and add its items to the board.
   - Amended 2026-12-04 (human ruling, verbatim: "1. Yes accept repo name 2. Yes bind repo automatically when exactly one of your logins owns it on GH. `pernix repo login` still overrides that."): WHEN a repo opens or `PUT /api/logins` saves, and the clone has no `pernix.user`, and its Orca remote key is `github.com/<owner>/<repo>`, and exactly one own login equals `<owner>` (any case, as GitHub compares) THEN the engine SHALL bind that login as R6.7 would (write `pernix.user`, reopen). Zero or several matches SHALL leave it `needs-login`. An automatic bind SHALL NEVER change an existing `pernix.user`, however it was set; who may replace one is in the 2026-12-05 amendment below and R6.7. Nothing new SHALL show beyond the resulting state.
   - Amended 2026-12-05 (human ruling, verbatim: "Bind automatically but do not push. Push only on manual `pernix repo login` or `pernix repo push` or when the first item is created for that repo."): an automatic bind SHALL record `pernix.bind=auto` in the clone's local git config before it writes `pernix.user`, and SHALL NOT push until one of: `pernix repo login` for that clone (records `pernix.bind=manual`; R6.7 policy from then on), `pernix repo push <repo> on`, or the first item created in that repo (records `pernix.bind=manual` without setting `pernix.push`, so the owner match applies to `origin` as after a manual login; a different `origin` owner stays commit-only until `pernix repo push <repo> on`). Fetching SHALL stay allowed. `pernix.push=false` (`pernix repo push <repo> off`) SHALL stop pushing for every clone, whatever the owner. `pernix repo login` SHALL replace an automatically bound login; a manually bound one keeps its login (R6.7). All of it SHALL survive a restart.
5. WHEN the board is read THEN each entry SHALL carry id, type, title, status, status since, assignee, agent, model, repo, project, login, doc gates (Spec), seal state, flags with age (`pernix_rules::flags` with `Observations.seal` filled, other observations empty until P11), and `writable` (login in own logins and not terminal).
6. WHEN the board is read with project and/or repo filters (K17) THEN only matching entries SHALL return.
   - Amended 2026-12-04 (human ruling, verbatim: "1. Yes accept repo name 2. Yes bind repo automatically when exactly one of your logins owns it on GH. `pernix repo login` still overrides that."): every route field or query that names a repo SHALL accept the Orca repo id or, when no repo has that id, the name of the one repo with that name, resolved to its id before use. A name several repos carry SHALL be refused as `bad-request` (field `repo`) naming their ids; an unknown key SHALL keep today's answer (`not-found`, or an empty filter result).
7. WHEN an item's login is outside the own logins THEN reads SHALL work and every write SHALL return `NotOwnItem` and change nothing (R1.5).
8. WHEN the index refreshes after a merge (`Index::refresh` with `Outcome.changed`) THEN the board SHALL reflect the merged state before the next board read returns.

### Requirement 3: Event log and live stream

**User Story:** As the UI and as P7 watch, I want each change as an event with a stable identity, so that live views update without polling and later cursors never key on per-clone positions.

#### Acceptance Criteria

1. WHEN a history event is appended by a command or arrives through a merge (`merge_fetched` changed items whose history gained identities not seen before) THEN the engine SHALL append one event per history event to an in-memory bounded log, ring size fixed in design.md.
2. WHEN an event is built THEN it SHALL carry event identity (item id, `k`, group index), log position, boot id, `at`, actor, kind (mapped from P2 `Op`, table in design.md, including `changes-requested`), summary (<= 200 chars, CR, LF and TAB replaced by a space) and detail. History `seq` SHALL NOT appear as an identity in any event, cursor or response field.
3. WHEN history is returned for display THEN it SHALL be ordered by `at`, file order as tie-break (P3 D5).
4. WHEN an event is published THEN it SHALL be serialized once and the same bytes shared by every live subscriber (architecture §9.5).
5. WHEN a UI session opens the event stream (SSE over the UI listener) with a last log position of the same boot id still in the ring THEN the stream SHALL replay every later event in order, then stream live.
6. IF the position is older than the ring, from another boot id, or absent THEN the stream SHALL send one `resync` frame first, after which the client re-reads the board.
7. IF a subscriber falls behind the ring THEN it SHALL get `resync` and SHALL NEVER block command handling or other subscribers.
8. WHEN no events occur THEN the stream SHALL send a keepalive comment at an interval design.md fixes, so the UI detects a dead connection (design 00 Reconnecting).
9. WHEN an event is a draft note change (AddNote, EditNote, DeleteNote before submission) THEN it SHALL reach only streams of the note's author (design 14 "drafts only you see").

### Requirement 4: Actor verification

**Amended:** R4.2, R4.8, R4.9, R4.10 and R4.11 are amended by `docs/specs/2026-12-02-agent-terminal-identity/requirements.md` R5.1; that spec wins on conflict.

**User Story:** As the human, I want each mutation tied to a verified actor, so that agents cannot act as me or as the foreman by mistake.

#### Acceptance Criteria

1. WHEN a request arrives on the UI listener with a valid session THEN the actor SHALL be `Human` with channel `ui`. A request body or header SHALL NOT change either.
2. WHEN a request arrives on the CLI listener with a terminal claim (handle, pane key, worktree id from `ORCA_TERMINAL_HANDLE`, `ORCA_PANE_KEY`, `ORCA_WORKTREE_ID`) THEN the engine SHALL verify it against the current `terminal.list` snapshot: a row with that handle exists, and (a) its `tabId:leafId` equals the pane key with no other row holding that key, or (b) its `recordedPaneKey` equals the pane key with no other row recording it (orca-dashboard §9.3 rules a, b). A verified caller has channel `cli-terminal`.
3. IF verification fails THEN the request SHALL be rejected with a typed `NotVerified { reason }` (no row, pane mismatch, ambiguous key, tab not open, Orca unavailable, snapshot older than the claim can be checked against with its data age) and nothing SHALL be applied. IF the handle is missing from a `terminal.list` read that is cut short (orca-reader R4.5: `truncated: true` or `totalCount` above the rows shown) THEN the reason SHALL be `agent-state-unknown` with the data age, not no row; hosts Orca left out alone keep no row, since a caller is a local process and Orca always reads host `local`. Foreman ruling 2026-12-04 (P104 D1).
4. WHEN verification needs a row the snapshot lacks THEN the engine MAY call `Reader::read_now` (rate-limited 2 s, socket path only) once and re-check; it SHALL NOT spawn `orca` or shorten a CLI floor (carry-over). In degraded mode a new terminal is refused until its section is read; the error SHALL name the section's data age.
5. WHEN an agent actor is built THEN `handle` SHALL come from the verified row; `agent` SHALL come from the row's `agentIdentity` when Orca reports it, else from the claim; `model` SHALL come from the claim, validated as P2 `ModelName`; design.md states the value used when absent.
6. WHEN an agent actor is built THEN `foreman` SHALL be `true` iff its handle is the `coordinator_handle` of a run in the `runs` snapshot and is not the `agentTerminalHandle` of any dispatch in `workers` (root coordinator, orca-dashboard §9.2 `foreman_of`). A claimed foreman bit SHALL be ignored. WHEN a create or command by a non-foreman agent is refused `ActorNotAllowed` THEN the daemon SHALL force one Orca read, wait at most the claim wait (2.5 s) for a runs read, and IF the handle is now a root coordinator THEN apply the request once more as foreman. Amended 2026-12-05 (v0.0.4 e2e E1).
7. WHEN a request arrives on the CLI listener without a complete terminal claim THEN the engine SHALL read the peer's process id from the OS (ruling Q2 a): `LOCAL_PEERPID` on macOS, `SO_PEERCRED` on Linux, `GetNamedPipeClientProcessId` on Windows.
8. WHEN the peer pid is known THEN the engine SHALL decide whether the peer runs inside an Orca-managed terminal from its process ancestry and its controlling pty, checked against the reader's terminal list, without spawning a process. design.md states the exact match per OS and the check used while the terminal list is unavailable.
9. IF the peer is not inside an Orca-managed terminal THEN the actor SHALL be `Human` with channel `cli-human`.
10. IF the peer is inside an Orca-managed terminal and sent no claim or a stripped claim (handle, pane key or worktree id missing), OR the peer pid, its ancestry or its pty cannot be read, THEN the request SHALL be rejected `NotVerified { reason }` (reasons include `in-orca-terminal-without-claim`, `peer-unknown`) and nothing SHALL be applied. Such a request SHALL NEVER be promoted to `Human`.
11. No client SHALL act as `System`. Verification guards against mistakes and stale handles, not a same-user impersonator (architecture §5). design.md SHALL state this limit and the residual risk of R4.8: a process that detaches from its terminal (re-parented, no controlling pty) passes as `Human`.
12. WHEN a command is accepted THEN every history event it appends SHALL record the actor's channel: `ui` (UI session, R4.1), `cli-human` (R4.9) or `cli-terminal` (verified claim, R4.2). History events the store makes itself (`lww`, P3 D8) SHALL record `system`. This is a P5 change to merged crates: `pernix-model` `Event` gains `channel: Channel` (`Event` stays <= 128 B), `pernix-rules` passes the channel from `Ctx` into `History::append`, and `pernix-store` writes and reads it in `history.jsonl` with golden fixtures updated. design.md states how lines without the field load.
13. WHEN an event is built (R3.2) THEN it SHALL carry the channel of its history event.
14. WHEN a command arrives THEN the engine SHALL check one table mapping every `CommandKind` and `CreateItem` to its allowed channel set, default all channels for every entry, before rules run. IF the caller's channel is not allowed THEN the request SHALL be rejected `ChannelNotAllowed { kind, channel }` and nothing SHALL be applied. Restricting an entry (for example human-only gates to `ui`) SHALL be a data change to that table plus its test, with no other code change.

### Requirement 5: Listeners and auth

**User Story:** As the human, I want the UI reachable only from my browser on this Mac and the CLI only by my OS user, so that no other host or user can read or change the board.

#### Acceptance Criteria

1. WHEN the daemon starts THEN it SHALL bind the UI listener to `127.0.0.1` only (address and port configurable, default port 4417) and the CLI listener to an owner-only socket or pipe in the data dir. It SHALL NEVER bind a non-loopback address (ruling Q1 a).
2. IF the UI port is taken THEN the daemon SHALL keep the CLI listener running, report a typed `ui-listener` error in `/healthz` and System status, and retry binding on an interval design.md fixes.
3. WHEN the CLI listener is created THEN the unix socket SHALL be mode 0600 in a 0700 dir owned by the user (a stale socket file of a dead daemon replaced, a live one refused), and the Windows pipe SHALL have an owner-only DACL and reject remote clients.
4. WHEN a request arrives on the CLI listener THEN it SHALL carry the CLI token read from a 0600 (owner-only ACL) file in the data dir (architecture D2); IF missing or wrong THEN it SHALL get 401 and nothing else.
5. WHEN a request arrives on the UI listener THEN its `Host` SHALL be `127.0.0.1:<port>` or `localhost:<port>`, else 421 or 403 (DNS rebinding). WHEN it is a mutation THEN `Origin` SHALL be absent or equal the listener origin, else 403.
6. WHEN the CLI asks to open the UI THEN a CLI-listener-only route SHALL mint an open token: random >= 128 bits, valid once, for 60 s (design 13), returning the URL `http://127.0.0.1:<port>/open#t=<token>`.
7. WHEN the UI posts an open token on the UI listener THEN a valid unused token SHALL be consumed and answered with a session cookie `HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000` (30 days, so a closed browser stays signed in; amended by it_9b3f0e3d5a), no `Domain`, no `Secure` (plain loopback). Every signed-in UI response SHALL send the cookie again with the same `Max-Age`, so use keeps it alive as it keeps the session alive (8). A wrong, used or expired token SHALL get one identical error that does not say which (design 13). Token exchange SHALL NOT exist on the CLI listener; token mint and session revoke SHALL NOT exist on the UI listener.
8. WHEN a session is unused for 30 days, revoked through the CLI listener (`pernix session revoke`, P6), or the daemon's session key is replaced THEN it SHALL stop working. A daemon restart SHALL keep sessions (design 13). Several sessions MAY exist at once, all `Human`.
9. WHEN a UI request has no valid session THEN API routes SHALL return 401 with a typed body so the UI shows Session ended.
10. WHEN any response is sent on the UI listener THEN it SHALL carry `Content-Security-Policy: default-src 'self'` (architecture §4), `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `Cache-Control: no-store` on API responses, and `X-Frame-Options: DENY`.
11. WHEN a request body exceeds the route's cap (design.md table; uploads R9) THEN it SHALL be refused with 413 without buffering beyond the cap.
12. Tokens, session ids, the CLI token and the session key SHALL NEVER appear in logs, errors, events, System status or `Debug` output.

### Requirement 6: Routes and errors

**User Story:** As the UI and the CLI, I want one typed route surface for every read and write, so that both clients see the same data and errors.

#### Acceptance Criteria

1. WHEN design.md lists routes THEN every P2 `CommandKind` and `CreateItem` SHALL be reachable through a mutating route, on both listeners, under the same paths (K14 by construction; parity test P6).
2. WHEN an item is read THEN the response SHALL carry its fields, rendered description (R8), dependencies, attachments (one list, R9.5), threads with rendered posts, history (R3.3), assignment records, notes visible to the caller (R10), review, QA and PR sub-states, flags, `moves()` for the caller's actor (P2 `[MoveOption; 9]` with `needs`), and `writable`.
3. WHEN the push policy route is called with `on: bool` for a repo THEN the engine SHALL call `Repo::set_push` and return the new effective policy (carry-over, P3 DC2). Only `Human` may call it.
4. WHEN a retry route is called for a repo (screen 12 Retry push) THEN the next commit, fetch, merge and push of that repo SHALL run now, single-flight per repo. WHEN the Orca retry route is called THEN the engine SHALL call `Reader::read_now`.
5. WHEN any route fails THEN the body SHALL be one typed JSON error: kind (`rule`, `store`, `auth`, `not-verified`, `channel-not-allowed`, `bad-request`, `not-found`, `too-large`, `unavailable`), the P2 or P3 variant as data, and a one-line message. HTTP status mapping SHALL be a fixed table in design.md.
6. WHEN an unknown item, thread, note or attachment id is named THEN the route SHALL return `not-found` with the id.
7. WHEN the P6 CLI sends a login it resolved (ruling Q1 b) THEN two routes SHALL receive it, on both listeners, `Human` only, each login validated as a GitHub login and lowercased: `POST /api/repos/{repo}/login` `{login}` binds an unbound clone (`RepoOpts.login`, P3 R7.2; a bound clone keeps its `pernix.user` and the response returns it, P3 R7.1; amended 2026-12-05 below), and `PUT /api/logins` `{logins}` replaces the persisted list of extra own logins (R2.2). Both return the effective own-login set.
   - Amended 2026-12-05 (human ruling 2026-12-05, verbatim: "Bind automatically but do not push. Push only on manual `pernix repo login` or `pernix repo push` or when the first item is created for that repo."): `pernix repo login` replaces an automatically bound login (`pernix.bind=auto`); an automatic bind never changes a bound clone; a login bound by `pernix repo login` is never replaced, and a later `pernix repo login` on it keeps that login and returns it (R2.4 amendments).

### Requirement 7: Health

**User Story:** As the CLI and System status, I want a cheap health route, so that version mismatches and a dead daemon show at once.

#### Acceptance Criteria

1. WHEN `GET /healthz` is called on either listener THEN it SHALL return `{app:"pernix", version, protocol, pid}` plus a boot id, without auth, with no secret and no path (architecture §5).
2. WHEN the protocol of the API changes incompatibly THEN `protocol` SHALL change; design.md states the rule.
3. WHEN `/healthz` is served THEN it SHALL not touch the store, git or Orca, and SHALL allocate within the budget design.md states.

### Requirement 8: Markdown rendering (K23)

**User Story:** As the human and agents, I want descriptions, posts, notes and markdown attachments rendered once by the daemon, so that the UI and CLI show the same output and no script runs.

#### Acceptance Criteria

1. WHEN a description, thread post, note body or markdown attachment is served rendered THEN the daemon SHALL render it with one renderer (`pulldown-cmark` per P1 pin row) supporting CommonMark plus GFM tables, task lists, strikethrough, autolinks and footnotes.
2. WHEN the same source bytes are rendered for a UI request and a CLI request THEN the rendered output SHALL be byte-identical (K23).
3. WHEN source contains raw HTML, inline or block THEN the output SHALL contain it escaped as text, never as markup.
4. WHEN a link or image URL is rendered THEN only `http`, `https`, `mailto` and relative URLs SHALL pass; others SHALL render as text. Images SHALL render only when they point at an attachment route of the same item; others SHALL render as a link (CSP `default-src 'self'` blocks remote images anyway).
5. WHEN a markdown attachment is rendered THEN every top-level block SHALL carry its 1-based inclusive source line range as data attributes, so the annotation view snaps a selection to whole source lines (design 14).
6. WHEN the same content hash is rendered again THEN the daemon SHALL serve it from a cache keyed by content hash and capped in bytes (size in design.md).
7. WHEN a body exceeds P2 limits THEN rendering SHALL not be reached: rules reject first (`BodyTooLarge`).
8. WHEN rendering runs THEN a sanitizer test corpus (script tags, event handler attributes, `javascript:` and `data:` URLs, nested HTML in tables and footnotes, entity tricks) SHALL produce no executable markup.

### Requirement 9: Attachments and images (K24)

**User Story:** As the human, I want to paste images into posts and attach files to items, so that evidence sits under the message and in the item's attachment list.

#### Acceptance Criteria

1. WHEN bytes are uploaded THEN the route SHALL stream them into `Repo::stage` with the declared media type, enforce P2 limits (images PNG, JPEG, GIF, WebP <= 10 MiB, other files <= 5 MiB) before buffering beyond the limit, and return the staged hash, size and line count (markdown).
2. WHEN an image is uploaded THEN its type SHALL be checked from magic bytes, not only the declared type; a mismatch SHALL be `ImageRejected`. SVG SHALL be rejected.
3. WHEN a post, `AddAttachment` or `UploadDoc` names staged uploads THEN the command SHALL reference them, rules SHALL record the attachments (posts: origin `{thread, post}`, P2 R15.4) in the same apply, and the store SHALL move staged bytes into the item in the same save.
4. IF a staged upload is not referenced within a time design.md fixes THEN it SHALL be removed from staging.
5. WHEN attachments are listed THEN images from posts and directly added files SHALL be one list naming origin thread and post.
6. WHEN an attachment is served THEN the bytes SHALL come from `Repo::open_attachment`, with `Content-Type` from the recorded media type, `nosniff`, `Content-Disposition: attachment` for non-image, non-markdown files, and `inline` for the four image types. Markdown SHALL be served raw (`text/plain; charset=utf-8`) and rendered (R8).
7. WHEN an attachment of an item outside the own logins is read THEN it SHALL be served (reads work for every login, P3 R7.7).

### Requirement 10: Annotation notes and Request Changes (K25)

**User Story:** As the human, I want notes on line ranges of a markdown attachment version and one Request Changes action, so that agents watching the item get exact feedback with line numbers.

#### Acceptance Criteria

1. WHEN a note is added, edited or deleted THEN the route SHALL map to P2 `AddNote`, `EditNote`, `DeleteNote` with target attachment id (the version), 1-based inclusive line range and markdown body; rules enforce range, author and sent checks (P2 R16).
2. WHEN notes are read for an attachment THEN each SHALL return number, file name, line range, excerpt (those source lines of that version), author, at, body (source and rendered), state (draft or sent) and submission id. Drafts SHALL return only to their author (design 14).
3. WHEN Request Changes is called for an attachment THEN it SHALL map to P2 `RequestChanges`; on success the engine SHALL publish a `changes-requested` event whose detail names item, attachment, file name, submission id, note count and the read command `pernix item notes <item id> <file name>` (design 04, 14).
4. WHEN Request Changes targets a Spec doc THEN the doc gate change of P2 R8.9 SHALL show in the same response and event; a custom file SHALL keep its notes with no state change (P2 R16.6).
5. WHEN a new version of the file is uploaded THEN notes on the old version SHALL stay readable by its attachment id (P2 R16.8).
6. WHEN the item is Done or Abandoned THEN note and Request Changes routes SHALL return `ItemTerminal`; reads SHALL work.

### Requirement 11: TypeScript types

**User Story:** As the web developer (W1-W4), I want TS types generated from the Rust API types, so that the UI cannot drift from the daemon.

#### Acceptance Criteria

1. WHEN the generator runs (an `xtask` command, never at daemon runtime) THEN it SHALL write every request, response, event and error type of the API into `web/src/api/`, with a header line naming the generator and "do not edit".
2. WHEN a Rust API type changes and `web/src/api/` is not regenerated THEN a test in the Cargo test suite SHALL fail, naming the drifted file.
3. WHEN generated files are committed THEN the web job (`tsc`, biome) SHALL pass on them.
4. The API types SHALL live in a crate the CLI links without axum, tokio, engine, store or rules (P1 D1); design.md picks `ts-rs` or `specta` (P1 pin row) and states the generator is a dev or xtask dependency only.

### Requirement 12: Daemon loop and store schedule

**User Story:** As the human with two machines, I want every repo's data branch committed, fetched, merged and pushed on schedule, so that my other machine sees changes without manual sync.

#### Acceptance Criteria

1. WHEN the daemon starts THEN it SHALL open every Orca repo of kind git (`repos` snapshot) with `Repo::open`, skip folder repos (state `skipped-not-git`), build the `Index` by `Index::scan`, then run `verify_seals` after it starts answering requests (P3 NFR).
2. WHEN Orca is not answering at start THEN the daemon SHALL open the repo roots it last knew, persisted locally in the data dir, so the board works without Orca (design 12 "board, threads, docs and approvals work"). WHEN Orca reports a repo added or removed THEN the daemon SHALL open or close it and update the board.
3. WHEN `Repo::due` says commit, fetch or push is due THEN the loop SHALL run it at that time: commit under the repo's lock; `FetchJob::run` and `PushJob::run` outside it (P3 D2); then `merge_fetched` / `record_push` under it; then `Index::refresh` with changed ids and events per R3.1.
4. WHEN a fetch or push runs THEN at most one network job per repo SHALL run at a time, and saves to that repo SHALL not wait on it.
5. WHEN store operations return reports (`ForeignEdit`, `Lww`, `LateForSealed`, `ForeignCommit`, `MergeKeptBoth`, `WorktreeRepaired`, `Tampered`) or errors (`AuthFailed`, `Network`, `PushRejected`, `PushRaced`, `GitBusy`, `GitTimeout`, ...) THEN the daemon SHALL keep the latest per repo (bounded) for System status and publish item-scoped reports as events.
6. WHEN nothing is due and no request arrives THEN the loop SHALL sleep until the earliest due time; it SHALL NOT poll repos or the filesystem.
7. WHEN the daemon gets a stop signal THEN it SHALL stop accepting requests, finish in-flight commands, commit pending writes once, and exit; network jobs in flight MAY be abandoned (store recovers at next open, P3 D16).
8. The engine SHALL NOT spawn any process. Spawning stays in `pernix-store` (git) and `pernix-orca` (orca CLI) (P1 D4 as amended by P3).

### Requirement 13: No interactive credential prompts

**User Story:** As the human, I want the daemon never to raise a keychain, credential or SSH dialog, so that a background push never interrupts me.

#### Acceptance Criteria

1. WHEN the daemon runs any git network operation THEN it SHALL run non-interactively only: the P3 D1 prefix and env (`GIT_TERMINAL_PROMPT=0`, `GCM_INTERACTIVE=never`, `credential.interactive=never`, empty `core.askPass`, no `SSH_ASKPASS`, ssh `BatchMode=yes`).
2. WHEN the daemon runs a git network job THEN credential helpers that can raise an OS dialog SHALL be disabled for that job only (ruling Q3 b). design.md SHALL list the helpers it treats as prompting (at least macOS `osxkeychain`), the evidence for each, and the mechanism, which SHALL leave the user's git config files unchanged.
3. IF credentials cannot be obtained without the disabled helpers THEN the repo SHALL enter a typed `push-needs-credentials` (or `fetch-needs-credentials`) state shown in System status with the manual command for the human (`git -C <main checkout>/.pernix push origin pernix`, or the fetch equivalent), commits SHALL stay local, and the daemon SHALL retry only at the next due time.
4. WHEN tests cover this THEN fake credential helpers on a local remote, each recording how it was invoked, SHALL prove: a helper of the prompting kind is never invoked by a daemon job; a non-prompting helper is invoked with the non-interactive settings; the daemon never waits past the git timeout; the repo reaches the typed state with the manual command. Tests SHALL NOT touch the real keychain, `~/.gitconfig` or real credentials.
5. WHEN the daemon starts on any OS THEN no code path SHALL call `security`, `osascript`, `sudo` or any command that raises an OS auth dialog.

### Requirement 14: Orca reader thread and data age

**User Story:** As the human, I want Orca data read in the background and its age shown, so that a slow or degraded Orca never stalls the board.

#### Acceptance Criteria

1. WHEN the daemon runs THEN one dedicated OS thread SHALL own the `pernix_orca::Reader`, loop `sleep(next_due) -> tick(now)`, and publish the `Arc<Snapshot>`, `OrcaState` and `ages` only when `Tick` reports a change (sections or state).
2. WHEN a UI session has the event stream open THEN the engine SHALL call `Reader::set_watched(true)`, else `false` (P4 R6.4).
3. WHEN an unchanged tick runs THEN the daemon side of the tick (wake, tick, publish decision) SHALL allocate nothing; the alloc test of R16 covers it.
4. WHEN the engine reads Orca data THEN it SHALL read only the published snapshot; it SHALL NOT block on the reader thread or spawn `orca`.
5. WHEN System status is read THEN it SHALL return `OrcaState` (variant, versions, reasons, CLI-routed methods with floors, partial sections), last good read, terminal and project counts, and per-section path and data age from `Reader::ages` (P4 design screen 12 mapping).
6. WHEN Orca is `Unavailable` or `Degraded` THEN board, threads, docs and approvals SHALL keep working; only actor verification of terminals not in the snapshot is affected (R4.4).

### Requirement 15: System status data (screen 12)

**User Story:** As the human, I want the System page to say what is healthy and what each failure means, so that I know whether my board is synced.

#### Acceptance Criteria

1. WHEN System status is read THEN it SHALL return: daemon version, build, uptime, UI listener address (or its error), CLI socket path, `startsAtLogin: null` (P8 fills); Orca block of R14.5; sync block: repos scanned, last push and last fetch across repos, commits waiting to push, own logins merged into You.
2. WHEN System status is read THEN each repo row SHALL hold repo, Orca project, data user (`pernix.user`), last push, last fetch, item count and one state of: `in-sync`, `local-commits-only` (policy forbids push), `push-failing` (with typed reason), `push-needs-credentials`, `fetch-failing`, `needs-login`, `skipped-not-git`, `unreadable` (open failed, typed reason).
3. WHEN System status is serialized THEN it SHALL hold no token, cookie, session id or CLI token (design 12 Copy report).
4. WHEN System status is read THEN it SHALL be served from in-memory state without touching git, the store files or Orca.
5. Footprint fields SHALL be absent until P14 (NG7).

### Requirement 16: Performance (K18)

**User Story:** As the human, I want the daemon to stay near zero cost, so that it runs all day unnoticed.

#### Acceptance Criteria

1. WHEN design.md is written THEN it SHALL state, for event append, board read, item read, SSE fan-out and `/healthz`, the allocations per operation with a justification, and a measured budget on this host.
2. WHEN tests run THEN a counting-allocator test SHALL assert: an unchanged Orca tick through the daemon publish path allocates 0; event fan-out to N subscribers encodes once (allocations independent of N); event append and board read stay within the stated per-operation counts.
3. WHEN a release-build perf test runs THEN it SHALL print board read time for the 300-item store fixture and command latency (apply + save, excluding git commit), and assert ceilings design.md fixes.
4. WHEN the daemon is idle (no clients, nothing due) THEN it SHALL wake only for `Reader::next_due` and `Repo::due` times.

### Requirement 17: Tests and hygiene

**User Story:** As a developer of later specs, I want P5 tested end to end without any real service, so that CI is safe and repeatable.

#### Acceptance Criteria

1. WHEN integration tests run THEN they SHALL start the daemon (or the api router) with a scratch data dir, scratch `HOME`/`USERPROFILE`, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`, scratch git repos with local bare remotes (`file://`), the P4 fake runtime and fake `orca`, and the P3 test `GitEnv`.
2. WHEN listeners bind in tests THEN the UI listener SHALL use `127.0.0.1` port 0 and the CLI listener a socket or pipe under the scratch dir.
3. WHEN tests run THEN no test SHALL connect to the live Orca socket, run the real `orca`, `claude`, `agy`, `opencode` or `gh`, touch real repos, `~/.gitconfig`, keychain or SSH keys, push to a real remote, open a browser or raise a dialog.
4. WHEN tests run THEN they SHALL cover over HTTP: every command kind's happy path and one rejection; idempotent retry and conflict; save failure leaves state unchanged (R1.5); auth (token one-use, expiry, wrong token same error, Host and Origin checks, session revoke, restart keeps session, CLI token); actor verification rules a and b, refusal reasons, foreman derivation; SSE replay, resync and slow subscriber; markdown corpus (R8.8) and UI/CLI output equality; uploads at and over limits, magic-byte check; notes and Request Changes event; push policy route; login routes (bind an unbound clone, bound clone unchanged, own-login set replace, `needs-login` repo joins the board after bind, no `gh` spawned); peer classification on each OS with a scripted process tree and pty (peer outside Orca -> `Human`; peer inside an Orca terminal with no claim or a stripped claim -> `NotVerified`; unreadable peer -> `NotVerified`; never `Human` in either refusal); channel recorded on history lines and events for `ui`, `cli-human`, `cli-terminal`, `system`, round trip through the store; channel table default allows every channel for every kind, and a test-only restricted entry rejects with `ChannelNotAllowed` and changes nothing; two-clone sync through the loop with events for merged changes; credential-helper cases (R13.4); draft-note events reach only the author (R3.9); TS drift (R11.2).
5. WHEN committed files are added THEN they SHALL hold no real user name, home path, private repo name or token-shaped literal.
6. WHEN CI runs THEN these tests SHALL run on macOS, Linux and Windows legs (named-pipe path on Windows).

## Non-Functional Requirements

### Code Architecture and Modularity
- Layers per P1: `pernix-engine` (L2: model, rules, store, orca) holds command path, Board, actor verification, event log, schedule logic; `pernix-api` (L3: model, engine) holds router, listeners, auth, SSE, markdown, uploads; `pernix-daemon` (L4) holds wiring, threads, signal handling. No new internal edge.
- Engine depends on traits for clock, entropy and Orca snapshot access so tests inject fakes (architecture §3).
- API wire types reachable by the CLI without server deps (P1 D1, R11.4).
- Merged crates change only for the channel field (R4.12): `pernix-model` `Event`, `pernix-rules` `Ctx` and `History::append` call, `pernix-store` history line codec and fixtures. Peer pid and process-tree reads sit in `pernix-api` or `pernix-engine` behind a trait so tests script them; design.md places any `unsafe` per the P1 lint table.
- Pure parts (Op -> event kind map, error -> status map, verification rules, foreman derivation, URL allowlist) testable without I/O.

### Performance
- R16 budgets. Targets of proposal §1.8 (< 0.15 % of a core sustained, < 40 MB RSS) guide design; soak measurement is P14.
- tokio `current_thread` runtime, store/git/markdown work on a blocking pool capped in design.md (architecture §9.1).
- Every new crate pinned `=x.y.z`, `default-features = false`, reason line, in `[workspace.dependencies]`; `deny-pure.toml` stays green.

### Security
- Loopback-only bind, owner-only socket or pipe, CLI token, one-time open token, `HttpOnly; SameSite=Strict` cookie, Host and Origin checks, CSP `default-src 'self'` (R5).
- Raw HTML never rendered; URL scheme allowlist; images type-checked by magic bytes; no SVG (R8, R9).
- Secrets never logged or serialized (R5.12, R15.3).
- No interactive credential or OS dialog; prompting helpers disabled for daemon jobs (R13).
- CLI callers without a claim are `Human` only when the peer is outside every Orca terminal; refusals never fall back to `Human` (R4.7-R4.10).

### Reliability
- Command atomicity: rejected or unpersisted commands change nothing (R1.4, R1.5).
- Orca down or degraded is a normal state (R14.6). Network failures keep local commits (R13.3).
- Kill at any point recovers through P3 D16 at next open; events lost from the ring are recovered by `resync` (R3.6).

### Usability
- Typed errors carry the P2/P3 variant so UI and CLI word them; System status states map 1:1 to screen 12 rows and banners.

## Decisions

Derived from binding inputs, no product change:

- **D1. Foreman is derived, not claimed.** Root coordinator per orca-dashboard §9.2 (`foreman_of` is total and acyclic on recorded hosts). Dispatched coordinators (C) are `AG`, not `FM` (R4.6).
- **D2. Repo roots persisted locally.** Design 12 requires the board to work while Orca is not answering, so the daemon keeps the last known repo roots in its data dir (R12.2). This is local state, never committed.
- **D3. Degraded Orca delays verification of new terminals.** Carry-over forbids spawning `orca` from the engine; a terminal absent from a CLI-routed snapshot is refused with its data age until the next floor read (R4.4).
- **D4. SSE resume by log position within one boot only.** Durable cursors are P7 and key on event identity (P3 D17); the UI recovers by `resync` (R3.5, R3.6).

### Rulings

Foreman, requirements approval 2026-11-21 ("approve, with rulings").

- **Q1 -> b. Login resolution.** The daemon never spawns `gh`. The P6 CLI resolves the login in the caller's process and sends it (R2.2-R2.4, R6.7). An unbound clone shows `needs-login`.
- **Q2 -> a, with two additions.** A CLI caller without a terminal claim is `Human`, but only when the daemon finds from the peer pid that the peer is not inside an Orca-managed terminal; a peer inside one with no or a stripped claim is refused `NotVerified`, never `Human` (R4.7-R4.10). Design states the residual risk of a process that detaches from its terminal (R4.11). Every history event and event records the actor's channel, and one per-`CommandKind` table, default all, says which channels may issue each command, so a later ruling can restrict human-only gates to the UI without a redesign (R4.12-R4.14).
- **Q3 -> b. Prompting credential helpers.** Disabled for daemon network jobs; such repos show `push-needs-credentials` with the manual command (R13.2, R13.3).
- **Draft notes.** Draft-note events stay author-only as written (R3.9).
