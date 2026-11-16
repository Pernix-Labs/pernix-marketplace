# Pernix item screens

Screens 3, 4, 5, 6 and 8 of proposal section 3: Item detail, Spec docs, Threads, Review and QA reports, Assignment and start. Each state exists for Desktop (1440) and Mobile (393, iPhone 16) in the light theme. The main state of each screen also has a Dark copy in variable mode `dark`.

## Files

| Path | What |
|---|---|
| `design/screens/item/item.figcraft` | The screens. It starts as a copy of `design/pernix.figcraft`, so it also carries the design system pages. The screen pages are `03 Item detail`, `04 Spec docs`, `05 Threads`, `06 Review and QA reports`, `08 Assignment and start`. |
| `design/screens/item/exports/<page>/<frame>.png` | A PNG of every screen frame and notes frame (95). |
| `design/screens/item/build/` | The generator. `kit.py` holds the instance helpers and the build driver, `shell.py` the item page frame, `p3_*.py` to `p8_*.py` one page each. |

Rebuild: `python3 design/screens/item/build/build.py && design/screens/item/build/export.sh`. The generator reads `design/pernix.figcraft` and reuses `design/build/core.py` without changing either. It overwrites `item.figcraft`.

## Page layout

Each page has `Notes — <screen>` at x 0 with the product rules, transitions and who may do what. Each row to its right is one state: Desktop, Mobile, then Dark Desktop and Dark Mobile for the main state. Frames are named `<nn> <Screen> · <Desktop|Mobile> · <State> · <Light|Dark>`.

## Frames

### 03 Item detail (main state: In Progress)

Draft · Planned · blocked · Specifying · In Progress · Code Review · round 2 · QA · cases · QA · execution · PR · CI running · PR · CI failed · PR · merge waits for you · PR · merged, cleaning up · Done · sealed · Abandoned · Tampered · Edited on two machines.

### 04 Spec docs (main state: Design waits for you)

Design waits for you · Requirements approved in the UI · Design approved verbally · Requirements edited after approval · Tasks waits for Design · Tasks live progress · Request changes (dialog, bottom sheet on mobile) · Editing Auto Approve (menu, bottom sheet on mobile).

### 05 Threads (main state: Open thread, your turn)

Thread list · Open thread, your turn · New thread · Agent's turn, reply sending · Reply failed · Resolved, item Done · No threads yet.

### 06 Review and QA reports (main state: Code Review rounds)

Code Review rounds · QA phase 1, cases in review · QA phase 2, run report · Round cap reached.

### 08 Assignment and start (main state: Ready to start)

Ready to start · Start requested · Working · Agent blocked on you · Terminal gone · Assigned to you.

Totals: 40 Desktop and 40 Mobile light frames, 10 Dark frames, 5 notes frames.

## How the screens use the system

Every chip, button, field, tab, avatar, assignee, banner, thread part, dialog, sheet and bar is an instance of a system component, set through its properties and slots. Everything else is a frame or text bound to `color/*` variables and `Pernix/*` text styles. No new colour, style or component was added.

Where a component has no property for a text or a nested state, the generator sets that one layer inside the instance (an override, not a detach). Each such case is a gap below.

## Design-system gaps

Each gap lists what the screens do instead. Adding these to `design/pernix.figcraft` would remove the overrides and compositions.

1. **Doc header** has no text properties for the doc name, the approval record or the approve button label, and no mobile size. Desktop overrides the texts and the pip letter. Mobile composes the header from Doc pip, heading-14, caption-12 and Touch buttons.
2. **Breadcrumb** and **Mobile header (Detail)** show a fixed item id. The id is overridden per item.
3. **Thread header** has no mobile size, a fixed "claude's turn" label and no way to drop Resolve/Reopen on a frozen thread. Desktop overrides the label and hides the button. Mobile composes the header from the thread icon, heading-14, Flag chip and a Ghost Touch button.
4. **Thread row** has a fixed Waiting on you flag and no Selected state. Rows override or hide the flag. The open thread uses the Hover state.
5. **Thread post (Agent)** and **Assignee** always show the claude avatar, and Assignee Full always shows Working liveness. The nested Avatar and Liveness are overridden for codex, opencode, antigravity and for Idle, Blocked and Gone.
6. **Multi-select** Filled and Open show fixed chips. The Auto Approve chips are overridden to Requirements and Design.
7. **Composer** has a fixed placeholder, draft and button label. New thread overrides them to its draft and Post.
8. **Bottom sheet** footer buttons have fixed labels. They are overridden per sheet.
9. **Empty state** has a fixed board icon and its Action cannot be left empty. The Action is hidden where there is no action.
10. **Result marker** for PASS, FAIL, BLOCKED, WAIVED, review verdicts, Running and Resolved does not exist. It is composed as a dot plus word on the shared feedback washes (`positive`, `negative`, `caution`, `info`, `sunken`) in micro-11, the same shape as Status chip.
11. **Details panel, dependency row, attachment row, history event, stage card, CI check row and assignment record** are not components. They are composed from the card recipe (surface, border, r-md), hairline dividers, caption-12 keys and Item cite, Status chip and Assignee instances.
12. **Doc switcher** (Doc pip beside a Tab) is not a component. It is composed from both.
13. **Rendered markdown** is not a component. It is composed from the `Pernix/md-*`, body-14 and mono-13 styles as on sheet 06.3, with Checkbox instances for tasks.
14. **Banner** keeps its action beside the text on mobile. The system notes say it moves under the text; the component has no mobile layout.
15. **Tab bar** has no scrolling or overflow pattern. Mobile shows four tabs (Overview, Docs, Threads, Reports) and puts History and Assignments at the end of Overview.
16. **Dialog** body content does not fill its width by default. The Textarea is set to fill.
