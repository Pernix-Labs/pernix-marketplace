# Pernix design system

High-fidelity design system for Pernix: Agent Mission Control, built headless in FigCraft. Screens (Board, Filter bar, Item detail, Create and edit, and the rest of the app) come later and use only what this file defines.

Inspired by two references, copying neither: the Orca app's graphite neutrals and dense developer layout, and the Forvox backoffice's ink ladder, dot-and-word status washes, flat bordered surfaces and light/dark variables. Pernix adds its own iris accent and item vocabulary.

## Files

| Path | What |
|---|---|
| `design/pernix.figcraft` | The design system. One page per sheet. |
| `design/exports/<page>/<frame>.png` | A PNG of every top-level frame. |
| `design/assets/agents/` | Agent logos for the Avatar: `claude.png`, `opencode.svg` (drawn as a vector), `antigravity.png` (converted from the supplied WebP). |
| `design/assets/samples/screenshot.png` | The sample image used by Image upload and Image thumb. |
| `design/build/index.py` | Writes `design/INDEX.md` from the three screens files after they are rebuilt. |
| `design/build/*.py` | The generator that writes `pernix.figcraft` through `figcraft-cli run`. |
| `design/build/export.sh` | Re-renders every frame into `design/exports/`. |

Rebuild: `python3 design/build/build.py && design/build/export.sh`, then rebuild and export the three screens sets and run `python3 design/build/index.py`. The generator overwrites the file. To extend the system, change the generator and rebuild. If you edit `pernix.figcraft` directly, the generator no longer matches it, so say so in your PR.

## Page layout

Every page has the same three top-level frames from left to right:

1. `Notes — <sheet>` (x 0, paper colour): usage rules and product rules. It sits outside the design frames and is never part of a screen.
2. `<nn> <Sheet> — Light` (x 600): the sheet. Main components live here.
3. `<nn> <Sheet> — Dark`: a duplicate of the Light sheet in variable mode `dark`. Its components are instances of the Light mains.

`00 Cover` and `01.1 Colour` have no Dark copy. The Colour sheet shows both modes in each row.

## Pages and components

| Page | Components (variant properties; text properties; slots) |
|---|---|
| 00 Cover | Principles and index |
| 01.1 Colour | Every `color/*` variable with its light and dark value and use. Agent identity tiles. |
| 01.2 Type | Text styles `Pernix/*` |
| 01.3 Spacing, radius, elevation | `space/*`, `radius/*`, shadow-1/2/3, desktop, tablet and mobile layout grids |
| 01.4 Icons | `Icon/<name>`, 42 icons on a 16 px grid, including the markdown toolbar set (heading, bold, italic, code, list, task, quote, image) and note, edit, trash, upload |
| 02.1 Buttons | Button (Variant Primary, Secondary, Ghost, Danger × State Default, Hover, Focus, Disabled, Loading × Size Md, Sm, Touch; Label). Icon button (Variant × State × Size). |
| 02.2 Text fields | Input and Textarea (State Default, Hover, Focus, Filled, Error, Disabled, Read-only × Size Md, Touch; Label, Value, Helper). Search (State × Size; Value). |
| 02.3 Selects and menus | Select (7 states × Size; Show avatar and Avatar swap for the Agent and Assignee pickers). Multi-select (Default, Open, Filled, Disabled × Size). Menu item (Kind Single, Multi, Agent × State × Size; Label, Meta; Avatar swap on Agent). Assembled menus. |
| 02.4 Choice controls | Checkbox (Value Off, On, Mixed × State). Radio. Toggle (Value × State × Size). Toggle row (Label, Description), used for Auto Merge. |
| 03.1 Status, flags, pips | Status chip (9 statuses; square r-xs corners, no dot). Flag chip (Blocked, Waiting on you, Waiting on foreman, Attention, Paused, Tampered; Age). Doc pip (Missing, Draft, Pending review, Approved, Changes requested; Letter). Type badge. Count badge. |
| 03.2 Assignee and avatars | Avatar (claude, opencode, antigravity with their logo; codex and Other as letter tiles; Human, Unassigned × Sm, Md). Liveness (Working, Idle, Blocked, Gone). Assignee (Agent, Human, Unassigned × Compact, Full; Label or Name, Detail). |
| 04.1 Item card | Item card (Type One-Off, Spec × State Default, Hover, Selected, Dragging, Read-only, Offline; Id, Title; slots Flags, Assignee, Docs; boolean Show flags). Item card · Mobile. Skeleton card. |
| 04.2 Board column | Column header (Status; Count). Column (Default, Drop allowed, Drop rejected; slots Header, Cards). Status switcher for mobile (Status; Count). |
| 05.1 Navigation | Nav item, Connection, Top bar (desktop), Mobile header (Root, Detail), Mobile tab bar, Breadcrumb |
| 05.2 Tabs and segmented | Tab (State × Size; Label, Count, Show count). Segmented. |
| 05.3 Filter bar | Filter chip (Kind Menu, Toggle × State). Filter bar for desktop (Default, Applied). Filter row for mobile (Default, Applied). |
| 06.1 Table and list | Table header. Table row (Default, Hover, Selected; Id, Title, Updated; slots Status, Assignee, Flags). List row for mobile. |
| 06.2 Thread | Thread post (Human, Agent × Default, Unread, Sending, Failed, plus System; Author, Meta, Body; Attachments slot for posted images). Thread header (Your turn, Agent's turn, Resolved). Composer (Default, Focus, Preview, Uploading, Upload failed, Read-only × Desktop, Mobile), built on the markdown editor. Thread row. Item cite. |
| 06.3 Markdown | Content styles (`Pernix/md-h1..h3`, body, lists, tasks, code, quote, table, link, cite). Doc header for Spec docs (Pending review, Approved, Approved verbally, Changed after approval). |
| 06.4 Markdown editor | Markdown toolbar (Mode Write, Preview × Size Md, Sm, Touch). Image upload (Uploading, Uploaded, Failed × Size; Name, Meta). Image thumb (Post, Grid, Row; Caption). Markdown editor (Default, Focus, Filled, Preview, Uploading, Upload failed, Error, Disabled × Md, Touch, Tall, Touch tall; Label, Value, Helper; Attachments slot). |
| 06.5 Annotation | Doc line (Style Body, Heading, Bullet, Code × State Default, Highlighted, Active, Selecting × Size; Lines, Text, Marker). Selection bar (Desktop, Mobile; Lines). Note card (Default, Active, New, Editing, Sent, Read-only × Size). Request changes bar (Empty, Ready, Sending, Sent, Read-only × Size; Summary, Command). |
| 07.1 Dialogs | Dialog (Sm 400, Md 560; Title, Description; slots Body, Footer). Abandon, override, failed precondition and move-back dialogs. |
| 07.2 Bottom sheets | Bottom sheet (Title; slot Body). Select, filter, move-to and confirm sheets on a 393 px phone. |
| 07.3 Popovers, tooltips, toasts | Tooltip (Top, Bottom). Popover. Toast (Success, Error, Info). |
| 08.1 Banners | Banner (Info, Warning, Error, Success, Sealed; Title, Body; slot Action). Item notices for tampered, abandoned and start requested. |
| 08.2 Empty, loading, error | Empty state (Page, Column, Mobile; Title, Body; slot Action). Loading columns. Error page (Desktop, Mobile). |

## Tokens

- **Colour:** one variable collection, `Pernix`, with modes `light` and `dark`. Every fill, stroke, text colour and shadow colour binds to a `color/*` variable. Never type a hex value. The Notes paper colour and the agent logo images are the only exceptions, because they are not Pernix colours. 2.1 adds `color/highlight`, `color/highlight-active` and `color/selection` for annotation.
- **Status colours:** `color/status/<status>-wash` and `-ink` for the nine statuses. **Flag colours:** the shared feedback colours plus `color/flag/waiting-*`.
- **Type:** text styles `Pernix/<role>`. Inter stands in for the UI font and Liberation Mono for code, ids, handles, SHAs and ages. Both are built into FigCraft. Always build with `--no-system-fonts`.
- **Spacing and radius:** number variables `space/*` (2–48) and `radius/*` (r-xs 3, r-sm 6, r-md 8, r-lg 12, r-full).
- **Elevation:** cards are flat with a border. shadow-1 is for hover, shadow-2 for popovers, menus and toasts, and shadow-3 for dialogs, sheets and a dragged card. Focus is a 1 px accent-solid stroke with a 3 px accent-ring halo.

## Version 2.0

Version 2.0 (shown on the cover) merges the gap lists of the three screen sets (system 20, board 17, item 16) into one list. Every real gap is closed in the system, in Light and Dark, with notes:

1. **App shell:** Top bar is Active (Board, Needs you, Project, System) × State (Connected, Reconnecting, Offline), plus a No session state with the logo only. It has a Needs you count, and New item is Secondary. New components: Status bar, Mobile header (Root, Detail and Form × connection states), Mobile tab bar with all four destinations and a count. Breadcrumb has Section, Project and Item text.
2. **Board:** Board rail names all nine statuses with counts and arrows, so the off-screen columns are reachable. Column has Message text. Filter bar has a Controls slot and Count text. Filter row has Search and Applied slots.
3. **Inputs:** Token, Multi-select (Tokens slot, Read-only), Menu (Items slot, search, footer), Field group (Group, Note, Options slot), Textarea Tall and Touch tall, Select Show helper, Icon button with an Icon swap, Segmented with a Selected option.
4. **Outcomes:** Result (Pass, Fail, Blocked, Waived, Running, Approved, Changes requested), Health (tone × size), Check row, Move target (status × Allowed or Locked, with a rule).
5. **Containers:** Panel (header, count, meta, Action and Body slots), Section header, Row, Key-value row, Skeleton, Paragraph, Code block, Quote. Table header, Table row and List row have a Select column.
6. **Item:** Doc header (State × Doc × Size, Record text, Actions slot), Doc tab, Thread header (mobile size, turn, age), Thread row (Selected, Flags slot), Composer (Draft, Actions slot), and Avatar swaps on Assignee and Thread post.
7. **Overlays and feedback:** Dialog and Bottom sheet use Heading and Summary, so they never pass Title or Description to instances in their slots. Bottom sheet also has a Footer slot. Toast has an Action slot. Banner has a Mobile size and Show action. Empty state has an Icon swap and Show icon. Error page has Title, Body, Command and Footnote.

Slot content that is specific to one screen, such as a Panel body, is built as a local component on each screens file's `_Slot content` page, because slots only accept components.

## Version 2.1: changes from the first human review

The review of 2026-11-17 asked for five changes. `design/INDEX.md` maps each to the frames that show it.

1. **Vertical alignment:** single-line text (every value, placeholder, label and count that truncates) now takes its line height as its box. FigCraft gave a truncating text a 15 px box, so a 22 px line overflowed downward and sat low in its 32 or 44 px control. The fix is in `core.T`, so every control and every screen inherits it.
2. **Status chip:** square r-xs corners and no dot, so it never reads as a flag. Column header, board rail, status switcher and move targets use a square status mark.
3. **Assignee:** agent logos in the Avatar, letter fallback for agents without a logo and for the human, agent name dropped beside a logo. Pickers show the Avatar too.
4. **Markdown editing:** the Markdown editor (06.4) replaces the Textarea for descriptions, replies, notes and the charter; images attach by button, paste or drop, with progress and errors, and show under their message and in Attachments.
5. **Annotation:** markdown attachments open in an annotation view (06.5 and screens page 14). Spec docs request changes only through it.

## Conventions for the next designers

1. Build screens only from instances of these components, plus frames that bind to these variables and styles. If you need something new, add it to the system first, with Light, Dark and Notes, then use it.
2. Each screen page has a `Notes — <screen>` frame at x 0, outside the design frames. It holds the rules, transitions and who may do what. Screen frames hold only UI.
3. Name frames `<nn> <Screen> · <Desktop|Mobile> · <State>`. Desktop is 1440 wide. Mobile is 393 wide (iPhone 16).
4. Mobile is the same web app in a responsive layout. Under 640 px, use bottom sheets instead of popovers, menus and dialogs, Touch sizes (44 px), the status switcher instead of columns, and the mobile header plus tab bar. There is no sign-in screen.
5. Status is never shown by colour alone. A status is a square-cornered chip with its word and no dot (or the square status mark in columns, the rail and move targets). A flag is a pill with a dot, its word and its age. Labels describe behaviour and never expose internal switch or flag names.
6. Use one Primary button per view. Danger is only for Abandon, Override and restoring a sealed version.
7. Set the content through component properties and slots (`instance.setProperties`, `instance.slotInsert`). Do not detach instances.
8. Agents show their Avatar: the logo for claude, opencode and antigravity, the initial otherwise. Beside a logo the agent name is dropped, so an assignee reads `opus-5.5`, not `claude · opus-5.5`.
9. Descriptions, comments, replies and notes use the Markdown editor, never the Textarea. The Textarea stays for plain reasons (abandon, override).
10. Data vocabulary: the statuses and flags on page 03.1, ids like `it_3f9a01c2d4`, agents claude, opencode, antigravity and codex, and the human shown as **You** on one merged board.
