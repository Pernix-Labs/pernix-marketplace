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

All gaps this set listed are resolved in design system 2.0. The merged list and the components that close each gap are in `design/README.md` under "Version 2.0". The frames use system components, properties and slots only, with no nested overrides. `build.py` uses the shared lookup in `design/screens/common.py` and runs in one pass. It sets no nested overrides.

Still composed on purpose: rendered markdown (headings, paragraphs and tables from text styles), and table bodies whose columns differ from the item Table row (for example the Repos table on System status).
