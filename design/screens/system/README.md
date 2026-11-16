# Pernix screens: app shell, Project, System status, First open

Screens 11, 12 and 13 of `pernix/proposal.md` section 3, plus the app shell and navigation every screen shares. Desktop is 1440 wide, Mobile 393 wide. Every frame has a Light version; the main state of each screen also has a Dark copy (variable mode `dark`).

## Files

| Path | What |
|---|---|
| `system.figcraft` | The screens. Pages `00 App shell and navigation`, `11 Project`, `12 System status`, `13 First open and session`. |
| `exports/<page>/<frame>.png` | A PNG of every top-level frame (42 frames and 4 notes frames). |
| `build.py` | The generator. It reuses `design/build/core.py` and writes `system.figcraft` through `figcraft-cli run`. |
| `export.sh` | Re-renders every frame of the four screen pages into `exports/`. |

Rebuild: `python3 design/screens/system/build.py && design/screens/system/export.sh`.

`system.figcraft` starts from a copy of `design/pernix.figcraft`, so its first 24 pages are the unchanged design system and every screen instance links to those components. `pernix.figcraft` is not published as a FigCraft library, so a separate screens file cannot link to it any other way. `build.py` never writes to `pernix.figcraft`.

Each page has a `Notes — <screen>` frame at x 0 with the product rules (what each state means, who may do what). Desktop frames sit in the first row, Mobile frames in the second row at y 2400, and each Dark copy closes its row.

## Frames

### 00 App shell and navigation

| Frame | Shows |
|---|---|
| `00 App shell · Desktop · Connected` (+ Dark) | Top bar with Board active, filter bar, board body. |
| `00 App shell · Desktop · Reconnecting` | Connection Reconnecting, New item disabled, info toast. |
| `00 App shell · Desktop · Offline` | Connection offline, error banner, cards in their Offline state. |
| `00 App shell · Mobile · Connected` (+ Dark) | Root header, filter row, status switcher, cards, tab bar. |
| `00 App shell · Mobile · Reconnecting` | Header shows Reconnecting, New dimmed, toast above the tab bar. |
| `00 App shell · Mobile · Offline` | Header offline, error banner, Offline cards. |

The Project and System pages show the Project and System destinations active, and the Needs you and item pages belong to the other designers.

### 11 Project

| Frame | Shows |
|---|---|
| `11 Project · Desktop · Normal` (+ Dark) | Project select, charter, standing rulings, context, repos, items by status. |
| `11 Project · Desktop · Editing charter` | Write and Preview control, charter textarea, Cancel and Save charter. |
| `11 Project · Desktop · Switch project` | Project select open with the Orca projects menu. |
| `11 Project · Desktop · Empty` | New Orca project: no charter, rulings or context. |
| `11 Project · Desktop · Loading` | Skeleton blocks. |
| `11 Project · Mobile · Charter` (+ Dark) | Charter tab. |
| `11 Project · Mobile · Rulings` | Rulings tab. |
| `11 Project · Mobile · Context` | Context tab with repos and items by status. |
| `11 Project · Mobile · Editing charter` | Charter editor with stacked Touch buttons. |
| `11 Project · Mobile · Switch project` | Project bottom sheet. |
| `11 Project · Mobile · Empty` | No charter yet. |

### 12 System status

| Frame | Shows |
|---|---|
| `12 System status · Desktop · Healthy` (+ Dark) | Daemon, Orca and Sync cards, repos table, footprint footer. |
| `12 System status · Desktop · Degraded` | Push to one repo failing, with the warning banner and Retry push. |
| `12 System status · Desktop · Orca disconnected` | Orca runtime socket not answering. |
| `12 System status · Desktop · Daemon unreachable` | The shared error page under an offline top bar. |
| `12 System status · Desktop · Loading` | Skeleton cards. |
| `12 System status · Mobile · Healthy` (+ Dark) | Stacked cards and a repo list. |
| `12 System status · Mobile · Degraded` | Push failing. |
| `12 System status · Mobile · Orca disconnected` | Orca not answering. |
| `12 System status · Mobile · Daemon unreachable` | The mobile error page. |

### 13 First open and session

| Frame | Shows |
|---|---|
| `13 First open · Desktop · Opening` (+ Dark) | Token exchange in progress, no session yet. |
| `13 First open · Desktop · Link no longer works` | Used, expired or wrong token. |
| `13 First open · Desktop · Session ended` | Dialog over the stale, read-only board. |
| `13 First open · Desktop · Daemon unreachable` | Error page before any session. |
| `13 First open · Mobile · Opening` (+ Dark) | Token exchange. |
| `13 First open · Mobile · Link no longer works` | Used, expired or wrong token. |
| `13 First open · Mobile · Session ended` | Bottom sheet over the stale board. |
| `13 First open · Mobile · Daemon unreachable` | Error page. |

## Design-system gaps

Each gap is built as the closest composition from existing components, variables and text styles. No new style was added. Overrides on nested layers of an instance are listed so the next system version can turn them into properties.

| # | Gap | What these screens do |
|---|---|---|
| G1 | Top bar has no property for the active destination. Board is always active. | Override the nested Nav item states for Project and System. |
| G2 | Top bar has no Reconnecting state. | Override the nested Connection to Reconnecting and New item to Disabled. |
| G3 | Top bar has no variant for the time before a session exists. | Hide the nested nav, connection, New item and avatar, which leaves the logo. |
| G4 | Mobile tab bar Active covers only Board and Needs you. | Recolour the nested glyph and label of Project or System to accent-ink. |
| G5 | Mobile header Root has no offline, reconnecting or no-session variant. | Override the nested Connection, dim the New icon to ink-disabled, or hide both. |
| G6 | Empty state has no icon property, and its board glyph cannot be replaced inside an instance. | Hide the icon wherever the board glyph would be wrong (charter, link no longer works). |
| G7 | Table row is item-specific (Id, Title, Status, Assignee, Flags, Updated). There is no generic data table. | Repos table built from frames with the Table header tokens: surface-inset header, eyebrow-10, hairline rows 44 high. |
| G8 | No key-value row for label and value pairs. | label-13 ink-2 label in a fixed column with a label-13 or mono-12 value. |
| G9 | No health indicator with a dot and a word other than Connection, whose text is fixed to pernixd. | Dot plus word composition with positive-600, info-600, negative-600 or ink-3. |
| G10 | Skeleton card is the only skeleton. There is no skeleton block. | Sunken bars with r-xs, as on sheet 08.2. |
| G11 | No panel or card container for page sections. | Surface frame with border, r-md, 20 padding and a heading-14 header. |
| G12 | Bottom sheet footer is not optional and its button labels are not properties. | Hide the footer for select sheets and override the nested button labels. A sheet without a footer has no 34 px safe area. |
| G13 | Dialog and Bottom sheet Body slots accept only components, so plain body text has no place. | Dialog uses Description. Session ended sheet overrides the placeholder text with body-14 ink-2. |
| G14 | Textarea has a fixed height, with no auto-grow or tall size for long markdown. | The charter editor shows a short excerpt. |
| G15 | The Top bar always carries a Primary New item, so a page with its own primary action (Save charter) shows two Primary buttons, against rule 6. | Kept as is. The system should decide whether the top bar's New item counts. |
| G16 | Toast always has an action button. | Hidden for the Reconnecting toast, which has nothing to act on. |
| G17 | Banner Action slot cannot be left empty. | Hidden on mobile banners, where the action is a full-width Touch button under the banner. |
| G18 | Assembled menus on sheet 02.3 are not a component. | Project menu: Menu item instances in a surface frame with border, r-lg and shadow-2. |
| G19 | Error page text is fixed. | Reused only where the message fits: the daemon is unreachable. |
| G20 | `pernix.figcraft` is not published as a library. | Screens file embeds a copy of the system (see Files). |
