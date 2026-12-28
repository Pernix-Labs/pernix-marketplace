---
status: approved
createdAt: 2026-12-21T04:53:32Z
updatedAt: 2026-12-28T13:18:41Z
approvedAt: 2026-12-21T04:55:50Z
completedAt: 2026-12-21T06:31:41Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Board: show and hide columns with the existing multi-select

**Spec ID:** 2026-12-20-board-columns
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)
**Item:** it_1bace28eba

## DAG shape

One task, one worker, in spec checkout. Reason: new required `FilterBar` props break typecheck of `BoardPage.tsx` and tests, removed row breaks two browser specs. No split leaves every gate green.

Code below was built and run once in scratch at `aa1982e3`: typecheck, lint, unit tests green, the two new or changed browser tests 40 of 40 on desktop.

## All tasks

### Rules

- Read first: requirements.md, design.md, this section, STANDARDS block of your dispatch.
- Build only what task says. Task unclear, or code contradicts it -> `orca orchestration ask`, never guess.
- Write only files in Files. Compiler or failing test names another file -> ask first.
- Lines are from `aa1982e3`. Find code by text, not by line.
- Only tests the task names. None may depend on wall clock, sleep or fixed timeout.
- No real `orca` (except `orca orchestration` to coordinator), `claude`, `agy`, `opencode`, `gh auth`. Never touch installed `pernixd` or its data. Loopback only.
- Headless only: no browser extension, desktop, permission dialog. No new dependency.
- Quoted heredocs only (`<<'EOF'`). Commit on spec branch, add files by name, plain message, no co-author line. No push, PR, rebase, tag, CI rerun.
- Scratch: one dir from `mktemp -d`. Delete at end with `rm -rf` on its literal printed absolute path, own command.
- Free disk below 8 GiB, or `pmset -g batt` below 30 % -> ask.
- Verifier: claude-opus-5-5, medium. Runs web gates itself, all findings in one round.

### Web gates

Setup, once per shell, node 22:

```sh
export pnpm_config_store_dir=<your scratch dir>/pnpm-store
export pnpm_config_cache_dir=<your scratch dir>/pnpm-cache
export pnpm_config_verify_deps_before_run=false
```

Corepack shim is broken. Run pnpm 12.18.0 as `node "$HOME/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs"`, wrapper script only in your scratch dir. `pnpm store path` must print scratch before install. `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`, long ones as `caffeinate -i -s timeout 1800 <command>`:

1. `pnpm install --frozen-lockfile`
2. `pnpm run typecheck`
3. `pnpm run lint`. Two warnings and two infos are there before the change, exit code 0 counts.
4. `pnpm test`
5. `pnpm run build`. Includes size check, must exit 0.
6. `pnpm run e2e:install` once, then `pnpm run e2e`: whole suite, desktop and mobile. It tests `web/dist`: build first, again after each source change. Never build and test at once in one checkout.

Unrelated browser spec fails -> run that spec alone once, report both results.

### Cargo lines of the item

Spec changes no Rust file, so nobody runs cargo here. Proof, before PR: `git diff --name-only origin/main...HEAD -- crates xtask Cargo.toml Cargo.lock` prints nothing. CI runs fmt, clippy, tests on PR head, and `embed` runs built web app against real pernixd. Command prints a file -> stop, tell coordinator: cargo lines then apply.

### Before the PR (coordinator)

1. `git fetch origin`, `git merge origin/main` into spec branch. it_41b769506c and it_16051212eb are in already. it_873baf3032 shares no file with this spec. Conflict in a file of task 1 -> back to worker.
2. Merge brought something -> web gates again on merged head. Cargo proof above.
3. PR body:
   - What changed for human: "Columns" chip after "Flag" replaces row, arrows, hint. Nothing ticked = every column. Choice in address as `column=`. Count text names items in hidden columns. Phone unchanged. Multi-select unchanged (human, th_6c3d2c57dc).
   - Not a defect, so no reproduction or cause: before (at_6ad318a287, click scrolls) and after instead.
   - Size, entry gzip: before 50212 B (+375 against recorded 49837), after from task 1 `worker_done`, measured again if main brought web changes. `SIZES` unchanged, `Rail.tsx` left `ENTRY_MODULES`, no new entry module.
   - it_a7aad54adf must follow: no Columns row in placeholder. Columns chip is in filter bar while loading already. Placeholder columns match column choice: `Loading` in `BoardPage.tsx` does not get `ticked` yet.
   - `card-tips.spec.ts` change: test only, page is 36 px shorter, sticky header covered the icon.
   - Unverified: cargo lines not run locally (no Rust change, CI covers), no real phone, no real screen reader, real pernixd only through CI.

## Tasks

- [x] 1 Columns chip replaces the Columns row
  - Files: web/src/board/query.ts, web/src/board/query.test.ts, web/src/board/FilterMenu.tsx, web/src/board/FilterBar.tsx, web/src/board/filterbar.test.tsx, web/src/board/BoardPage.tsx, web/src/board/board.test.tsx, web/src/board/Rail.tsx, web/src/board/board.css, web/scripts/size-limits.mjs, web/e2e/board.spec.ts, web/e2e/routes.spec.ts, web/e2e/card-tips.spec.ts, web/e2e/filters.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: desktop filter bar gets "Columns" chip with existing filter menu, to show and hide columns. Scroll row goes. (R1, R2, R3, R4)
  - Leverage: `MenuChip`, `FilterMenu`, `CheckRows`, `summary`, `counts` in `Loaded`, `encode`, `decode`, `remember`. Design "Code reuse", "Components and interfaces".
  - Must not touch: look or behavior of `MenuChip`, `CheckRows`, `FilterMenu`, `Select`. `FilterSheet.tsx`, `StatusSwitcher.tsx`, `drag.ts`, `legacy.ts`, `filters.ts`, `Loading` in `BoardPage.tsx`, `SIZES` in `size-limits.mjs`, `design/`.
  - Steps:
    1. **`query.ts`.** `decode` also returns `cols: Status[]`: `(q.getAll("column") as Status[]).filter((c) => STATUSES.includes(c))`. `encode(f, status, cols: Status[] = [])`: after `status`, `for (const c of cols) q.append("column", c);`.
    2. **`FilterMenu.tsx`.** Add `export type MenuDim = Dim | "column";`. `DIM_LABEL: Record<MenuDim, string>` gets `column: "Columns"`. `field` gets `column: "columns"`. Prop `dim` of `FilterMenu` becomes `MenuDim`. `Dim` and every other signature stay. `countText` becomes:

       ```ts
       /** `hidden`: how many of `shown` are in hidden columns; left out while every column is shown. */
       export function countText(shown: number, total: number, hidden?: number): string {
         if (hidden !== undefined)
           return `${shown - hidden} of ${total} items · ${hidden} in hidden columns`;
         return shown === total ? `${total} items` : `${shown} of ${total} items`;
       }
       ```
    3. **`FilterBar.tsx`.** `FilterBarProps` gets required `cols: Status[]`, `onCols: (cols: Status[]) => void`, `counts: Map<Status, number>`. `DesktopBar` takes all three. State `open` becomes `MenuDim | null`. Import `Status`, `statusLabel` (`../text/labels`), `STATUSES` (`./order`), `MenuDim`, `Row`, `summary`. Before `return`:

       ```tsx
       const off = STATUSES.filter((s) => cols.length > 0 && !cols.includes(s));
       const hidden = off.length ? off.reduce((n, s) => n + (counts.get(s) ?? 0), 0) : undefined;

       const menu = (
         d: MenuDim,
         sel: string[],
         value: string,
         list: () => Row[],
         pick: (values: string[]) => void,
         empty: string,
         note?: string,
       ) => (
         <span key={d} class="px-fb-anchor">
           <MenuChip
             label={DIM_LABEL[d]}
             value={value}
             applied={sel.length > 0}
             open={open === d}
             onOpen={() => setOpen(open === d ? null : d)}
             onClear={() => pick([])}
             chipRef={open === d ? opener : undefined}
           />
           {open === d && (
             <FilterMenu
               dim={d}
               rows={list()}
               selected={sel}
               note={note}
               empty={empty}
               onChange={pick}
               onClose={() => setOpen(null)}
               opener={opener}
             />
           )}
         </span>
       );
       ```

       Block `{DIMS.map((d) => ( ... ))}` becomes:

       ```tsx
       {DIMS.map((d) =>
         menu(
           d,
           selected(f, d),
           chipValue(f, d, system),
           () => rows(d, entries, f, system),
           (vs) => onChange(withDim(f, d, vs, entries, system)),
           emptyText(d, !!system),
           d === "repo" && f.projects.length > 0 ? "Repos of the chosen projects." : undefined,
         ),
       )}
       {menu(
         "column",
         cols,
         summary(cols.map(statusLabel)),
         () => STATUSES.map((s) => ({ key: s, label: statusLabel(s), count: counts.get(s) ?? 0 })),
         (vs) => onCols(vs as Status[]),
         "",
       )}
       ```

       Count span: `{count ?? countText(shown, total, hidden)}`.
    4. **`BoardPage.tsx`, function `BoardPage`.** `const { f: filters, status, cols } = decode(search);`. `const change = (f: Filters, s = status, c = cols) => set(encode(f, s, c));`. `badStatus` and its effect become:

       ```ts
       const q = new URLSearchParams(search);
       const bad = (status === null && q.has("status")) || q.getAll("column").length > cols.length;
       useEffect(() => {
         if (bad) change(filters);
       }, [bad]);
       ```

       `<Loaded>` gets `ticked={cols}`.
    5. **`BoardPage.tsx`, function `Loaded`.** New prop `ticked: Status[]`. Type of `onChange` becomes `(f: Filters, s?: Status | null, c?: Status[]) => void`. Local `cols` there is the `Map` of cards, leave it. `<FilterBar>` gets `cols={ticked}`, `onCols={(c) => onChange(filters, picked, c)}`, `counts={counts}`. Delete `<Rail ... />` and its import. Desktop list: `STATUSES.filter((s) => !ticked.length || ticked.includes(s)).map(...)`. `scroller` stays, phone branch stays.
    6. **Delete row.** `Rail.tsx` whole. In `board.css` every `.px-rail*` rule, but of `.px-rail__count, .px-col__count, .px-switch__count` only the first selector. `"src/board/Rail.tsx"` in `ENTRY_MODULES`. After it `grep -rn "px-rail\|/Rail" web/src web/scripts` prints nothing.
    7. **Unit tests.**
       - `query.test.ts`. Round trip: `encode(full, "qa", ["pr", "draft"])`, expected text ends `&status=qa&column=pr&column=draft`, decoded `cols: ["pr", "draft"]`. Empty decode: `cols: []`. Unknown-value test: address gets `&column=limbo&column=qa`, result `cols: ["qa"]`.
       - `filterbar.test.tsx`. Helper `props`: `cols: []`, `onCols: () => {}`, `counts: new Map([["draft", 2], ["qa", 1]])`. Test "count text and Clear filters visibility" gets: `cols: ["draft", "pr"]` contains `>2 of 3 items · 1 in hidden columns<`, not `Clear filters`. `cols: [...STATUSES]` contains `>3 items<`.
       - `board.test.tsx`, "Normal: nine columns, rail, ...": name says "Columns chip" for "rail", scroll-hint line becomes `toContain('<span class="px-fb-chip__label">Columns</span> All')`.
       - `board.test.tsx`, new test after it, "ticked columns alone render, in board order whatever the tick order": `go("column=pr&column=draft")`, one Draft and one QA entry. `[...h.matchAll(/class="px-col" data-status="([^"]+)"/g)].map((m) => m[1])` equals `["draft", "pr"]` (cards carry `data-status` too, so keep the class in the pattern). Contains `<span class="px-fb-chip__label">Columns</span> PR +1` and `1 of 2 items · 1 in hidden columns`.
       - `board.test.tsx`, "mobile: switcher opens ...": `go("column=pr")` before first `page(es)`. Line `not.toContain("Shift + scroll")` becomes `not.toContain(">Columns<")`.
    8. **Browser tests, delete.** `board.spec.ts` "rail: segment scrolls its column into view and in-view marks follow". `routes.spec.ts` "rail marks in-view columns again after a filter remounts them".
    9. **`card-tips.spec.ts`**, "the pointer crosses the gap to a tooltip below its icon in 1 px steps": before the `window.scrollTo` line add code below. Comment above says why: sticky header would cover the icon. Not `page.addStyleTag`: page's Content-Security-Policy blocks it and test fails.

       ```ts
       await page.locator(".px-header").evaluate((h) => {
         h.style.position = "static";
       });
       ```
    10. **`filters.spec.ts`.** Type `Dim` gets `| "Columns"`. New test before "Board in the nav while on the filtered board adds no history entry (D6)":

        ```ts
        test("Columns shows the ticked columns alone, apart from the filters, across reload", async ({
          fake,
          page,
        }) => {
          test.skip(isMobile(page), "the Columns chip is desktop only");
          await ready(page, fake);
          const cols = page.locator(".px-col");
          const text = page.locator(".px-fb-count");
          const inCols = (e: BoardEntry) => e.status === "draft" || e.status === "qa";
          await expect(cols).toHaveCount(9);
          const menu = await openDim(page, "Columns");
          await row(menu, "Draft").click();
          await expect(cols).toHaveCount(1);
          await row(menu, "QA").click();
          await menu.getByRole("button", { name: "Done" }).click();
          const chosen = async () => {
            await expect(cols).toHaveCount(2);
            await expect(page).toHaveURL(/\/board\?column=draft&column=qa$/);
            await expect(text).toHaveText(
              `${count(inCols)} of ${TOTAL} items · ${count((e) => !inCols(e))} in hidden columns`,
            );
          };
          await chosen();
          await mine(page);
          await expect(page).toHaveURL(/\/board\?mine=1&column=draft&column=qa$/);
          await page.getByRole("button", { name: "Clear filters" }).click();
          await chosen();
          await page.reload();
          await chosen();
          await page.getByRole("button", { name: "Clear Columns" }).click();
          await expect(cols).toHaveCount(9);
          await expect(page).toHaveURL(/\/board$/);
          await expectShown(page, TOTAL);
        });
        ```
  - Gate: web gates 1 to 6. Then both browser tests of steps 9 and 10 repeated: `pnpm run e2e filters card-tips -g "Columns shows the ticked|tooltip below its icon" --project=desktop --repeat-each=40`.
  - Acceptance:
    - Every gate exits 0, only files in Files changed.
    - Entry line of `check-size.mjs` near 49902 B (before: 50212 B). Above 50212 B -> ask with numbers.
    - `worker_done` has: entry line before and after, whole-suite result, repeat result, anything done otherwise than written here.

## Changelog

- 2026-12-21: first draft.
