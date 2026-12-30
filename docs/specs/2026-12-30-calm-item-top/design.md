---
status: approved
createdAt: 2026-12-30T09:33:01Z
updatedAt: 2026-12-30T15:19:55Z
approvedAt: 2026-12-30T15:19:55Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: A calm top section of the item page that stays in place

**Spec ID:** 2026-12-30-calm-item-top
**Requirements:** [requirements.md](./requirements.md)

## Overview

Shown: A facts in chips, B open list, C one chip. Human chose: "A for Desktop. Mixture of A & C for Mobile. Chips look the same in both. Only difference is that on Mobile when there are more chips they are collapsed under "x More ⌄"."

- Chips carry the facts, details behind "i". No sentences in the top.
- One main button. All else in the "⋯" menu.
- Header and tabs are one sticky box. Window and dialog body stay the scrollers.
- Notice and missing-experts note stand under the tabs and scroll away.
- Web only. No daemon, wire or CLI change.

Chip texts, colours, order and tooltips: **chip list** in the item description. It binds. This doc says only how they are built.

Lines: this branch, #311 merged. **[P]** proven in headless Chromium with a prototype on the real web code. **[R]** read in the code. **[H]** check by hand.

## Code reuse

| Existing | Use |
|---|---|
| `Popover` (`web/src/ui/Popover.tsx`) | Popup of "x More", list of waiting things. Brings focus in, Tab trap, Escape, press outside, focus back, stays on screen |
| `Menu` (`web/src/ui/Menu.tsx`) | "⋯" menu. `disabled` + `helper` show why an action is off |
| `attachTips` (`web/src/board/tips.ts:9`) | All tooltips with text only. Escape runs in capture phase and stops there. "Blocked by": `LinkTip` (C4) |
| `FlagChip`, `StatusChip`, `TypeChip`, `LineIcon` (`web/src/board/glyphs`) | Chips, type icon on the phone |
| `sortedFlags`, `standingChip`, `stoppedInfo`, `waitText` (`web/src/board/Card.tsx`) | Order, grey chips, two tooltips. Order already equals the chip list |
| `humanActions`, `startAction`, `actionsFor`, `waitsOnDeps` (`web/src/item/Header.tsx:84`, `:183`, `:194`, `:177`) | Conditions of all actions, unchanged |

## Components

### C1. `ItemTop` (new, `web/src/item/ItemTop.tsx`)

Wraps `Header` and tabs (`web/src/item/ItemPage.tsx:192`, `:203`). Props: `id`, `tab`, `children`. Renders `<div class="px-item__top">`.

| Part | Page, phone | Item dialog |
|---|---|---|
| Position | `sticky`, `top: calc(52px + env(safe-area-inset-top))` | `sticky`, `top: -8px`: covers top padding of the body (`web/src/ui/ui.css:371`) |
| At rest | Negative top margin takes back padding of `.px-item` (`web/src/item/lazy.css:2`), same amount as own top padding | Same, 8 px |
| Background | `--canvas` | `--surface` |
| Side edges | `box-shadow` left and right in that colour. No negative side margin: it widens the scroll area [P] | Same |
| Layer | `z-index: 10`: over content, under app bar (20) and popups of the content (20 and more) | Same |

Rules:
1. **Publishes its height** as `--px-item-top` on its scroller (`.px-dialog__body`, else `<html>`), by `ResizeObserver`. Scroller gets `scroll-padding-top`: page 52 px + safe area + height, dialog height. Serves part links, note keys, keyboard focus.
2. **Is a component, not a hook in `ItemPage`.** The hook runs while the skeleton shows and never sees the top [P].
3. **`.px-item__top *` gets `scroll-margin-top: calc(-1 * (var(--px-item-top) + 60px))`.** Else focus on heading or tab scrolls the page back, and Back restores the wrong place [P].
4. **Own scroll correction only when `!CSS.supports("overflow-anchor", "auto")`:** `scrollTop += new - old` when scrolled. Both together move the line twice [P].
5. **Dialog:** change of `tab` sets body `scrollTop = 0`. On the page the router does it (`web/src/router.ts:118`).
6. **Typing on touch:** while a text field in the content is in use, `.px-item` has `data-typing`, and under `@media (pointer: coarse)` the top is `position: static`, scroll padding without its height. Set by `focusin`, removed by the next `click` when no text field has focus. Not by blur: the top would come back between press and click and take the tap from "Reply" [P].

No motion is added (R6.3).

### C2. Layout of `Header` (`web/src/item/Header.tsx`)

DOM order = shown order = reading order: Back, id, type, status, chips, `h1`, main button, "⋯", tabs.

| | Desktop, 640 px and wider | Phone, below 640 px (`useMobile`) |
|---|---|---|
| Line 1 | Back, id (not in dialog), type, status, all chips. Wraps | `ChipRow` (C3). Id only in the app bar, not twice |
| Line 2 | `h1`, right of it main button and "⋯" | `h1`. Below it main button in full width and "⋯". No main button: "⋯" stands right of `h1`, no own line |
| Low window, height up to 480 px | Chips in one row, scrolls sideways, right edge faded, no wrap. Fade is a sticky gradient over the row, no `mask-image`: a mask cuts off `LinkTip` | Same as always |
| Height up to 640 px | `h1` one line, 16 px | Same |

- 200 % zoom of 1280 × 800 is 640 × 400: desktop, low window.
- `h1`: at most two lines, cut with "…".
- **Full title when cut** (R5.2): while `scrollHeight > clientHeight`, the text in `h1` is a `<button aria-expanded>`. Press or Enter shows all lines, again cuts it. No toggle while text is selected. Screen reader gets the whole title always.
- `h1` keeps `tabindex={-1}`: router and dialog focus it.
- Project link goes, it is in Details (`web/src/item/Details.tsx:656`).
- "⋯" of the phone moves from the app bar into the top: delete portal, `HeaderSlot.tsx`, its use in `MobileHeader.tsx:69` and `.px-mhead__slot`.
- Banners "Loading Move to…", "Can't load …" and dialogs stay in `Header`: short-lived, answer to a press there.

### C3. `ChipRow` (new, `web/src/item/ChipRow.tsx`), phone only

Props: `type`, `status`, `chips: { key, text, el }[]` in final order. `text` = label + age + "i" if any: key of the width cache.

**What fits.** `room` = `clientWidth` of the row (`ResizeObserver`), gap 6 px, 66 px kept for "x More". Type is its 16 px icon, name as `aria-label`.
1. All chips fit with type icon and status: show all, no "x More".
2. Else leave out chips from the end until row and "x More" fit. First chip is never left out.
3. First chip and "x More" do not fit: type icon goes. Its name stays as `px-sr-only`, Details shows it.
4. Still not: status goes too. It is then the first chip in the popup and counts in x.

At 390 px only step 2 happened in all cases tried, at 320 px steps 3 and 4 [P].

**Measuring.** Chips look the same in row and popup, so widths are read from the chips on the page, in a layout effect:
- All widths known: compute `lead` (icon and status, status, none) and `n` in render.
- Unknown text, popup closed: one pass with all chips in the row (`overflow: hidden` on the row for this pass only), read, compute. Before paint.
- Unknown text, popup open: keep last `lead` and `n`, read each width where the chip stands. Else the popup closes each time an age changes [P].
- `document.fonts.ready`: clear cache, measure again.

**"x More".** `<button aria-haspopup="dialog" aria-expanded aria-label="{x} More chips">{x} More` + `chevron-down`. Popup: `Popover label="More chips"`, right edge of the row, one chip per line, 44 px each.

| Input | Result | |
|---|---|---|
| Tap, click, Enter, Space on "x More" | Opens. Again: closes, focus on "x More" | [P] |
| Tap or click outside | Closes | [P] |
| Tab, Shift+Tab | Stays in the popup, each "i" and link | [P] Tab |
| Focus on "i" by keyboard | Tooltip opens, as today. So does the first "i" when the popup opens by keyboard | [P] |
| Tap on "i" in the popup | Tooltip opens, popup stays | [P] |
| Link in the tooltip of "Blocked by", row and popup | Tap, or Tab and Enter: opens the other item. Popup stays until then | [P] |
| Escape | First tooltip, then popup, focus on "x More" | [P] |
| Chip comes, goes, changes, screen turns | Row, x and open popup follow. Nothing left: popup and button go | [P] |
| Focused element is gone | Focus on "x More", else `h1` | [P] |
| Screen reader | "3 More chips", button, expanded or not. Each chip is in the page once | [P] names, [H] voice |

### C4. Chips and tooltips

**`web/src/text/labels.ts`**: `reasonLabel` (`:71`) gets the red texts of the chip list: `dispatch-failed`, `dispatch-lost`, `terminal-gone`, `no-heartbeat`, `agent-unreachable`, `ci-auth`, `pr-conflict`. So cards get them too (NG1). Filter "Needs attention" on the board keeps its name: it is the kind.

**Trap:** `Header.tsx:530` and `Notice.tsx:111` use `reasonLabel(…) !== null` for "is `agent-stopped` or `no-agent`". Add `isStanding(r: FlagReason): boolean` in `labels.ts` and use it in `Header.tsx`. Else the second red chip never shows.

**`web/src/item/chips.ts`** (new), pure:
- `topLabel(r, v): string | null`: texts that only the item top has: "Blocked by" (cards keep "Blocked"), "Item limit reached", "Review limit reached", "QA limit reached", "Task limit reached". `null`: label of `sortedFlags`.
- `chipInfo(f, v, ctx): string | undefined`: tooltip text. `switch` over all reasons with `assertNever`. `dependency`: text without the id, `Header` puts it into `LinkTip`. `ctx`: board entries, `inProgress`, expert name, `main` (C5), agent.
- `foremanSteps(v, ctx): string[]`: all steps of the foreman that the view holds, that of the flag first: docs in `autoApprove` with `pending-review` and `docNeeded`, `startRequest`, `standing.wait` for foreman, `qa.runs` with open `fail:env`, `closing(v)`. Tooltip joins them. So no step is lost behind another (R1.6).
- `draftInfo(failed)`: "Missing before Planned: description, agent and model.", only what is missing. Replaces `needLine` (`Header.tsx:156`).

**`FlagChip`** (`web/src/ui/FlagChip.tsx`): "i" becomes own component `Info` in the same file, also used beside `StatusChip` for a Draft. New prop `tail?: ComponentChildren`, shown in the place of the "i": holds `LinkTip`. The chip "Blocked by" is no link.

**`LinkTip`** (new, `web/src/item/LinkTip.tsx`): "i" + tooltip of "Blocked by". Props `id`, `text`. Neither existing component fits: `tips.ts` has one box in `body` with `role="tooltip"`, text only, `pointer-events: none`. `Popover` takes the focus and does not open by hover or focus.
- Texts, only the id is a `Link`: "it_4c1a90be27: Shared column picker. In Progress waits until it is Done.", "it_4c1a90be27: Shared column picker was abandoned. Remove or replace this dependency.", "it_4c1a90be27: Shared column picker is not Done." Title unknown: "it_…: In Progress waits until it is Done.", "it_… was abandoned. …", "it_… is not Done." Cases as `depSegs`.
- DOM: `<span class="px-linktip">` with `<button class="px-info" aria-expanded aria-label="Reason: <whole text>">`, right after it `<span class="px-cardtip" role="group" aria-label="Reason">` while open. Not `role="tooltip"`: that must not hold a link. Next in the DOM, so Tab goes from "i" to the link.
- Look: class `px-cardtip`, plus `pointer-events: auto`, `white-space: normal`. Link: colour of the text, underlined.
- Opens: click, tap, `:focus-visible` on "i", mouse enter. Closes: Escape, press outside, focus leaves both, mouse leaves both while focus is not inside.
- Mouse path: box is a child of the span, its `::before` covers the gap to the "i". So no timer.
- Escape: listener on `document` in capture phase with `preventDefault`, as `tips.ts`. Closes only the tooltip. Focus was on the link: back to "i", without opening again.
- Place: `position: fixed`, **always below the "i"**, 8 px from the window edge, placed again on scroll and resize. Above, on the page it lies under the app bar (layer 20 over 10) and the link can not be reached [P].
- `tips.ts:174` selects `.px-info[data-tip]`, else it opens an empty box for this "i".
- All of this [P], page, dialog, 640 × 400, phone 390 and 320 px, row and popup. Voice of a screen reader [H].

**`tips.ts:40`**: inside `.px-popover` the tooltip opens below the chip. Above, it covers the chip before it [P]. All else unchanged: tap, click, focus, whole on screen.

**`Header`** attaches tips always when the top holds a `.px-info`, host `.px-ihead`, as today (`:546`).

### C5. Main action and "⋯" menu (new, `web/src/item/mainAction.ts`), pure

`mainAction(v, { canMove, planned, held, offline }): { main, waiting, menu }`. `Header` only draws it.

**Waiting for human**, from the item, not from flags (a flag names only one, F8):

| Thing | Condition | Since | Action |
|---|---|---|---|
| Thread | `asks(t)`: new in `web/src/threads/model.ts`, mirrors `turn_at` (`crates/pernix-rules/src/threads.rs:229`). `turnOf` sees only the thread of the flag | Post that asks | Open thread |
| Doc | `pending-review`, not in `autoApprove`, `docNeeded` | `submittedAt` | Review doc |
| Merge | `humanActions(v).merge` | Flag | Approve merge |
| Agent or expert in its terminal | `v.waits`. Without it `expert-waiting`, `agent-blocked` | `since`, flag | Its `TermLink`. No button in Pernix |

**Main**, first hit:
1. Oldest waiting thing with an action (foreman's decision). Same time: order of the table.
2. "Request restart", when `startAction` gives "restart".
3. "Open system", only for `ci-auth`.
4. Draft: "Choose agent", else "Move to Planned". Planned: "Start".
5. None.

- Held by dependency or start request (`held`, `Header.tsx`): not main, goes to the menu with the reason. The chip says it already.
- Offline (`offReason`): main stays, disabled, as today. Else it would jump.
- Foreman's step is never main (F7): it is in no line above.
- Looks: primary. Done item: no main, "New follow-up" as secondary button in the top.

**Several waiting (R2.2).** `waiting.length > 1`: split button, main action + "2 ⌄" (`aria-label` "2 things wait for you"). Opens `Popover` with all of them, oldest first: action, below it title of thread, doc or agent. Main button is the oldest thing that has an action. Agent or expert in its terminal waits longest: it stands first in the list, main button is the next thing with an action. No action among them (only terminals): secondary button "2 things wait for you ⌄".

**Failure beside a wait.** Wait is main. "Request restart" is first in the menu. The red chip then has its "i" "The agent needs a restart.", because no such button shows in the top.

**Menu**, conditions and rights as today, no action lost (R2.5). Empty: no "⋯".

| Group | Entries, when not main |
|---|---|
| Steps | Request restart, Start, Choose agent, Move to Planned, Review <doc> (each of `humanActions(v).review` that waits for the foreman), Open system |
| Item | Move to…, Edit, Open PR |
| Rare | Take back merge approval, Override (round or task limit), Drop assignment, Restore sealed version |

- Off actions: `disabled` + reason as `helper`, today only `title`. Drop assignment: `helper` "To start again from Planned. The branch and any open pull request stay." when no restart is possible (`DROP`, `web/src/text/flags.ts`).
- Links use `navigate`, "Open PR" `window.open(href, "_blank", "noopener")`.
- "Move to…" gets the "⋯" button as anchor (`moveTo`, `Header.tsx:309`). Menu closes first.
- Prefetch of `Move to` and form: on pointer enter and focus of "⋯".

### C6. Under the tabs

Order: `Notice`, `MissingNote`, content of the tab. On every tab. Moves only in `ItemPage.tsx` (`:201`, `:202` behind `:203`).

`Notice` keeps what has an own fact or control:

| Stays | Change |
|---|---|
| Tampered (show changes), project pause (resume), agents that wait (terminal links), start requested (cancel), newer edit, CI failed, closed, replaced, abandoned | None |
| Terminal gone | Body only "No heartbeat since …". Rest is in the tooltip. "Open history" |
| Limit reached | One banner per entry of `limitsOf(v).reasons`, not only the first. Limit that no longer holds: `OVER` text here (R1.7) |
| Done | Without "New follow-up": it is in the top |

Goes, chip and tooltip say it: all of the last general case ("Needs attention", `Notice.tsx`, `if (r)`), "Paused" of one item, expert wait without `v.waits`, "Merged". `noticed` (`:105`) shrinks to these cases, `useExpertName` moves to `Header`.

`scrollBy` for the notice (`Notice.tsx:360`) runs only without `overflow-anchor`, as C1 rule 4, and in the dialog on its body.

**Doc head** (`web/src/docs/DocHead.tsx:173`), banner of tone `info` for the doc on screen (R1.7):
- `standing.decisions` holds it: "An earlier doc changed. The coordinator decides whether this doc still fits."
- `test-cases`, `pending-review`, QA skipped: "QA is skipped, so the test cases need no approval."

### C7. Links into the content

- Thread in the dialog: open thread stands below the list. `ThreadsTab` (`web/src/threads/ThreadsTab.tsx:35`) scrolls it to its start in a layout effect on `t?.id`, when the start is not in the upper half of the content. With 25 threads start is 2,500 px below the view today, then at the tabs [P].
- Doc part, note keys: no change, rule 1 of C1 serves them (`web/src/docs/DocsTab.tsx:55`, `web/src/annotate/AnnotateView.tsx:236`).

### C8. Capital letters (R3)

**Rule:** first word has a capital. All else is lower case, except names of statuses (Planned, In Progress), proper names and short forms (Pernix, Orca, GitHub, PR, QA, CI) and settings (Auto Approve, Auto Merge). Docs, tabs, pages: lower case. Exception: "x More".

| Today | New | Where |
|---|---|---|
| Review Design, … | Review design, … | `web/src/item/Header.tsx:440` |
| Open System | Open system | `web/src/item/Header.tsx:455` |
| Open History | Open history | `web/src/item/Notice.tsx:94` |
| Open Design, … | Open design, … | `web/src/docs/text.ts:38` |
| Approve Design, … and title "Approve Design?" | Approve design, … "Approve design?" | `web/src/docs/text.ts:55`, `:49` |
| Go to Overview | Go to overview | `web/src/docs/text.ts:41`, `web/src/annotate/text.ts:32` |
| All in History (link) | All in history | `web/src/item/Overview.tsx:93` |

Helper `docName(d)` = lower case `docLabel`, in `labels.ts`, also for `MissingNote.tsx:11` and `ExpertAssign.tsx:66`. No text of the table shows outside the item page (R3.4). All other buttons follow the rule already.

## Fact table (R1.2)

"Tip" = tooltip of the chip list. Each has a chip unless said.

| Reason, state | Own fact is shown |
|---|---|
| `dependency` | Chip "Blocked by", card "Blocked". Tip: id as link, title from board entry, then step, abandoned, or not Done after the merge (C4 `LinkTip`). More dependencies: Overview, Dependencies |
| `capacity` | Tip with count. No count known: no "i" |
| `doc-approval`, human | None: button names it. QA skipped: doc head |
| `doc-approval`, foreman | Tip |
| `thread-turn` | None |
| `merge-permission` | None. After a merge: chip "Merged" |
| `proposal` | Never raised (F23). `chipInfo` returns `undefined` |
| `agent-blocked`, `expert-waiting` | Tip. Terminal: notice under tabs, list of waiting things |
| `pr-verdict`, `qa-env`, `start-requested`, `asked`, `close` | Tip |
| `spike-review` | Tip, own text while the Spike is not In Progress |
| `round-cap`, `dag-cap` | Chip names the limit. Tip: who decides, tasks. No longer holds: notice |
| `dispatch-failed`, `dispatch-lost`, `no-heartbeat` | Tip, unless "Request restart" is main. No restart possible in this status: no "i", `helper` of "Drop assignment" says what to do |
| `terminal-gone` | Tip: what stays. Last sign of life: notice |
| `agent-unreachable`, `ci-auth`, `ci-stalled`, `pr-conflict`, `agent-stopped` | Tip |
| `paused` | Tip with commit |
| `seal-mismatch` | Tip. Changed files: notice |
| `merge-refused`, `no-agent` | None |
| "Inactive for 20m" | None |
| "Waits until 15:00" | Tip |
| Red "Waiting on foreman" | Tip, as blue |
| Second red chip | Own chip, own tip. Card has one place |
| Open doc decision | Doc head (C6) |
| Draft needs something (F3) | "i" beside status chip |
| Merged, foreman closes (F3) | Chip "Merged", tip of "Waiting on foreman" |

Item of another login (`writable: false`): tip only says what happens, no advice such as "Remove or replace this dependency.", as `flags.ts` does today with `own`.

## Heights (R5.1)

Prototype, title 120 characters, seven chips after type and status, scrolled. CSS px [P].

| Size | Top | Limit |
|---|---|---|
| Phone 390 × 844 | 201 | 396 |
| 640 × 400 page | 128 | 174 |
| 640 × 400 dialog | 173 | 180 |
| 1280 × 600 page | 154 | 274 |
| 1280 × 600 dialog | 199 | 270 |
| Phone 320 × 700 | 201 | 324 (no limit in R5.1) |

Dialog at 640 × 400 has 7 px left: no more padding there.

Touch targets (R5.4): "i" and "x More" are 44 × 44 px by an invisible edge [P]. The id in the tooltip of "Blocked by" is 44 px high by the same edge [P]. Link chip "Waiting on you" gets it too, height only. Buttons and "⋯" use size `touch`.
Contrast (R6.2): only tokens in use today. "x More" in `--ink-2`.

## Checked again: what depends on the scroller

| Fact | Result | |
|---|---|---|
| F12, F13 | Upper edge same at rest and scrolled, nothing shows above | [P] |
| F14 | Back restores 700 of 700. Forward same code (`web/src/router.ts:218`) | [P], [R] |
| F16 | Part and note start at lower edge of tabs | [P] |
| F18 | Top grows 72 px, line moves 0. Correction alone, without anchoring, also 0 | [P], [H] Safari |
| F19, F21 | Existing tests of doc view and popups pass | [P] |
| F20 | Page Down, Space, arrows, Home, End scroll without a click | [P] |
| F22 | Match visible on the page. In the dialog a script find scrolls neither today nor then | [P], [H] search bar, dialog |
| Focus | Shift+Tab over 28 links: 0 hidden | [P] |
| Keyboard open | Field and "Reply" stand where they stand today, with a shrunk window | [P], [H] phones |
| Sideways | None at 390 and 320 px | [P] |

Proven on the code of it_885cf49669 before its merge. `web/src` of main differs from it only in `web/src/ui/atoms.css` (3 lines, chip style).

## Data and wire changes

None.

## Error handling

| Case | Result |
|---|---|
| `tips.ts` does not load | Chips stay, "i" keeps its text as name for a screen reader. As today |
| Board not loaded, other item not on it | Tip with id and step, without title |
| Expert name not loaded | "An expert waits for your answer." |
| More dialogs do not load | Banner with Retry, as today |

## Files, in building order

1. `web/src/text/labels.ts`: red texts, `isStanding`, `docName`. `web/src/item/Header.tsx:530`, `Notice.tsx:111` use `isStanding`. With tests of labels, board, item.
2. C8: `docs/text.ts`, `annotate/text.ts`, `Overview.tsx`, `MissingNote.tsx`, `ExpertAssign.tsx`, `Header.tsx`, `Notice.tsx`, tests.
3. `web/src/threads/model.ts` (`asks`), `web/src/item/mainAction.ts` + test.
4. `web/src/item/chips.ts`, `web/src/ui/FlagChip.tsx`, `web/src/item/LinkTip.tsx`, `web/src/board/tips.ts`.
5. `web/src/item/ItemTop.tsx`, `web/src/item/item.css`, `ItemPage.tsx`, `ThreadsTab.tsx`. New `web/e2e/item-top.spec.ts`.
6. `web/src/item/ChipRow.tsx`.
7. `Header.tsx` (C2, C5), `Notice.tsx` (C6), `DocHead.tsx`, delete `HeaderSlot.tsx`. `flag-matrix.test.tsx`, `header-actions.test.tsx`.

Steps 1 to 4 are clear parts. 5 to 7 need the prototype's findings above. 5 to 7 touch the same files: one after the other. Steps 1 and 2 share files too.

## Web size

- **Entry: static graph does not grow.** No new static import in an entry module. Texts in `labels.ts` add about 0.1 KB, `HeaderSlot` goes.
- New files hang on `ItemPage.tsx`, which is lazy.
- Measured: prototype adds 1.6 KB script and 0.9 KB styles (gzip) to the `ItemPage` chunk, without `chips.ts`, `mainAction.ts` and menu, but with code of B and C.
- Estimate for all: **+3.5 to +4.5 KB (`LinkTip` about 0.5) on `src/item/ItemPage.tsx` (32235)**, same on `src/item/edit.tsx` (44944), which counts that chunk. More than the slack of 1 KB: **coordinator must allow both lines before they are raised**, with the numbers of the build.
- `DocsTab`, `ThreadsTab`, `tips.ts`: inside the slack.

## Tests

No test waits for time: `expect.poll` on positions. The app clock is set where ages show.

| Test | Covers |
|---|---|
| `web/src/item/flag-matrix.test.tsx`, extended | Each reason and state: chip text, tooltip or none, no sentence, at most one primary button. Fails for a reason without a place |
| `web/src/item/mainAction.test.ts`, new | Table of cases: order, two threads, foreman's doc, failure beside a wait, held, offline, every F6 action in main or menu |
| `web/src/item/header-actions.test.tsx`, changed | Buttons that move to the menu |
| `web/src/text/labels.test.ts`, `web/src/board/board.test.tsx`, changed | Red texts on cards |
| `web/e2e/item-top.spec.ts`, new, page and dialog | Edge at rest and scrolled, focus in top, part and thread start, Shift+Tab, tab change, growing top. Heights of R5.1 with most chips |
| Same file, phone 390 and 320 | x = chips in the popup, no cut, "i" in row and popup without navigation, Escape twice, chip changes while popup is open, focus after the last chip goes |
| Same file, "Blocked by", page and phone popup | Mouse from "i" to the link keeps it open (`mouse.move` with steps), Tab and Enter, tap, Escape closes tooltip, then popup. Waits for states, no timer |
| `web/e2e/nav.spec.ts:164`, extended | Back on an item page |
| `web/e2e/threads-compose.spec.ts`, extended | Low phone window: field and "Reply" free, tap sends |
| `web/e2e/axe.spec.ts`, one state more | Popup open, light and dark |
| `web/e2e/details-edit.spec.ts:608`, set-up changed | It centres the opener below the top. Menu is whole there |
| 19 text places in `web/e2e`, tests that press "Move to…", "Edit" or "More" | New texts, way through the menu |

Existing browser tests on the sticky prototype: 1,910 pass unchanged, one fails: the set-up named above.

**By hand [H]:** find in page with the search bar, page and dialog. Keyboard of iPhone and Android. Safari: growing top. Real 200 % zoom. VoiceOver: row, "x More", popup, link in the tooltip.

## Requirements to parts

| Requirement | Part |
|---|---|
| R1.1 | C2, C4, C6 |
| R1.2 | Fact table |
| R1.3 | Tests, `flag-matrix` |
| R1.4 | C3, C4 |
| R1.5 | C4 `LinkTip` |
| R1.6 | C4 `foremanSteps`, C5 waiting list, C6 limits |
| R1.7 | C6 |
| R2.1, R2.3, R2.4 | C5 main |
| R2.2 | C5 several waiting |
| R2.5 | C5 menu |
| R3 | C8 |
| R4.1 to R4.3 | C1 |
| R4.4 | C1 rule 1, C7 |
| R4.5, R4.7, R4.8 | C1 rules 1, 3 |
| R4.6 | C1, [H] |
| R4.9 | C1 rule 4, C6 |
| R4.10 | C1 layer, C3 |
| R5.1, R5.2 | C2, Heights |
| R5.3 | C1 rule 6 |
| R5.4 | C3, Heights |
| R6 | C2, C3, Heights |
| R7 | Pictures 1 to 11 in the thread. R7.5 and R7.6: human |
| R8.1, R8.2 | C4 |
| R8.3 | C2 desktop |
| R9.1 to R9.4 | C3 what fits |
| R9.5 to R9.9 | C3 table, C4. Links of R9.6: "Waiting on you" chip, id in the tooltip of "Blocked by" |

## Changelog

- 2026-12-30: proposals, fact table, common parts.
- 2026-12-30: full design after human's choice. Q1 to Q3 closed: web only (NG4), full title by press, doc for the foreman shows no chip while a thread waits (#311).
- 2026-12-30: review: main button is the oldest thing with an action, list stays oldest first. Tips follow the new lines of the chip list.
- 2026-12-30: human: "I approve it with a small change to the "Blocked by" chip. Rename this chip literally to "Blocked by". The `it_...` with a link lives inside the tooltip and as a link, is clickable." New `LinkTip`, `target` of `FlagChip` gone.
