# Pernix item screens

Screens 3, 4, 5, 6 and 8 of proposal section 3: Item detail, Spec docs, Threads, Review and QA reports, Assignment and start, plus 14 Markdown annotation from the first human review. Each state exists for Desktop (1440) and Mobile (393, iPhone 16) in the light theme. The main state of each screen also has a Dark copy in variable mode `dark`.

## Files

| Path | What |
|---|---|
| `design/screens/item/item.figcraft` | The screens. It starts as a copy of `design/pernix.figcraft`, so it also carries the design system pages. The screen pages are `03 Item detail`, `04 Spec docs`, `05 Threads`, `06 Review and QA reports`, `08 Assignment and start`, `14 Markdown annotation`. |
| `design/screens/item/exports/<page>/<frame>.png` | A PNG of every screen frame and notes frame. |
| `design/screens/item/build/` | The generator. `kit.py` holds the instance helpers and the build driver, `shell.py` the item page frame, `p3_*.py` to `p8_*.py` and `p14_annotate.py` one page each. |

Rebuild: `python3 design/screens/item/build/build.py && design/screens/item/build/export.sh`. The generator reads `design/pernix.figcraft` and reuses `design/build/core.py` without changing either. It overwrites `item.figcraft`.

## Page layout

Each page has `Notes — <screen>` at x 0 with the product rules, transitions and who may do what. Each row to its right is one state: Desktop, Mobile, then Dark Desktop and Dark Mobile for the main state. Frames are named `<nn> <Screen> · <Desktop|Mobile> · <State> · <Light|Dark>`.

## Frames

### 03 Item detail (main state: In Progress)

Draft · Planned · blocked · Specifying · In Progress · Code Review · round 2 · QA · cases · QA · execution · PR · CI running · PR · CI failed · PR · merge waits for you · PR · merged, cleaning up · Done · sealed · Abandoned · Tampered · Edited on two machines.

### 04 Spec docs (main state: Design waits for you)

Design waits for you · Requirements approved in the UI · Design approved verbally · Requirements edited after approval · Tasks waits for Design · Tasks live progress · Changes requested with notes (Request changes now opens page 14 instead of a reason dialog) · Editing Auto Approve (menu, bottom sheet on mobile).

### 05 Threads (main state: Open thread, your turn)

Thread list · Open thread, your turn · New thread · Agent's turn, reply sending · Reply failed · Resolved, item Done · No threads yet · Reply with formatting · Reply preview · Image pasted, uploading · Image upload failed · Reply posted with an image.

### 06 Review and QA reports (main state: Code Review rounds)

Code Review rounds · QA phase 1, cases in review · QA phase 2, run report · Round cap reached.

### 08 Assignment and start (main state: Ready to start)

Ready to start · Start requested · Working · Agent blocked on you · Terminal gone · Assigned to you.

### 14 Markdown annotation (main state: With notes)

Empty · Selecting a passage · Adding a note · With notes · Editing a note · Note deleted · Sending · Sent · Custom markdown file · Read-only, item Done.

Totals: 40 Desktop and 40 Mobile light frames, 10 Dark frames, 5 notes frames.

## How the screens use the system

Every chip, button, field, tab, avatar, assignee, banner, thread part, dialog, sheet and bar is an instance of a system component, set through its properties and slots. Everything else is a frame or text bound to `color/*` variables and `Pernix/*` text styles. No new colour, style or component was added.

Where a component has no property for a text or a nested state, the generator sets that one layer inside the instance (an override, not a detach). Each such case is a gap below.

## Design-system gaps

All gaps this set listed are resolved in design system 2.0. The merged list and the components that close each gap are in `design/README.md` under "Version 2.0". The frames use system components, properties and slots only, with no nested overrides. Item kit: `build/kit.py` and `build/shell.py` use the shared lookup in `design/screens/common.py`. Panel bodies are local slot content on `_Slot content`, filled at the end of the build.

Still composed on purpose: rendered markdown (headings, paragraphs and tables from text styles), and table bodies whose columns differ from the item Table row (for example the Repos table on System status).
