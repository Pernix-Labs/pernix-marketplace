# CI record: local run of every `web` job step (task 16)

- Commit: `2fa42751c4b5eaa69d1b43ff9c6436deffdba6cf` (spec branch head)
- Date: 2026-11-23
- Host: macOS (darwin, arm64). Linux container run: not run here (coordinator's).
- Checkout: clean `git worktree add --detach` in a scratch dir, removed after the run.
- Env: `env -i PATH=<scratch>/bin:<node 22.18.0 bin>:/usr/bin:/bin HOME=<scratch>/home TMPDIR=<scratch>/tmp`. No `CLAUDE_CONFIG_DIR`, no `ORCA_*`.
- Versions: node v22.18.0 (matches `web/.nvmrc`), pnpm 12.18.0 (matches `packageManager`), Playwright 1.65.0 (`@playwright/test`), chromium_headless_shell-1254.
- pnpm launch: the corepack `pnpm` shim fails here (expects `pnpm.cjs`). `<scratch>/bin/pnpm` is a two-line shell wrapper that runs `node <corepack cache>/pnpm/12.18.0/bin/pnpm.mjs "$@"`, so every command below runs exactly as the workflow writes it.
- Playwright browsers: `web/.cache/ms-playwright` inside the scratch checkout (set by `web/scripts/e2e.mjs`), headless shell only.
- Working directory for every step: `web/` (workflow `defaults.run.working-directory`).

## Summary

| # | Command | Exit | Duration |
|---|---------|------|----------|
| 1 | `pnpm install --frozen-lockfile` | 0 | 10 s |
| 2 | `pnpm run typecheck` | 0 | 1 s |
| 3 | `pnpm run lint` | 0 | 1 s |
| 4 | `pnpm test` | 0 | 2 s |
| 5 | `pnpm run build` | 1 (expected size failure) | 1 s |
| 5b | `pnpm exec vite build` (run after the expected size failure) | 0 | <1 s |
| 6 | `pnpm run e2e:install` (run after the expected size failure) | 0 | 19 s |
| 7 | `pnpm run e2e` (run after the expected size failure) | 0 | 60 s |

The workflow stops at step 5. Steps 5b, 6 and 7 were run anyway so the e2e result is on record.

## 1. `pnpm install --frozen-lockfile`: exit 0

```
+ @playwright/test 1.65.0
+ @types/node 22.20.5
+ preact-render-to-string 6.8.3
+ typescript 7.0.2
+ vite 8.3.8
+ vitest 5.1.0

Done in 9.7s using pnpm v12.18.0
```

## 2. `pnpm run typecheck`: exit 0

```
$ tsc
```

## 3. `pnpm run lint`: exit 0

```
$ biome check .
Checked 341 files in 74ms. No fixes applied.
```

## 4. `pnpm test`: exit 0

```
 Test Files  48 passed (48)
      Tests  682 passed (682)
   Duration  1.06s
```

## 5. `pnpm run build`: exit 1 (expected)

`vite build` and `check-dist.mjs` pass. `check-size.mjs` fails on the form caps it still holds (form group 12 288, routes 53 248) while the ruled caps (form group 16 384, routes 57 344) await the human decision. No cap was edited.

Full check-size output (gzip bytes):

```
    1885  lazy   assets/dialogs-DF5Dfaeh.js
   11854  lazy   assets/FormPage-A4AOrbyZ.js
    2418  lazy   assets/FormPage-Cn9u7ILM.css
   32804  entry  assets/index-CvF9dYVD.js
    7745  entry  assets/index-DP8MEU9X.css
    1132  lazy   assets/ItemPage-B_Z3Akb9.css
    7064  lazy   assets/ItemPage-f8keucwX.js
    1043  lazy   assets/MarkdownHtml-wxD6eJhn.js
    1735  lazy   assets/MoveTo-BfuME4Uj.js
     777  lazy   assets/MoveTo-DfEdd6jE.css
     440  lazy   assets/TextField-DoIJZ1w9.js
     218  entry  theme-boot.js
   15755  group src/form/FormPage.tsx (cap 12288)
    9239  group src/item/ItemPage.tsx (cap 9630)
    4837  group src/move/MoveTo.tsx (cap 5073)
    2325  group src/move/dialogs.tsx (cap 2668)
   40767  route /board (cap 53248)
   50006  route /items/:id (cap 53248)
   56522  route /items/new (cap 53248)
   56522  route /items/:id/edit (cap 53248)
   40767  entry (budget 40960)
   69115  total (no cap)
group src/form/FormPage.tsx over cap by 3467 B
route /items/new over cap by 3274 B
route /items/:id/edit over cap by 3274 B
[ELIFECYCLE] Command failed with exit code 1.
```

Against the ruled caps: form group 15 755 <= 16 384 (pass), `/items/new` and `/items/:id/edit` 56 522 <= 57 344 (pass). Every other number passes the caps in `check-size.mjs`: entry 40 767 <= 40 960, item 9 239 <= 9 630, Move to 4 837 <= 5 073, dialogs 2 325 <= 2 668, `/board` 40 767 and `/items/:id` 50 006 <= 53 248.

## 5b. `pnpm exec vite build`: exit 0 (run after the expected size failure)

```
dist/assets/index-CvF9dYVD.js         97.50 kB │ gzip: 33.13 kB

✓ built in 78ms
```

Same hashed asset names as step 5.

## 6. `pnpm run e2e:install`: exit 0 (run after the expected size failure)

```
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 1.4 MiB
FFmpeg (playwright ffmpeg v1013) downloaded to <scratch>/ci/web/.cache/ms-playwright/ffmpeg-1013
```

Installed: `chromium_headless_shell-1254`, `ffmpeg-1013`.

## 7. `pnpm run e2e`: exit 0 (run after the expected size failure)

Per project:

| Project | Passed | Skipped | Failed |
|---------|--------|---------|--------|
| desktop | 190 | 10 | 0 |
| mobile | 160 | 40 | 0 |
| perf | 9 | 0 | 0 |
| total | 359 | 50 | 0 |

Last lines:

```
B9 item-click -> item-paint median 30.1 ms (45.8, 29.5, 32.5, 30.1, 27.8)
  ✓  407 [perf] › e2e/perf.spec.ts:264:1 › B9 warm cache: card click -> item paint <= 600 ms, no chunk request (888ms)
B10 form-click -> form-paint median 32.9 ms (37.5, 32.8, 35.6, 32.9, 31.8)
  ✓  408 [perf] › e2e/perf.spec.ts:337:1 › B10 warm form chunk: New item click -> form h1 <= 600 ms (906ms)
B11 form-click -> filled form-paint median 29.9 ms (43.8, 28.7, 33.8, 28.8, 29.9)
  ✓  409 [perf] › e2e/perf.spec.ts:357:1 › B11 warm form chunk: Edit click -> filled form incl. item read <= 600 ms (945ms)

  50 skipped
  359 passed (59.2s)
```

The checkout's `git status --short` was empty after all steps.
