# Web UI navigation audit (v0.0.14)

Input to the 2026-12-10-web-nav requirements. Method: headless Playwright against the fake daemon (`web/e2e/fake`), desktop 1440x900 and mobile 390x844. Fake data adds three Orca projects whose keys differ from their names: `orca-1` = `pernix-e2e-sandbox`, `orca-2` = `Claude-Forvox-PA` (repo skipped, not git), `orca-3` = `zeta-empty` (0 items). Screenshots: `.claude/orca-spec/runs/run_d75bdb53032a/audit/shots/` (git-ignored), named `<desktop|mobile>-<id>-<state>.png`. Below, `S09` means both `desktop-09-*.png` and `mobile-09-*.png`.

## 1. Route map

Routes live in `web/src/routes.ts:68`. Matching is in `web/src/router.ts:8`. The URL holds path plus query. Hash is used only by `/open`.

| URL | Page | State held in URL | State lost on reload / share |
|---|---|---|---|
| `/` | redirects to `/board` (`canon`, `web/src/router.ts:24`) | none | none |
| `/open#t=<token>` | session exchange, then replace to `/board` | token, scrubbed | n/a |
| `/board` | Board | none | Filters (project, repo, mine, type, flag, text) are in localStorage `pernix.board.filters`: they survive reload on the same browser but are not shared. Lost on reload and on Back: horizontal column scroll, "Show N more" expansion, the mobile status column |
| `/needs-you` | Needs you | none | Bulk merge selection |
| `/project` | Project, first project by name | none | Which project is shown depends on the alphabetical order of names, not on the URL |
| `/project?p=<orca key>&t=<charter\|rulings\|context\|history>` | Project | project key, mobile tab (`t` is ignored on desktop) | Open History panel (desktop), open dialogs, charter draft |
| `/project?p=<anything else>` | Project of the **first project by name**, URL unchanged | nothing correct | All of it. This is the reported bug, F1 |
| `/system` | System status plus settings | none | Unsaved limit field |
| `/items/new[?from=<id>]` | New item form | follow-up source | Draft (a leave guard protects it) |
| `/items/:id` | Item, Overview tab | item, tab | Scroll, open dialogs |
| `/items/:id/:tab` (`docs`, `threads`, `reports`, `history`, `assignments`) | Item tab | tab, `?doc=` / `?thread=` / `?report=` | Composer drafts (guarded) |
| `/items/:id/attachments/:at` | Item with annotate view | attachment | none |
| `/items/:id/edit` | Edit form | item | Draft (guarded) |
| anything else, or a bad `:id` | Page not found | n/a | n/a |

## 2. Per page

| Page | Ways in | Ways out | Back / forward / reload | Breadcrumb | Active nav | Empty / disabled states | Shots |
|---|---|---|---|---|---|---|---|
| Board | Nav, `/`, `/open`, "Go to board" on errors, "Open on the board" on Project, breadcrumb root | Card to item, New item, nav | Filters come back from localStorage. Column scroll and "Show more" reset on Back (desktop: scrollLeft 428 to 0, 46 to 36 cards shown). The mobile status column resets to the first non-empty column (Specifying to Draft, 14 to 4 cards) | none | Board | Project filter for a project with 0 items is pruned silently, so the whole board shows (F5) | S01, S19, S20, A1, A3, `mobile-A0-status-switcher` |
| Needs you | Nav (with count badge) | Row to `/items/:id[/tab?x=]`, "Back to board" on empty | Mobile in-app Back returns to Needs you. Selection is lost | none | Needs you | Bulk merge is disabled with no selection | S02, E1 |
| Project | Nav, item and form breadcrumb (broken, F1), picker | "Open on the board", nav | Picker uses `replace`, so Back skips every project you looked at (C1, then Back lands on `/board`). Reload of `/project` with no `p` shows whichever name sorts first | none | Project | Edit charter, Add ruling, Add context, Retire and Remove are greyed. The reason (`NO_REPO` or reconnect) is only in a `title` tooltip (F7). "Open on the board" shows even with 0 items (F5) | S03 to S07, B1, C1, D1 |
| System | Nav | Nav only | Plain | none | System | "Set limit" greys out until the value changes, with no hint why. Auto Merge and Auto Approve defaults are settings that sit among status cards (F8) | S08 |
| Item | Card, Needs you row, dependency link, Notice actions, deep link | Breadcrumb (desktop), mobile Back, tabs, Edit, nav | Tabs and `?doc/thread/report` survive reload and share. Mobile Back uses `history.back()` when the entry is in-app, else `/board` (`web/src/shell/MobileHeader.tsx:15`). Desktop has no Back control | Desktop `Board > <project> > <id>`. The project crumb is broken (F1). Mobile shows no breadcrumb | Always Board, even when you came from Needs you or Project (F3) | Mobile has no History or Assignments tab, but their URLs render with no tab active (F9) | S09 to S13, A2, B1, E1 |
| New / Edit form | New item button (top bar, board empty state), Notice "New follow-up", item Edit | Cancel, save, breadcrumb | Leave guard on a dirty draft | `Board > [project] > id\|New item`. The project crumb is broken (F1) | Board | Submit is disabled until valid | S14 to S16, F1 |
| Not found | Unknown path or bad id | "Go to board" | Plain | none | none | n/a | S17 |

The fake answers every item id, so the "Item not found" state (`web/src/item/ItemPage.tsx:57`) is from code reading only (S18 shows a fixture item).

## 3. Findings

| ID | Sev | Finding | Evidence | Code |
|---|---|---|---|---|
| F1 | High | **Project bug.** `?p=` is matched only against the Orca **key**, but the item and form breadcrumbs put the project **name** in `?p=`. When the name differs from the key, `projectOf` finds nothing and silently falls back to the first project sorted by name. The URL keeps the wrong value and nothing is reported. `pernix-e2e-sandbox` therefore renders `Claude-Forvox-PA` (it sorts first: "C" < "p"), including that project's skipped repo and greyed actions | B1, S05: URL `/project?p=pernix-e2e-sandbox`, h1 `Claude-Forvox-PA`. S04 (`?p=orca-1`) is correct | Fallback: `web/src/system/model.ts:89-90`. Name put into `?p=`: `web/src/item/Header.tsx:414`, `web/src/form/FormPage.tsx:285`. Read: `web/src/project/ProjectPage.tsx:133` |
| F2 | High | Board view state is not in the URL. Filters live in localStorage, so a shared or bookmarked `/board` shows the receiver's own filters. Back from an item loses column scroll, "Show more" and the mobile status column, because `navigate` calls `scrollTo(0,0)` and the board remounts with fresh `useState` | A1 vs A3. Diagnostics: scrollLeft 428 to 0, cards 46 to 36, status Specifying to Draft | `web/src/board/filters.ts:120,148`, `web/src/router.ts:62`, `web/src/board/Column.tsx:23`, `web/src/board/BoardPage.tsx:261` |
| F3 | Medium | The active nav marks Board on every item and form route, whichever page you came from. Coming from Needs you or Project highlights Board, and the breadcrumb says `Board > …` | E1/E2: active `Board`. S09 | `web/src/routes.ts:108-147` (`nav: "board"`) |
| F4 | Medium | Project scope works three different ways that don't link up: a Project page picker (`?p=key`), a board filter chip (localStorage, by name), and an item breadcrumb (`?p=name`). Choosing a project on one does not carry it to another. The board filter persists invisibly across sessions | S04 vs S20 vs B1 | `web/src/project/ProjectPage.tsx:448` (localStorage write), `web/src/board/filters.ts:93` |
| F5 | Medium | "Open on the board" shows with 0 items. It saves a project filter, then `prune` drops any project with no entries, so the user lands on the **unfiltered** board with no message | D1: filters `[]` after the jump | `web/src/project/ProjectPage.tsx:448`, `web/src/board/BoardPage.tsx:98-101`, `web/src/board/filters.ts:93` |
| F6 | Medium | The Project picker navigates with `replace`, so Back never returns to the previous project. `/project` with no `p` picks a project by sort order and never writes it to the URL | C2: Back from `orca-2` lands on `/board` | `web/src/project/ProjectPage.tsx:247`, `web/src/system/model.ts:90` |
| F7 | Medium | Disabled actions give no visible reason. Project write buttons explain themselves only in a `title` tooltip (unavailable on touch). "Set limit" gives no reason at all. In the F1 case the wrong project's missing repo disables everything | B1, S06, S08 | `web/src/project/ProjectPage.tsx:227,262-264`, `web/src/system/Limit.tsx:110` |
| F8 | Low | System mixes health (Daemon, Orca, Sync, Repos) with three settings (in-progress limit, Auto Merge default, Auto Approve default). The nav label "System" does not hint that settings are there | S08 | `web/src/system/SystemPage.tsx:266-280` |
| F9 | Low | Mobile item tabs omit History and Assignments. Their URLs (including Needs you "blocked" links to `/assignments`) render with no tab active and no way to switch between them | `mobile-12`, `mobile-13`: active `[]` | `web/src/item/ItemPage.tsx:143-160`, `web/src/needs/model.ts:49` |
| F10 | Low | Desktop has no Back affordance on item and form pages, only the breadcrumb (which goes to the Board root, not where you came from). Mobile has no breadcrumb, so project context is lost (the Details "Project" value is not a link) | S09 desktop vs mobile | `web/src/item/Header.tsx:409`, `web/src/item/Details.tsx:303` |
| F11 | Low | Page titles are generic: `Project · Pernix` for every project, `System status` vs the nav label "System" | log `title` | `web/src/routes.ts:91,99` |

## 4. Proposed information architecture

### 4.1 Where project scope lives

| Option | Shape | Pro | Con |
|---|---|---|---|
| O1 | Project as a route: `/projects/:key/board`, `/projects/:key` | Scope is obvious and shareable | Doubles routes. An all-projects board needs its own URL. Large rework of BoardPage and nav |
| O2 | Project as a board **URL filter** (`/board?project=<key>`) plus a project page at `/projects/:key` | Small change. One mechanism for scope. Share and reload reproduce the view | Scope shows only on Board and Project, not globally |
| O3 | Global project switcher in the top bar | Always visible | Hidden global state, unclear on Needs you and System, the same class of bug as F4 |

**Recommendation: O2.** Scope belongs to Board filters and to the Project page, each held in the URL by **key**. `/project?p=` becomes `/projects/:key`, an unknown key renders "Project not found" (no fallback), and `/projects` lists projects. Trade-off: no persistent cross-page scope. Users re-apply the filter, or follow links that carry it.

### 4.2 Nav items and active rules

| Nav | Active when |
|---|---|
| Board | `/board*` |
| Needs you | `/needs-you` |
| Projects | `/projects*` |
| System | `/system` |
| Settings (new) | `/settings` |

Item and form pages mark the nav of the **origin** (taken from the history state `from` that `navigate` already records, `web/src/router.ts:58`). On a deep load, nothing is marked.

### 4.3 Breadcrumb rule

The breadcrumb shows the **hierarchy**, not the history: `Projects > <project name> > <item id>`, and every crumb links by key. Board is not a crumb. "Back" (desktop and mobile) uses `history.back()` when the entry is in-app, otherwise it goes to the item's project board, `/board?project=<key>`. Mobile shows the project as a link under the title.

### 4.4 URL as source of truth

1. Every view-defining choice is in the query: board `project`, `repo`, `mine`, `type`, `flag`, `q`, and mobile `status`. Project tab. Item tab and its subselection (already done).
2. Reload and a shared link reproduce the view exactly. localStorage may hold only a "last used board query", applied by redirect when you land on bare `/board`, and that redirect is written into the URL.
3. Filter changes use `replace` (no history spam). Switching page or project uses `push`.
4. Back restores scroll and expansion: the router keeps per-entry scroll and "Show more" state in `history.state`, and skips `scrollTo(0,0)` on popstate.
5. An unknown key or id shows a not-found state. No silent fallback.

### 4.5 Settings vs status

System keeps health only: daemon, Orca, sync, repos, CI. A new `/settings` holds the in-progress limit, Auto Merge default, Auto Approve default and theme. Settings is reached from the avatar menu and the nav.

### 4.6 Empty and disabled states

1. Never show a greyed control without visible text explaining why, next to the control (not a tooltip).
2. If an action can't apply (0 items), hide it or replace it with an explanation. Don't offer a link that lands on an unfiltered view.
3. A filter that matches nothing stays applied and shows "No items in <project>" with a "Clear filter" button. No silent pruning.
4. Disabled "Set limit" style buttons: say "Change the value to save".

## 5. Fit and rework

| Part | Verdict | Note |
|---|---|---|
| `web/src/router.ts` | Fits, extend | Add per-entry scroll and state restore, and expose `from` for the active nav |
| `web/src/routes.ts` | Rework | `/projects/:key`, `/projects`, `/settings`, origin-based `nav` |
| `web/src/board/filters.ts`, `web/src/board/BoardPage.tsx`, `web/src/board/Column.tsx` | Rework | Filters, status and expansion move to the query. `prune` should no longer drop filters silently |
| `web/src/system/model.ts` `projectOf` | Rework | Exact key match, with a not-found result |
| `web/src/project/ProjectPage.tsx` | Rework | Route param instead of `?p=`. Picker uses push. "Open on the board" links to `/board?project=`. Visible disabled reasons |
| `web/src/item/Header.tsx`, `web/src/form/FormPage.tsx` | Rework (small) | Breadcrumb by key (F1 fix is `encodeURIComponent(key)`, using a name-to-key lookup) |
| `web/src/item/Details.tsx` | **Flag: another worker is changing this file** | Only change proposed here: the Project value becomes a link (F10). Coordinate or defer |
| `web/src/item/ItemPage.tsx` | Small | Mobile tabs include History and Assignments, or a "More" tab (F9) |
| `web/src/system/SystemPage.tsx`, `web/src/system/Limit.tsx`, `web/src/system/AutoMergeDefault.tsx` | Move | Settings cards move to a Settings page. Components are reused as-is |
| `web/src/shell/TopBar.tsx`, `web/src/shell/TabBar.tsx`, `web/src/shell/MobileHeader.tsx` | Small | New destinations, origin active state, desktop Back |
| Needs you, Not found, Open | Fit | No change |
