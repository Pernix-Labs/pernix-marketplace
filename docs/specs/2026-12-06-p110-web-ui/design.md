---
status: approved
createdAt: 2026-12-07T04:57:59Z
updatedAt: 2026-12-07T05:01:33Z
approvedAt: 2026-12-07T05:01:33Z
---

# Design: P110 web UI requests (links, docs dialog, markdown, notes "+", board height)

**Spec ID:** 2026-12-06-p110-web-ui
**Requirements:** [requirements.md](./requirements.md)

## Overview

Five web changes, one daemon change. Web: shared link controls + one "Copied" tooltip (R1, R2), Docs tab as dialog (R4), one markdown stylesheet (R3), "+" replaces selection bar (R5), board fills viewport (R6). Daemon: one UI-only route `POST /api/terminal/focus` sending Orca `terminal.focus` over the socket (RL4). No new dependency. No new import in the entry static graph. Code read at `8f954a9d`.

## Code Reuse Analysis

### Existing Components to Leverage
- **`pernix-orca` `Client`** (`client.rs`): discovery, token, NDJSON envelope, retry-once, `valid_handle` (`term_` + UUID). Focus reuses `attempt` path; no new transport.
- **`pernix_orca::fake::FakeRuntime`**: socket fake, records every call in `calls()` before method lookup. Gets one `terminal.focus` answer branch.
- **`Who` extractor + `On::Ui`** (`routes.rs`): UI listener with valid session cookie ⇒ `Actor::Human`; `gate_check` enforces Host and Origin. Same as `POST /api/session`.
- **`parse_handle`** (`pernix-model/src/text.rs`): R1.7 input check.
- **`ui/Overlay`, `ui/Dialog` `useModal`**: Dialog >= 640 px, BottomSheet < 640 px, focus trap, inert, Escape, focus restore. Already in item route (`item/changes.tsx`, `ConfirmDialog.tsx`).
- **`ui/IconButton`** ghost variant, icon `plus` exists in `ui/icons.ts`.
- **`navigator.clipboard.writeText`** pattern (`annotate/RequestBar.tsx:81`).
- **`client/http.ts` `call`**: POST helper, as `client/settings.ts`.
- **`.px-md` rules** in `item/item.css`: moved, then extended.
- **`useSelection`, `gutterKey`, `linesText`, `ADD_NOTE`** (`annotate/Selection.tsx`, `annotate/text.ts`): kept; only `SelectionBar` view replaced.

### Integration Points
- **Orca socket**: one new method name `terminal.focus`, params `{"terminal":"<handle>","navigation":"host"}`.
- **CLI parity** (`crates/pernix-cli/tests/parity.rs` `UI_ONLY`): new exemption row for the On::Ui route.
- **Wire types**: `FocusTerminal { handle: Handle }` in `pernix-model/src/wire.rs` with ts-rs export ⇒ 1 new `web/src/api/FocusTerminal.ts`.
- **Size gate** `web/scripts/check-size.mjs`: route and chunk caps raised to measured, logged per PR. Entry unchanged.

## Architecture

```mermaid
graph TD
  subgraph Web lazy chunks
    TL[ui/TermLink] --> FC[client/terminal.ts focusTerminal]
    TL -- fail --> CP[ui/copy.ts copyWithTip]
    PL[ui/PathLink] --> CP
    MD[ui/MarkdownHtml + ui/markdown.css] -- inline code term_ --> TL
    CP --> TIP[single .px-tip + live region]
    DT[docs/DocsTab in Overlay] --> MD
    AV[annotate/AnnotateView] --> PLUS[Selection AddPlus]
  end
  FC -->|POST /api/terminal/focus| R[pernix-api routes.rs focus_terminal]
  R -->|Who human, On::Ui, parse_handle| F[pernix-orca focus.rs Focus]
  F -->|terminal.focus over socket| O[(Orca)]
  F -. tests .-> FAKE[(FakeRuntime)]
```

Rules:
- New web modules imported only from lazy chunks (item route, project, threads, assign, reports, annotate, docs). Never from `router.ts`, `routes.ts`, board, shell, `text/history.ts` (entry graph, E1).
- `pernix-api` still spawns nothing (`nospawn.rs` green): focus is socket I/O only.
- `Method` table stays read-only and unchanged; the write lives outside it (R3.1 tests untouched).

## Components and Interfaces

### C1. `pernix-orca` `focus.rs` (P5)
- **Purpose:** the daemon's only Orca socket write (RL4).
- **Interfaces:**
  ```rust
  pub const FOCUS: &str = "terminal.focus";
  pub struct Focus { client: Client, timeout: Duration }
  impl Focus {
      pub fn new(cfg: &Config) -> Focus;            // user_data_dir resolved as Reader::new does
      pub fn focus(&mut self, handle: &str) -> Result<(), ErrorKind>;
  }
  ```
  `focus`: `valid_handle(handle)` else `Err(NotAllowed)`, nothing sent. Params `{"navigation":"host"}` + extra `("terminal", handle)`. Deadline = `Timeouts.socket` (5 s). Any `ok:true` envelope = success, result ignored. `ok:false` ⇒ `Remote{code,..}`.
- **Client change:** split `call_inner` so the name comes from the caller: `call` passes `method.socket_name()`, new `pub(crate) fn write(&mut self, name: &'static str, params, extra, deadline)` passes `FOCUS`. Same retry-once and runtime-id handling (focus is idempotent).
- **Dependencies:** `client`, `discovery`, `Config`.
- **Reuses:** all of `Client`. One test pins the full request line (`"method":"terminal.focus","params":{"navigation":"host","terminal":"term_…"}`) and that an invalid handle sends nothing.

### C2. Fake `terminal.focus` (P5)
- `fake/server.rs` `answer`: before `Method::from_name`, `req.method == FOCUS` ⇒ ok `{}` if the handle is in the `terminal.list` fixture, else error `terminal_not_found`. Optional `FakeRuntime::focus_error(code)` script for one forced failure. Call recorded in `calls()` as today.

### C3. Route `POST /api/terminal/focus` (P5)
- **Purpose:** R1.3, R1.6, R1.7.
- **Interfaces:** `r("POST", "/api/terminal/focus", On::Ui)`; body `FocusTerminal { handle }` (`deny_unknown_fields`, `Handle` deserialises through `parse_handle`).
  ```rust
  async fn focus_terminal(_g: Gate, State(c): State<Conn>, who: Who, body) -> Result<Response, ApiError> {
      let req: FocusTerminal = parse(body, JSON_MAX)?;     // 400 before any Orca call
      let f = Arc::clone(&c.app.focus);
      spawn_blocking(move || lock(&f).focus(req.handle.as_str())).await
      // Ok ⇒ 204; Err ⇒ ApiError::Unavailable("orca") ⇒ 503
  }
  ```
  No `human_only` call (Q1): `On::Ui` with a valid session cookie already yields `Actor::Human`, and reusing an unrelated `Action` value as a guard would mislead readers.
- **State:** `App.focus: Arc<Mutex<Focus>>`, built in `lib.rs` from `Parts.orca` (same config as the doorbell lane). Mutex serialises clicks; a hung Orca blocks only further focus calls, capped at 5 s each.
- **Logs:** one line per failure with `ErrorKind` (no handle text beyond the validated id).

### C4. `web/src/client/terminal.ts` (P5)
- `focusTerminal(handle: string): Promise<boolean>` = `call<void>("POST", "/api/terminal/focus", { json: { handle } satisfies FocusTerminal, mutate: true })` ⇒ `r.ok`. Never throws.

### C5. `web/src/ui/copy.ts` + `.px-tip` (P4)
- **Purpose:** R2.3-R2.8, used by C6, C7 and the markdown upgrade.
- **Interfaces:** `copyWithTip(anchor: HTMLElement, text: string): Promise<void>`. Writes clipboard; shows "Copied" or "Copy failed".
- **Behaviour:** one module-level `div.px-tip` (`position: fixed`, `pointer-events: none`) and one `role="status" aria-live="polite"` sr-only node, both created lazily on first use and appended to `document.body`. Each call: place tip above anchor's `getBoundingClientRect()` (below when no room), set text, restart (`classList.remove`, reflow, `add("px-tip--on")`), clear and re-arm one `setTimeout(1500)` that hides it. One tip in the page ⇒ never stacks (R2.6). CSS: fade via `@keyframes` opacity 1 → 0 over the last 500 ms; `prefers-reduced-motion: reduce` ⇒ no animation, hide at 1.5 s. No focus move, no layout shift (fixed, outside flow).
- **Texts:** `COPIED = "Copied"`, `COPY_FAILED = "Copy failed"` in `ui/copy.ts`.

### C6. `web/src/ui/TermLink.tsx` (P5; P4 ships nothing of it)
- `<TermLink handle={h} />` ⇒ `<button type="button" class="px-link px-link--mono" aria-label={`Focus terminal ${h}`}>{h}</button>`.
- Click: `if (!(await focusTerminal(h))) await copyWithTip(el, h)`. Success: nothing shown (R1.5).
- Also exports `TERM_RE = /^term_[0-9a-f-]{1,43}$/` (mirror of `parse_handle`) and `onTermClick(root)` for C8.

### C7. `web/src/ui/PathLink.tsx` (P4)
- `<PathLink path={p} />` ⇒ button, visible text `p`, `aria-label={`Copy path ${p}`}`, click `copyWithTip(el, p)`.
- Asset paths (R2.1) render as `Link` to the in-app route at the call site (attachments, docs), not through `PathLink`.
- Style `.px-link`: inline, no button chrome, `color: var(--accent-ink)`, underline on hover, `:focus-visible` ring from tokens, mono variant `font: var(--type-mono-13)`. Enter and Space are native button behaviour (R2.7).

### C8. Sites (P4 paths, P5 handles)
| Site | Today | Change | PR |
|---|---|---|---|
| `assign/AssignTab.tsx:126` Handle kv | text | `<TermLink>` | P5 |
| `assign/AssignTab.tsx:129` Worktree kv | text | `<PathLink>` | P4 |
| `threads/Post.tsx:76` meta | string `handle · time` | `<TermLink>` + ` · time` | P5 |
| item history rows (`text/history.ts` `actorText` callers: `item/HistoryList.tsx`, `annotate/NotesPanel.tsx:78`, `annotate/AnnotateView.tsx:280`) | string | `<Who a={…}/>` in `ui/Who.tsx`: prefix text + `<TermLink>` | P5 |
| project history, rulings, charter versions (`project/text.ts` `whoText` callers) | string | same `<Who>` | P5 |
| `project/Context.tsx:6` path | `<code>` | `<PathLink>` | P4 |
| `item/changes.tsx:81` PR file path `h3` | text | `<h3><PathLink></h3>` | P4 |
| `reports/RunTable.tsx:38,78` case cell | text | `<PathLink>` when the case string contains `/`, else text | P4 |

`text/history.ts` and `project/text.ts` keep their string functions (used for aria labels and tests); `Who` is a new lazy-only component. `actorText` split: `Who` renders `actorText` minus the trailing handle, then `TermLink`. Foreman form `foreman · <handle>` likewise.

### C9. Markdown handle upgrade (P5)
- In `ui/MarkdownHtml.tsx`: `useLayoutEffect([html])` walks `root.querySelectorAll("code:not(pre code)")`; each whose `textContent` matches `TERM_RE` is wrapped in `button.px-link.px-link--mono[type=button][data-term][aria-label="Focus terminal …"]`. One delegated `click` listener on the root calls the C6 handler with the button as anchor. Sanitised HTML is unchanged; the upgrade only adds a button around existing text (R3.5, D3).
- `docs/DocsTab.tsx` body-click guard extends `closest("a")` to `closest("a, button")` so a handle click does not open annotate.
- Annotate: button keeps `data-l` ancestors; selection units unaffected (button is inline inside the unit).

### C10. `web/src/ui/markdown.css` (P2)
- **Purpose:** R3.1-R3.3. Imported by `ui/MarkdownHtml.tsx` (not in entry graph: importers are item route, project, threads, docs, annotate, reports, editor). All `.px-md` rules leave `item/item.css`.
- **Rules (tokens only, no new tokens):**
  - Root: `font: var(--type-body-14); line-height 1.6; overflow-wrap: anywhere; max-width: 100%`.
  - Rhythm: `.px-md > * + *, .px-md > [data-l] + [data-l]` `margin-top: var(--space-3)`; headings: top `var(--space-6)` (h1-h2), `var(--space-5)` (h3-h6), bottom `var(--space-2)` via next-sibling rule; first child no top margin.
  - Headings: h1-h3 existing `--type-md-h1..h3`; h4 `--type-label-13-strong` at 15 px weight 600; h5-h6 `--type-label-13-strong`, h6 `color: var(--ink-2)`. h1/h2 bottom border `1px solid var(--border)`, padding-bottom `var(--space-1)`.
  - Lists: `padding-left: var(--space-5)`; `ul` disc, `ul ul` circle, `ul ul ul` square; `ol` decimal, `ol ol` lower-alpha, `ol ol ol` lower-roman; `li + li`, nested list top `6px`; `li > p` margin 0.
  - Task list (pulldown-cmark emits `<li><input type=checkbox disabled>`): `li:has(> input[type=checkbox])` `list-style: none; margin-left: calc(-1 * var(--space-5) + 4px)`; input `margin: 0 6px 0 0; vertical-align: middle`.
  - Inline code: `font: var(--type-mono-13); padding: 1px 4px; border-radius: var(--r-sm); background: var(--sunken)`. `pre code` resets padding and background.
  - Fenced code: `pre` `overflow-x: auto; white-space: pre; padding: var(--space-3); border-radius: var(--r-md); background: var(--sunken); border: 1px solid var(--border)`; `code[class^="language-"]` no extra style (R3.6).
  - Tables: wrapper-free horizontal scroll via `table { display: block; max-width: 100%; overflow-x: auto; border-collapse: collapse }`; `th` `background: var(--sunken); font-weight: 600`; `th, td` padding `var(--space-1) var(--space-2)`, `border: 1px solid var(--border)`, `text-align: left`, `vertical-align: top`; `td[align], th[align]` honour `style="text-align"` from pulldown-cmark.
  - Blockquote: existing left rule + `color: var(--ink-2)`.
  - `img { max-width: 100%; height: auto }`; `hr` existing; `del { color: var(--ink-2) }`.
  - Footnotes: `sup.footnote-reference` `font: var(--type-mono-12)`; `.footnote-definition` `font: var(--type-caption-12); display: flex; gap: var(--space-1)`; first definition `margin-top: var(--space-6); padding-top: var(--space-3); border-top: 1px solid var(--border)`.
- Page-specific overrides stay in `docs/docs.css`, `annotate/annotate.css`, `threads` css (e.g. post compact rhythm) and never redefine the base rules.

### C11. Docs dialog (P3)
- **ItemPage** (`item/ItemPage.tsx`): `tab === "docs"` no longer selects `lazyMain`; main renders Overview as for `overview`, and after the cols renders `<Panel of={docs} props={props} failed="Can't load this tab" key="docs" />` when `tab === "docs"`. No new import (Panel, docs part exist). Tab bar unchanged; "Docs" stays active while open (RL5).
- **DocsTab** wraps today's `section.px-docs` in `<Overlay size="lg" title={docLabel(doc)} onClose={close}>`. Body content, `DocHead`, switcher, empty and missing states unchanged (R4.1, R4.8, R4.10).
- **Router** (`router.ts` `navigate`): a push writes `{ px: true, from: <current path + search> }`; a replace writes `{ ...history.state, px: true }`, so `from` survives a replace on the same entry. `px` alone no longer means "the previous entry is ours", because a replace also stamps it (a direct load followed by a doc switch has `px: true` and no previous Pernix entry).
- `close`: `history.state?.from === base ? history.back() : navigate(base, { replace: true })`. Back only when the entry before the dialog is the item page `/items/:id` inside Pernix. Direct load (state `null`), direct load then doc switch (`{ px: true }`, no `from`), and opening from another tab or page (`from` ≠ `base`) all replace to `/items/:id` (D4, R4.3). Focus: `useModal` restores the opener; on direct load it falls back to `#main` today ⇒ change fallback order to opener, then `h1[tabindex=-1]` in `#main`, then `#main` (item heading, R4.3).
- Doc switch (`?doc=`) uses `navigate(…, { replace: true })` (R4.6).
- Body click and "Request changes" navigate to annotate as today; the route change unmounts the dialog (D5, R4.7).
- **Dialog size `lg`**: `ui/Dialog.tsx` size union `"sm" | "md" | "lg"`, `ui/ui.css` `.px-dialog--lg { width: min(960px, 100%); height: min(100%, 90vh) }`; `.px-dialog__body` already scrolls (R4.9). `Overlay` size prop widened to match. BottomSheet: full height via `.px-sheet--full` modifier passed when `size === "lg"` (R4.5).
- Confirm dialogs from `DocHead` render later in DOM ⇒ above (R4.8); `useModal` stacks (inner inerts outer, restores on close).

### C12. Note "+" (P1)
- `annotate/Selection.tsx`: `SelectionBar` replaced by `AddPlus({ range, units, docRef, mobile, onAdd, prefetch })`.
- Position: last line box = last rect of `getSelection().getRangeAt(0).getClientRects()` when the DOM selection is inside the doc, else last rect of the unit element for `range.end` (`[data-row]` / `[data-block]`, gutter keyboard path). Top = rect centre − button half height, relative to the doc container (`position: relative`); right = container right padding (far right of the line's row).
- Render: `<IconButton icon="plus" variant="ghost" size={mobile ? "touch" : "sm"} label={`Add note on ${linesText(start,end).toLowerCase()}`} class="px-addplus" onClick={onAdd} />`. Placed in DOM right after the doc body so Tab from the selection reaches it (R5.6).
- Hide: when `range` is null (existing collapse, Escape, outside click paths of `useSelection`) (R5.4). Move: recompute on `range` change and on container `resize` (R5.5). Read-only: not rendered, same condition as the bar today (R5.7).
- CSS: `.px-selbar*` rules removed from `annotate/annotate.css`; `.px-addplus { position: absolute; color: var(--ink-2) }`, hover/focus fill from IconButton ghost. Perf mark `pernix:selection-bar` kept (existing perf test name).

### C13. Board height (P1)
- `board/board.css` inside existing `@media (min-width: 640px)`:
  ```css
  .px-shell:has(.px-board__cols) { height: 100vh; }
  .px-shell:has(.px-board__cols) > main { display: flex; flex-direction: column; min-height: 0; }
  .px-board { min-height: 0; }
  .px-board__cols { flex: 1; min-height: 0; align-items: stretch; }
  .px-col { max-height: none; min-height: 0; }
  ```
  `.px-col__cards` already `min-height: 0; overflow-y: auto` ⇒ only it scrolls (R6.2). Horizontal scrollbar of `.px-board__cols` sits at viewport bottom; page does not scroll (R6.3). `:has` already used in item.css. List, Empty, No match layouts use `.px-board__list` / `.px-board__center` ⇒ `:has(.px-board__cols)` leaves them unchanged (R6.4). DnD: drop targets are columns; taller columns only enlarge targets; auto-scroll reads `scroller` ref (unchanged) (R6.5).

## Data Models

### FocusTerminal (wire, `pernix-model/src/wire.rs`)
```rust
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FocusTerminal { pub handle: Handle }
```
Response: 204 empty; failure 503 `{ code: "unavailable", id: "orca" }` (existing `ApiError::Unavailable` shape). No other new model.

## Error Handling

1. **Orca down / no discovery / timeout / `terminal_not_found` / stale handle.** Handling: `Focus` returns `ErrorKind`; route 503. User impact: handle copied, "Copied" tooltip (R1.4). No text names Orca or the failure (RL2).
2. **Handle fails `parse_handle`.** 400 `body` before any call (R1.7). Web never sends one (TERM_RE); if it does, falls back to copy.
3. **Handle passes `parse_handle` but not `valid_handle` (non-UUID).** `NotAllowed`, nothing sent, 503 ⇒ copy.
4. **CLI listener or no session.** CLI: `not-found` route (On::Ui). UI without cookie: 401 `NoSession`. Bad Origin: 403. No Orca call (R1.6).
5. **Clipboard rejected** (permission, not focused document). "Copy failed" tooltip (R2.5).
6. **Docs chunk fails to load.** `Panel` shows "Can't load this tab" in place; Overview still renders behind (no dialog). Same failed text as today.
7. **Unknown `?doc=`.** Existing replace to default doc inside the dialog (R4.2).
8. **Markdown upgrade on huge doc.** Single `querySelectorAll` per render; O(code spans). No observer.

## Testing Strategy

All fakes (RL3): `FakeRuntime` for Orca, Playwright `e2e` fake daemon/fixtures as today, headless only. No timing tests except tooltip hide, which is asserted by state with fake timers.

### Unit Testing
- `pernix-orca`: `focus_request_line` (exact bytes), `focus_invalid_handle_sends_nothing`, `focus_remote_error_maps`, `focus_retry_on_runtime_change`; fake: focus ok for fixture handle, `terminal_not_found` otherwise. `method.rs` tests unchanged (table untouched).
- Web (vitest): `copy.test.ts` (Copied, Copy failed, restart not stack, reduced-motion class, live region text); `TermLink.test.tsx` (focus ok ⇒ no tip, fail ⇒ clipboard + tip, aria-label); `PathLink.test.tsx`; `MarkdownHtml` upgrade (exact match only, `pre code` skipped, prose `term_…` untouched); `Who.test.tsx` (agent, foreman, human, system); `Selection` (`AddPlus` shows on range, hides on null, label, gutter Enter still adds); `DocsTab` close logic (`from === base` ⇒ back; null ⇒ replace; `{ px: true }` without `from`, as after direct load then doc switch ⇒ replace; `from` ≠ `base` ⇒ replace); `router` (push stamps `from`, replace keeps it).

### Integration Testing
- `pernix-api` route tests with `FakeRuntime`: 204 + one `terminal.focus` call with exact params; CLI listener ⇒ not-found and zero calls; no cookie ⇒ 401 and zero calls; bad handle ⇒ 400 and zero calls; fake down ⇒ 503.
- `crates/pernix-cli/tests/parity.rs` `UI_ONLY` gains `("POST", "/api/terminal/focus", "UI-only terminal focus (p110 RL4)")`.
- `crates/pernix-daemon/tests/nospawn.rs` unchanged and green.
- `check-size.mjs`: entry size unchanged; route caps raised to measured per PR, logged with spec id.

### End-to-End Testing (headless Playwright, fake daemon)
- **P1:** board 1280×800 with 1 card per column ⇒ column bottom within page padding of viewport bottom; `document.scrollingElement.scrollHeight === innerHeight`; overflow column scrolls its list only. Notes: drag-select ⇒ one `button[aria-label^="Add note on"]`, no `.px-selbar`; Escape ⇒ gone; mobile 375 ⇒ 44 px target.
- **P2:** fixture doc `web/e2e/fixtures/markdown-all.md` (every R3.2 construct incl. 3-level mixed lists, task list, aligned table wider than 375 px, fenced code with info string, footnote, image, `del`); assertions on computed styles (list-style-type per level, `th` background, `pre` white-space, inline code background) and `scrollWidth <= clientWidth` on `html` at 375 and 1280 px; same fixture via thread post and project charter ⇒ same computed styles (R3.3).
- **P3:** deep link `/items/:id/docs?doc=design` ⇒ `role=dialog` named by doc, Overview behind inert; Escape ⇒ URL `/items/:id`, focus on item heading; open from tab ⇒ close ⇒ Back semantics, focus to tab; open from tab, doc switch, close ⇒ Back to `/items/:id` (history length unchanged); direct load `/items/:id/docs?doc=requirements`, doc switch, close ⇒ URL `/items/:id` by replace and the page stays in Pernix; doc switch keeps dialog and replaces URL; body click ⇒ annotate; spec doc with frontmatter ⇒ no `status:` text in dialog (R3.4 regression over F2); 375 px ⇒ bottom sheet; axe clean.
- **P4:** path click ⇒ clipboard (Playwright clipboard permission on fake origin) has exact path, tooltip text "Copied" visible then gone (fake clock), keyboard Enter/Space.
- **P5:** handle click with fake daemon focus 204 ⇒ no tooltip; 503 ⇒ clipboard handle + "Copied"; inline code handle in a post ⇒ same control.

## PR plan (from requirements, refined)

| PR | Content | Rust | Gen. TS files |
|---|---|---|---|
| P1 | C12, C13 | no | 0 |
| P2 | C10 | no | 0 |
| P3 | C11 (after P2) | no | 0 |
| P4 | C5, C7, PathLink sites of C8 | no | 0 |
| P5 | C1-C4, C6, C9, TermLink sites of C8, `ui/Who.tsx` (after P4) | yes | 1 |

## Open questions

1. [x] **Q1. `human_only` action on the focus route.** On::Ui + `Who` already restricts to the human session. Design reuses an existing `Action` value only as a guard (C3) to avoid a new wire enum value. Alternative: drop the guard. Foreman pick; no human input needed. **Decided:** drop the guard (C3).
2. [x] **Q2. QA case path heuristic (C8 RunTable).** Case strings are ids or test paths; design links only strings containing `/`. Confirm acceptable or limit P4 to worktree, project context and PR file paths. **Decided:** keep the `/` heuristic (C8).

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-24-docs-reports-ui` (Docs tab, bundle caps), `docs/specs/2026-11-25-entry-diet` (entry budget).
- Orca focus source: F7 (`orca terminal switch` ⇒ `terminal.focus`).
