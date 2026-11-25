---
status: approved
createdAt: 2026-11-25T04:28:37Z
updatedAt: 2026-11-25T04:35:41Z
approvedAt: 2026-11-25T04:35:41Z
---

# Design: API gaps 2 (thread, review, QA and document data the merged web specs lack)

**Spec ID:** 2026-11-25-api-gaps-2
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-25T04:14:30Z, foreman msg_d2f8359a3897)

## Overview

R1-R7 in one PR: `crates/`, `Cargo.lock` (no new dependency), regenerated `web/src/api/*.ts`. Every change additive: optional request fields (`title`, `findings`, `cases`, `upTo`), optional response fields, one new route, three new types, store keys F4-F6. Rules validate; store owns F4-F6 lines; engine owns read marks (`<data>/reads.json`) and per-viewer views; api maps the route and renders marks; cli maps flags.

**PROTOCOL stays 2.** No wire type changes incompatibly: no field, variant or route removed or renamed; new request fields absent = today's meaning; new response fields optional; old CLI ignores unknown response keys (serde default). **Generated-type renames or removals: none.**

**Q3 outcome O1b** (DS9, DS10, Q-D1): paragraphs keep their block range; per-line numbers inside a paragraph come from the pinned break rule (DS10). Lists, table rows, blockquote children and code lines are marked.

**Agent marks: none** (DS4). Read marks are kept for the human viewer only. Agent viewers get no `unread` key; agent mark-read is refused.

## Code Reuse Analysis

### Existing Components to Leverage
- **`wire.rs` optional-field pattern** (`DaemonInfo.watch_journal`, spec A DS1): `Option<T>` + `#[serde(default, skip_serializing_if = "Option::is_none")]` + `#[cfg_attr(feature = "ts", ts(optional))]`. Fields the requirements say are `null` use `#[serde(default)]` + `ts(optional = nullable)` (ts-rs 12.0.1 `optional.rs`), serialized as `null` -> TS `f?: T | null`.
- **`idem.rs` `put_added`** (spec A `RecordCi`): appends new fields to the fingerprint only when present, so keys recorded before this spec keep their fingerprint (R1.6, R3.3, R5.7).
- **`check_title`, `check_reason`, `check_qa_case_path`** (`pernix-model/src/text.rs`): R1.2, R5.5, case path shape.
- **`Op::QaCases { attachment, paths }`** in `item.history` (loaded with every item): the current case set for R5.3. No new store field (DD3).
- **`lines.rs` DTOs** (`ThreadLine::Open`, `ReviewLine`, `QaDto`, `deny_unknown_fields`, `skip_serializing_if`): F4-F6 are one optional key each; absent key renders today's bytes.
- **`roots::write_atomic`** (tmp + `sync_all` + rename, used by `logins`): marks file write (R2.9).
- **`journal::Damage` + `DaemonInfo.watch_journal`**: marks damage reported the same way (R2.10).
- **`Who` + `Core::item_view(item, viewer, ..)`**: viewer identity for unread; views built per request, never cached.
- **`markdown.rs` `render` + `pulldown_cmark::html::write_html_fmt`**: per-line marks added in the same event pass (DS9).
- **CLI `forms.rs` + `tests/parity.rs`**: new route fails parity until its form row exists (R7.5).
- **Fixtures** `crates/pernix-store/tests/fixtures/item-golden/` (thread open lines, `reviews.jsonl`, `state.json` `caseReview`), `item-sealed/` (sealed review and QA), `tests/compat.rs` (`main_era_files_load`, `new_keys_round_trip`): R7.3, R7.4.

### Integration Points
- **Data dir**: `<data>/reads.json` beside `watch.jsonl` and `logins`. Never under a repo's `.pernix/` worktree.
- **Generated types**: `cargo xtask gen-ts`. New files: `CaseReview.ts`, `MarkRead.ts`, `ReadMark.ts` (3, under the 8-per-commit rule). Changed: `Thread.ts`, `NewPost.ts`, `ReviewRound.ts`, `QaState.ts`, `CommandKind.ts`, `ThreadView.ts`, `PostView.ts`, `RoundView.ts`, `ReviewView.ts`, `QaView.ts`, `DaemonInfo.ts`.

## Architecture

```mermaid
graph TD
  subgraph model[pernix-model]
    M1[thread.rs Thread.title; command.rs NewPost.title, RecordReview.findings, RecordCaseReview.cases]
    M2[review.rs ReviewRound.findings; qa.rs QaState.case_reviews, CaseReview]
    W[wire.rs ThreadView.title/unread, PostView.unread, RoundView.findings, ReviewView.cap, QaView.cap/caseReviews, DaemonInfo.readMarks, MarkRead, ReadMark]
  end
  subgraph rules[pernix-rules]
    RT[threads.rs title check, reply refusal]
    RR[review.rs findings]
    RQ[qa.rs case_paths, per-case checks, Q4]
    RI[idem.rs put_added]
  end
  subgraph store[pernix-store]
    S[lines.rs F4 open title, F5 findings, F6 caseReviews]
  end
  subgraph engine[pernix-engine]
    E1[reads.rs Reads: baseline, marks, load/damage/save]
    E2[core.rs item_view unread + cap; mark_read; post marks]
  end
  subgraph api[pernix-api]
    A1[routes.rs POST /api/items/:id/threads/:th/read]
    A2[markdown.rs data-sl marks]
  end
  CLI[pernix-cli thread open --title, thread read, review --findings, qa case-review --case, item show]
  model --> rules --> engine
  store --> engine --> api --> CLI
  W --> api
```

Mark read (R2.4, R2.14-R2.16):

```mermaid
sequenceDiagram
  participant V as Viewer (UI/CLI)
  participant A as api
  participant C as Core
  participant F as reads.json
  V->>A: POST /api/items/{id}/threads/{th}/read {upTo?}
  A->>C: mark_read(id, th, upTo, viewer)
  C->>C: viewer Human? else BadRequest("viewer")
  C->>C: load item (NotFound) -> thread (UnknownThread) -> upTo post (BadRequest("upTo")) or newest
  C->>C: advance mark if later (never back)
  C->>F: write_atomic (only if moved)
  A-->>V: 200 ReadMark {item, thread, upTo}
```

### Design decisions

- **DS1 Thread title (R1).** `NewPost.title: Option<Box<str>>` (optional attrs); `Thread.title` same. `threads::check`: `OpenThread` with `Some(t)` -> `check_title(t)` (trim, 1-120 chars) then `t.chars().any(char::is_control)` -> `Text(Shape { field: Title })`; stored trimmed. `Reply` with `post.title.is_some()` -> `Text(Shape { field: Title })` (R1.5). `check_title` unchanged: `EditTitle` and `CreateItem` keep today's rule (DD2). Fingerprint: `NewPost` appends `title` via `put_added` (R1.6). Store F4: `ThreadLine::Open.title` (skip when none), read through `check_title` + control check (fails -> `Corrupt`). `Op::ThreadOpened` unchanged. `ThreadView.title: Option<&str>`, `serde(default)` + `ts(optional = nullable)`: always sent, `null` when none (R1.3, R1.4).
- **DS2 Finding count (R3).** `RecordReview.findings: Option<u16>`; `ReviewRound.findings` set by `review::commit`. Type bound only (0-65535; larger or negative JSON -> serde `bad-request` 400, as every malformed body). F5: `ReviewLine.findings` between `verdict` and `w`, skipped when none. `RoundView.findings`: always sent, `null` when none (R3.2). Fingerprint `put_added` (R3.3). `Op::ReviewReport` unchanged.
- **DS3 Round cap (R4).** `ReviewView.cap` and `QaView.cap: Option<u8>`, optional attrs, engine always sets `Some(pernix_rules::ROUND_CAP)` (the constant `held()` reads). Item fact, same for every viewer.
- **DS4 Read marks, human only (R2).** Need analysis for agents: agents learn of new posts through watch (thread hits, delivery acked per watch key, journaled), and an agent viewer is a terminal handle that churns across sessions (watch R2.2), so per-handle marks would mostly be first-open marks. No need shown: no agent marks. Agent viewer: `ThreadView.unread` and `PostView.unread` absent; mark-read refused `CoreError::BadRequest("viewer")` 400. Human viewer (UI session, claim-less CLI peer): `Some(bool)` on every thread and post.
- **DS5 Unread rule.** `Reads { baseline: Millis, marks: HashMap<(ItemId, ThreadId), PostId>, damage: Option<Damage> }` in `Core`. For the human viewer, post `i` of thread `t` is unread iff `author != ActorRef::Human` and `at > baseline` and (`mark(t)` resolves to index `m` in `t.posts` -> `i > m`; else unread). Thread unread = any post unread. Computed inside the existing `item_view` `map` closures: one hash lookup + one position scan per thread, a `bool` per post, no allocation. Views are built per request; unread is never stored in `Derived`, the board, the markdown cache, watch frames or `/api/events` frames (no `ItemView` reaches them) (NG5). `Applied.item_view` carries unread for the acting viewer.
- **DS6 Mark moves.** `Reads::advance(item, thread, &posts, ix) -> bool`: moves only when `ix >` current index (R2.15). Mark-read: `upTo` absent -> newest post (R2.4); present -> its index, `BadRequest("upTo")` when not in the thread (R2.16). Own post (R2.6): `Core::command` after a committed `OpenThread`/`Reply` by `Actor::Human` advances to the new post (last post of that thread). Not a `Command`: no history event, no idempotency key, no `EventLog` publish, no watch hit, no repo write (R2.7, R2.8). Position marks hold across merges: D5 union keeps local lines first and appends remote ones, so a remote post lands after the mark (unread).
- **DS7 Marks file.** `<data>/reads.json`, one JSON line, marks sorted by `(item, thread)` for stable bytes. Written by `write_atomic` (tmp + `sync_all` + rename) after each move, under the core lock (R2.9). Mark-read write failure: in-memory move reverted, 503 `unavailable` reason `read-marks`. Own-post write failure: logged, the in-memory mark kept, next write carries it; the post never fails (R2.17). Open: leftover `reads.json.tmp` deleted; no file -> `baseline = now`, file written (R2.11; one baseline for every viewer, including later ones); unparseable or unreadable -> renamed `reads.json.bad-<ms>`, `baseline = now`, marks empty, `damage = Some(Damage { at, bytes })` -> `DaemonInfo.read_marks` (R2.10). Load never returns an error to `Core::open` (R2.17).
- **DS8 Per-case QA verdicts (R5).** `RecordCaseReview.cases: Option<Box<[CaseReview]>>`, `CaseReview { case: Box<str>, verdict: Verdict, note: Option<Box<str>> }` (new type, `Hash`, `note` `serde(default)`). `qa::check`, after today's checks: `Some(v)` with `!v.is_empty()` -> each `case` in `case_paths(item)` (the `paths` of the newest `Op::QaCases` whose `attachment == qa.cases`; none found -> every path refused) else `Text(Shape { field: QaCasePath })` (R5.3); a repeated `case` -> same (R5.4); `note` -> `check_reason` (R5.5); overall `Pass` with any `ChangesRequested` -> `Text(Shape { field: QaCasePath })` (R5.9, Q4). `None` or empty -> today's checks only (R5.2, R5.10). Commit: `qa.case_reviews = cases` (request order, R5.1); cleared wherever `case_review = None` today: `RecordQaCases` (R5.6) and a run with a case FAIL (DD4). `Op::QaCaseReview` unchanged (DD7). F6: `QaDto.caseReviews` after `caseReview`, skipped when empty; the "empty qa" test in `write_state` includes it. Fingerprint `put_added` (R5.7). `QaView.case_reviews: Cow<[CaseReview]>`, `serde(default)` + `ts(optional)`, always sent, `[]` when none.
- **DS9 Per-line marks (R6), Q3 O1b.** Attribute `data-sl="from-to"` (1-based inclusive, numbers only), only when `Mode.lines`. Marked: every `<li>`; every table row (`<tr>` of head and body); every child block of a blockquote (its start tag: `<p>`, `<hN>`, `<code>` of `<pre>`, `<ul>`, `<ol>`, `<blockquote>`, `<table>`, `<hr />`); every code-block line as `<span data-sl="n-n">…</span>` inside `<code>`. Range = today's depth-0 rule (start offset line, last byte after trimming trailing whitespace) plus trimming trailing blockquote `>` markers. Injection: after the `Start` event the renderer pushes a trusted `Html("<sl from-to>")` (`"<sl from-to>\n"` after `List`/`BlockQuote`, whose start text ends in a newline, so the writer's newline state is unchanged); output goes through `html::write_html_fmt` into a `fmt::Write` shim that turns each `<sl …>` string into ` data-sl="…"` inserted before the `>` (or ` />`) of the last tag written and writes nothing else. Source HTML is already converted to escaped text, and escaped text holds no `<`, so `<sl ` cannot come from a document (R6.4). Depth-0 `<div data-l>` wrappers: same code, byte-identical (R6.2, prototype-checked). Paragraphs: block range only (DS10).
- **DS10 Paragraphs: block range + pinned break rule (Q3 O1b).** A per-line attribute needs one element per source line, and a paragraph's lines share one `<p>` joined by soft breaks; inline elements cross line ends. Measured with today's renderer: `para *em\nphasis* one\nline two` -> `<p>para <em>em\nphasis</em> one\nline two</p>`. Line 1 ends inside `<em>`. Any per-line element either stays when its attribute is removed (an added `<span>`, so R6.6 fails) or must split `<em>` (bytes and structure change). So no per-line attribute on paragraphs (requirements R6 preamble). Paragraphs keep their block range: `data-l` at depth 0, `data-sl` as blockquote children. Pinned contract instead: each source line break inside a paragraph renders as exactly one `"\n"` (soft break) or `"<br />\n"` (hard break), inside emphasis and links too; exception: a line break inside an inline code span renders as a space (fewer breaks than lines). Test `paragraph_breaks_match_source_lines` (R6.6). Budget is not the reason: the O1 render delta is below.
- **DS11 CLI (K14, R7.5).** `thread open --title <text>` (local `check_title` + control check, exit 2); `thread read <id> <thread> [--up-to <post>]` -> new route, text `<thread> read up to <post>`, `--json` = `ReadMark`; agent refusal text "read marks are kept for the human only". `review record ... [--findings <n>]` (clap `u16`). `qa case-review ... [--case <path>=<pass|changes-requested>[:<note>]]...`: split at the first `=`, verdict up to the first `:`, rest = note; path checked with `check_qa_case_path` locally. `review record` and `qa case-review` stop sharing `Report` (each gets its own args struct). `item show` text: thread line `<id>  <state>[  unread]  <title>` (`unread` only when `Some(true)`, title only when set); Review and QA lines end `  cap <n>`. Findings and per-case verdicts in `--json` only (DR7). `item show --json` prints the HTTP `ItemView` (R7.6). `pernix item render` serves the route bytes, marks included (R6.5).
- **DS12 Comments in generated types.** New model and wire fields carry no `///` doc comment (ts-rs copies doc comments into `web/src/api/*.ts`, which the comment-verbosity hook counts). Notes use `//`.

## Components and Interfaces

### Files (changed unless marked new)

| File | Change |
|---|---|
| `crates/pernix-model/src/thread.rs` | `Thread.title` |
| `crates/pernix-model/src/command.rs` | `NewPost.title`, `RecordReview.findings`, `RecordCaseReview.cases` |
| `crates/pernix-model/src/review.rs` | `ReviewRound.findings` |
| `crates/pernix-model/src/qa.rs` | `CaseReview` (new type), `QaState.case_reviews` |
| `crates/pernix-model/src/wire.rs` | `ThreadView.{title, unread}`, `PostView.unread`, `RoundView.findings`, `ReviewView.cap`, `QaView.{cap, case_reviews}`, `DaemonInfo.read_marks`, `MarkRead`, `ReadMark` |
| `crates/pernix-rules/src/threads.rs` | title checks, reply refusal |
| `crates/pernix-rules/src/review.rs` | store `findings` |
| `crates/pernix-rules/src/qa.rs` | `case_paths`, per-case checks, Q4, reset |
| `crates/pernix-rules/src/idem.rs` | `put_added` for `NewPost.title`, `findings`, `cases`; `Fingerprint for CaseReview` |
| `crates/pernix-store/src/lines.rs` | F4 `ThreadLine::Open.title`, F5 `ReviewLine.findings`, F6 `QaDto.case_reviews` |
| `crates/pernix-store/src/item_io.rs` | open line title into `Thread` |
| `crates/pernix-engine/src/reads.rs` (new) | `Reads`: `load`, `unread`, `advance`, `save` |
| `crates/pernix-engine/src/core.rs` | `Core.reads`; `item_view` unread + cap + caseReviews + title + findings; `mark_read`; own-post advance; `read_marks_damage` |
| `crates/pernix-api/src/routes.rs` | `ROUTES` row + `thread_read` handler; `DaemonInfo.read_marks` |
| `crates/pernix-api/src/markdown.rs` | DS9 marks, shim writer |
| `crates/pernix-cli/src/cli.rs`, `build.rs`, `forms.rs`, `out.rs` | DS11 |
| tests (callers to update for new fields) | `pernix-model/tests/wire_roundtrip.rs`; `pernix-rules/tests/{threads,review,qa,props,alloc}.rs`, `tests/support/mod.rs`; `pernix-store/tests/{d1,roundtrip,format,compat}.rs`; `pernix-engine/tests/{core,watch,journal}.rs`; `pernix-cli` struct literals |
| `crates/pernix-engine/tests/reads.rs` (new), `crates/pernix-daemon/tests/threads.rs` (new), `crates/pernix-daemon/tests/reviews.rs` (new) | see Testing |
| `web/src/api/*.ts` | regenerated only |

### Routes

| Route | Body -> response | Who | Req |
|---|---|---|---|
| `POST /api/items/{id}/threads/{th}/read` (both listeners) | `MarkRead {upTo?}` (`{}` allowed) -> 200 `ReadMark {item, thread, upTo}` | human (agent: 400 `viewer`) | R2.4, R2.12-R2.16 |

Existing routes extended: `GET /api/items/{id}` and every `Applied.itemView` (title, unread, findings, cap, caseReviews), `POST /api/items/{id}/commands` (`open-thread`/`reply` `title`, `record-review` `findings`, `record-case-review` `cases`), `GET /api/items/{id}/attachments/{at}/rendered` (marks), `GET /api/system` (`daemon.readMarks`).

### CLI (K14)

| Command | Route |
|---|---|
| `pernix thread open <id> --title <text> ...` | commands `open-thread` |
| `pernix thread read <id> <thread> [--up-to <post>]` | mark read |
| `pernix review record <id> <path> --verdict <v> [--findings <n>]` | commands `record-review` |
| `pernix qa case-review <id> <path> --verdict <v> [--case <path>=<verdict>[:<note>]]...` | commands `record-case-review` |
| `pernix item show <id>` | prints title, unread, cap |

### Reused refusals (R7.2; no new union member)

| Case | Variant reused | Status |
|---|---|---|
| R1.2 title empty / over 120 chars | `check_title`: `RuleError::Text(TextError::TooShort { field: Title, min: 1 } / TooLong { field: Title, max: 120 })` | 422 |
| R1.2 title with control chars | `RuleError::Text(TextError::Shape { field: TextField::Title })` | 422 |
| R1.5 reply with title | `RuleError::Text(TextError::Shape { field: TextField::Title })` | 422 |
| R1.6, R3.3, R5.7 same key, different payload | `RuleError::IdempotencyConflict` | 409 |
| R2.12 unknown item | `CoreError::NotFound(id)` | 404 |
| R2.12 unknown thread | `RuleError::UnknownThread(th)` | 404 |
| R2.16 `upTo` not in thread | `CoreError::BadRequest("upTo")` | 400 |
| DS4 agent mark-read | `CoreError::BadRequest("viewer")` | 400 |
| DS7 marks write failed | `CoreError::Unavailable("read-marks")` | 503 |
| R5.3 case path not in current set, R5.4 repeated, R5.9 pass with a changes-requested case | `RuleError::Text(TextError::Shape { field: TextField::QaCasePath })` | 422 |
| R5.5 note | `check_reason`: `RuleError::Text(TextError::TooShort / TooLong { field: Reason })` | 422 |

### Text tables note for the web spec (api-switch / later UI spec)

- **R5.9 refusal code**: status 422, `kind: "rule"`, `detail: {"rule":{"text":{"shape":{"field":"qa-case-path"}}}}` on `record-case-review`. The same code covers R5.3 and R5.4. The page tells them apart from its own request: overall `verdict: "pass"` with any case `changes-requested` = R5.9 ("Overall verdict can't be Pass while a case is Changes requested"); else a case path is not in the current case set or is repeated.
- Mark read: reading an item never marks it. The page posts `{"upTo": "<newest post id shown>"}` when it shows a thread (Q2 race). 400 `{"bad-request":{"field":"upTo"}}` = post not in thread; 400 `{"bad-request":{"field":"viewer"}}` = agent session (unreachable from the UI); 404 `{"not-found":{"id":…}}` = item or thread gone.
- `unread` absent = viewer has no marks (agent); `false`/`true` = human.
- Paragraph line numbers (DS10): line `from + k` starts after the k-th line break of the paragraph's rendered text. Safe rule: if (line breaks in its rendered text + 1) != (`to - from + 1`) of its range (inline code span case), show the block range only, never guessed numbers.

## Data Models

### Store-format fields added (api-gaps Q3: absent = today's meaning, no backfill, no version marker)

| Id | File | Field | Example line |
|---|---|---|---|
| F4 | `threads/<th>.jsonl` open line | `title` (after `at`, omitted when none) | `{"t":"open","by":"human","at":"2026-11-25T10:00:00.000Z","title":"Retry budget for flaky CI"}` |
| F5 | `reviews.jsonl` round line | `findings` (after `verdict`, before `w`, omitted when none) | `{"n":2,"from":"0101010101010101010101010101010101010101","to":"0202020202020202020202020202020202020202","report":"at_3f9a01c207","by":"term_77bb claude claude-opus-5-5","verdict":"changes-requested","findings":3,"w":"2026-11-25T10:00:00.000Z"}` |
| F6 | `state.json` `qa` | `caseReviews` (after `caseReview`, omitted when empty; pretty, 2-space) | `"caseReviews": [{"case": "docs/test-cases/feature/login.md", "verdict": "changes-requested", "note": "Step 3 has no expected result"}],` (one object per line block as `to_writer_pretty` prints it) |

Current case paths (requirements F6 note): already stored in the `history.jsonl` `qa-cases` op line (`paths`); no new field (DD3).

Data dir, not a store format: `<data>/reads.json`: `{"baseline":"2026-11-25T10:00:00.000Z","marks":[["it_3f9a01c201","th_3f9a01c201","po_3f9a01c203"]]}`. Ids only, no actor identity (human only).

### Wire and model (TS-optional, DS1/DS12)

```rust
// model
pub struct CaseReview { pub case: Box<str>, pub verdict: Verdict, #[serde(default)] pub note: Option<Box<str>> }
// optional attrs (absent when none): Thread.title, NewPost.title, ReviewRound.findings: Option<u16>,
//   QaState.case_reviews: Vec<CaseReview> (skip when empty), CommandKind::RecordReview.findings: Option<u16>,
//   CommandKind::RecordCaseReview.cases: Option<Box<[CaseReview]>>
// wire
pub struct MarkRead { #[serde(default)] pub up_to: Option<PostId> }   // request
pub struct ReadMark { pub item: ItemId, pub thread: ThreadId, pub up_to: PostId }   // response
// null when none, always sent (serde(default), ts(optional = nullable)): ThreadView.title: Option<&str>,
//   RoundView.findings: Option<u16>
// absent when none (optional attrs): ThreadView.unread, PostView.unread: Option<bool> (absent for agents),
//   ReviewView.cap, QaView.cap: Option<u8> (always Some(3)), DaemonInfo.read_marks: Option<JournalDamage>
// always sent (serde(default), ts(optional)): QaView.case_reviews: Cow<'a, [CaseReview]>
```

TS: `ThreadView.title?: string | null`, `unread?: boolean`, `RoundView.findings?: number | null`, `cap?: number`, `caseReviews?: Array<CaseReview>`, `NewPost.title?: string | null`. No existing field changes type.

## Budgets (K18; measured on this host: Apple M1 Pro, macOS, release, scrubbed env, scratch HOME/TMPDIR)

| Operation | Allocations | Release ceiling | Measured (today / prototype) |
|---|---|---|---|
| Item read with unread, human viewer (211 events + threads fixture) | today + 0 (asserted: human read count == agent read count on the same item) | ≤ 5 ms (unchanged) | today 870 allocs, 0.40 ms (`pernix-daemon` `--test alloc`, `--test perf`, 2026-11-25) |
| Mark read, 1 000 marks | load (as item read) + marks JSON `String` | ≤ 20 ms | write_atomic 6.0 ms at 1 000 marks (51 KB), 6.3 ms at 10 000 (510 KB), 4.9 ms at 100; dominated by `sync_all` |
| Human post (command) incl. marks write | command + 1 marks write | ≤ 50 ms (unchanged) | command 10.8 ms today + ~6 ms |
| Render with lines, 64 KiB mixed source | not counted | ≤ 3 ms | today 1.03 ms -> O1 1.88 ms (+82 %); HTML 184 KB -> 258 KB (+41 %) |
| Render with lines, 1 MiB mixed source | not counted | ≤ 60 ms | today 22.2 ms -> O1 39.4 ms (+77 %); HTML 2.99 MB -> 4.30 MB (+44 %) |
| Render without lines (descriptions, posts, `/api/render`) | unchanged | unchanged | no code path change (R6.3) |
| Daemon open, `reads.json` with 10 000 marks | parse | ≤ 20 ms | measured in the budgets task |

Prototype: scratch crate outside the repo (deleted), today's `render` copied verbatim minus the link filter (same in both variants), O1 per DS9; mixed doc = heading, 3-line paragraph, nested and task list, 2-row table, fenced code, blockquote with list and rule, ordered list; mean of 400 (64 KiB) / 30 (1 MiB) runs. The prototype allocates one `String` per mark; the implementation may cut that. Engine-api has no render time row; its markdown budget is the 4 MiB HTML cache cap (RK2). Debug ceilings 10x, as today. The budgets task re-measures every row and records an amendment.

## Error Handling

1. **Marks file damaged at open**: moved aside, all read up to now, `daemon.readMarks` in System status; reads and posts unaffected (R2.10, R2.17).
2. **Crash during marks write**: tmp left, old file intact; tmp deleted at next open.
3. **Marks write fails** (disk full, permissions): mark-read 503 `read-marks`, mark unchanged; post succeeds, mark kept in memory, rewritten with the next move.
4. **`upTo` unknown / older than mark**: 400 `upTo` / no move, 200 with the current mark.
5. **Per-case path set unknown** (no `qa-cases` op for the current `qa.cases`, e.g. hand-edited history): every per-case request refused 422; calls without per-case data unchanged.
6. **F4-F6 read by an old build**: `Corrupt` (unreadable, no write, nothing lost; api-gaps Q3, accepted).
7. **Large document**: render over 4 MiB HTML is served uncached (existing `Cache::get` rule).

## Testing Strategy

Every test: scratch HOME and data dir, env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset ORCA_<name>` lines, P3 git env helper, loopback ephemeral ports, fake Orca only, synthetic names.

### Requirement -> test (one Rust test per criterion; tasks.md may rename, closeout records the final table)

| Req | Test | File |
|---|---|---|
| R1.1 | `open_thread_title_stored_and_served` | `crates/pernix-daemon/tests/threads.rs` |
| R1.2 | `open_thread_bad_title_is_422_and_changes_nothing` (empty, spaces, 121 chars, `\u{7}`) | `crates/pernix-daemon/tests/threads.rs` |
| R1.3 | `open_thread_without_title_is_null` | `crates/pernix-daemon/tests/threads.rs` |
| R1.4 | `main_era_files_load` (extended: titles `None`, files byte-unchanged after load) | `crates/pernix-store/tests/compat.rs` |
| R1.5 | `reply_with_title_is_422` | `crates/pernix-daemon/tests/threads.rs` |
| R1.6 | `open_thread_title_in_fingerprint` | `crates/pernix-rules/tests/threads.rs` |
| R1.7 | `thread_open_title_flag_and_show_line` | `crates/pernix-cli/tests/commands.rs` |
| R2.1 | `thread_unread_for_human_viewer` | `crates/pernix-engine/tests/reads.rs` |
| R2.2 | `post_unread_per_post` | `crates/pernix-engine/tests/reads.rs` |
| R2.3 | `marks_are_per_viewer` (human mark moves; agent view bytes of threads unchanged, `unread` absent) | `crates/pernix-engine/tests/reads.rs` |
| R2.4 | `mark_read_without_up_to_moves_to_newest` (UI and CLI listener) | `crates/pernix-daemon/tests/threads.rs` |
| R2.5 | `marks_survive_restart` | `crates/pernix-daemon/tests/threads.rs` |
| R2.6 | `own_post_marks_thread_read` | `crates/pernix-engine/tests/reads.rs` |
| R2.7 | `mark_read_emits_no_event_or_watch_hit` (history length, SSE, armed watch key) | `crates/pernix-daemon/tests/threads.rs` |
| R2.8 | `mark_read_touches_no_repo_file_or_commit` (`.pernix/` tree, `git status`, `pernix` ref) | `crates/pernix-daemon/tests/threads.rs` |
| R2.9 | `marks_written_atomically_in_data_dir` (only `<data>/reads.json`, no tmp left, tmp at open deleted) | `crates/pernix-engine/tests/reads.rs` |
| R2.10 | `damaged_marks_moved_aside_and_reported` | `crates/pernix-engine/tests/reads.rs` |
| R2.11 | `upgrade_baseline_reads_existing_posts` | `crates/pernix-engine/tests/reads.rs` |
| R2.12 | `mark_read_unknown_item_or_thread_404` | `crates/pernix-daemon/tests/threads.rs` |
| R2.13 | `never_opened_thread_shows_other_posts_unread` | `crates/pernix-engine/tests/reads.rs` |
| R2.14 | `up_to_moves_mark_to_post` | `crates/pernix-engine/tests/reads.rs` |
| R2.15 | `up_to_never_moves_back` | `crates/pernix-engine/tests/reads.rs` |
| R2.16 | `mark_read_up_to_unknown_post_400` | `crates/pernix-daemon/tests/threads.rs` |
| R2.17 | `damaged_marks_never_block_reads_or_posts` | `crates/pernix-engine/tests/reads.rs` |
| R3.1 | `record_review_findings_served` | `crates/pernix-daemon/tests/reviews.rs` |
| R3.2 | `findings_null_without_count_or_old_round` (request without count; round loaded from a main-era line) | `crates/pernix-daemon/tests/reviews.rs` |
| R3.3 | `record_review_findings_in_fingerprint` | `crates/pernix-rules/tests/review.rs` |
| R3.4 | `review_record_findings_flag` | `crates/pernix-cli/tests/commands.rs` |
| R4.1 | `item_view_cap_equals_round_cap` | `crates/pernix-daemon/tests/reviews.rs` |
| R4.2 | `item_show_prints_cap` | `crates/pernix-cli/tests/commands.rs` |
| R5.1 | `case_reviews_stored_in_request_order` | `crates/pernix-daemon/tests/reviews.rs` |
| R5.2 | `no_case_reviews_keeps_case_verdict` (absent, empty, main-era state) | `crates/pernix-rules/tests/qa.rs` |
| R5.3 | `case_path_not_current_is_422` | `crates/pernix-daemon/tests/reviews.rs` |
| R5.4 | `case_path_twice_is_422` | `crates/pernix-daemon/tests/reviews.rs` |
| R5.5 | `case_note_bad_is_422` | `crates/pernix-daemon/tests/reviews.rs` |
| R5.6 | `new_case_set_clears_case_reviews` | `crates/pernix-rules/tests/qa.rs` |
| R5.7 | `case_reviews_in_fingerprint` | `crates/pernix-rules/tests/qa.rs` |
| R5.8 | `qa_case_review_case_flag` | `crates/pernix-cli/tests/commands.rs` |
| R5.9 | `pass_with_changes_requested_case_is_422` | `crates/pernix-daemon/tests/reviews.rs` |
| R5.10 | `no_case_data_any_verdict` | `crates/pernix-rules/tests/qa.rs` |
| R6.1 | `per_line_marks` (li, nested li, task li, head and body rows, blockquote children, code lines) | `crates/pernix-api/src/markdown.rs` (unit) |
| R6.2 | `depth0_wrappers_unchanged` (wrapper sequence equals today's; `line_spans` unchanged) | `crates/pernix-api/src/markdown.rs` (unit) |
| R6.3 | `no_marks_without_lines` | `crates/pernix-api/src/markdown.rs` (unit) |
| R6.4 | `sanitizer_corpus` (extended: corpus with lines keeps marks; `<sl 1-1>` in source renders as text; `span` added to the tag allowlist) | `crates/pernix-api/src/markdown.rs` (unit) |
| R6.5 | `cli_html_equals_ui_html` (extended: `data-sl` present) | `crates/pernix-cli/tests/markdown.rs` |
| R6.6 | `paragraph_breaks_match_source_lines` (soft and hard breaks, breaks inside emphasis and links: one break per source break; code-span break: fewer breaks than lines) | `crates/pernix-api/src/markdown.rs` (unit) |
| R7.1 | `generated_types_additive` (every field of the main-era generated files kept with its type; new fields `?:`) | `crates/pernix-model/tests/ts.rs` |
| R7.2 | `refusal_unions_unchanged` (`RuleError.ts`, `TextError.ts`, `TextField.ts`, `ErrorDetail.ts`, `ErrorKind.ts`, `Action.ts` equal main-era bytes) | `crates/pernix-model/tests/ts.rs` |
| R7.3 | `main_era_files_load` (extended) | `crates/pernix-store/tests/compat.rs` |
| R7.4 | `new_keys_round_trip` (extended with F4-F6) | `crates/pernix-store/tests/compat.rs` |
| R7.5 | `thread_read_route_has_a_form` + existing `every_cli_route_has_a_form` / `routes_table_matches_listeners` | `crates/pernix-cli/tests/parity.rs` |
| R7.6 | `item_show_json_equals_http` | `crates/pernix-cli/tests/commands.rs` |
| R7.7 | `protocol_stays_2` (existing) | `crates/pernix-api/src/lib.rs` (unit) |

Plus: store `lines.rs` golden lines for F4-F6 in `tests/fixtures/lines.jsonl`; `extra_key_is_corrupt_for_every_line` unchanged; wire round-trip for new DTOs; budgets rows in `crates/pernix-daemon/tests/alloc.rs` and `perf.rs`.

### Web (read-only gate)
After gen-ts: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm test`, `pnpm run build` in `web/` with no web edit (G2); e2e in CI.

## Task outline (for tasks.md, 10)

1. Model + wire: new fields and types (DS1-DS3, DS8, DS12), gen-ts, web read-only gate, R7.1/R7.2 tests.
2. R1 rules + store F4 + view + CLI `--title` / show line.
3. R3 findings (rules, F5, view, CLI) + R4 cap (view, CLI).
4. R5 per-case (rules incl. Q4, F6, view, CLI `--case`).
5. R2 engine `reads.rs` (file, baseline, damage, `DaemonInfo.readMarks`) + unread in `item_view`.
6. R2 route + CLI `thread read` + own-post marks + no-event / no-git tests.
7. R6 renderer marks (DS9) + `paragraph_breaks_match_source_lines` (DS10) + CLI markdown test.
8. Compat (R7.3, R7.4), JSON parity (R7.6), parity (R7.5).
9. Budgets measured (alloc + perf rows) + record-only amendment.
10. Closeout (requirement-to-test table, deviations; measured render cost: +77-82 % time, +41-44 % HTML; render budgets from earlier specs still hold, with numbers: engine-api item read ≤ 5 ms, 4 MiB HTML cache cap, this spec's ≤ 3 ms / ≤ 60 ms rows).

Impl gate: recheck `unchanged_orca_steps_and_healthz_allocate_nothing` (`crates/pernix-daemon/tests/alloc.rs`, failed under load, unrelated) on a quiet machine; a quiet-machine failure is reported to C, never loosened. Verdict ask lists DD1-DD8.

## Risks

- **RK1 Marks write holds the core lock ~6 ms** (`sync_all`), human-paced (mark-read, own post). Commands already hold it for a git spawn (10.8 ms). Accepted.
- **RK2 Render cache threshold**: marks add ~44 % HTML, so sources above ~0.95 MiB (today ~1.4 MiB; `FILE_MAX` 5 MiB) exceed the 4 MiB cache cap and render per request (≤ 60 ms for 1 MiB). No cap change in this spec.
- **RK3 One refusal code for three per-case causes** (R5.3, R5.4, R5.9): the web tells R5.9 apart from its own request. Proper members belong to a later spec (as api-gaps Q-D2).
- **RK4 Baseline uses post `at`**: a post written on another clone before the upgrade and merged after it reads as read. One-time.
- **RK5 Agents have no unread**: they rely on watch delivery. A later need for agent marks adds a viewer column to `reads.json`.
- **RK6 Parallel api-switch**: all type changes TS-optional; either merge order compiles; the second to merge reruns gen-ts.

## Deviations from requirement text

- **DD1** R6.1: paragraphs get no per-line attribute (Q3 O1b, DS10); per-line numbers come from the pinned break rule (`paragraph_breaks_match_source_lines`, R6.6).
- **DD2** R1.2 control-char rule is a thread-title check beside `check_title` (which has none); `EditTitle` and `CreateItem` unchanged.
- **DD3** F6 "current case paths stored": no new field; read from the existing `qa-cases` history op.
- **DD4** R5.6 reset also on a run with a case FAIL (today's `case_review` reset point).
- **DD5** R2 marks for the human only; agent `unread` absent; agent mark-read 400 `viewer` (DS4).
- **DD6** R5.3, R5.4 and R5.9 share one refusal code (RK3).
- **DD7** Per-case verdicts not in history (`qa-case-review` op unchanged).
- **DD8** Code-line marks are `<span data-sl>` elements inside `<code>` (the only element R6 adds).

## Rulings (design gate, foreman msg_a4fd7e4b5836)

1. [x] **Q-D1 Q3 outcome.** O1b: paragraphs keep their block range; Rust test pins one output line break per source line break, code-span case included; web note carries the safe rule (DS10).
2. [x] **Q-D2 R5.9 code.** O1: `Text(Shape { field: QaCasePath })` shared with R5.3/R5.4, web disambiguates from its request.
3. [x] **Q-D3 Agent mark-read.** O1: 400 `bad-request` `viewer`.
4. [x] **RK2** accepted.

## Links

- Related specs: `docs/specs/2026-11-23-api-gaps/` (DS1, Q2, Q3, Q-D2), `2026-11-21-engine-api/` (markdown, K18 table), `2026-11-17-store/` (D5 union, D6), `2026-11-22-cli/`, `2026-11-22-watch/` (R2.2 handle churn, R5.9 journal damage), `2026-11-23-threads-docs-ui/` (DV1, DV3), `2026-11-24-docs-reports-ui/` (DV1-DV3, DV7).
- Seams for the later web spec: `web/src/threads/title.ts` `titleOf`, `web/src/reports/model.ts` `roundRow`, `web/src/item/confirm.tsx` `capText`, `web/src/reports/QaCard.tsx` phase 1, `web/src/annotate/blocks.ts` `parseBlocks` (add `data-sl` reading; `data-l` unchanged).
