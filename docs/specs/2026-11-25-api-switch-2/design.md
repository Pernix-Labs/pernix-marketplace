---
status: approved
createdAt: 2026-11-25T14:54:10Z
updatedAt: 2026-11-25T14:58:16Z
approvedAt: 2026-11-25T14:58:16Z
---

# Design: API switch 2 (merged pages use api-gaps-2 data)

**Spec ID:** 2026-11-25-api-switch-2
**Requirements:** [requirements.md](./requirements.md) (approved; wins over goal text, DR5)

## Overview

`web/` only, generated `web/src/api` untouched (types already on main 4fc4838). Seven deviations removed by switching seams to served data:

| Req | Removes | Change in one line | Chunk |
|---|---|---|---|
| R1 | threads-docs-ui DV3 | `titleOf` returns `t.title`; New thread gets a Title field; `open-thread` carries `title` | threads group, compose group, shared `title` chunk |
| R2 | threads-docs-ui DV1 | new seam `threads/unread.ts`: Unread row and post states, mark-read on open and on visible arrival, confirmed marks only | threads group |
| R3 | docs-reports-ui DV1 | `roundRow` adds `found` text; Reports rows and item Code Review stage rows show it | shared reports chunk, reports group, stages group |
| R4 | docs-reports-ui DV2 | `reviewCap` seam; Reports card meta `Round cap <cap>` (T1); stage card title `Code Review · round <n> of <cap>` (T16) | shared reports chunk, reports group, stages group |
| R5 | docs-reports-ui DV3 | `reportRows` adds per-case rows; Reports right pane shows Test cases card for the case-review report | reports group |
| R6 | docs-reports-ui DV7 | `annotate/blocks.ts` `parseDoc` builds line units from `data-sl` and the paragraph break rule; gutter shows one button per unit | annotate group |
| R7 | api-switch DN4 | `entryTargets` passes `entry.skips` into `ruleText` | entry (only entry change) |

Measured at 4fc4838 (`pnpm run build`, this worktree): entry 39 974 B; caps and measured values in "Bundle".

## Code Reuse Analysis

### Existing Components to Leverage
- **`threads/title.ts` `titleOf`**: single title seam; every thread name already goes through it (row, header, Attachments card, captions). One-line change.
- **`threads/ComposerStub.tsx` drafts store, `settle`, `dirty`**: Title lives in the same `Draft`, so leave guard, lock while pending and clear on 200 come for free (R1.7, R1.8).
- **`threads/send.ts` `Pending`, `send`**: carries `title`; Retry resends the same `Pending` with the same key (R1.7).
- **`ui/TextField.tsx` `TextField`**: Title input (label, helper, error, `readOnly`); already a shared lazy chunk (`TextField-*.js`, 445 B).
- **`text/rules.ts` `ruleText`**: Title refusal and local too-long text (`Title allows at most 120 characters.`), one string source.
- **`client/http.ts` `call` with `mutate: true`**: offline guard (`config.writable()` = `useLive().writable`) for mark-read; same as `client/seal.ts`.
- **`client/http.test.ts` route pins + source scan**: pins the new `threads.markRead`.
- **`reports/model.ts` (`roundRow`, `reportRows`), `reports/text.ts`**: already a shared chunk of the reports and stages groups (`text-*.js`), so the cap and findings seams cost the item group nothing.
- **`reports/RunTable.tsx` `Chip`, `px-runtable` styles, `stacked` mode**: Test cases table copies the run table pattern.
- **`annotate/range.ts` `snap`, `extend`; `annotate/Selection.tsx` `gutterKey`, `domRange`**: typed over `{from,to}[]`; unchanged signatures work on line units (R6.6).
- **`move/flow.ts` `fromMoves`, `text/rules.ts` `previous`**: R7 passes skips through; no new logic.
- **`seams.test.ts`**: one row per new seam.
- **`e2e/fake/server.ts` hook pattern (`onX(fn)` + request log)**: mark-read handler and log.

### Integration Points
- **Daemon routes**: `GET /api/items/{id}` (new optional fields), `POST /api/items/{id}/commands` (`open-thread` `title`), `POST /api/items/{id}/threads/{th}/read` (`MarkRead` -> `ReadMark`), `GET .../attachments/{at}/rendered` (`data-sl`), `GET /api/board` (`BoardEntry.skips`).
- **Storage**: none. Confirmed read marks are page-lifetime memory (module map), never browser storage (threads-docs-ui C3).

## Architecture

```mermaid
graph TD
  subgraph entry[entry chunk]
    FLOW[move/flow.ts entryTargets] --> RULES[text/rules.ts ruleText ctx.skips]
  end
  subgraph threads[threads group]
    TT[ThreadsTab] --> TL[ThreadList] --> UN[threads/unread.ts]
    TT --> TH[Thread] --> UN
    TH --> PO[Post unread prop]
    TT --> NT[NewThread + TextField Title]
    UN --> CT[client/threads.ts markRead]
  end
  subgraph compose[compose group]
    CO[Composer submit] --> SE[send.ts Pending.title]
  end
  TITLE[threads/title.ts titleOf] --- TL
  subgraph shared[shared reports chunk]
    RM[reports/model.ts roundRow.found, reviewCap, reportRows.reviews]
    RX[reports/text.ts findingsText, capMeta, roundOfText, case texts]
  end
  RT[reports group ReportsTab + CaseTable] --> RM
  ST[stages group item/stages.tsx ReviewCard] --> RM
  subgraph annotate[annotate group]
    AV[AnnotateView gutter units] --> BL[annotate/blocks.ts parseDoc]
    AV --> SEL[Selection.tsx domRange data-row / data-block]
  end
```

Mark read (R2.4-R2.10):

```mermaid
sequenceDiagram
  participant T as Thread (mounted)
  participant U as unread.ts
  participant D as daemon
  T->>U: useMarkRead(item, t, online)
  U->>U: target = markTarget(item, t, first, visible)
  alt target and online and none in flight
    U->>D: POST .../threads/{th}/read {upTo: target}
    D-->>U: 200 ReadMark {upTo}
    U->>U: confirmed[item/th] = upTo (only if later); bump store
  else hidden (arrival)
    U->>U: deferred = true; wait visibilitychange
  end
```

### Design decisions

- **DS1 Title (R1).** `titleOf(t) = t.title || <today's first line> || threadFallback(t.id)`. `Draft` gains `title: string` (`EMPTY.title = ""`) and `titleError?: string`. `NewThread` renders `TextField` label `Title`, helper `NEW_HELPER` ("Every new comment starts its own thread.", moved from the standalone `<p>` into the field helper, design 05), `error = d.titleError ?? localTitleError`, `readOnly = !!pend` (R1.7), above `ComposerStub`, so DOM order is Title, body, Post (R1.3). `submit` (Composer) sets `Pending.title = isNew ? d.title.trim() || undefined : undefined`; `send` spreads `title` into the `open-thread` post only when set (R1.4: no key when empty, byte-equal body), never into `reply` (R1.9). `dirty` adds `d.title !== ""` (R1.8). Settle on 200 clears via `EMPTY` (title too).
- **DS2 Title length (R1.5).** Count = `[...title.trim()].length` (code points = Unicode scalar values, as `check_title` counts `chars()`). No `maxLength` attribute (it counts UTF-16 units and would refuse valid astral titles). Over 120: field error `ruleText({ text: { "too-long": { field: "title", max: 120 } } })` and Post disabled (`Composer` `off` gains `isNew && titleLong(d.title)`; `titleLong` in `threads/text.ts`). Control chars: an `<input>` cannot hold newlines; others are left to the daemon refusal (R1.6).
- **DS3 Title refusal routing (R1.6).** `send` returns `Sent = { thread?, error?, field?: "title" }`; `field` set when `d.rule` is `{ text: { <variant>: { field: "title" } } }`. `settle` writes `titleError` instead of `error` for `field === "title"`; draft kept (today's refusal path). Typing in Title clears `titleError`.
- **DS4 Unread seam (R2.14).** `web/src/threads/unread.ts`, only reader of `.unread`:
  - `confirmed: Map<"item/th", postId>` + `marks = store(0)` version (page lifetime).
  - `unreadPost(item, t, p) = p.unread === true && index(p) > index(confirmed)`; `unreadThread(item, t) = t.unread === true && t.posts.some(unreadPost)` (R2.1-R2.3, R2.7). Absent `unread` -> false everywhere -> no send (R2.3, agent viewer).
  - `markTarget(item, t, opts: { first, visible, online, inflight }): string | null` (pure): `null` if `!online`, in flight, `!unreadThread`, or (`!first && !visible`); else newest served post `t.posts.at(-1).id` (newest shown, R2.4; pending local posts are not in `t.posts`), and `null` if its index ≤ confirmed index (R2.10).
  - `useMarkRead(item, t, online): ReadonlySet<string>` (hook used by `Thread`, keyed by thread id so it remounts per open): runs `markTarget` on mount (`first`) and on every new `t` / `online`; on `!visible` with unread arrivals sets `deferred` and listens to `visibilitychange` (R2.5); on 200 sets `confirmed` only if `ReadMark.upTo` is later than the current mark, bumps `marks`; after settle re-checks only if `t`'s newest post changed during the flight (no retry of a failure, R2.9); unmount removes the listener. Returns `held`: ids of posts for which `unreadPost` was true when rendered in this mount (R2.8, Q2 O1).
  - `ThreadList` subscribes to `marks`; row Unread = `unreadThread(item, t)` (row clears on the 200, R2.7). `Post` gets `unread = held.has(p.id)`; pending rows never (R2.12).
- **DS5 Mark-read client (R2.13).** New lazy route module `web/src/client/threads.ts`: `markRead(id, th, upTo) => call<ReadMark>("POST", `${itemPath(id)}/threads/${encodeURIComponent(th)}/read`, { json: { upTo }, mutate: true })`. Imported only by `threads/unread.ts`. `mutate: true` gives the offline guard and an `Idempotency-Key` header (daemon `mark_read` has no `Idem` extractor; header ignored, RK1). Repeated or raced requests are harmless: the daemon mark never moves back (api-gaps-2 R2.15), a same or older `upTo` leaves it and the 200 returns the current mark, and the web keeps the later of its confirmed mark and `ReadMark.upTo` (DS4). Pinned by `src/threads/unread.test.ts` "repeat same upTo and raced older upTo keep the later mark" and `e2e/fake.spec.ts` "mark-read repeat same upTo and raced older upTo return the current mark".
- **DS6 Unread UI (R2.1, R2.2).** Row: `<span class="px-tlist__unread"><span class="px-sr-only">Unread</span></span>` before the meta (8 px `--accent-solid` dot, design 06.2 Thread row Unread). Post: class `px-post--unread` (`background: var(--accent-25)`, `border-radius: var(--r-md)`, padding as design 06.2) + `<span class="px-sr-only">Unread</span>` in the post header. `threads.css` only.
- **DS7 Findings (R3).** `RoundRow.found: string | null = r.report === null || r.findings == null ? null : findingsText(r.findings)` in `roundRow` (only `.findings` reader). `findingsText(n) = n === 1 ? "1 finding" : `${n} findings`` (`reports/text.ts`). Surfaces (R3.1, designs checked): Reports tab Code Review rows (06 "Code Review rounds": `<span class="px-rlist__meta">` after the verdict chip) and item-page Code Review stage card rows (03 "Code Review · round 2": "3 findings · fixed in 2 commits"; `stages.tsx` `ReviewCard` maps rounds through `roundRow` and shows `found` as `px-stage__meta` after the chip; "fixed in 2 commits" not served, DN2).
- **DS8 Cap (R4).** Seam `reviewCap(v): number | null = v.review.cap ?? null` in `reports/model.ts` (shared chunk of reports and stages groups; the item group and the entry do not load it). Texts in `reports/text.ts`: `capMeta(c) = `Round cap ${c}`` (T1), `roundOfText(n, c) = `${CODE_REVIEW} · round ${n} of ${c}`` (T16). Reports Code Review section gets `<header class="px-panel__head">` with the `<h2>` and, when `reviewCap(v) !== null`, `<span class="px-panel__meta">` (as the QA section). `ReviewCard` title = cap `null` ? `Code Review` : `roundOfText(v.review.rounds.at(-1).n, cap)` (card renders only with rounds). T2-T15, T17 untouched (DR5). `qa.cap` not read (T17 unchanged).
- **DS9 Per-case rows (R5).** `reportRows` `cases` gains `reviews: CaseRow[]` from `q.caseReviews ?? []` in served order, `CaseRow = { id: string; folder: string | null; verdict: Verdict; note: string | null }`, `id` = last path segment without `.md`, `folder` = `/^docs\/test-cases\/(product|feature)\//` group or `null` (shown "—"). `cases` row object stays non-null under today's rule (R5.4, R5.5). Right pane: when the selected report is `rows.cases.review` and `reviews.length > 0`, render before the report body (same slot as the run table): header `Test cases · <n>` + meta `Case review by <actorText(caseReviewer)>` (omitted when reviewer null), `CaseTable` (`RunTable.tsx`, columns `Case`, `Folder`, `Case review`; Title column omitted, DN1), then one `<p class="px-reports__note">` per non-empty note: `<id>: “<note>” <reviewer>, <timeText(review.at, now)>` (desktop). Mobile (`stacked`): row = id + chip, then the note; folder hidden; no separate note lines (design 06 Mobile). Text nodes only (R5.6). The case-review row only links once its attachment exists, so the card is reachable exactly when a case review was recorded with a report.
- **DS10 Line units (R6).** `annotate/blocks.ts` adds `parseDoc(html, parse = domBody): { blocks: DocBlock[]; units: Unit[] }` on the same inert `DOMParser` document (`parseBlocks` unchanged, R6.9). `Unit = { from; to }`; `DocBlock = Block & { first: number; count: number }` (its unit index span). Per depth-0 `div[data-l]`:
  1. Marked elements: every descendant with `data-sl` whose value matches `^(\d+)-(\d+)$`, `from <= to`, inside the block range (R6.8; others ignored). A marked element with marked descendants is a container and not a unit, except `<li>` (own text on its first line): drops `<ul>`/`<ol>`/`<table>`/`<code>`/`<blockquote>` wrappers whose children carry the lines (MIX: `code 31-34` -> spans 32, 33).
  2. Paragraphs: a depth-0 `<p>` (range = block `data-l`) or a `<p data-sl>` (its range): `n = count of "\n" in p.textContent`; IF `n + 1 === to - from + 1` THEN line units `from..to`: every text node is split at `"\n"`, each piece wrapped in `<span data-row="<unit>">`, a `"\n"` directly after a `<br>` is removed, every other `"\n"` becomes `<br>`; a line with no text piece -> paragraph falls back (no guess). ELSE the paragraph is one unit (its range) if it carries `data-sl`, else nothing (R6.2, R6.3).
  3. Units stamped `data-row="<global index>"`; block wrapper keeps `data-block="<block index>"`. No units found -> `count = 1`, the block itself is the unit (today, R6.4).
  `units` = all units in document order across blocks (flat list = gutter order = keyboard order).
- **DS11 Gutter layout (R6.1, R6.2).** Grid unchanged (`auto | 1fr`, one row per block). Block with one block-unit: today's button (label `gutterLabel(from, to)`, unchanged). Block with line units: gutter cell `.px-annotate__lines` (`position: relative`, `min-width` from `--px-gutter-ch` = digits of the last line + padding) holding one `<button data-row>` per unit, `position: absolute`, `top` set in a `useLayoutEffect` from `unitEl.getBoundingClientRect().top - cell.top` (first `[data-row=i]` in the block); re-run by a `ResizeObserver` on `.px-annotate__doc` (width, fonts). Button text `from`, `aria-label` `Line <n>` / `Lines <from> to <to>` (`unitLabel`, `annotate/text.ts`), `padding-block: 0` and `line-height` ≤ the code line height so stacked code lines never overlap. Same on mobile. Numbered paragraphs show each source line on its own visual line in this view only (DD3).
- **DS12 Selection and highlight (R6.5-R6.7).** `domRange`: anchor/focus -> `closest("[data-row]")` (unit) else `closest("[data-block]")` (its unit span); `snap(units, minIndex, maxIndex)` (today's function over the flat list). Gutter click/Enter/Space -> `snap(units, i, i)`; Shift+Arrow -> `extend(range, units, dir)` (one unit). Highlight: `useLayoutEffect` sets `data-on` (in range) / `data-note` (note intersects) on `[data-row]` elements inside block HTML (Preact never rewrites `dangerouslySetInnerHTML` with the same string); CSS backgrounds as today's `--on`/`--note` block classes; block-units keep today's classes. Note numbers sit on the first unit in document order intersecting the note. Notes saved with block ranges cover all units of the block (R6.7). Selection bar renders after the block containing `range.end`.
- **DS13 Drag text (R7).** `RuleCtx` gains `skips?: readonly Stage[]`; `invalid-transition`: `const s = ctx.item === null ? ctx.skips : (ctx.item?.skips ?? []); const p = s ? previous(ty, to, s) : null;` (item path unchanged; entry path with skips = item-path text; without = "Not from <from>"). `entryTargets = (e) => fromMoves(e.moves ?? [], null, e.skips)`; `fromMoves(..., skips?)` passes `{ item, skips }`. Only `move/flow.ts` and `text/rules.ts` change (Q1). No new import.
- **DS14 Seams (R8.3).** `seams.test.ts` rows: `ThreadView.title` `/\b(t|thread)\.title\b/` home `threads/title.ts#titleOf`; `.unread` `/\.unread\b/` home `threads/unread.ts`; `.findings` `/\.findings\b/` home `reports/model.ts#roundRow`; cap `/\b(review|qa)\.cap\b/` home `reports/model.ts#reviewCap`; `.caseReviews` home `reports/model.ts#reportRows`; `data-sl` `/data-sl/` home `annotate/blocks.ts`; `BoardEntry.skips` `/\be\.skips\b/` home `move/flow.ts`. Generated `api/*.ts` declare fields without a leading dot; no allow entries expected (checked at 4fc4838: no other match).

## Components and Interfaces

### Files (changed unless marked new)

| File | Change | Req |
|---|---|---|
| `web/src/threads/title.ts` | `titleOf` reads `t.title` | R1.1-R1.2 |
| `web/src/threads/ComposerStub.tsx` | `Draft.title`, `titleError`; `settle` routing; `dirty` | R1.6-R1.8 |
| `web/src/threads/Composer.tsx` | `submit` sets `Pending.title`; `off` adds title length | R1.4, R1.5 |
| `web/src/threads/send.ts` | `Pending.title`; post spread; `Sent.field` | R1.4, R1.6, R1.9 |
| `web/src/threads/NewThread.tsx` | Title `TextField`, helper moved | R1.3, R1.7 |
| `web/src/threads/text.ts` | `titleLong` | R1.5 |
| `web/src/threads/unread.ts` (new) | DS4 | R2 |
| `web/src/client/threads.ts` (new) | `markRead` | R2.13 |
| `web/src/threads/ThreadList.tsx`, `Thread.tsx`, `Post.tsx`, `threads.css` | DS6 | R2.1, R2.2, R2.8 |
| `web/src/reports/model.ts` | `found`, `reviewCap`, `reviews` | R3, R4, R5 |
| `web/src/reports/text.ts` | `findingsText`, `capMeta`, `roundOfText`, `TEST_CASES`, `caseReviewBy`, `CASE_COLUMNS`, `caseNote` | R3-R5 |
| `web/src/reports/ReportsTab.tsx`, `RunTable.tsx` (`CaseTable`), `reports.css` | DS7-DS9 | R3-R5 |
| `web/src/item/stages.tsx` | `ReviewCard` title and `found` | R3.1, R4.7 |
| `web/src/annotate/blocks.ts` | `parseDoc` | R6 |
| `web/src/annotate/AnnotateView.tsx`, `Selection.tsx`, `text.ts`, `annotate.css` | DS11-DS12 | R6 |
| `web/src/move/flow.ts`, `web/src/text/rules.ts` | DS13 | R7 |
| `web/src/seams.test.ts`, `web/src/client/http.test.ts` | DS14, pin `threads.markRead` | R8.3, R2.13 |
| `web/e2e/fake/server.ts`, `web/e2e/fake/fixtures.ts`, `web/e2e/fake/mix.ts` (new) | Fake (below) | R8.1 |
| `web/scripts/check-size.mjs`, `web/scripts/check-size.test.mjs` | caps (Bundle) | R9 |
| tests listed in Testing Strategy | | |

### Fake daemon (R8.1)
- **Mark read**: `POST /api/items/{id}/threads/{th}/read` -> 404 `{"not-found":{"id":…}}` unknown item or thread; 400 `{"bad-request":{"field":"upTo"}}` post not in thread; else mark = later of current and `upTo` (never back), 200 `ReadMark { item, thread, upTo: <mark> }`. Hooks `onMarkRead(fn)` (hold, destroy, refuse) and `markReads()` log.
- **Unread on read**: `GET /api/items/{id}` applies marks to fixture threads whose posts carry `unread` (post after mark stays as fixture says; at or before mark -> `false`; thread `unread` = any). Never marks on read. Own-post marking is done by test `onCommand` handlers that append the human post with `unread: false`.
- **Fixtures**: item `UNREAD` (two threads: one titled with an agent post `unread: true`, one `title: null`); review rounds with `findings` (3, 1, `null`) and `cap: 3` on `review`/`qa`; `caseReviews` (6 cases, one `changes-requested` with note) on the QA phase 1 item; board entries with `skips` (one entry whose invalid-transition target gives "Only after In Progress"); `MIX` rendered doc (below).
- **`data-sl` fixtures**: `web/e2e/fake/mix.ts` holds `MIX_LINES` = daemon `lines(MIX)` output, built from `MIX_TODAY` plus the 13 asserted fragments of `per_line_marks` (all 26 marks), and `BREAKS` docs from the `paragraph_breaks_match_source_lines` cases (`<p>` wanted strings in daemon `<div data-l>` wrappers), plus `mixDoc(mib)` that repeats `MIX_LINES` with shifted line numbers for the 1 MiB perf doc. Drift guard `web/src/annotate/mix.test.ts` reads `crates/pernix-api/src/markdown.rs` and asserts: every fragment and `<p>` case appears verbatim there, `unmarked(MIX_LINES) === MIX_TODAY` (port of the Rust `unmarked`), `data-sl=` count 26.

## Data Models

```ts
// threads/ComposerStub.tsx
type Draft = { body: string; title: string; needsReply: boolean; uploads: Upload[]; error?: string; titleError?: string };
// threads/send.ts
type Pending = { /* today */ title?: string };
type Sent = { thread?: string; error?: string; field?: "title" };
// threads/unread.ts (page lifetime)
const confirmed: Map<string /* item/thread */, string /* post id */>;
// reports/model.ts
type RoundRow = RoundView & { file: AttachmentView | null; found: string | null };
type CaseRow = { id: string; folder: string | null; verdict: Verdict; note: string | null };
// annotate/blocks.ts
type Unit = { from: number; to: number };
type DocBlock = Block & { first: number; count: number };
// text/rules.ts
type RuleCtx = { item?: ItemView | null; skips?: readonly Stage[] };
```

## Bundle (R9; measured 4fc4838 -> estimate; tasks measure, caps = measured + 128 under ruling (a))

| Cap | Cap now | Measured now | Expected growth | Cause |
|---|---|---|---|---|
| Entry | 40 960 (hard) | 39 974 | +20-40 B (≤ 40 014) | R7 `skips` pass-through; no new import or preload. Spec limit 40 300 |
| Group `src/threads/ThreadsTab.tsx` | 10 407 | 10 276 | +1 300-1 700 | `unread.ts`, `client/threads.ts`, Title field (+ shared `TextField` chunk 445), CSS |
| Group `src/threads/Composer.tsx` | 7 712 | 7 596 | +20-60 | `title` in submit / `off` |
| Group `src/reports/ReportsTab.tsx` | 7 265 | 7 132 | +500-800 | cap meta, findings, `CaseTable`, case texts (shared chunk part counted) |
| Group `src/item/stages.tsx` | 4 343 | 4 213 | +80-150 | title, `found` (shared reports chunk) |
| Group `src/annotate/AnnotateView.tsx` | 13 496 | 13 354 | +1 000-1 400 | `parseDoc`, unit gutter, highlight effect, CSS |
| Group `src/annotate/NoteEditor.tsx` | 7 469 | 7 347 | 0-40 | shared chunk shift only |
| Routes `/items/:id/threads`, `threads+compose` | 62 743, 67 507 | 62 616, 67 383 | follow groups | |
| Routes `/items/:id/reports`, `+stage`, `attachments/:at`, `+note` | 59 890, 61 651, 65 853, 70 856 | 59 762, 61 523, 65 694, 70 696 | follow groups | |

Untouched: item group (`ItemPage.tsx` 14 711), confirm, ConfirmDialog, dialogs, MoveTo, form, docs, attachments, upload (no R4 banner/Override change, DR5). Any entry byte beyond 40 300, or any static import added to the entry graph -> stop and ask (R9.2).

## Error Handling

1. **Mark-read fails** (offline guard, network, 400, 404, 503): markers stay as served; no toast, banner or loop; next mount or next served `t` re-evaluates (R2.9). 401 runs the shell session-ended flow (existing `call`).
2. **Mark-read 200 with an older `upTo`** (race with another tab): `confirmed` keeps the later mark (R2.10).
3. **Title refused 422** (`text` field `title`): error under Title, title and body kept, Post re-enabled (R1.6). Other refusals: today's error above the composer.
4. **Title too long locally**: field error, Post disabled; nothing sent.
5. **`data-sl` malformed or out of block range**: element ignored; paragraph rule mismatch: block range (R6.3, R6.8). Unit layout cannot be measured (element missing): button stays at `top: 0` of its block, still labelled and usable.
6. **Absent data** (older daemon): `title`, `unread`, `findings`, `cap`, `caseReviews`, `data-sl`, `skips` absent -> today's output, one unit test per seam (G2).

## Testing Strategy

Names extend requirements R10 table (tasks.md fixes final names). Paths relative to `web/`.

### Unit Testing (Vitest, node env, DOM stubs as `selection.test.tsx`)
- R1: `src/threads/model.test.ts` "titleOf uses the served title, first line as fallback"; `src/threads/composer.test.tsx` "new thread sends a trimmed title, omits an empty one", "title over 120 code points disables Post with the rule text", "title refusal shows under Title and keeps the draft", "retry resends the same title and key", "title text makes the tab dirty"; `src/threads/send.test.ts` "reply never carries title".
- R2: `src/threads/unread.test.ts` (new) "unreadPost and unreadThread from served unread and confirmed mark", "markTarget: newest served post on open, null when absent, offline, in flight or not later", "arrival while hidden waits for visible", "200 with an older upTo keeps the later mark", "failure does not resend until a new view"; `src/threads/threads.test.tsx` "unread row and post states, none when absent", "row clears only after the 200; post highlight held until remount".
- R3-R5: `src/reports/model.test.ts` "roundRow finding counts, none when null or running", "reviewCap from review.cap, null when absent", "case reviews in served order with folder and note"; `src/reports/reports.test.tsx` "Code Review card meta shows the served round cap, none when absent", "Test cases card for the case review report, stacked on mobile"; `src/item/stages.test.tsx` "Code Review stage title shows round of cap, plain title when cap absent", "stage rows show finding counts".
- R6: `src/annotate/blocks.test.ts` "data-sl lines and paragraph break rule, block range on mismatch", "containers drop, li keeps", "malformed or out-of-range data-sl ignored"; `src/annotate/mix.test.ts` (new) drift guard; `src/annotate/selection.test.tsx` "domRange snaps to line units, block fallback"; existing `range.test.ts` unchanged.
- R7: `src/move/flow.test.ts` "entry skips give the item-path refusal text" (table over fixture types, from, to, skips), "no skips keeps Not from"; `src/text/rules.test.ts` "ctx.skips".
- R8, R9: `src/seams.test.ts` new rows; `src/client/http.test.ts` pin `threads.markRead` (POST, `/api/items/it%2F1/threads/th%3A1/read`); `scripts/check-size.test.mjs` cap pins.

### Integration Testing
- Fake daemon contract: mark-read refusals and never-back in `e2e/fake.spec.ts` "mark-read route: 200, never back, 400 upTo, 404".

### End-to-End Testing (Playwright headless, both projects; fail on console error or CSP violation)
- `e2e/threads.spec.ts`: "new thread with a title shows it in the list and header"; "title refusal under Title"; "unread thread marked read on open" (one request, `upTo` newest served, row dot gone after 200, post highlight kept until another thread opens); "mark-read failure keeps markers"; "post arriving in a background tab is marked read on return" (`document.visibilityState` overridden to `hidden` + `visibilitychange`, live event adds an unread post, no request; set `visible`, one request); "agent viewer fixture (no unread) sends nothing".
- `e2e/reports.spec.ts`: "Code Review rounds show finding counts and round cap"; "QA phase 1 shows the per-case review table" (desktop note line, mobile stacked).
- `e2e/stages.spec.ts`: "03 Code Review · round 2 title shows round 2 of 3".
- `e2e/annotate.spec.ts`: "gutter numbers each list item and code line; note on one list item" (MIX: exact button label sequence, no two buttons overlap, select inside `qb` -> `Line 25`, note `lines {25,25}`, highlight only that item); "paragraph lines numbered; inline code paragraph keeps its block range".
- `e2e/drag.spec.ts`: "board drag refusal names the predecessor with skips".
- `e2e/a11y.spec.ts`: Unread text alternative, Title label and error description, unit gutter buttons keyboard path (Enter, Shift+Arrow by unit), no horizontal scroll 1440/393/320.
- `e2e/perf.spec.ts`: B7 drag re-measured; new "B14 annotate 1 MiB with marks: parseDoc + first gutter layout" median recorded (target ≤ 200 ms desktop; above 200 ms -> stop and ask the coordinator with numbers before changing the approach).
- Existing e2e: unchanged except Q1.

## Deviations

### From requirement text
- **DD1** R9.3 lists "compose group (Title field)": the Title field is in `NewThread.tsx`, a threads-group module; the compose group only adds `title` to `submit`.
- **DD2** R9.3 lists "item group (banner cap), confirm and dialogs groups (Override cap)": no change there (R4 T2-T10 unchanged, DR5).
- **DD3** R6.2 "beside the start of that line's text": in the annotation view a numbered paragraph shows each source line on its own visual line (soft breaks rendered as `<br>`), so each number sits beside its line. Docs tab and posts unchanged. No design frame (design 14 paragraphs are one line). Conditions (foreman msg_478afd197ba7): (a) a paragraph that falls back to its block range (break-rule mismatch) renders exactly as today in the annotation view, no span or `<br>` rewriting: unit `src/annotate/blocks.test.ts` "fallback paragraph html byte-identical to parseBlocks", e2e `e2e/annotate.spec.ts` "inline code paragraph renders as today with its block range"; (b) Docs tab, posts and Reports rendering stay byte-identical, `parseDoc` rewriting confined to the annotation view: unit `src/annotate/blocks.test.ts` "parseDoc is imported only by AnnotateView" (source scan) plus `src/docs/docs.test.tsx`, `src/threads/threads.test.tsx`, `src/reports/reports.test.tsx` "rendered html passed through unchanged", e2e `e2e/docs.spec.ts` "Docs tab, post and report html byte-identical to the served html" (innerHTML of `.px-md` equals the fixture html). Human notice: "In the annotation view, a paragraph whose source lines can be numbered now shows each source line on its own line, with its own line number; the Docs tab, threads and reports look as before."
- **DD4** R10 table test files: mark-read unit tests in new `src/threads/unread.test.ts`, not `model.test.ts` (the logic is in `unread.ts`).
- **DD5** R8.2 "existing e2e unchanged": five assertions on the `docBody` paragraph (lines 3-4) updated to the per-line gutter: `e2e/a11y.spec.ts:623`, `e2e/annotate.spec.ts:71,74,90,104`, `e2e/docs-lazy.spec.ts:203` (Q1 O1). The old assertions pinned the block-range gutter this spec replaces.

### New deviations (no design frame)
- **DN2** 03 Code Review stage row "3 findings · fixed in 2 commits": "fixed in N commits" not served; row shows "3 findings".

## Risks

- **RK1** `mutate: true` adds `Idempotency-Key` to mark-read. Checked: `crates/pernix-api/src/routes.rs` `mark_read` takes `Gate`, `Who`, path and body, no `Idem` extractor, so the header is ignored. Risk only if a later daemon adds one. A repeated or raced request is harmless (DS5).
- **RK2** Unit gutter layout depends on measurement; fonts or late images reflow. `ResizeObserver` on the doc covers both; e2e asserts no overlap on desktop and mobile.
- **RK3** 1 MiB doc: ~30 000 units -> one batched layout read; budget recorded by B14. Above 200 ms -> stop and ask the coordinator with numbers before changing the approach.
- **RK4** ci-recorder (parallel, `crates/`) may regenerate `web/src/api`; merge main when told (R8.4). The MIX drift guard reads `crates/pernix-api/src/markdown.rs`; a change there fails it loudly.

## Resolved questions

1. [x] **Q1 Existing e2e on the `docBody` paragraph (R8.2 vs R6.2).** Foreman msg_478afd197ba7 (verbatim): "approve design.md. Q1: O1 (update the five assertions to the per-line gutter, record the R8.2 deviation; the old assertions pinned the behaviour this spec replaces). DD3 accepted for the annotation view only, with two conditions: a paragraph that falls back to its block range (break-rule mismatch) renders exactly as today, and the docs tab, posts and reports rendering stay byte-identical (test both). List DD3 for the human notice with a one-line description of what they will see. DD1, DD2, DD4, DN2 accepted. Mark-read: since the daemon ignores the idempotency key, state why a repeated or raced request is harmless (never moves back) and pin it. B14 above 200 ms -> ask me with numbers before changing the approach." Recorded as DD5, DD3 conditions, DS5, RK1, B14.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-25-api-gaps-2/` (design "Text tables note for the web spec", DS9-DS10, closeout sections 5-6), `docs/specs/2026-11-23-threads-docs-ui/` (DS5, closeout review-fix (c)), `docs/specs/2026-11-24-docs-reports-ui/` (DS7, DS10-DS11, DS15), `docs/specs/2026-11-25-api-switch/` (DR1, DN4), `docs/specs/2026-11-25-entry-diet/closeout.md` (caps)
- Designs: `design/INDEX.md` 03 "Code Review · round 2", 05 (Thread list, Open thread your turn, New thread), 06 (all states), 14 (all states); `design/build/sheets_c.py` (Thread row and post Unread); `design/screens/item/build/p3_detail.py`, `p5_threads.py`, `p6_reports.py`, `p14_annotate.py`
- Daemon: `crates/pernix-api/src/markdown.rs` (`per_line_marks`, `paragraph_breaks_match_source_lines`, `MIX`, `MIX_TODAY`)
