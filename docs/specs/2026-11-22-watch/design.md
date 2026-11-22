---
status: pending-review
createdAt: 2026-11-22T15:16:23Z
updatedAt: 2026-11-22T22:26:06Z
approvedAt: 2026-11-22T15:26:18Z
---

# Design: watch

**Spec ID:** 2026-11-22-watch
**Requirements:** [requirements.md](./requirements.md)

## Overview

`pernix watch` = long-running CLI. Arms one stream on the CLI listener (`GET /api/events`, now `On::Both`), prints one stdout line per delivered event, mail row or state change, acks delivered identities on `POST /api/watch/acks`. Daemon side: `pernix-engine` `watch` module inside `Core` holds watcher keys, watch sets, delivered sets and pending mail; filters every published event under the existing core lock and sends the shared frame to matching live streams; persists to an append-only journal in the data dir. Mail rows come from the reader's existing T0 `orchestration.inbox{limit:10}` read. No new dependency.

## Gate rulings (requirements, foreman 2026-11-22T15:03:29Z, binding)

- **Q1 = b.** A post (`ThreadOpened`, `Post`) or `ChangesRequested` subscribes the item's current assignee and the agents with an open review or QA on it. No @mentions. Rule table in "Auto-watch".
- **Q2 = a.** At-least-once only at the kill-between-write-and-ack boundary. Event identity on every line so a consumer drops the repeat; stated in "Line format".
- **Q3 = a.** One manual probe by the design architect through the P4 read-only method table; sanitized; raw capture deleted. Facts below. No test touches the live socket.
- Conditions: `--agy` and mail tests never run real `agy` or `orca` (fakes on `PATH`, fake runtime). `pernix-orca` `Message` fields optional and additive; no-alloc tick test unchanged.
- Design gate (foreman, approve with conditions): C1 no further live-Orca access ("Inbox probe facts", "Manual"); C2 replay lock hold <= 5 ms (DW11, "Replay", K18 table, perf test, RW3); C3 journal crash tests ("Journal lines" crash safety, `journal.rs` tests, Error Handling); C4 mail latency in `--help` ("CLI usage"); C5 generated `web/src/api/` only ("Wire"); C6 orphaned key line ("Watcher key", `WatchState::Resumed`, line text, tests, RW1).

## Inbox probe facts (R1.2)

Run 2026-11-22 ~15:10Z, Orca 1.4.267, macOS, this Mac. Throwaway binary (scratchpad, never committed) linking `pernix-orca` feature `record`, calls only `Client::call_raw` with table `Method`s: `terminal.list`, `orchestration.runList`, `orchestration.workerList` (table params), `orchestration.inbox` with table params `{"limit":10}` once plus 90 times at 2 s, and three param variants on the same table method: `{"limit":500}`, `{"limit":5000}`, `{"limit":100,"terminal":<own handle>}`. No `check`, `ack`, `reply`, `send`, no CLI path, no `orca` spawn, no mail sent. Raw JSON in a 0700 scratch dir, aggregated in memory, deleted; build artifacts removed. Gate C1: this was the spec's only live-Orca access; none follows. Second source: Orca 1.4.267 bundle read-only (`app.asar.unpacked/out/shared/rpc-contract/orchestration/orchestration-params.js`, `orcad-template/orcad-server.js`) for param schema and SQL. Only aggregates below; no handle, id, subject, body or path.

| R1.2 | Fact |
|---|---|
| a coverage | Without `terminal`/`run`: every mailbox on this Orca (`getInbox`: `SELECT * FROM messages ... ORDER BY sequence DESC LIMIT n`). 5000-row read: 394 h of mail. Addressed (`to_handle`) to `run:<run_id>` 80.4 % (coordinator mailbox), `dispatch:<dispatch_id>` 19.6 % (worker mailbox), bare `term_` handle 0.06 %. Mailbox != terminal handle; own bare handle: 0 rows. |
| b params | `InboxParams { limit, terminal, run }` (zod). No since, cursor or paging. `limit` uncapped: 500 and 5000 accepted (5000 rows = 7.3 MB, 262 ms; table read 17 KB, 3 ms). `terminal` = one mailbox address (`to_handle = ?`, default limit 100). |
| c `read` | Number 0/1. Set to 1 by consuming `check`, `check --ack` (`UPDATE messages SET read = 1`) and answered asks. 0.6 % of 5000 rows unread. 1 flip 0 -> 1 seen in 3 min. Unread = not yet taken by the recipient. |
| d types | Seen: `heartbeat` 29.8 %, `status` 28.1 %, `worker_done` 25.9 %, `question` 14.5 %, `escalation` 1.7 %. Enum also `dispatch`, `merge_ready`, `handoff`, `decision_gate`. |
| e replies, answers | 722 of 723 `question` rows have a `status` row with `thread_id` = question id: ask answers and replies are ordinary `status` mail to the asker's mailbox. |
| f bursts | Max rows in any window over 394 h: 3 per 2 s, 4 per 5 s, 5 per 10 s, 13 per 60 s. 90 reads at 2 s: 1 new row, 0 reads with possible loss. `sequence` not contiguous (800 gaps in 5000 rows): gap proof cannot use contiguity. |
| fields | Every row has `subject` (max 120 chars seen), `body`, `thread_id`, `priority`, `delivery_contract` (`current_delivery`), `read`. |

Consequences: R1.5 not triggered (mail readable by the table read, non-consuming). Mail matching uses mailbox addresses, not bare handles (DW7). `limit:10` at the 10 s unwatched band holds 2x the worst observed burst; table params stay `{"limit":10}`. `Message` gains `subject`, `read` (R1.4).

## Code Reuse Analysis

### Existing Components to Leverage
- **P5 `EventLog::append` / `encode`** (`events.rs`): one encode per event; the same `Bytes` frame goes to UI SSE and every watch stream. `view()` builds replay frames from disk history.
- **P5 `events::{group, audience, actor_key}`**: identity group index, draft-note audience, actor key. Reused as is.
- **P5 `Core::{command, create, publish, load}`, `fold_fetch` merge loop**: the two places events are appended; watch hooks sit next to `log.append`.
- **P5 board filter** (`Core::board`: `q.project`/`q.repo` vs `index.project(e)`/`index.repo_key(e)`): extracted to `board::matches(&Index, &Entry, &BoardQuery)`, used by board and watch.
- **P5 `verify::TermIndex::row(handle)`**: pane key and pty id of a verified handle (watcher key, DW4).
- **P5 `sse.rs`**: `body()` forwarder pattern, keepalive, `Stream` body; keepalive interval becomes a parameter.
- **P5 `Who` extractor + claim verification**: arm request is verified like any CLI call (R2.1).
- **P5 `Watch` guard** (subscriber count -> `set_watched`): not used for CLI streams (DW8).
- **P4 `Snapshot.{inbox, runs, workers}`**, `Run.coordinator_handle`, `Worker.{dispatch_id, terminal_handle}`: mailbox map (DW7).
- **P4 schema `MESSAGE` table, `Ty::StrN`, `opt()`**: two optional fields.
- **P4 `fake::FakeRuntime`** scripted inbox rows for mail tests.
- **P6 `conn::{connect, token, listener}`, `http::{write_head, request, parse_head}`, `Headers` claim, `exit` table, `spawn::{which, run}` (DC7), `fake-tool` personas, `tests/common` harness, `alloc.rs` counting allocator**.
- **P1/P5 pins `libc`, `windows-sys`, `serde_json`, `bytes`, `tokio`**: added to crates that lack them; no new crate.

### Integration Points
- **Engine**: `Core` owns `Watch`; `publish` and the merge loop call `watch.dispatch`; `command`/`create` call `watch.auto` before `publish`.
- **API**: `GET /api/events` on the CLI listener -> watch stream; `POST /api/watch/acks` (CLI only); an Orca-change task feeds `core.watch_orca(&Published)`.
- **Orca thread** (`orca.rs::step`): notifies `orca_changed` when `TERMINALS|INBOX|RUNS|WORKERS` changed; unchanged tick untouched.
- **Data dir**: `<data>/watch.jsonl` (journal), 0600 under the 0700 dir (P5).
- **TS**: new wire types and one additive `EventView` field regenerate `web/src/api/` (list in "Wire").

## Architecture

```mermaid
graph TD
    subgraph pernixd
      CMD[routes: command/create] --> CORE[Core::command/create]
      CORE -->|save ok| AUTO[watch.auto: subscriptions]
      AUTO --> PUB[Core::publish -> EventLog::append]
      MERGE[fold_fetch merge] --> PUB
      PUB -->|Ev frame + Meta| SSE[UI SSE broadcast, unchanged]
      PUB --> DISP[watch.dispatch: match per live stream]
      ORCA[orca thread] -->|orca_changed| OT[api task: core.watch_orca]
      OT --> MAIL[watch.mail: mailbox match, pending]
      DISP -->|try_send Bytes| WS[CLI stream body]
      MAIL -->|mail frame| WS
      ACK[POST /api/watch/acks] --> J[watch.ack -> delivered + journal]
      J --> FILE[(data/watch.jsonl)]
      AUTO --> FILE
    end
    WS -->|SSE frames over CLI listener| CLI[pernix watch]
    CLI -->|line| OUT[stdout / agy send-message]
    CLI -->|identities after flush| ACK
```

```mermaid
sequenceDiagram
    participant C as pernix watch
    participant A as pernix-api
    participant W as Core.watch
    C->>A: GET /healthz (protocol)
    C->>A: GET /api/events?item=..&mail=1 + claim
    A->>A: Who (verify claim), terms row
    A->>W: arm_begin(key ref, args) (lock hold <= 1 ms)
    W->>W: resolve key, apply args, journal, candidates, register Live{Replaying}
    W-->>A: hello frame, state lines
    A-->>C: 200 text/event-stream (chunked), hello
    loop each slice (own lock hold <= 5 ms)
      A->>W: arm_slice: load next candidates, collect undelivered matches
    end
    A->>W: arm_finish (lock hold <= 1 ms): drop now-delivered, sort, + held live frames, + pending mail, Live -> Streaming
    W-->>A: frames
    A-->>C: replay, held live, mail
    loop each burst
      A-->>C: frames
      C->>C: format, write, flush (one write)
      C->>A: POST /api/watch/acks {watch, events, mail}
      A->>W: ack -> delivered sets, journal append
    end
```

### Design decisions

- **DW1 Filtering inside `Core`, per-stream `mpsc`, not the UI broadcast.** `publish` already holds the core lock and the item, index and derived data a filter needs (board match, assignee, review/QA). Dispatch = for each live stream, `matches()` then `try_send(frame.clone())` (refcount). Arm registers the stream first and builds replay in bounded slices (DW11): no gap, no duplicate at the replay/live boundary. Rejected: filter on the broadcast receiver (needs repo/project/assignee per event in `Ev`, plus a set-refresh protocol between the async task and `Core`).
- **DW2 Delivered sets of full identities, per (watcher key, item).** Sorted `Vec<(IdemKey, u16)>`; collapsed to `Complete` once the item is terminal (Done/Abandoned reject all writes, P2) and every event is delivered or filtered. Rejected: per-item file-position cursor (P3 D5: fast-forward after a peer's union moves own lines, `[a1,a2,b1,b2]`); DE5 `fnv64` hash (P5 DE5: P7 keys on full identity).
- **DW3 Filtered events are never recorded.** Self (R4.1-R4.2), before-start (R3.8) and draft-audience (R4.4) are pure functions of fixed data (handle sets only grow, start times fixed, audience of an event fixed), so a re-arm skips them again without journal writes (R4.5).
- **DW4 Watcher key = AR four-identity resolver over the verified row.** Match stored keys by pane key, then pty id, then handle (R2.2). A handle match is refused when the stored key has a pane key or pty id that differs from the row's (handle reuse by another terminal, R2.5).
- **DW5 Journal, not SQLite.** Append-only JSONL `<data>/watch.jsonl`, compacted at start and past 8 MiB. Torn last line ignored; no fsync (a lost ack only replays, R5.8). Rejected: SQLite (`state.db` in proposal) = new C dependency for a few KB of state (K18, P1 pins); one file per watcher (rename storms on ack).
- **DW6 `GET /api/events` serves both listeners.** UI listener: P5 SSE unchanged (R9.4). CLI listener: watch stream, same frame bytes plus `hello`/`mail`/`state` frames. Removes the P6 parity exemption (P6 design §P7, R9.3). Acks on `POST /api/watch/acks` (`On::Cli`); HTTP/1.1 streaming response cannot carry client data back on the same request.
- **DW7 Mailboxes, not handles.** Probe (a): 99.9 % of mail goes to `run:<id>` or `dispatch:<id>`. Watcher mailboxes = current handle, `run:<id>` for every run whose `coordinator_handle` is that handle, `dispatch:<id>` for every active worker whose `terminal_handle` is that handle, recomputed on each `RUNS|WORKERS|TERMINALS` change.
- **DW8 No extra Orca polling for watches.** CLI streams do not set `Reader::set_watched`. Mail latency = T0 band: <= 10 s unwatched, 2-5 s while a UI tab is open (P4 R6.4). Orca-side cost added: 0 calls. Rejected: `watched = true` per mail watcher (2.5x Orca reads while any agent watches; probe f shows 10 s holds the burst).
- **DW9 CLI single thread, blocking read, no timer.** Idle = blocked in `read` on the stream socket. Daemon keepalive on CLI streams every 60 s (UI keeps 15 s); CLI read timeout 180 s = outage. One wake per minute, no allocation.
- **DW10 Per-process CLI dedupe ring.** Last 4096 written identities and mail ids; a repeat after a reconnect with lost acks is dropped (R5.6). Only a killed process repeats (Q2).
- **DW11 Replay in slices, stream registered first (gate C2).** One core-lock hold stays <= 5 ms at 300 items: `arm_begin` (resolve, candidates, register `Live` in `Replaying`) <= 1 ms; each `arm_slice` loads whole items until 4 ms have passed (an item is never split; P5 item read 0.34 ms per 201-event item, so about 10 items per slice; one item alone stays under 5 ms up to about 2 500 events); `arm_finish` <= 1 ms. Each step is its own `spawn_blocking` task, so commands queued on the lock run between slices. Boundary: see "Replay". Rejected: one hold for the whole replay (about 100 ms at 300 items, RW3); loading items outside the lock (P5 `Core` reads items only under the lock; a concurrent save could be read half-written).

## Components and Interfaces

| File | Change |
|---|---|
| `pernix-model/src/wire.rs` | `EventIdent { item: ItemId, key: IdemKey, group: u16 }` (Copy, 44 B); `EventView.thread: Option<ThreadId>` (additive, skipped when none); `WatchLine`, `MailView`, `WatchState`, `WatchAck`, `WatchHello` (below); all `ts` exported |
| `pernix-orca/src/{snapshot,schema}.rs` | `Message.subject: Option<Box<str>>`, `Message.read: Option<bool>`; `MESSAGE` gains `opt("subject", Ty::StrN(PATH), 6)`, `opt("read", Ty::Num, 7)` (`read` = num != 0); test `inbox_drops_and_ignored_fields` drops `read` from the ignored set; fixtures already carry both fields |
| `pernix-engine/src/events.rs` | `Meta { id: EventIdent, actor: ActorKey, thread: Option<ThreadId>, audience: Audience, at: Millis }` built in `append` (Copy, no alloc); `append` returns `(pos, Meta, Bytes)` for the hook; `view` fills `thread` |
| `pernix-engine/src/board.rs` | `matches(&Index, &Entry, &BoardQuery) -> bool` extracted from `Core::board` |
| `pernix-engine/src/watch.rs` (new) | `Watch` registry: keys, subs, delivered, pending mail, live streams; `resolve`, `arm_begin`/`arm_slice`/`arm_finish`, `auto`, `dispatch`, `mail`, `ack`, `compact`; pure `matches(&Key, &Meta, &Entry) -> bool` |
| `pernix-engine/src/journal.rs` (new) | `Journal { file, buf: Vec<u8> }`: `load(path) -> (State, Reset)`, `append(&Op)`, `rewrite(&State)` (temp + rename, 0600) |
| `pernix-engine/src/core.rs` | `Core { watch: Watch, .. }`; `command`/`create`: `watch.auto(&item, before.., actor)` after save, before `publish`; `publish` and merge loop: `watch.dispatch(&item, &meta, frame)`; `watch_arm`, `watch_ack`, `watch_orca` methods |
| `pernix-engine/src/orca.rs` | `Shared.orca_changed: Notify`; `step` notifies when `changed` hits `TERMINALS\|INBOX\|RUNS\|WORKERS` |
| `pernix-api/src/routes.rs` | `GET /api/events` `On::Both`; CLI branch -> `watch::arm`; `POST /api/watch/acks` `On::Cli`; `ROUTES` rows updated |
| `pernix-api/src/watch.rs` (new) | query parse (`WatchArgs`), stream body (reuses `sse::Stream`, keepalive 60 s), ack handler, Orca-change task |
| `pernix-api/src/sse.rs` | keepalive interval as argument (UI 15 s unchanged) |
| `pernix-cli/src/watch.rs` (new) | arm, reconnect loop, frame reader, ack, dedupe ring, exit |
| `pernix-cli/src/line.rs` (new) | event/mail/state line formatter (human and `--json`) |
| `pernix-cli/src/http.rs` | `parse_head` accepts `Transfer-Encoding: chunked` (`Head.len: Option<u64>`, callers unchanged for length bodies); `Chunked<R: Read>` reader |
| `pernix-cli/src/sig.rs` (new) | SIGTERM/SIGINT/SIGHUP flag via `libc::sigaction` without `SA_RESTART`; Windows `SetConsoleCtrlHandler`; `#![allow(unsafe_code)]` with reason |
| `pernix-cli/src/spawn.rs` | `Prog::Agy` (`agy`, `PATH` only, 10 s kill deadline) |
| `pernix-cli/src/{cli,forms,exit}.rs` | `watch` subcommand; `FORMS` rows `watch`/`stream` -> `GET /api/events`, `watch`/`ack` -> `POST /api/watch/acks`; `Local::Replaced` = 6 |
| `pernix-cli/src/bin/fake-tool.rs` | persona `agy` (`agentapi send-message <cid> <line>`) |
| `pernix-cli/tests/parity.rs` | `UI_ONLY` = `[POST /api/session]` |

### `Watch` interface (engine)

```rust
pub struct KeyRef<'a> { pub actor: &'a Actor, pub pane: Option<&'a str>, pub pty: Option<&'a str>, pub wt: Option<&'a str> } // from Who + TermIndex::row
pub struct WatchArgs { items: Vec<ItemId>, threads: Vec<(ItemId, ThreadId)>, board: BoardArg, mail: Option<MailTypes> }
pub enum BoardArg { Keep, Clear, Set(BoardQuery) }
impl Watch {
    pub fn load(path: &Path, now: Millis) -> Watch;                         // journal load + compaction
    pub fn arm_begin(&mut self, k: KeyRef, a: WatchArgs, ctx: &ArmCtx, tx: mpsc::Sender<Bytes>) -> Armed; // ArmCtx = index, terms, now
    pub fn arm_slice(&mut self, sid: u64, ctx: &ArmCtx, load: &mut dyn FnMut(ItemId) -> Option<Item>, budget: Duration) -> bool; // true = candidates left
    pub fn arm_finish(&mut self, sid: u64, boot: u64) -> Vec<Bytes>;     // sorted replay, held live frames, pending mail; Live -> Streaming
    pub fn auto(&mut self, item: &Item, from: usize, actor: &Actor, now: Millis);
    pub fn dispatch(&mut self, item: &Item, entry: &Entry, meta: &Meta, frame: &Bytes);
    pub fn mail(&mut self, snap: &Snapshot);                                // rows, runs, workers, terms
    pub fn ack(&mut self, a: &WatchAck<'_>) -> Result<(), CoreError>;       // unknown sid -> not-found
}
pub struct Armed { pub sid: u64, pub first: Vec<Bytes> /* hello, state lines (reset, resumed, gap) */ }
```

## Data Models

### Engine state

```rust
struct Key {
    pane: Option<Box<str>>, pty: Option<Box<str>>, handles: Vec<Handle>, human: bool,
    wt: Option<Box<str>>,                           // worktree id of the verified row (gate C6)
    orphan_of: Option<u32>, orphaned: bool,         // successor link reported once; predecessor never reported twice
    items: HashMap<ItemId, Millis>,                 // item subscriptions -> start
    threads: Vec<(ItemId, ThreadId, Millis)>,
    board: Option<(BoardQuery, Millis)>,
    delivered: HashMap<ItemId, Delivered>,          // any match path
    mail: Option<MailTypes>,                        // durable: collect pending while no stream
    mail_done: HashSet<Box<str>>,                   // delivered message ids
    pending: Vec<MailView<'static>>,                // owned rows not yet delivered
    gap: bool, reset: bool, used: Millis,
}
enum Delivered { Ids(Vec<(IdemKey, u16)>), Complete }
struct Live { key: u32, sid: u64, tx: mpsc::Sender<Bytes>, mail: bool, sent: VecDeque<EventIdent> /* cap 256, prealloc */, mode: Mode }
enum Mode {
    Replaying { todo: VecDeque<ItemId>,                          // candidates not yet loaded
                got: Vec<(Millis, ItemId, u32, EventIdent, Bytes)>, // collected replay (at, item, file ix)
                held: Vec<(EventIdent, Bytes)> },                // live frames for items already loaded
    Streaming,
}
```

### Journal lines (`<data>/watch.jsonl`, one op per line, `w` = key number in this file)

```
{"op":"key","w":3,"pane":"<tabId:leafId>","pty":"<id>","h":"term_…","wt":"<worktree id>","human":false,"at":…}
{"op":"succ","w":7,"prev":3}                           (key 7 resumed after orphaned key 3, gate C6)
{"op":"succ","w":3,"prev":3}                           (self-link: kept orphaned predecessor 3 with no kept successor, as shipped)
{"op":"handle","w":3,"h":"term_…","at":…}           (handle joins the key: owner interval start)
{"op":"hclose","w":3,"h":"term_…","at":…}           (handle seen on another terminal: owner interval end)
{"op":"item","w":3,"item":"it_…","at":…}            {"op":"thread","w":3,"item":"it_…","th":"th_…","at":…}
{"op":"board","w":3,"project":"…"|null,"repo":"…"|null,"at":…}   {"op":"board","w":3,"clear":true}
{"op":"mail","w":3,"types":["worker_done",…]|null}    {"op":"pend","w":3,"m":<MailView>,"at":…}
{"op":"ack","w":3,"item":"it_…","k":"…","g":0}        {"op":"mack","w":3,"id":"msg_…","at":…}
{"op":"hit","w":3,"item":"it_…","k":"…","g":0}        (board match at dispatch, live or offline key; cleared by the ack)
{"op":"fresh","w":3,"item":"it_…","k":"…","g":0}      (merge brought (k, g) into a Complete item: only it is deliverable)
{"op":"open","w":3,"item":"it_…"}                     (read for older journals only; `fresh` replaced it)
{"op":"done","w":3,"item":"it_…"}                      {"op":"used","w":3,"at":…,"live":true|false}
```

Field sets of these ops are as shipped in `crates/pernix-engine/src/journal.rs` (`Op`, `write_op`); a missing `at` on an older `handle` line reads as 0.

Load: fold in order; a line that fails to parse is ignored only when it is the last line (torn write); elsewhere the readable prefix is kept, the tail from the bad line moves to `watch.jsonl.bad-<ms>` and every key is marked `reset` (R5.9). A well-formed line with an unknown `op` (a newer daemon) is skipped, not damage, and is dropped at the next rewrite. Compaction (start, and after an ack when size > 8 MiB): drop keys with `used` older than 30 days (`used` is written on every arm, never by auto-watch; a key never armed counts from its `key` op time; orphaned keys follow the same rule), drop `delivered`/`done` of items absent from the index, drop `mail_done` older than 7 days (ids carry no time: kept with the `mack` time), write the fold as minimal ops to `watch.jsonl.tmp`, fsync, rename. Compaction runs under the core lock, so no ack is appended between fold and rename.

Crash safety (gate C3):
- Ack order: the ack handler writes the whole batch as one `write` of complete lines, then answers 204. The CLI drops an identity from its pending acks only on 204 and resends the rest; `ack` is idempotent (set insert). A torn last line = a write the daemon died in = no 204 = resent: no lost delivery; the CLI dedupe ring (DW10) suppresses the replayed line in the same process: no duplicate.
- Compaction steps and recovery on load: (1) `watch.jsonl.tmp` written, (2) fsynced, not renamed, (3) renamed. Load always reads `watch.jsonl` and deletes a leftover `watch.jsonl.tmp` first. Crash after 1 or 2: old journal intact, tmp discarded, state equal. Crash after 3: compacted journal = same fold by construction. Every step loads to the same delivered sets and pending mail.

Bound (R5.10): live items x events per item per key plus terminal markers; 50 live items x 50 events x 40 B ~ 100 KB per board watcher.

### Wire (`pernix-model::wire`, TS exported)

```rust
pub struct EventIdent { pub item: ItemId, pub key: IdemKey, pub group: u16 }
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum WatchLine<'a> { Event { event: EventView<'a> }, Mail { mail: MailView<'a> }, State { state: WatchState<'a> } } // type for decoders and TS; the CLI splices the frame's EventView bytes verbatim, no re-encode
pub struct MailView<'a> { pub id: &'a str, pub kind: &'a str, pub from: Option<&'a str>, pub to: &'a str, pub subject: &'a str, pub sequence: i64 }
pub enum WatchState<'a> { DaemonUnavailable { reason: &'a str }, DaemonOk, Replaced, StateReset, MailGap, ProtocolMismatch { daemon: u32, cli: u32 }, NotVerified { reason: &'a str }, Exit { signal: &'a str },
    Resumed { since: Millis, items: u32, threads: u32, board: bool, sample: Cow<'a, [ItemId]> } } // gate C6; sample <= 5 item ids
pub struct WatchHello { pub watch: u64 }                              // hex on the wire
pub struct WatchAck<'a> { pub watch: u64, pub events: Cow<'a, [EventIdent]>, pub mail: Cow<'a, [&'a str]> }
```

Regenerated `web/src/api/`: `EventIdent.ts`, `WatchLine.ts`, `MailView.ts`, `WatchState.ts`, `WatchHello.ts`, `WatchAck.ts`, `EventView.ts` (field `thread`), `index.ts`. Additive. Board-ui (W2) owns `web/`: this spec changes only these generated files, only through `cargo xtask gen-ts`, never by hand, and nothing else under `web/` (gate C5). Whichever PR merges second reruns `cargo xtask gen-ts`; the PR body lists the regenerated files.

### Arm query (`GET /api/events` on the CLI listener)

`item=<id>` (repeat), `thread=<id>:<th>` (repeat), `board=set|clear` with optional `project=`, `repo=` (absent = keep), `mail=1` with optional `types=<csv>` (`[a-z_]{1,32}`, `heartbeat` refused), `json` is CLI-local. Bad value -> `bad-request` 400 with the field (P6 exit 15). Response: `200 text/event-stream`, chunked. Frames:

```
event: hello\ndata: {"watch":"<16 hex>"}\n\n
id: <boot hex>-<pos>\nevent: ev\ndata: <EventView>\n\n        (shared live frame; replay frames same shape, pos 0)
event: mail\ndata: <MailView>\n\n
event: state\ndata: <WatchState>\n\n
:\n\n                                                          (keepalive, 60 s)
```

`POST /api/watch/acks` body `WatchAck` (JSON cap 1 MiB, P5) -> 204. Unknown `watch` -> `not-found` (id `watch`). Acks of a replaced stream's sid still count (same key).

## Line format (stable; `pernix watch --help` prints this table)

```
<item> <kind> <key>/<group> by=<actor> [th=<thread> ]<summary>[ | read: <command>]
mail <type> <message_id> from=<handle> <subject>
pernix: <state text>
```

- `<item>` `it_<10 hex>`; `<kind>` P5 kind name; `<key>/<group>` event identity (`[A-Za-z0-9_-]{1,36}` / decimal). Identity on every event line: a line repeated after a kill between write and ack (Q2) carries the same `<item> <key>/<group>`; drop repeats on it.
- `<actor>`: `human`, `system`, or the agent handle (`foreman` agents: handle + `*`).
- `th=` for `thread-open`, `thread-post`, `thread-state`. `<summary>` P5 summary (<= 200 chars, CR/LF/TAB -> space). `changes-requested` ends with ` | read: pernix item notes <item> <file>` (R6.2).
- `mail` line = inbox-watch.sh format; `<subject>` CR/LF/TAB -> space, cut at 200 chars; `from=` empty when unknown.
- State texts: `daemon unavailable: <reason>`, `daemon ok`, `replaced by another watch`, `watch state was reset; earlier events may repeat or be missing`, `mail may be missed; run orca orchestration check`, `protocol mismatch: daemon <n>, cli <m>`, `not verified: <reason>`, `stopped by <signal>`, and (gate C6) `resumed under a new watcher key; the previous key for this worktree (last used <since, ISO 8601 UTC>) watched <n> items, <t> threads[, a board query]; changes after <since> were not replayed: check them with pernix item show <id> (<id> ...[ +<k> more])`.
- `--json`: each line one `WatchLine` document; `event` is the frame's `EventView` JSON byte for byte (`id` = identity; `pos`/`boot` are UI resume positions, never a watch cursor).
- Changing any of this is a `protocol` change (R6.7). Golden tests pin each form.

Example:

```
it_3f9a01c2d4 thread-post k_7a2f/0 by=term_1b2c th=th_02 Can we split the cursor work?
it_3f9a01c2d4 changes-requested k_9d1e/0 by=human 2 notes on design.md | read: pernix item notes it_3f9a01c2d4 design.md
mail worker_done msg_0a1b2c3d4e5f from=term_8ca9 requirements drafted
pernix: daemon unavailable: connection refused
```

## Algorithms

### Watcher key (R2)

`KeyRef` from `Who`: `Human` -> the single human key. Agent -> `TermIndex::row(handle)` gives pane key, pty id (verified this request, P5 R4.2). Resolve: key with equal pane key; else equal pty id; else key whose handle set holds the handle and whose stored pane/pty are absent or equal to the row's. Match -> add handle if new (`handle` op), update pane/pty. No match -> new key (`key` op). After a reset, new keys carry `reset` -> first arm sends the `StateReset` state frame once. One live stream per key: an arm on a key with a live stream sends `Replaced` to the old stream and drops its sender; that CLI prints the state line and exits 6 (R2.4).

Orphaned key after a host restart (gate C6, RW1). The daemon can know only at the first arm of an agent key (no earlier `used` op) whose verified row has worktree id `W`, when a predecessor exists: a key `P` with `P.wt == W`, not human, not `orphaned`, no live stream, at least one subscription, and gone from Orca (none of `P.handles` has a row in the current `TermIndex`, and `P.pane`/`P.pty` match no current row). Several -> the one with the latest `used`. Then: `succ` op, `P.orphaned = true`, and the arm's first frames carry `Resumed { since: P.used, items, threads, board, sample }` (sample = up to 5 of `P`'s item ids). Reported once per predecessor. Subscriptions are not moved: the worktree may now host another agent (a reused worktree, a new dispatch), and moving them would replay another agent's history; the agent re-adds what it needs with `--item`/`--thread`. Not knowable: restart into another worktree, or the old terminal still listed (another live pane in the same worktree): no line. Cleanup: `P` stops collecting mail (no current handle, so no mailbox) and gets no new subscriptions; it is dropped with its delivered sets by the 30-day `used` retention at compaction like any unused key (Data Models).

### Auto-watch (R3, Q1)

Run by `watch.auto` after a successful save, before `publish` (so the same events dispatch to new subscribers). Start = command `now`.

| Trigger (history ops of this command) | Subscribed | Key |
|---|---|---|
| any op by a verified agent actor (create, every `CommandKind`, attachment) | actor | `resolve` by handle through current `TermIndex` |
| `Assignee { to: Agent }`, `AssignmentStarted` | new assignee | same, by assignee handle; new handle-only key if no row |
| `ThreadOpened`, `Post`, `ChangesRequested` (Q1 b) | current assignee (agent); reviewer of the open review round (last round, `verdict == None`, `reviewer` agent); QA agents while status is QA (`case_author`, `case_review` actor, last run `by`) | same |
| Human, System actors | nobody (R3.7) | — |

Rejected commands add nothing (R3.9): `auto` runs only on the success path.

### Match (pure, `watch::matches`)

Event `m` on item `e` matches key `K` iff all hold:
1. `m.audience == All` (draft notes never, R4.4);
2. actor not self: `Agent(h)` with `h ∈ K.handles` -> no; `Human` with `K.human` -> no (R4.1, R4.2);
3. some subscription covers it with `start <= m.at`: `K.items[e.id]`; or a `K.threads` entry with equal item and `m.thread`; or `K.board` with `board::matches(index, e, q)` at event time (R3.5);
4. `m.id ∉ K.delivered[e.id]` (and not `Complete`).

Live dispatch adds 5: `m.id ∉ live.sent` (two clones of one repo publish one identity twice, R5.4); push to `sent` on send.

### Replay (R5.1, R5.5)

Three steps, each its own core-lock hold (DW11, gate C2):

1. `arm_begin` (<= 1 ms): resolve key, apply args, journal; candidates = `K.items` ∪ thread items ∪ (board -> index entries matching) minus `Complete`, sorted by item id into `todo`; register `Live { mode: Replaying }`; return hello and state frames.
2. `arm_slice` (repeat until `todo` is empty; stops after the item that crosses 4 ms): pop an item, `Core::load` from disk (store), walk history, push `(at, item, file ix, ident, frame)` to `got` for matches (`view(.., pos 0, boot)`); an item that is terminal with nothing collected and nothing filtered as undelivered -> `done` op.
3. `arm_finish` (<= 1 ms): drop `got` entries whose identity is now delivered (an ack that landed between slices, e.g. from the replaced stream); sort `got` by `(at, item, ix)` (P5 R3.3 order per item); emit `got`, then `held` in publish order, then pending mail (oldest first), then `MailGap` if `K.gap`; set `Streaming`.

Boundary (no gap, no duplicate): every save happens under the lock before its `publish`, so for each candidate item exactly one of two holds. (a) The item is still in `todo` when an event is published: dispatch skips it for this stream; the later slice loads it from disk with that event. (b) The item was already loaded (or is not a candidate: created later, newly matched, or auto-watched during replay): dispatch appends the frame to `held`, never to the channel, and the loaded snapshot cannot contain it. Events published before `arm_begin` are on disk and loaded by their slice. `dispatch` for a `Replaying` stream also checks `matches` and `sent` as in Streaming. Stream stall rule applies after `arm_finish`; `held` is bounded by the events published during the replay (about 100 ms).

Cost: one item load per live candidate (P5 measured 0.34 ms per 201-event item): 300-item board ~ 100 ms of total work per arm, in slices of <= 5 ms; commands wait at most one slice.

### Mail (R7)

`watch_orca(&Published)` on every `orca_changed`:
1. Mailboxes per mail-enabled key with a current handle `h`: `{h}` ∪ `{"run:"+r.id | r.coordinator_handle == h}` ∪ `{"dispatch:"+w.dispatch_id | w.terminal_handle == h}` (DW7).
2. If `INBOX` changed: new rows = `sequence > last_newest` (daemon-local, not persisted). Gap: `last_newest` known, `rows.len() == 10`, every row newer -> `gap` on every mail key (state frame now if live, else on next arm) (R7.6).
3. Each new row with `to` in a key's mailboxes, `type != heartbeat`, type in the key's filter, id ∉ `mail_done`, id ∉ `pending` -> `pend` op; frame to the live stream if it armed with `mail=1`.
4. First arm of a key with `mail=1` (no `mail_done`, no `pending` yet): rows in the current window addressed to its mailboxes with `read == Some(false)` become pending (R7.5; probe c: `read` = not taken).
5. Ack (`mack`) removes from `pending`, adds to `mail_done`.

Latency: next T0 read after Orca stores the row: <= 10 s unwatched, <= 5 s watched (DW8). Orca calls added: 0. Daemon work: one lock and an `O(rows x mail keys)` match per inbox change; nothing on unchanged ticks.

### CLI loop (`pernix watch`)

1. Parse args; `--mail` without a full `ORCA_*` claim -> exit 2 (R7.7); `--agy` checks `ANTIGRAVITY_CONVERSATION_ID` `[A-Za-z0-9_-]{1,128}` -> else exit 2 (R8.1). Install signal flag.
2. Connect, `/healthz` (P6 DC3): mismatch -> state line, exit 4 (R10.2). Unreachable -> `daemon unavailable` line once, backoff 2, 4, ... 60 s (R10.1).
3. Send pending acks from a previous connection (R5.6), then arm (`GET /api/events?...`, claim headers as P6). Non-200 -> P6 error table; `not-verified` prints the state line, exit 13.
4. Read frames (chunked decoder, reused buffer growing to the largest frame). Burst (R6.5): after the first frame, keep reading with a 50 ms read timeout until it expires (no timer while idle); then: drop identities in the dedupe ring, format lines into one reused `Vec`, one `write` + flush to stdout; with `--agy` one `send-message` per line (R8.2). Then one `POST /api/watch/acks` with the burst's identities on a second keep-alive connection; on failure keep them pending.
5. EOF or read timeout (180 s) -> `daemon unavailable: stream closed` (first time per outage) and step 2. `Replaced` frame -> line, exit 6.
6. Signal flag (checked after each `read`/`write`, `read` returns `EINTR` without `SA_RESTART`): finish the current write, send pending acks with a 2 s deadline, print `stopped by <signal>`, exit 128 + signo (Windows ctrl event: 130) (R10.3).
7. `EPIPE` on stdout -> exit 1 without acking the unwritten burst (R10.4).

`--agy`: `agy agentapi send-message <cid> <line>`, `agy` from `PATH` only (DC7), kill after 10 s; failure -> stderr line, retry after 1 s and 2 s, then give up and ack (orca-inbox-tail behaviour, R8.3). `--json` sends the JSON line (R8.4).

#### CLI usage

```
pernix watch [--item <id>]... [--thread <id>:<thread>]...
             [--board [--project <key>] [--repo <key>] | --no-board]
             [--mail [--mail-types <csv>]] [--json] [--agy]
```

P6 global flags apply unchanged (`--data-dir`; `--timeout` bounds connect, `/healthz` and each ack request, never the stream). All flags below are checked before connecting (R10.5); every listed error is exit 2 with one stderr line naming the flag.

| Flag | Value grammar | Repeat | Query parameter | Usage errors (exit 2) |
|---|---|---|---|---|
| `--item <id>` | P2 `ItemId`: `it_` + 10 lowercase hex | yes; `--item` + `--thread` <= 64 per arm | `item=<id>` per flag | bad id; over 64 |
| `--thread <id>:<thread>` | P2 `ItemId`, `:`, P2 `ThreadId` | yes; shares the 64 cap | `thread=<id>:<thread>` per flag | missing `:`; bad item or thread id; over 64 |
| `--board` | none | once | `board=set` | given twice; with `--no-board` |
| `--project <key>` | P2 `ProjectKey` | once | `project=<key>` | without `--board`; bad key; given twice |
| `--repo <key>` | P2 `RepoKey` (Orca repo id) | once | `repo=<key>` | without `--board`; bad key; given twice |
| `--no-board` | none | once | `board=clear` | given twice; with `--board`, `--project` or `--repo` |
| (no board flag) | — | — | no `board` param: stored board query kept (R3.6) | — |
| `--mail` | none | once | `mail=1` | given twice; caller has no full claim (`ORCA_TERMINAL_HANDLE`, `ORCA_PANE_KEY`, `ORCA_WORKTREE_ID`), since the human key has no mailbox (R7.7) |
| `--mail-types <csv>` | comma list of `[a-z_]{1,32}`, non-empty, no duplicates; default (flag absent) = every type except `heartbeat` | once | `types=<csv>` (absent = default) | without `--mail`; empty item; bad name; duplicate; `heartbeat` (R7.3) |
| `--json` | none | once | none (CLI-local) | given twice |
| `--agy` | none; reads `ANTIGRAVITY_CONVERSATION_ID` | once | none (CLI-local) | given twice; env unset or not `[A-Za-z0-9_-]{1,128}` (R8.1) |
| any other flag or positional argument | — | — | — | clap usage error |

`--board` with neither `--project` nor `--repo` = whole board. `--mail` sets the stored type filter (`--mail-types` value or the default); without `--mail` this arm prints no mail lines and the stored filter stays for pending collection (Data Models `Key.mail`). Daemon-side validation of the same query (`bad-request`, exit 15) stays as the backstop for other clients.

`pernix watch --help` prints this synopsis, this table and the "Line format" table, plus this mail note (gate C4, DW8): "Mail lines appear up to 10 s after Orca stores the message (up to 5 s while the board UI is open). Watching adds no Orca calls."

### Exit codes (`pernix watch`)

| Code | When |
|---|---|
| 1 | internal, stdout closed |
| 2 | usage (incl. `--mail` without claim, bad `--agy` env) |
| 4 | protocol mismatch |
| 6 | replaced by another watch of the same key (new `Local::Replaced`) |
| 12, 13, 15 | P6 table: auth, not-verified, bad-request |
| 128 + signo | SIGTERM 143, SIGINT 130, SIGHUP 129; Windows ctrl 130 |

Daemon unreachable never exits (R10.1).

## Performance and allocations (K18, R11)

Counted as in P5/P6 `alloc.rs`: heap allocations by our code on the measured thread; hyper/axum per-request overhead measured and printed, not asserted.

| Path | Budget | Why each allocation |
|---|---|---|
| Daemon, event append | P5 row unchanged (2) | `Meta` is Copy, built from the item; frame shared |
| Daemon, dispatch per event to N live streams | 0 per stream; total independent of N (N = 1, 8, 32) | `matches` reads borrowed state; `Bytes` clone = refcount; `try_send` into a channel preallocated to 64 frames; `sent` ring preallocated |
| Daemon, auto-watch per command | <= 1 amortized | `items` map insert growth; journal line formatted into the reused `Journal.buf` |
| Daemon, ack request handler | <= 2 + 1 per 16 identities | body `Vec`; `WatchAck` slice decode (`Cow::Owned` once); delivered `Vec` growth amortized; journal writes from `buf` |
| Daemon, mail per inbox change | 1 per new matching row | owned `MailView` in `pending` (row leaves the 10-row window); frame `Vec` |
| Daemon, idle second per watcher | 0 | task parked on `mpsc::recv` + keepalive `sleep` reset (no alloc); keepalive frame `Bytes::from_static` |
| CLI per delivered event | 0 (no JSON escapes in strings), + 1 per escaped string field | frame read into the reused buffer; borrowed decode (`EventIdent`, kind, actor, summary as `Cow`); line into reused `Vec`; dedupe ring and pending acks preallocated; ack request written from a reused buffer, response head on the stack |
| CLI per mail line | <= 1 | message id into the dedupe ring (`Box<str>`) |
| CLI idle second | 0 | blocked `read`; one keepalive parse per 60 s, no alloc |
| CLI `--agy` per line | measured, not asserted | process spawn (`Command`, argv, env) dominates |
| Daemon, arm core-lock hold (gate C2) | <= 5 ms per hold at 300 items (`arm_begin`, `arm_finish` <= 1 ms; each `arm_slice` stops after the item crossing 4 ms) | time, not allocations: slices bound the stall a command sees; allocations per replayed event = 1 frame + 1 `got` slot (amortized), not on the live path |

Targets per idle watcher (R11.4, architecture §6): CPU < 0.01 % of a core over 60 s (< 6 ms CPU), CLI RSS < 5 MB. Expected: 1 wake per 60 s; P6 measured CLI start RSS well under 5 MB.

Tests:
- `pernix-cli/tests/alloc.rs`: in-process daemon, `watch::run` on a thread with a counting allocator; 64 events (no escapes) -> 0 per event after the first burst; 64 events with escaped summaries -> <= 1 per event; 60 s simulated idle with paused-time keepalives -> 0.
- `pernix-api` `tests/watch_alloc.rs`: dispatch of 64 events to N = 1, 8, 32 armed streams -> equal totals; idle streams over a paused-time minute -> 0; ack handler counts.
- `pernix-cli/tests/perf.rs` (release asserts, debug 10x): spawn `pernix watch` against an in-process daemon, settle 5 s, sample child CPU time and resident size at 0 and 60 s (macOS `libc::proc_pid_rusage`, Linux `/proc/<pid>/stat` + `status` `VmHWM`; Windows not run, cross-clippy only): CPU delta < 6 ms, RSS < 5 MB; prints event-to-stdout latency (median of 100) and replay time for a 300-item board.
- `pernix-api/tests/perf.rs` arm lock (gate C2; release asserts, debug 10x): 300-item store fixture (P3 generator), a board watcher arms while a second thread runs `item show` in a loop; `Watch` test counter `max_hold` (an `Instant` around each `arm_*` step, test feature only) <= 5 ms, and `item show` p99 latency during the arm <= 5 ms + its idle p99; prints slice count and total replay time.
- Release figures measured on this host at implementation and recorded here as a record-only amendment (R11.2).

### Measured figures (record-only)

Host: Apple M1 Pro, 10 cores, 16 GiB, macOS (Darwin 27.2.0 arm64). Commit `b3529c9` (spec branch head, watch task 5 merged). Release profile: `cargo test --release -p pernix-cli --test alloc --test perf -- --nocapture` and `cargo test --release -p pernix-daemon --test watch_alloc --test watch_perf --test alloc --test perf -- --nocapture`, both exit 0. The daemon watch alloc and perf tests live in `crates/pernix-daemon/tests/watch_alloc.rs` and `crates/pernix-daemon/tests/watch_perf.rs` (not `pernix-api/tests`).

| Path | Budget | Measured |
|---|---|---|
| Daemon, event append | 2 | 2.00 per event (128 allocs over 64 events), 983 ns mean |
| Daemon, dispatch per event to N live streams | equal totals for N = 1, 8, 32 | 6809 allocs, 1618 reallocs for 16 commands (edit + dispatch) at N = 1, 8 and 32 |
| Daemon, auto-watch per command | <= 1 amortized | not measured separately by the K18 tests (inside the dispatch totals) |
| Daemon, ack request handler | <= 2 + 1 per 16 identities | 16 ids: 2 (bound 3); 32 ids: 2 (bound 4); 64 ids: 2 (bound 6) |
| Daemon, mail per inbox change | 1 per new matching row | not measured separately by the K18 tests |
| Daemon, idle per watcher | 0 | 0 allocs, 8 streams x 10 paused minutes |
| CLI per delivered event | 0, + 1 per escaped string field | 64 events without escapes: 0 allocs (1 realloc); 64 events with an escaped summary: 64 allocs; every event kind frame: 0 |
| CLI per mail line | <= 1 | 8 lines: 8 allocs |
| CLI idle | 0 | 62 s incl. one keepalive: 0 allocs |
| Daemon, arm core-lock hold (gate C2) | <= 5 ms per hold at 300 items | arm `max_hold` 4.61 ms; 8 slices, 500 replay frames, 35.2 ms total; `item show` p99 idle 3.82 ms, during arm 3.70 ms (ceiling 8.82 ms) |
| Idle watcher CPU (R11.4) | < 6 ms over 60 s | 0.129 ms |
| Idle watcher CLI RSS (R11.4) | < 5 MB | 1 556 480 B |

Printed, not asserted: event to stdout median 88.0 ms of 100 (command round trip included); 300-item board replay (CLI spawn + arm + 300 created lines) 97.6 ms, 106.5 ms and 89.9 ms over repeat release runs; one run measured 1.21 s under host load and is excluded as an outlier.

Design-only budgets: the "auto-watch per command" and "mail per inbox change" rows have no dedicated test (not in R11.1), accepted record-only.

### As shipped (record-only, no requirement changed)

- DW7: `dispatch:<id>` mailboxes cover every listed worker whose `terminal_handle` is the handle, not only active ones. Effect: an earlier dispatch's mail can reach the agent now in that reused terminal.
- Journal: `{"op":"succ","w":3,"prev":3}` self-link records a kept orphaned predecessor with no kept successor (Journal lines block).
- Engine interface: `Core::watch_arm_begin(k, &WatchArgs, snap, terms, tx)` takes the request's published Orca snapshot and terms; `watch_arm_slice(sid, watch::SLICE)`; `watch_arm_finish(sid)`; `ArmCtx` carries `boot`; `watch_orca(snap, terms)`; `Watch::ack(&WatchAck, now, keep)` with a keep fn for items in the index; `CoreError::NoWatch` -> `not-found` with id `watch`.
- Test locations: two clones of one repo and the Q1 reviewer/QA targets are covered by engine tests (`identity_once_across_clones`, `merge_arrived_events_delivered`, `auto_watch_q1_targets`), not by the binary e2e.
- Windows: no pipe read timeout; each read is one burst; outage = EOF only.
- CLI idle timeout 180 s is a const (`IDLE` in `crates/pernix-cli/src/watch.rs`) and has no test.

## Review round 1 (record-only)

Shipped contract after review round 1. No requirement, budget or approved behaviour changed.

Foreman rulings:
- **F2 O1.** Compaction drops records of items absent from the index only while every repo slot is open.
- **F6 O1.** Board matches are journaled as hit ops at dispatch time, for live and offline keys, and cleared by the ack. Replay = undelivered hits. A join replays from join time. Hits of a key with no stream for 30 d are dropped at compaction.
- **F13 O1.** Handles carry an owner interval. A handle seen on another pane or pty is closed for the old key. Mail addressing and self-exclusion use the handles open at the time. DW3 wording note: a key's handles grow, each with `since`/`until`.

Fixes:
- **F14.** Stream ids are 64 random bits from the OS. `Core::watch_ack(k: KeyRef, a, now)` accepts acks only from the stream's own key. Another key's sid -> `NoWatch` (404 `not-found`, id `watch`).
- **F3 ack claim fallback.** `POST /api/watch/acks` checks the CLI token, then runs `verify_claim` once, with no read-now wait. If that fails, the route looks up the one row whose pane key (or recorded pane key) equals the claim's pane. When that row's handle differs from the claim's handle, the claim is verified again with that handle. Rules a/b, tab-open and worktree equality all still apply. Only handle equality is dropped. The `KeyRef` comes from the verified row, as in arm. The engine accepts only the stream's own key. Another key's sid gets `NoWatch` (404). A claim-less caller takes the human peer path. P5 has no peer/process checks on claimed requests (`verify_claim` compares headers to rows only). Test (2) therefore covers a wrong worktree and an unknown pane.
- **F1.** A damaged journal keeps the readable prefix, moves the bad tail to `watch.jsonl.bad-<ms>` and marks keys reset. `system status` shows `DaemonInfo.watchJournal {at, bytes}`.
- **R5.7 bound.** At most N = 256 lines per burst before its ack (`pernix_cli::watch::BURST_LINES`). Ack bodies split at 1 MiB. A refused (400/413) batch is dropped once with a stderr line and replays (Q2).
- **F15.** The read suffix quotes the file name for display only: bare, `'...'` with `'\''` for `'`, `$'...'` for control chars. The CLI builds it from item + file.
- **F5.** `MailView`, `WatchState` text, `EventView.summary`, `EventDetail` file/read and `StoreErrorView.path` are `Cow<str>` (borrowed on the daemon path). Actor handle/agent/model and `EventId.key` stay `&str` (their grammars hold no JSON-escaped char).

K18 table additions:

| Path | Budget |
|---|---|
| Daemon, board hit | 1 journal write of 55 B + idempotency key length per matching event per board key (live or offline); 0 allocations per stream (N = 1, 8, 32) |
| Stream channel | `CHANNEL` = 65 (64 frames + 1 reserved `Replaced` slot) |

Regenerated `web/src/api/`: the 8 files of task 1 ("Wire") plus `DaemonInfo.ts` and `JournalDamage.ts`.

## Review round 2 (record-only)

Shipped contract after review round 2. No requirement, budget or approved behaviour changed.

Engine fixes (test):
- **R2-F1.** A terminal replay candidate with held live events is not marked `done` during the replay (`board_start_closed_during_replay_delivered`).
- **R2-F3.** `used` carries `live`; a key whose stream was open when the daemon stopped counts as used at load (`live_key_kept_across_restart`).
- **R2-F4.** Retention that drops undelivered pending mail sets the key's gap flag, so the next arm prints `mail-gap` (`pending_ttl_drop_reports_gap`).
- **R2-F5.** After a failed journal append the next write rewrites the whole fold (`failed_append_rewritten_at_next_write`).
- **R2-F6.** Handles record a join time; ownership is `[since, until)` and self-exclusion counts from the join (`joined_handle_owns_from_join`).
- **R2-F9.** A merge into a `Complete` item journals `fresh` for the new identities only (`merge_into_complete_cost_new_only`).
- **R2-F11.** A failed append is cut back to the last complete line (`failed_append_cut_back`).
- **R2-F13.** Stream ids come from `Config.entropy`; no entropy -> `Core::watch_arm_begin` returns `Err`, the route answers 503 `unavailable` (`arm_without_entropy_unavailable`).
- **R2-F14 (journal).** A well-formed line with an unknown op is skipped (`unknown_op_skipped`).

API and CLI fixes (test):
- **R2-F2.** A stop signal mid `--agy` flush acks only the lines whose send finished (a send given up after its retries counts as finished, R8.3); written but unsent lines stay unacked and replay (`sigterm_mid_agy_flush_acks_only_sent_lines_and_replays_the_rest`, `sigterm_during_agy_flush_exits_143_within_3_s`).
- **R2-F7.** The replay loop stops taking core-lock slices once the client's body is closed and drops its receiver, so the engine drops the stream (`gone_client_stops_replay_slices`).
- **R2-F8.** Every CLI watch frame send (replay and live) has a deadline `pernix_api::sse::STALL` = 30 s. Past it the daemon closes the connection (per-connection `listen::Abort`), the engine drops the `Live` and the next arm replays (R11.5). UI SSE is unchanged (`pump_gives_up_on_a_stalled_reader`, `stalled_watch_reader_is_disconnected_after_the_bound`).
- **R2-F12.** A read suffix for a file name starting with `-` is `pernix item notes <id> -- <file>`; `item notes` accepts `--` (`read_suffix_quotes_file_names`).
- **R2-F14 (CLI).** An event with an unknown kind, actor or detail variant prints as `<item> <kind> <key>/<group> by=<actor variant> <summary>` and is acked (`unknown_actor_and_detail_variants_decode`, `unknown_event_variants_print_generically_and_ack`).

Test location: the R2-F7/F8 stream tests are in `crates/pernix-daemon/tests/watch_stream.rs`.

Known limits:
- The mail gap flag lives in memory only: it is lost if the daemon restarts twice before the key re-arms.
- A key whose stream ended normally since the last rewrite is kept up to one extra 30 d TTL.
- Unknown journal ops are skipped but dropped at the next rewrite.
- R2-F8 covers a reader that stalls while frames flow. A stream that ends normally (e.g. `Replaced`) while its reader is stalled is not closed by the deadline.

## Error Handling

| Scenario | Handling | User impact |
|---|---|---|
| Daemon down at arm / stream drops | backoff 2-60 s, reconnect, replay | one `daemon unavailable`, later `daemon ok` |
| Claim not verified (terminal gone after Orca restart) | P6 error; state line | exit 13; re-arm in the new terminal |
| Second watch on the same key | old stream gets `Replaced` | old exits 6 |
| Stream channel full (stalled CLI, 64 frames) | daemon drops the `Live`; body ends | CLI reconnects; replay from disk |
| Ack lost (daemon restart between write and ack) | CLI keeps pending acks, resends before re-arm | none |
| CLI killed between write and ack | identities replay on next arm (Q2) | repeat line, same identity |
| Journal torn last line (daemon died inside an ack write) | ignored at load; no 204 was sent, so the CLI resends that ack | none: delivery kept, repeat dropped by the CLI dedupe ring |
| Crash during compaction | leftover `watch.jsonl.tmp` deleted at load; `watch.jsonl` (old or renamed) authoritative | none |
| Host restart orphans a key (RW1) | `Resumed` state line on the new key's first arm when the predecessor is knowable | agent told what it may have missed and how to check |
| Journal corrupt mid-file | readable prefix kept; tail moved to `.bad-<ms>`; keys marked reset | `watch state was reset...` once per key |
| Journal write fails (disk full) | ack still answered 204; in-memory state kept; stderr log in daemon; the failed append is cut back and the next write rewrites the whole fold | after a daemon restart lines may repeat |
| Stalled CLI reader (a frame not taken for `sse::STALL` = 30 s) | daemon closes the connection; the engine drops the `Live` | CLI reconnects; replay from disk |
| Inbox burst > 10 rows between reads | `gap` flag | `mail may be missed; run orca orchestration check` |
| Orca down | no mail lines; events unaffected | mail resumes with Orca |
| `agy` missing or failing | stderr, 2 retries, ack | line on stdout still |
| stdout closed | exit 1, burst not acked | lines replay on next arm |

## Testing Strategy

All tests: in-process daemon (P6 `tests/common`), scratch `HOME` and data dir, env without `CLAUDE_CONFIG_DIR`/`ORCA_*`, P4 fake runtime for terminals, runs, workers and inbox rows, `fake-tool` personas on a scratch-only `PATH`, loopback ephemeral ports. Never the live socket, real `orca`, `agy`, `claude`, `opencode`, `gh` (R12.1).

### Unit
- `watch.rs`: `matches` table (self by every handle of the key, human key vs `Human`, `System` delivered, draft audience, start boundary `at == start`, thread vs item vs board, delivered, `Complete`); `resolve` (pane, pty, handle order; handle reuse with different pane -> new key; churn keeps key); orphan predecessor (gate C6): same worktree and old terminal gone -> `Resumed` once with counts and sample; old terminal still listed -> none; other worktree -> none; human key -> none; second new key in the same worktree -> no repeat; predecessor with no subscriptions -> none; `replay` boundary (gate C2): event on an item still in `todo` skipped live and found by its slice; event on a loaded item goes to `held`; item created or auto-watched during replay goes to `held`; ack landing between slices drops the collected frame; each case once, none missing; auto-watch rule table incl. Q1 targets and rejected command; mailbox map; gap rule; mail first-arm `read` filter.
- `journal.rs`: fold of every op incl. `succ`; corrupt middle -> reset; compaction retention (30 d keys incl. orphaned ones, absent items, 7 d mail ids); round trip after compaction equal.
- `journal.rs` crash cases (gate C3), each followed by load and a replay against the same history, asserting equal delivered sets and pending mail, no identity replayed that was acked, no un-acked identity missing: torn last line (an ack batch cut mid-line; the cut ack resent by the CLI harness, applied once); compaction stopped after tmp written, after fsync before rename, after rename (test seam `CrashAt` like P3 `CrashPoint`, returns before the next step); leftover tmp deleted at load.
- `line.rs`: golden lines for every kind, thread, foreman actor, `changes-requested` read suffix, mail with CR/LF/TAB, every state incl. `Resumed` with 0, 5 and 7 sample items (`+2 more`) and with and without a board query; `--json` documents decode to `WatchLine`.
- `http.rs`: chunked decoder (split chunks, extensions, trailer, bad size).
- `schema.rs` (orca): `subject`, `read` parsed; absent -> `None`; `read` flips mark `INBOX` changed.

### Integration (`pernix-cli/tests/watch.rs`, binary + in-process daemon)
- Self-exclusion: own command, subagent with the same handle, human UI change to the human watch.
- Auto-watch: create, one command per kind class, upload + attach, assignment; Q1: post and changes-requested subscribe assignee, open reviewer, QA agents.
- Thread-only and board subscriptions incl. `created` under a board query; subscription start time.
- Replay: CLI SIGKILL after write (repeat line, same identity), SIGTERM (no repeat), stream drop in-process (no repeat), daemon restart (un-acked replayed, acked not), two clones of one repo (once).
- Handle churn (fake runtime: same pane key, new handle) keeps set and cursor and excludes old-handle events; handle reuse by another pane -> separate key.
- One live stream per key (exit 6); draft notes never printed; `changes-requested` read command.
- Orphaned key (gate C6): fake runtime terminal T1 in worktree W; arm, subscribe two items, stop; fake runtime replaced by T2 (new pane key, pty id, handle; same W); another actor changes both items; arm from T2 -> first lines are the `Resumed` line naming both items, no replay of T1's subscriptions; re-arm from T2 -> no `Resumed` line; daemon restart -> still none.
- Arm during writes (gate C2): 300-item board arm while another client posts on items at the start, middle and end of `todo` and on a new item; every post printed exactly once.
- Ack loss (gate C3): daemon killed after the ack line write and before 204 (test seam), restarted; CLI resends; no line printed twice in the same CLI process, none missing after a CLI restart either.
- Mail: fake inbox rows to `run:`, `dispatch:`, bare handle; heartbeat suppressed; type filter; once per id across daemon restart; first-arm `read` filter; gap line; `--mail` without claim exit 2.
- `--agy`: `calls.jsonl` argv per line; bad conversation id exit 2; failing fake -> 2 retries, stderr, continue.
- Lifecycle: daemon stopped/started (state lines, replay), protocol mismatch stub (exit 4), signals (exit codes), `EPIPE`.
- `parity.rs`: `UI_ONLY` = `[POST /api/session]`; `watch` forms on both routes.
- UI SSE regression: P5 `events` tests unchanged and green (R9.4).
- R11 alloc and perf tests above.

### Manual
- Probe (R1, done 2026-11-22, facts above). No other live-Orca step (gate C1): no socket, no `orca` CLI, no Orca app bundle read for the rest of this spec; a new Orca fact goes to the coordinator first.

## Dependencies

None new. `pernix-cli` adds `libc` (unix) and `windows-sys` (windows, `Win32_System_Console`) from existing P1/P5 pins; `pernix-engine` already has `serde_json`, `bytes`, `tokio`.

## Protocol

Additive only: `GET /api/events` answers on the CLI listener (was `not-found`), new `POST /api/watch/acks`, new optional `EventView.thread`, new wire types. `PROTOCOL` stays `1` (P5 R7.2). Line format changes after release bump it (R6.7).

## Risks

- **RW1 Full host restart** may change pane key, pty id and handle together: no key match, old subscriptions orphaned until the agent's next command or assignment re-adds them (AR resolver limit). The new key's first arm prints the `Resumed` line when the predecessor is knowable (same worktree, old terminal gone; "Watcher key"); otherwise silent. Orphaned key dropped by the 30-day retention.
- **RW2 Clock skew** between machines: subscription start compares the writer's `at` with this daemon's `now`; a merged event stamped before the start by a fast/slow clock is skipped or kept accordingly.
- **RW3 Replay under the core lock** (resolved by gate C2, DW11): replay runs in slices; one hold <= 5 ms at 300 items, asserted by `pernix-api/tests/perf.rs`. Residual: one item with more than about 2 500 events can hold the lock longer, as a plain `item show` of it already does.

## Links

- Related specs: 2026-11-17-orca-reader (method table, fake runtime), 2026-11-21-engine-api (events, routes, verification), 2026-11-22-cli (transport, parity, exit codes, fake-tool).
- Architecture: proposal §1.9, research/architecture.md §6, research/workflow-model.md §1.12.
