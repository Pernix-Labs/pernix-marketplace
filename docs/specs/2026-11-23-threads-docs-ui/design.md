---
status: approved
createdAt: 2026-11-23T14:27:43Z
updatedAt: 2026-11-23T14:33:28Z
approvedAt: 2026-11-23T14:33:28Z
---

# Design: Threads and attachments (item page)

**Spec ID:** 2026-11-23-threads-docs-ui
**Requirements:** [requirements.md](./requirements.md) (approved; PR A scope: R1-R9, R14-R16)

## Overview

Item page gains a Threads tab and an Attachments card, both behind `import()`; uploads load on gesture. `item/panels.tsx` (item group) holds one memoised loader per lazy part and one `Panel` that renders skeleton, error + Retry, then the part. Threads tab (`web/src/threads/`) reads `ItemView.threads`, keeps unsent posts in a page-lifetime queue (Sending/Failed, one idempotency key per action), and writes through `client.command`. Reading a thread never loads the editor: the composer is a plain field in the threads group that loads the composer group (`threads/Composer.tsx` + `editor/` + upload hooks) on first focus or on New thread / Start a thread, keeping any text typed before the load. Attachments card (`web/src/attach/AttachmentsCard.tsx`) lists `ItemView.attachments`; upload module (`web/src/attach/upload.tsx`) stages bytes (`client.upload`) and is shared by composer, card and item-form description editor. The item-form markdown editor moves to `web/src/editor/` (working assumption O1, Budgets) and gains image hooks. Every uploaded file reaches the DOM only as `<img src={attachmentUrl}>` (png, jpeg, gif, webp) or a download link (D13). No new route, no new dependency, no generated-type edit.

## Rulings and working assumptions

- **Requirements gate (approved):** Q1 PR A only; Q2 title = first line of first post (D11); Q3 description images on edit only, create shows disabled image button + helper from `form/text.ts`; Q4 new caps proposed here with measured numbers, no existing cap raised; Q5 a-d to api-gaps, e indeterminate progress (D3); uploads: limits from daemon refusal only, sanitised display, SVG/HTML no-script test.
- **Cap conflict (measured, asked msg_ecaea63ca4da, pending human):** empty shells already exceed the item group cap (9 650 > 9 630) and leave the form group 83 B (Budgets). Every option raises at least one existing cap, against Q4. Foreman (msg_1f92d9fc792a): design on **O1** (shared editor in `web/src/editor/`) as working assumption; the existing-cap change is its own first task (task 0), dispatched only after the human's sentence arrives; no cap or `check-size.mjs` edit before it.
- **Design gate (foreman, approved with conditions; record):** budgets provisional until the human answers thread th_9956dddbbe. C1 task 1 re-measures and sets each new cap at measured + margin, never above its proposal; over -> stop and ask. C2 threads route must not pay for the editor up front: composer editor lazy (DS6), check prints read path and compose path. C3 test: Failed post -> reload and tab close show the leave guard; nothing in localStorage/sessionStorage. C4 attachment headers confirmed from the daemon (Integration Points). Task 0 (existing caps) held until the foreman's nudge.

## Code Reuse Analysis

### Existing Components to Leverage
- **`item/ItemPage.tsx`**: tab row, layout, `useItem` (`view`, `set`, `fresh`); gains Threads tab, mobile tab row, two `Panel` slots.
- **`item/lazy.tsx` pattern (DS18/DS19)**: memo cleared on rejection, prefetch once, swallow failure; copied into `item/panels.tsx` as one generic `part()` factory (two parts share it).
- **`item/useItem.ts`**: event re-read 300 ms (DS10), `set(Applied.itemView, events)`, `fresh()`.
- **`form/MarkdownEditor.tsx`**: moves to `editor/MarkdownEditor.tsx` (O1); `wrap`/`prefix`, toolbar, Write/Preview, `client.render` single flight, `editor.css`, toolbar icons (`form/icons.ts` -> `editor/icons.ts`).
- **`form/guard.tsx`** `useLeaveGuard`, `Discard`: move to `ui/guard.tsx` (with its 4 strings) so threads and form share one guard (R9.5); form imports from there.
- **`ui/MarkdownHtml.tsx`**: only insertion path for `bodyHtml` (and preview HTML).
- **`client/routes.ts`**: `command`, `upload`, `attachmentUrl`, `render`. No new client function.
- **`client/http.ts`**: `Result`/`Fail`; offline gate sends nothing; 401 -> shell session ended.
- **`live.ts`**: `useLive()` (`writable`), `useBoard()` (cite titles).
- **`router.ts`**: `navigate`, `Link`, `useRoute().url` (query `thread`), `setLeaveGuard`.
- **`text/rules.ts`** `ruleText` (exhaustive), **`text/history.ts`** `actorText`, `time.ts` `age`/`useNow`.
- **`ui/*`**: `Tabs` (gains nothing: `count` exists), `Avatar`/`LOGOS`, `FlagChip`, `Button`, `IconButton`, `Checkbox`, `EmptyState`, `ErrorPage`, `Banner`, `Overlay`, `Skeleton`, `toasts.toast`, `media.useMobile`, tokens.
- **`e2e/fake/server.ts`, `fixtures.ts`, `test.ts`**: extended (below); CSP + console-error fixture reused.

### Integration Points
- **engine-api**: `POST /api/items/{id}/commands` `open-thread` (`NewPost`), `reply {thread, post}`, `resolve-thread {thread, note: null}`, `reopen-thread {thread}`, `add-attachment` (`NewAttachment`) -> `Applied` (`events[].detail.op`: `thread-opened {thread, post}`, `post {thread, post}`, `attachment-added <id>`); `POST /api/items/{id}/uploads` (raw body, `Content-Type` from `File.type`) -> `Staged`; `GET .../attachments/{at}` (bytes; images inline, `Other` media `Content-Disposition: attachment`).
- **Attachment response headers (C4, read from `crates/`, confirmed):** `GET .../attachments/{at}` (`crates/pernix-api/src/routes.rs:765-789`) sets `Content-Type` + `Content-Disposition` per `MediaType`: png/jpeg/gif/webp -> `image/*`, `inline` (`:773-776`); markdown -> `text/plain; charset=utf-8`, `inline` (`:777`); every other type, incl. SVG (`image/svg+xml` parses to `Other`, `crates/pernix-api/src/upload.rs:26-32`) and HTML -> `Content-Type` as uploaded, `attachment` (`:778`, `:787`). `router()` wraps every response in `secure` (`routes.rs:222`, `:229-231`) -> `headers::apply` (`crates/pernix-api/src/headers.rs:10-22`): `X-Content-Type-Options: nosniff`, `Content-Security-Policy: default-src 'self'`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Cache-Control: no-store`. No client workaround needed. Gap (not blocking): no Rust test pins the per-media disposition (`headers.rs:28-41` tests `apply` only); the e2e fake mirrors these headers; candidate for api-gaps.
- **Daemon security already merged**: CSP `default-src 'self'` on every response; markdown renderer turns raw HTML into text and allows `<img>` only for this item's attachment routes; post images refused unless image media (`image-rejected`).
- **api-gaps (P53, later)**: thread title (Q2) -> `threads/model.ts` `titleOf` only; unread (Q5a) -> no seam needed now.

## Architecture

```mermaid
graph TD
  Routes[routes.ts ItemTab: undefined, history, threads -> ItemRoute] --> Item[item/ItemPage.tsx item group]
  Item --> Panels[item/panels.tsx part, Panel, prefetch]
  Panels -. "import()" .-> Threads[threads/ThreadsTab.tsx read path: list, thread, posts, ComposerStub]
  Panels -. "import()" .-> Card[attach/AttachmentsCard.tsx]
  Card -. "import() on Add file / image click" .-> Up[attach/upload.tsx upload, UploadRow, ImageView, display]
  Threads -. "import() on composer focus / New thread" .-> Comp[threads/Composer.tsx compose group]
  Comp --> Ed[editor/MarkdownEditor.tsx]
  Comp --> Up
  Threads --> Guard[ui/guard.tsx]
  Threads --> Queue[threads/send.ts pending posts, keys]
  Queue --> Client[client.command]
  Up --> Upload[client.upload, client.command add-attachment]
  Form[form/MainPanel.tsx] --> Ed
  Form -. "import() on image gesture (edit only)" .-> Up
  Form --> Guard
  Threads --> Html[ui/MarkdownHtml.tsx]
```

### Reply flow

```mermaid
sequenceDiagram
  participant U as User
  participant C as Composer
  participant Q as send.ts
  participant A as API
  U->>C: Reply
  C->>Q: enqueue {thread, body, needsReply, images}, key = uuid
  Q-->>C: pending Sending (shown under posts), composer cleared
  Q->>A: POST commands reply, Idempotency-Key = key
  alt 200 Applied
    Q->>Q: drop pending; useItem.set(itemView, events) or fresh()
  else rule refusal
    Q->>Q: drop pending
    Q-->>C: restore text + images, error above composer
  else network / offline / 5xx
    Q-->>C: pending Failed + Retry (same key, same body)
  end
```

### Design decisions

- **DS1 Lazy parts (R1.3-R1.5, C2).** `item/panels.tsx` (item group): `part(load)` returns `{ load(), prefetch() }` with memo cleared on rejection and prefetch once per session, failure swallowed. Parts: `threads` (`import("../threads/ThreadsTab")`), `attachments` (`import("../attach/AttachmentsCard")`). `Panel({ of, props, label })`: `Skeleton` block with `aria-busy` while loading; on rejection Error state (`ErrorPage` small, title "Can't load this tab" for Threads, "Can't load attachments" for the card) + Retry (re-calls `load()`); then the part. No idle prefetch. Threads tab link: `onPointerEnter`/`onFocus` -> `threads.prefetch()` (module-level handler). Card loads when Overview renders (counted in `/items/:id`, Q4). The composer group is a third lazy part, owned by the threads group (DS6), not by `item/panels.tsx`.
- **DS2 Tabs (R1.1, R1.2).** Desktop `Tabs`: Overview, Threads (`count` = `view.threads.length`), History. Mobile: `Tabs size="touch"` row Overview, Threads; History stays at end of Overview. No Docs/Reports entries. `routes.ts` `ItemTab`: `tab` undefined, `history` or `threads` -> `ItemRoute`; `docs`, `reports`, `assignments` keep the W1 placeholder; `annotate` route unchanged (D12).
- **DS3 Thread model (R2, D1, D11).** `threads/model.ts`, pure: `titleOf(t)` = first non-empty line of text content of `posts[0].bodyHtml` (parsed with `DOMParser` into an inert document, `textContent`; never inserted), fallback "Thread <id>"; `excerpt(t)` = `<actorText(latest.author)>: <first line of latest post text>`; `turnOf(t, flags)` -> `"you"` when a `flags` entry has `reason["thread-turn"] === t.id`, `{ agent: string }` when the latest non-system post is human with `needsReply`, the agent name taken from the item's latest agent author in that thread (none -> "Agent's turn"), else `null`; `sortThreads(ts)` = open first, then latest post `at` desc, then id. Seam for api-gaps title: `titleOf` only.
- **DS4 URL state (D9).** `ThreadsTab` reads `thread` from `useRoute().url` query; `new` or a thread id; unknown id -> list + "Pick a thread" (desktop) / list (mobile) and `navigate(?thread removed, {replace})`. Row activation -> `navigate("/items/<id>/threads?thread=<tid>")`. Mobile: `thread` present -> thread screen with back link "Threads" to the list URL.
- **DS5 Pending posts (R3.3-R3.6, R4.2-R4.3).** `threads/send.ts` module store keyed by item id: `Pending = { key, thread: string | "new", body, needsReply, images: Ready[], state: "sending" | "failed", at }`. `send(id, p, set, fresh)`: `client.command(id, kind, p.key)`; 200 -> remove, `set(itemView, events)` when `itemView` else `fresh()`; new thread id = `events` op `thread-opened.thread` (fallback: thread in the new view absent from the old view) -> `navigate(?thread=<id>, {replace})`. Rule refusal -> remove, return `{ restore: p, error: ruleText(e) ?? e.message }` to the composer. Network/offline/5xx -> `failed`; Retry resends the same `key` and body; `replayed: true` counts as 200. Dirty: any pending post (Sending or Failed) makes the tab dirty for the leave guard (DS6), so reload, tab close and in-app navigation warn while a post is unsent. Nothing is written to `localStorage`, `sessionStorage` or IndexedDB: pending posts and drafts live only in memory (C3). Shown: pending posts of the open thread render after its real posts with Sending/Failed state; a pending post is hidden once a real human post in that thread has the same body and `at >= p.at` (event re-read raced the 200). Store lives for the page session (survives tab switches), cleared on success.
- **DS6 Composer, lazy editor (R3.2, R3.8, R6, R9.5, C2).** Two parts. `threads/ComposerStub.tsx` (threads group): a native `<textarea>` styled as the 06.4 editor box (label "Reply" / "Message", placeholder per 05, `rows=3`), no toolbar; it holds the draft until the editor arrives. First `focus` or `input` in the stub, or activation of New thread / Start a thread, calls `composer.load()` (`part()` pattern: memo cleared on rejection, `prefetch()` on `pointerenter` of the stub and New thread). Loaded -> `threads/Composer.tsx` (compose group) replaces the stub with the same draft text, focus and caret (selection copied), then renders `MarkdownEditor` (`item` = id, `onFiles` -> upload), image rows (`UploadRow`), `Checkbox` "No reply needed" (`needsReply: !checked`), Primary "Reply"/"Post" disabled while body empty, any upload `uploading`, read-only, or shell `writable` false (hint "Reconnect to send."). Loading: stub stays editable, `aria-busy` on the composer box. Failure: stub stays with the draft, inline error "Can't load the editor" (`role="alert"`) + Retry (re-calls `load()`); no send button until loaded. Drafts `{ body, needsReply, uploads }` per thread key in a page-lifetime in-memory map shared by stub and composer (R3.8). Dirty = any draft body non-empty, any upload present, or any pending post of this item (DS5) -> `useLeaveGuard(true)` (`ui/guard.tsx`, threads group: guard must work before the editor loads); tab change inside the item goes through `navigate`, so the same guard covers it; `beforeunload` covers reload and tab close.
- **DS7 Upload module (R6, R7.3, R8, D3, D4, D5).** `attach/upload.tsx`: `type Upload = { id: string; file: File; state: "uploading" | "done" | "failed"; staged?: Staged; error?: string }`. `start(item, file, onChange)`: `client.upload(item, file, file.type, key)` with one key per upload; 200 -> `done` + `staged`; failure -> `failed` with `uploadError(fail)`: `too-large {limit}` -> "<size> · limit is <limit>" (sizes formatted by `bytes()`), rule `image-rejected`/`attachment-too-large`/`body-too-large` -> `ruleText`, `bad-request` -> `Error.message`, network -> "Couldn't upload." No client check of type, extension or size (R6.6). `toNew(u)` -> `NewAttachment { name: file.name || "pasted-image.<ext from staged.media>", media, size, hash, lines }`. `addFile(item, u, key)` -> `add-attachment` command; attachment id = `events` op `attachment-added`. `UploadRow` renders name, size, state (indeterminate `role="progressbar"` while uploading; `role="alert"` + Retry + Remove when failed; Remove when done). Pasted images show name + size only (no `blob:`).
- **DS8 Image display (R6.4, R7.2, R7.5, D12, D13).** `attach/display.ts`: `isImage(media)` true only for `"png" | "jpeg" | "gif" | "webp"`; `display(a)` -> `"image"` or `"download"`. Image thumb `<img src={attachmentUrl(id, a)} alt={name} loading="lazy">`; activation opens `ImageView` (`Overlay` with `<img>` at natural size, max viewport, Escape closes, focus returns). Every other attachment (markdown included) -> `<a href={attachmentUrl} download={name}>`. No `innerHTML` of bytes, `iframe`, `object`, `embed`, `data:`/`blob:` URL, `target` navigation to a non-image. Post images: `PostView.images` ids resolved against `view.attachments`; an id whose attachment is not an image (cannot happen today: daemon refuses) renders as download.
- **DS9 Attachments card (R7).** `attach/AttachmentsCard.tsx`: panel "Attachments" with count meta; rows newest first: media icon (`Icon` image/file/doc by `display`), name, `bytes(size)`, `actorText(by)` + `age(at)`, origin line "from thread <titleOf>" as `Link` to `?thread=<id>` when `origin.post`. "Add file" (Secondary, writable only) -> hidden `<input type="file">` -> `import("./upload")` -> `start` -> `addFile` -> `set(itemView, events)`; rows for in-flight uploads inside the card. Empty: "No attachments yet." The card group holds list rendering only; upload code and `ImageView` load on first gesture.
- **DS10 Description images (R8, D5, Q3).** `editor/MarkdownEditor.tsx` props: `label`, `placeholder`, `helper`, `onFiles?: (f: File[]) => void`, `imageOff?: string`. Toolbar gains image button (06.4 icon) when `onFiles` or `imageOff` is set: enabled with `onFiles` (opens file chooser, `accept` not set: no client type rule), disabled with `imageOff` as `aria-describedby` helper. Paste/drop with files: `onFiles` present -> `preventDefault` + `onFiles(files)`; absent -> `preventDefault`, text unchanged (today's behaviour). Form edit: `onFiles` -> `import("../attach/upload")` -> per file `start` -> `addFile` -> insert `![<name>](<attachment id>)` at the selection saved when the gesture began; rows render under the editor via the loaded module's `UploadRow`; helper "Markdown. Paste or drop images." plus "Images are added to the item when they upload." under the rows. Form create: `imageOff` = `IMAGES_AFTER_CREATE` ("Add images after the item is created.", `form/text.ts`). `Applied.itemView` from `add-attachment` is not merged into form values (only `attachments` changed; DS10 of item-form keeps user values).
- **DS11 Resolve and reopen (R5).** Thread header: open + writable -> Secondary "Resolve" -> `resolve-thread {thread, note: null}`; resolved -> "Resolved by <actorText> · <age>" and, writable, "Reopen" -> `reopen-thread`. One key per action; busy while in flight; 200 -> `set`; refusal or failure -> Error toast (`ruleText` / "Couldn't resolve. Try again."). Composer read-only on resolved threads.
- **DS12 Read-only (R9).** `ro = status === "done" || status === "abandoned" || !view.writable`. `ro` hides New thread, Start a thread, Resolve, Reopen, Add file, image button, composer send; composer shows the 05 Read-only state; `!view.writable` adds Info banner "This item is on another login's board. It can't be changed here." above the thread view and the card. Shell `writable` false: buttons disabled with "Reconnect to send.", drafts and uploads kept, nothing auto-sent.
- **DS13 Posts (R3.1).** `threads/Post.tsx`: `article` labelled "<author>, <time>"; Human "You"; Agent `Avatar` logo per K26 (name dropped beside a logo), meta desktop "<handle> · <time>", mobile time; System meta "<time> · daemon". Body `MarkdownHtml html={bodyHtml}`. "No reply needed" mark on agent posts with `needsReply: false`. `cites` -> `Item cite` `Link`s (title from `useBoard()` entry, id only when absent). Images per DS8.
- **DS14 Live (R3.7).** `useItem` re-read on events updates `view`; tab components derive everything from `view` + module stores, so drafts, pending posts and scroll survive. New posts in the open thread announced via a polite live region ("New post from <author>"), only for posts whose id was not in the previous render.
- **DS15 Text (R14).** `threads/text.ts` and `attach/text.ts` hold group-only strings (05/03/07 verbatim). Exhaustive switches ending in `assertNever`: `ThreadStateView` (open / resolved), `MediaType` (`mediaText`, `display`), `ActorView` via existing `actorText` (post author uses its own switch for "You"/logo/system). Refusals via `ruleText`. Nothing added to `text/rules.ts` or `text/labels.ts` (entry chunk).
- **DS16 Shared editor (O1, C2).** Form imports the editor statically (form group, as today); threads reaches it only through the compose group (DS6), so the threads read path never fetches it. `editor/MarkdownEditor.tsx`, `editor/icons.ts`, `editor/editor.css` moved from `form/` with `git mv`; Write/Preview/Retry/preview texts move into `editor/text.ts`; label, placeholder, helper become props; `editor.test.ts` moves with it. Form `MainPanel` passes description label, placeholder, helper. No behaviour change for the form beyond DS10.

## Components and Interfaces

### Files

| Path | Group | Purpose |
|---|---|---|
| `web/src/routes.ts` | entry | `ItemTab` adds `threads` (DS2) |
| `web/src/item/ItemPage.tsx` | item | tabs, mobile tab row, `Panel` slots (DS1, DS2) |
| `web/src/item/panels.tsx` | item | `part`, `Panel`, `threads`, `attachments` (DS1) |
| `web/src/threads/ThreadsTab.tsx` | threads | split view, URL state, empty states (DS4) |
| `web/src/threads/ThreadList.tsx`, `Thread.tsx`, `Post.tsx`, `ComposerStub.tsx`, `NewThread.tsx` | threads | 05 read parts, stub field, `composer` part loader (DS6, DS11, DS13) |
| `web/src/threads/Composer.tsx` | compose (lazy, dynamic entry) | editor, image rows, No reply needed, send (DS6) |
| `web/src/threads/model.ts` | threads | DS3 pure functions |
| `web/src/threads/send.ts` | threads | DS5 pending queue |
| `web/src/threads/text.ts`, `threads.css` | threads | DS15, styles |
| `web/src/attach/AttachmentsCard.tsx`, `attach.css` | attachments | DS9 |
| `web/src/attach/upload.tsx`, `display.ts`, `ImageView.tsx`, `text.ts`, `upload.css` | upload (shared with threads) | DS7, DS8 |
| `web/src/editor/MarkdownEditor.tsx`, `icons.ts`, `text.ts`, `editor.css` | shared (form + compose) | DS16, DS10 hooks |
| `web/src/ui/guard.tsx` | shared (form + threads read path) | moved `useLeaveGuard`, `Discard` |
| `web/src/form/MainPanel.tsx`, `form/text.ts`, `form/guard.tsx` (removed) | form | DS10 wiring, `IMAGES_AFTER_CREATE` |
| `web/scripts/check-size.mjs`, `check-size.test.mjs` | build | task 0 (existing caps, human ruling, held until foreman nudge); task 1 new group caps + routes `/items/:id/threads` (read) and `/items/:id/threads+compose` (Budgets) |
| `web/e2e/fake/server.ts`, `fixtures.ts` | test | `onUpload(fn)`, attachment bytes per id with daemon headers, fixtures `thread(...)`, `post(...)`, `attachment(...)` |
| `web/e2e/threads*.spec.ts`, `attachments.spec.ts`, `upload-safety.spec.ts`, `form-images.spec.ts`, `perf.spec.ts`, `budget.spec.ts`, `a11y.spec.ts` | test | Testing Strategy |

### Key interfaces

```ts
// item/panels.tsx
export type Part<P> = { load(): Promise<(p: P) => JSX.Element>; prefetch(): void };
export function part<P>(f: () => Promise<(p: P) => JSX.Element>): Part<P>;
export const threads: Part<TabProps>;
export const attachments: Part<TabProps>;
export type TabProps = { view: ItemView; set: (v: ItemView, e?: EventView[]) => void; fresh: () => Promise<ItemView | null> };
export function Panel<P>(p: { of: Part<P>; props: P; failed: string }): JSX.Element;

// threads/ComposerStub.tsx (threads group)
export const composer: Part<ComposerProps>; // import("./Composer")
export type ComposerProps = { item: string; thread: string; draft: Draft; onDraft(d: Draft): void; selection: [number, number]; io: TabProps };
export type Draft = { body: string; needsReply: boolean; uploads: Upload[] };

// threads/model.ts
export function titleOf(t: ThreadView): string;
export function excerpt(t: ThreadView): string;
export function turnOf(t: ThreadView, flags: Flag[]): "you" | { agent: string | null } | null;
export function sortThreads(ts: ThreadView[]): ThreadView[];

// threads/send.ts
export type Pending = { key: string; thread: string; body: string; needsReply: boolean; images: NewAttachment[]; state: "sending" | "failed"; at: number };
export function pendingFor(item: string, thread: string): Pending[];
export function send(item: string, p: Pending, io: TabProps): Promise<{ thread?: string; restore?: Pending; error?: string }>;

// attach/upload.tsx
export type Upload = { id: string; file: File; state: "uploading" | "done" | "failed"; staged?: Staged; error?: string };
export function start(item: string, file: File, on: (u: Upload) => void): Upload;
export function toNew(u: Upload): NewAttachment;
export function addFile(item: string, u: Upload, key: string): Promise<Result<{ at: string; applied: Applied }>>;
export function UploadRow(p: { u: Upload; onRetry(): void; onRemove(): void }): JSX.Element;

// attach/display.ts
export function isImage(m: MediaType): boolean;
export function display(a: AttachmentView): "image" | "download";

// editor/MarkdownEditor.tsx (moved; new props)
export function MarkdownEditor(p: { value: string; onInput(v: string): void; item: string | null; label: string;
  placeholder: string; helper?: string; error?: string; readOnly?: boolean; onFiles?: (f: File[]) => void; imageOff?: string }): JSX.Element;
```

## Data Models

No new wire model. Nothing persisted in browser storage (C3). Local: `Pending` (module store per item, page session), drafts map per thread key (page session), `Upload` (component state), `Part` memo (module).

## Budgets (K18)

### Measured (main 64cc7ed, throwaway build in this worktree, pnpm 12.18.0, `check-size.mjs`, reverted)

| Part | Baseline | Empty shells | O1 shells (shared editor, empty composer) | Cap today |
|---|---|---|---|---|
| Entry | 40 764 | 40 802 | 40 827 | 40 960 |
| Item group | 9 255 | 9 650 (over by 20) | 9 697 (over by 67) | 9 630 |
| Form group | 16 161 | 16 301 | 17 000 (over by 616) | 16 384 |
| Move to / dialogs | 4 835 / 2 323 | 4 845 / 2 330 | 4 846 / 2 332 | 5 073 / 2 668 |
| Threads group | — | 145 | 4 017 | none |
| Attachments group | — | 151 | 150 | none |
| Upload group | — | 96 | 96 | none |
| Route `/items/:id` | 50 019 | 50 603 | 50 674 | 53 248 |
| Route `/items/:id/threads` | — | 50 597 | 53 474 | none |
| Routes `/items/new`, `/items/:id/edit` | 56 925 | 57 103 | 57 827 | 57 344 |

Shells: `item/panels.tsx` (part + Panel, 2 loaders), Threads tab link, `routes.ts` threads, empty `ThreadsTab`/`AttachmentsCard`, `upload.ts` calling `client.upload`, form editor paste trigger `import("../attach/upload")`. O1 adds `editor/MarkdownEditor.tsx` (form text split out) imported by form and threads. Tried and rejected: `HistoryList` lazy to free item bytes (item group 9 713: its deps became a shared chunk counted twice). Note: form group baseline is 16 161, not the brief's 15 754 (223 B headroom).

### Options for existing caps (asked msg_ecaea63ca4da; human ruling pending)

| Option | Item group | Form group | Form routes | Cost |
|---|---|---|---|---|
| **O1 (working assumption)** shared `editor/` | 9 630 -> 10 240 | 16 384 -> 17 920 | 57 344 -> 58 880 | one editor; per-file gzip split cost in form (+839 B) |
| O2 threads editor copy | 9 630 -> 10 240 | 16 384 -> 17 408 | 57 344 -> 58 112 | two editors to maintain (~2.2 KB duplicated in threads group) |
| O3 O2 + defer R8 description images | 9 630 -> 10 240 | unchanged | unchanged | amends approved R8; DV1 stays |

Item group raise is unavoidable in every option: tab loader + Panel must live in the item group; entry has 158 B left.

### Estimates and proposed new caps (O1, lazy composer; provisional until the human answers th_9956dddbbe)

Task 1 re-measures and sets each new cap at measured + margin (512 B, or 1 024 B for groups over 8 KiB), never above the proposal below; anything over a proposal -> stop and ask the foreman with numbers. Method: item-form's measured ratios (JS 0.19-0.20 gzip per source char, CSS 0.28), shared chunks counted in every group that imports them (DS18 accounting).

| Part | Estimate | Proposed cap |
|---|---|---|
| Item group: shell 9 697 + mobile tab row, threads count, prefetch handler (~600 chars) | ~9 820 | 10 240 (existing, task 0) |
| Form group: O1 shell 17 000 + image button, `imageOff`, `onFiles` wiring, insert, `IMAGES_AFTER_CREATE`, `ui/guard.tsx` split (~2 400 chars) | ~17 450 | 17 920 (existing, task 0) |
| Form routes: entry + form group | ~58 280 | 58 880 (existing, task 0) |
| Threads group, read path (C2): own JS without composer (~24 000 chars: tab, list, thread, post, stub, new thread shell, model, send, text) ~4 600 + `threads.css` (~2 400) ~700 + MarkdownHtml shared 1 067 (measured) + `ui/guard.tsx` shared ~350 + `display.ts` ~100 + `composer` loader ~150 | ~7 000 | 8 192 (was 13 312) |
| Compose group (`threads/Composer.tsx` dynamic entry): editor shared chunk 2 217 + `editor.css` 492 (both measured, O1 shells) + Composer own (~5 500 chars) ~1 100 + composer CSS ~150 + upload shared ~1 500 | ~5 450 | 6 144 (new) |
| Attachments group (list only; upload and ImageView on gesture): ~6 000 chars JS ~1 150 + CSS ~250 | ~1 400 | 2 048 |
| Upload group (upload state, UploadRow, ImageView, display, text, CSS, ~7 000 chars) | ~1 500 | 2 048 |
| Route `/items/:id` = entry + item + attachments | ~52 050 | 53 248 (existing, unchanged) |
| Route `/items/:id/threads` read path = entry + item + threads | ~57 650 | 59 392 (new; well under 64 512) |
| Route `/items/:id/threads+compose` compose path = read path + compose group | ~63 100 | 64 512 (the proposal the human was told) |
| Entry | ~40 830 | 40 960 (existing, unchanged) |

Fallback without a new ask: attachments over 2 048 -> media icon map moves into the upload group. Entry over, any existing cap over its ruled value or a new group over its proposed cap by more than margin -> stop and ask with numbers. Never edit an existing cap without the human ruling quoted in the commit.

| Id | Budget | Local | CI | Test |
|---|---|---|---|---|
| B1 | `check-size.mjs`: entry, every group, every route incl. read and compose lines for `/items/:id/threads` | caps above | same | build |
| B8 | Idle `/board`, `/items/:id` 120 s; idle `/items/:id/threads?thread=<id>` 120 s | 0 `/api/*`; 0 threads/upload chunk fetch on item; 0 compose/editor chunk fetch while only reading | same | `budget.spec.ts` extended |
| B12 | Warm Threads chunk (prefetched by hover): tab click -> thread list painted (`pernix:threads-click` -> `pernix:threads-paint`) | <= 100 ms | <= 600 ms | `perf.spec.ts` |
| B13 | Reply click -> Sending post painted | <= 50 ms | <= 300 ms | `perf.spec.ts` |

## Error Handling

| Scenario | Handling | User impact |
|---|---|---|
| Threads or Attachments chunk fails | `Panel` error, memo cleared (DS1) | "Can't load this tab" / "Can't load attachments" + Retry |
| Compose chunk fails (first focus / New thread) | stub keeps draft, memo cleared (DS6) | "Can't load the editor" + Retry; draft kept; no send until loaded |
| Upload chunk fails on gesture | toast Error, memo cleared | "Couldn't start the upload. Try again." |
| Reply/Post network, offline, 5xx | pending `failed` (DS5) | post stays, "Couldn't send. Retry"; same key |
| Reply/Post rule refusal (`thread-resolved`, `body-too-large`, `image-rejected`, `unknown-item`) | pending removed, text + images restored | refusal text above composer |
| Reply 200 `replayed: true` | success | post shown once |
| Upload refused (`too-large`, `image-rejected`, `attachment-too-large`, `bad-request`) | row `failed` with daemon numbers (DS7) | "<size> · limit is <limit>" + Retry/Remove; text kept |
| `add-attachment` refused or failed | row `failed`; description not changed | row error + Retry (same key) |
| Resolve/Reopen refused or failed | Error toast (DS11) | thread unchanged |
| 401 | shell session ended | drafts and pending kept in memory |
| Shell `writable` false | send disabled, "Reconnect to send." | nothing auto-sent |
| Item Done/Abandoned or other login | DS12 read-only | readable, no actions |
| Unknown `?thread=` | list + Pick a thread, URL cleaned | no error |
| Unknown future variant | `assertNever` fallback text | plain text, no crash |

## Testing Strategy

### Unit Testing (Vitest)
- `threads/model.test.ts`: `titleOf` (markdown heading, code, empty first post, HTML entity text, fallback); `excerpt`; `turnOf` (thread-turn flag, human needsReply latest, system post ignored, agent `needsReply: false`, resolved); `sortThreads`.
- `threads/send.test.ts` (fake client): dirty true while any pending is Sending or Failed; 200 drops pending and calls `set`; `thread-opened` event gives new id, fallback diff; refusal returns restore + text; network -> failed, Retry same key and body; `replayed` success; duplicate hiding by body + `at`.
- `attach/upload.test.ts`: state machine; error text per refusal from response numbers; no client type/size branch (literal test: `upload.tsx` source has no `size >`/`type ===` checks besides `display.ts`); `toNew` names for pasted files; `addFile` attachment id from event.
- `attach/display.test.ts`: every `MediaType` variant (incl. `{ other: "image/svg+xml" }`, `{ other: "text/html" }`) -> download except the four images.
- `editor/editor.test.ts` (moved) + `onFiles`/`imageOff` paths; `form` tests updated for the move.
- `item/item.test.tsx`: tabs per viewport, no Docs/Reports links; `routes.test`: `threads` -> `ItemRoute`, docs/reports unchanged.
- `scripts/check-size.test.mjs`: new groups and route present; uncapped group fails (existing behaviour).

### End-to-End Testing (Playwright, headless Chromium, scratch browsers, both projects unless noted; every test fails on console error or CSP violation)
- `threads.spec.ts`: every 05 state except Unread styling (Thread list, Open thread your turn, New thread, Agent's turn reply sending (fake holds command), Reply failed (fake destroys socket) + Retry one mutation per key, Resolved item Done, No threads yet, Reply with formatting, Reply preview, Image pasted uploading (fake holds upload), Image upload failed (`too-large {limit}`), Reply posted with an image, Open thread · Dark); refusal restores text; live event appends a post without losing the draft; `?thread=` reload/back; mobile list/thread screens.
- `attachments.spec.ts`: 03 Attachments card list, origin link, Add file success/failure, empty state, image overlay (Escape, focus return), markdown and other file render as download links (`download` attribute, no navigation).
- `form-images.spec.ts`: 07 Description · image pasted, uploading and upload failed on edit; success inserts `![name](at_…)`; create shows disabled image button with "Add images after the item is created." and paste leaves text unchanged.
- `upload-safety.spec.ts` (R16.6): fake stores bytes and serves daemon headers (`image/svg+xml` and `text/html` as `Other` media with `Content-Disposition: attachment`). Upload SVG with `<script>window.__px=1</script>` and `onload="window.__px=2"`, and HTML with `<script>window.__px=3</script>`: as post image (fake answers `image-rejected` like the daemon) and as Attachments file (accepted). Assert `window.__px` undefined, page URL unchanged, each shows as refusal row or download link, no `<img>`/`iframe`/`object`/`embed` pointing at them, no CSP violation; plus a post `bodyHtml` with script/handler payload stays inert.
- `threads-guard.spec.ts` (C3): a Failed post (fake destroys socket) -> `page.reload()` raises a `beforeunload` dialog (`page.on("dialog")`, type `beforeunload`, dismissed keeps the post) and `page.close({ runBeforeUnload: true })` raises it too; same for a Sending post (fake holds the command) and for a typed draft; after a post fails and after a draft is typed, `localStorage.length === 0` and `sessionStorage.length === 0` (and no IndexedDB database created); in-app link with a Failed post opens the Discard dialog.
- `threads-compose.spec.ts` (C2): opening and reading a thread fetches no compose/editor chunk (request log); first focus in the stub fetches it once; text typed before it lands is kept with caret; New thread loads it; aborted compose chunk -> "Can't load the editor" + Retry, draft kept, Retry renders the editor.
- `threads-lazy.spec.ts`: held chunk -> skeleton; aborted chunk -> "Can't load this tab" + Retry; hover/focus Threads tab -> exactly one chunk fetch; attachments chunk abort -> card error + Retry.
- `connection` and read-only: offline disables send with hint, draft kept, nothing sent on reconnect; Done and other-login read-only (both tab and card).
- `a11y.spec.ts` extended: tabs `aria-current`, post articles labels, live region announcements, progressbar/alert roles, keyboard-only reply (desktop), leave guard dialog on tab change with draft, no horizontal scroll at 1440/393/320.
- `perf.spec.ts`: B12, B13. `budget.spec.ts`: B8 extended.

### CI
Web job steps unchanged (`pnpm install --frozen-lockfile`, `typecheck`, `lint`, `test`, `build`, `e2e:install`, `e2e`); local Mac run + Linux container per coordinator, recorded in journal.

## Task outline (for tasks.md)

0. **Existing caps (held until the foreman's nudge):** apply the human's ruled values for item group, form group, form routes in `check-size.mjs` with the ruling quoted in the commit.
1. Lazy shells (DS1, DS2, empty threads/attachments/upload parts, empty compose part behind the stub, editor move DS16, guard move); re-measure; set each new cap at measured + margin, never above its proposal; add route lines read path and compose path; journal real bytes; over a proposal -> stop and ask.
2-n. Threads model + send queue; thread list + URL; thread + posts; composer + reply; new thread; resolve/reopen; upload module + rows; composer images; Attachments card; image overlay + display; description images (form); read-only/offline/guard; fake + fixtures; e2e per spec file; a11y + perf + budget; CI record.

## Deviations from designs

- **DV1** No Unread row/post state (D2, Q5a; owner api-gaps).
- **DV2** Upload progress indeterminate "Uploading · <size>", no percentage, no local thumbnail of pasted images (D3, Q5e).
- **DV3** Thread title = first line of first post; New thread has no Title field (D11, Q2; owner api-gaps).
- **DV4** Markdown and other attachments download; no annotation view in PR A (D12; owner docs-reports-ui).
- **DV5** Description images on edit only; create shows disabled image button + helper (Q3).
- **DV6** Threads tab and Attachments card loading/error states, Reopen action, refusal-above-composer state: no frame.
- **DV7** Composer has no cite picker (NG9).

## Risks

- **RK1** Existing caps (item, form, form routes) need a human ruling before any implementation can pass `check-size.mjs` (task 0 gate). Without it, PR A cannot merge.
- **RK2** Estimates, not measurements, for threads/compose/attachments/upload groups; task 1 re-measures; any cap over its proposal -> ask (C1).
- **RK3** Entry headroom 133 B after shells (40 827); the threads route stub is the only entry change.
- **RK4** `titleOf` from `bodyHtml` text depends on daemon HTML; DOMParser into an inert document never runs script (unit + e2e).
- **RK5** api-gaps regenerates `web/src/api` mid-flight -> `tsc` fails in exhaustive switches; extend, rebase, never edit types.
- **RK7** Attachment headers: confirmed in the daemon (Integration Points, C4); not blocked. No Rust test pins per-media disposition; a daemon change could regress it unseen by web tests (fake mirrors it) -> api-gaps candidate.
- **RK8** Composer swap from stub to editor must keep caret and IME composition; while an IME composition is active the swap waits for `compositionend`; tested on desktop and mobile.
- **RK6** Failed dynamic `import()` cached by the browser module map (board-ui RK6): lazy e2e abort-then-Retry detects; fallback `location.reload()`.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-22-board-ui/` (DS8, DS10, DS12, DS16, DS18, DS19, DV7a, DV10a), `docs/specs/2026-11-23-item-form/` (DS1, DS8, DS9, DS11, DS18, budget amendment, DV1), `docs/specs/2026-11-22-web-shell/`, `docs/specs/2026-11-21-engine-api/`
- Designs: `design/INDEX.md` 03, 05, 07; `design/screens/item/build/p5_threads.py`, `p3_detail.py`, `shell.py`; `design/build/sheets_*.py` (06.2, 06.4)

## Amendments

- 2026-11-23, foreman ruling msg_663362afa283 (under the human's delegation): `check-size.mjs` `groups()` no longer walks a static import of a chunk that is a dynamic entry with its own capped group. As a guard, the check fails if any route includes the importing group but not the imported one. Tests: the threads group excludes the ItemPage chunk, the `/items/:id/threads` route counts ItemPage bytes once, and a group that statically imports a capped group missing from its route fails. No cap value changes. This amends item-form DS18's group rule for chunks that are dynamic entries with their own capped group.
- 2026-11-23, foreman ruling msg_e01fca2417da (under the human's delegation), part of the DS18 amendment above: a group on no route counts the bytes of a capped group it statically imports in its own cap check. The skip applies only to a group listed on a route, and the route guard requires every route listing it to also list the imported group. Test: a MoveTo-like group on no route that imports a capped dialogs group includes its bytes. No cap value changes.
