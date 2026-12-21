---
status: approved
createdAt: 2026-12-21T04:49:23Z
updatedAt: 2026-12-21T04:49:23Z
approvedAt: 2026-12-21T04:51:06Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Test cases: Board: show and hide columns with the existing multi-select

**Spec ID:** 2026-12-20-board-columns

By hand, headless, on branch head after code review. Not here:

- Filters Project, Repo, Flag, "Mine" one by one: `web/e2e/filters.spec.ts`. TC1 and TC3 use Type, which shares markup with Columns.
- Size limits: build in step 3 fails above them. Size numbers and it_a7aad54adf notes in PR text: PR review.
- Real phone. TC7 is Chromium with touch at 390 px.

## Preconditions

Checkout at branch head, clean. `bash`, `node` 22. Hard timeout on every command. No fixed waits: wait on page state or CLI output.

Built `pernixd`, `pernix`, embedded web, fake Orca, scratch repo and data dir. Kits of `docs/specs/2026-12-18-priority-size/test-cases.md` and `docs/specs/2026-12-19-board-cards/test-cases.md`, plus `kit/cols` below.

Never: real `orca`, `claude`, `agy`, `opencode`; installed `pernix`, `pernixd`, its data dir, its service; non-loopback listener; desktop or browser extension. Any `STOP` line: end run, report it.

1. `mktemp -d /tmp/clq.XXXXXX`, note printed path.
2. In checkout, one `bash` for all cases:

   ```bash
   export X=<printed path> W=$PWD PATH="$HOME/.cargo/bin:$PATH"
   unset CLAUDE_CONFIG_DIR ORCA_TERMINAL_HANDLE ORCA_PANE_KEY ORCA_WORKTREE_ID ORCA_USER_DATA_PATH
   unset ORCA_AGENT_LAUNCH ORCA_AGENT_LAUNCH_TOKEN
   export K=$X/kit NEW=$X/t-new
   export pnpm_config_store_dir=$X/ps pnpm_config_cache_dir=$X/pc pnpm_config_verify_deps_before_run=false
   export PLAYWRIGHT_BROWSERS_PATH=$W/web/.cache/ms-playwright
   mkdir -p $K/rig/src/bin
   for d in 2026-12-18-priority-size 2026-12-19-board-cards 2026-12-20-board-columns; do
     awk -v x="$X/" '/^```[a-z]+ kit\//{f=x $2; printf "" > f; next} /^```$/{f=""} f{print > f}' docs/specs/$d/test-cases.md
   done
   printf '. $K/more\n. $K/cols\n' >> $K/lib   # sh() of kit/ui.mjs loads only kit/lib
   sed "s|@W@|$W|" $K/rig/Cargo.toml > $K/rig/c && mv $K/rig/c $K/rig/Cargo.toml; cp Cargo.lock $K/rig/
   CARGO_TARGET_DIR=$K/rig-t cargo build --manifest-path $K/rig/Cargo.toml
   ```

3. Web first, then binaries. `pnpm store path` must print a path under `$X`, else stop. If `pnpm` fails with `Cannot find module …/pnpm.cjs`: two-line wrapper `pnpm` in `$X/bin`, first on `PATH`, runs `bin/pnpm.mjs` of same Corepack folder with `node`. Do not repair Corepack folder.

   ```bash
   (cd web && pnpm store path && pnpm install --frozen-lockfile && pnpm run build && node scripts/e2e.mjs install)
   PERNIX_WEB=require CARGO_TARGET_DIR=$NEW cargo build --locked -p pernix-cli --bin pernix \
     -p pernix-daemon --bin pernixd -p pernix-orca --features pernix-orca/fake --bin fake-orca
   ```

4. Each case: new subshell, `export Q=$(mktemp -d $X/c.XXXX); . $K/lib; cols_world`. End: `stop_all`, `exit`.
5. Browser: `WIDTHS=1440 node $K/ui.mjs <steps file>`, TC7 `WIDTHS=390`. `sh("<kit command>")` runs CLI while page stays open. `PAGE ERROR` line fails case. Other width: `page.setViewportSize`. Dark: `page.emulateMedia({ colorScheme: "dark" })`.

`cols_world` makes 13 items:

| Column | Items | Count |
| --- | --- | --- |
| Draft | Tasks `apple 1`..`apple 9` (`$a1`..`$a9`) | 9 |
| Planned | Specs `plum 1`, `plum 2` (`$p1`, `$p2`) | 2 |
| In Progress | Task `kiwi` | 1 |
| Abandoned | Task `grape` | 1 |
| Specifying, Code Review, QA, PR, Done | none | 0 |

"Text" = count text in filter bar. "Address" = query of page URL. Page starts at bare `/board` unless case names an address. Look at every screenshot, do not only compare values.

Cleanup: `git status` clean, then `rm -rf <printed path>`, literal path, own command.

## Cases

### TC1 Chip and menu, look and keyboard

Covers: R1.1-R1.4, R1.8, R1.9, R2.2

1. Screenshot board, light and dark. Read chips left to right, chip values, text, columns.
2. Open Type, screenshot. Open Columns, screenshot. Light and dark. Read nine rows: label, count, disabled or not.
3. Tick Spec in Type and Planned in Columns, "Done" each. Screenshot both chips, light and dark.
4. Clear both. At 1440, 1280, 900, 640 px, unticked and with Type Spec + Columns Draft and Planned ticked: open Columns, screenshot, close. Read `scrollWidth` and `clientWidth` of `html` and of `.px-board__cols`. Unticked: scroll `.px-board__cols` to its right end.
5. Keyboard alone, at 1440 px, light and dark: Tab to Type, Enter, Space on Spec, Escape. Same on Columns with Draft. Tab to its clear button, Enter. Look at focus mark at each stop.

Expected:

- Step 1: Project, Repo, Type, Flag, Columns, then "Mine". Every value "All". "13 items". Nine columns. No row between filter bar and columns.
- Step 2: same menu form: rows, boxes, count place, footer, edge, colours. Columns rows Draft 9, Planned 2, Specifying 0, In Progress 1, Code Review 0, QA 0, PR 0, Done 0, Abandoned 1. Zero rows disabled.
- Step 3: both chips same applied style, "Type Spec" and "Columns Planned", clear button on each.
- Step 4: `html` never wider than window. Unticked, column area scrolls and Abandoned is reachable. Menu whole inside window. Filter bar may wrap, nothing cut or overlapped.
- Step 5: Columns acts as Type at every key, focus mark visible each time, focus returns to chip after Escape.

### TC2 Show and hide columns

Covers: R1.4-R1.8, R2.1, R2.2, R3.1

1. Open Columns. Tick Planned, then Draft. After each tick read columns, text, address. "Done", read chip.
2. Open, untick Draft, untick Planned. Read columns, text, address, row states.
3. Tick Draft, press "Clear" in menu. Read same.
4. Tick Draft, "Done", press "Clear Columns" on chip. Read same.

Expected:

- Step 1:

  | Ticked | Columns | Text | Address |
  | --- | --- | --- | --- |
  | Planned | Planned | "2 of 13 items · 11 in hidden columns" | `column=planned` |
  | + Draft | Draft, Planned | "11 of 13 items · 2 in hidden columns" | `column=planned&column=draft` |

  Chip "Columns Planned +1". Counts in menu never change.
- Steps 2 to 4: nine columns, "13 items", bare address, chip "All" each time. Page is never without columns in between.

### TC3 Filters and search with hidden columns

Covers: R1.3, R1.8, R2.1, R2.3, R2.4, R2.9

1. Tick Planned in Columns. Look for "Clear filters".
2. Search `apple`. Read columns, text, rows of Columns menu.
3. Tick Task in Type. Read text. Press "Clear filters".
4. Search `zzz`. Read middle of page. Press its "Clear filters".

Expected:

- Step 1: no "Clear filters".
- Step 2: Planned alone, no cards, no "No items match". "0 of 13 items · 9 in hidden columns". Draft 9. Planned 0, ticked, enabled. All other rows 0, disabled.
- Step 3: same text before press. After it: search and Type empty, no "Clear filters", Planned still ticked with both cards, "2 of 13 items · 11 in hidden columns".
- Step 4: "No items match", "1 filter hides all 13 items.". After press as end of step 3.

### TC4 Move cards while columns are hidden

Covers: R1.8, R2.1, R2.5-R2.7

One page, never reloaded: `window.__qa = 1` after load, read at end.

1. Tick Draft and Planned. Drag `apple 1` by real mouse steps. While held: screenshot, list columns that react. Drop on Planned, confirm if asked.
2. Drag `apple 2` right of Planned, over empty area, drop.
3. Focus `apple 3`, press `m`. List statuses. Choose Abandoned, fill what it asks, confirm. Read columns, text, menu counts.
4. `sh("abandon $a4")`. Read text and menu counts.
5. Untick Draft. `sh("abandon $a1; abandon $p1; abandon $p2")`. Read columns, text, Planned row.
6. Untick Planned.

Expected:

- Step 1: only Draft and Planned react. Card is in Planned, text stays "11 of 13 items · 2 in hidden columns".
- Step 2: `apple 2` stays in Draft, no request sent.
- Step 3: "Move to" has same statuses as with every column shown (compare once after step 6 on `apple 5`), Abandoned included. Card gone, "10 of 13 items · 3 in hidden columns", Abandoned 2.
- Step 4: "9 of 13 items · 4 in hidden columns", Abandoned 3.
- Step 5: Planned alone, still shown, empty. "0 of 13 items · 13 in hidden columns". Row Planned 0, ticked, enabled.
- Step 6: nine columns, "13 items", row Planned disabled.
- `window.__qa` is `1`.

### TC5 Choice survives leaving and reload

Covers: R2.8, R3.1, R3.2

1. Press "Show 2 more" in Draft. Tick Planned, "Done". Open Columns, tick Draft too. Count cards in Draft.
2. Tick Spec and Task in Type. Reload. Read columns, chips, text, address.
3. Open a card's item page, then "Board" in navigation. Read same.
4. New page in same context, bare `/board`. Read same.
5. "Clear Columns". Reload. New page, bare `/board`.

Expected:

- Step 1: 9 cards, no "Show … more" in Draft.
- Steps 2 to 4: Draft and Planned, "Columns Planned +1", "Type Spec +1", "11 of 13 items · 2 in hidden columns", address has both `column` and both `type` values.
- Step 5: nine columns, Type still ticked, no `column` in address, both times.

### TC6 Address written by hand

Covers: R1.6, R2.1, R2.2, R3.3, R3.4

1. Open each address, read columns, chip, text, address:

   | Address | Columns | Address after |
   | --- | --- | --- |
   | `/board?column=limbo&column=planned&column=draft&status=nope` | Draft, Planned | `column=planned&column=draft` |
   | `/board?type=spec&column=limbo` | all nine | `type=spec` |
   | `/board?column=limbo` | all nine | none |
   | `/board?column=draft&column=planned&column=specifying&column=in-progress&column=code-review&column=qa&column=pr&column=done&column=abandoned` | all nine | unchanged |

2. On last address: open Columns, read rows. Untick QA. Read columns, text, QA row.

Expected:

- Step 1: as table. Last address: "13 items", chip "Columns Draft +8".
- Step 2: nine rows ticked and enabled. Then eight columns without QA, "13 of 13 items · 0 in hidden columns", QA row disabled.

### TC7 Phone

Covers: R4.1, R4.2

390 px, light and dark screenshots.

1. Open `/board?column=planned&column=draft`. Look at page, open status switcher, open "Filters" and read its fields and "Show … items".
2. In switcher pick In Progress. Read address.
3. In "Filters" tick Type Task, show items. Read address, `localStorage` key `pernix.board.query`.
4. Open `/board?column=limbo&column=planned`. Read address.
5. Open address of step 3 again. `page.setViewportSize` 1440 x 860.

Expected:

- Step 1: one column, nine statuses in switcher with counts of all items, no Columns chip or field, "Show 13 items", no words about hidden columns, no sideways page scroll.
- Step 2: `kiwi` shown though its column is not ticked. `status=in-progress`, `column=planned`, `column=draft`.
- Step 3: address and stored query both have `type=task`, `status=in-progress`, both `column` values.
- Step 4: `column=planned` alone.
- Step 5: Draft and Planned, "Columns Planned +1", "9 of 13 items · 2 in hidden columns".

## Kit

```bash kit/cols
# Sourced by the last line of kit/lib. cols_world: machine m1 with the 13 items of the table, ids exported
cols_world() { w1 $NEW || return 1; local n i
  for n in 1 2 3 4 5 6 7 8 9; do export a$n=$(new task draft "apple $n"); done
  export p1=$(new spec planned "plum 1") p2=$(new spec planned "plum 2")
  i=$(new task planned kiwi); start $i 0a >/dev/null
  i=$(new task draft grape); abandon $i
  fm item list; }
```

## Changelog

- 2026-12-21: first draft. Fixture commands dry-run on code before this change. Browser steps not run: they need the built change.
