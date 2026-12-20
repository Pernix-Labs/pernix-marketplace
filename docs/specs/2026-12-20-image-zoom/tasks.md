---
status: approved
createdAt: 2026-12-20T12:50:00Z
updatedAt: 2026-12-20T12:49:21Z
approvedAt: 2026-12-20T13:02:37Z
completedAt: 2026-12-20T15:06:12Z
---

# Tasks: Read the details of a tall or large image

**Spec ID:** 2026-12-20-image-zoom
**Requirements:** [requirements.md](./requirements.md) (approved, R1-R8)
**Design:** [design.md](./design.md) (approved)
**Item:** it_2093156d87

## DAG shape

```
1 ──> 2 ──> 3
```

- One worker at a time, all in the spec checkout. 1 and 2 share files, 3 needs both.
- 1 = zoom, move, closing, own root. 2 = Previous/Next. Each works and is reviewed alone.
- 3 = merge main, sizes, evidence, full gate. Writes no product code.
- One PR. No release, version bump or tag.

Code was read at `e2a8f243`. Find code by symbol name. Line numbers move.

## All tasks

### Rules

- Read first: requirements and design sections the task names, this section, STANDARDS block of your dispatch.
- Design decisions are made. Task unclear, or code contradicts task or design -> `orca orchestration ask`, never guess.
- Write only files in Files. Compiler or a failing test names another file -> ask first. Never touch `web/src/ui/*`, `web/e2e/fake/*` or any file listed in `ENTRY_MODULES`.
- Verifier: claude-opus-5-5, medium. A task that fails review twice goes to claude-opus-5-5, medium.
- Only tests the task names. No sleep, fixed wait or wall clock: `expect.poll` and locator assertions. Never change an expectation to hide a failure.
- Never call real `orca` (except `orca orchestration`), `claude`, `agy`, `opencode`. Never touch installed `pernixd`, its login service, its data dir, `~/.local/bin`, `~/Library/LaunchAgents`. Never `gh auth`. Listeners on loopback only.
- Headless Playwright only: no desktop, browser extension or permission dialog.
- Committed text holds no real user name, home path, private repo name or token-shaped text. No new dependency.
- Quoted heredocs only (`<<'EOF'`). Small plain commits on the spec branch, no co-author line. Add files by name, never `git add -A`. No push, PR, rebase, tag, CI rerun.
- Scratch: one dir from `mktemp -d`. Delete at the end with `rm -rf` on its literal printed absolute path, in its own command.
- Hard timeout on every gate command: `caffeinate -i -s timeout 1800 <command>`. Longer than 10 minutes possible -> run in background. Record `pmset -g batt` per run: below 30 % -> ask. Free disk below 8 GiB -> ask.

### Evidence

- Task 1 makes one evidence dir with a second `mktemp -d`, names its absolute path in `worker_done`. Coordinator gives the path to task 3. Nobody deletes it before the upload to the item.
- Fixture data only. Uncommitted specs live in `web/e2e/` only while they run. Keep the copy in the evidence dir, remove it from the tree before each commit.

### Web gates

Setup, once per shell, node 22.18.0:

```sh
export pnpm_config_store_dir=<your scratch dir>/pnpm-store
export pnpm_config_cache_dir=<your scratch dir>/pnpm-cache
export pnpm_config_verify_deps_before_run=false
```

Run pnpm 12.18.0 through its `bin/pnpm.mjs` (corepack shim is broken). `pnpm store path` must print your scratch dir before install. Compare `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`:

1. `pnpm install --frozen-lockfile`
2. `pnpm run typecheck`, `pnpm run lint`, `pnpm test`
3. Build. Tasks 1 and 2: four commands, each on its own, because `pnpm run build` stops at the size check: `pnpm exec vite build`, `node scripts/check-dist.mjs`, `node scripts/check-size.mjs`, `node scripts/compress.mjs`. Task 3: `pnpm run build`.
4. `pnpm run e2e:install` once, then `pnpm run e2e` (whole suite, projects desktop and mobile). It tests `web/dist`: build first, also after each change. One file: `pnpm run e2e image-dialog.spec.ts --project=desktop`.

**Size check in tasks 1 and 2** may exit 1 with one error only: `src/attach/upload.tsx grew ...`. Not a failed gate. Put lines of the four groups (entry, `upload.tsx`, `ThreadsTab.tsx`, `AttachmentsCard.tsx`) into `worker_done`. Any other error, `upload.tsx` above 7500 B or `ThreadsTab.tsx` above 13336 B -> ask with numbers. Never edit `size-limits.mjs`, never cut a function for size.

No Rust file changes: Rust gates run only in task 3.

### PR text (coordinator)

1. Defect by hand on unfixed code: steps and output (task 1).
2. Cause: size limit `web/src/attach/upload.css:23-28` with no zoom in `web/src/attach/ImageView.tsx:17-20`. Closing by a drag: `web/src/ui/Dialog.tsx:119`, `web/src/ui/BottomSheet.tsx:24`. Closing at 640 px: `web/src/item/ItemPage.tsx:196`, `web/src/threads/ThreadsTab.tsx:114`.
3. Fix, and same steps after it (task 3).
4. Tests red before: T2 press on image or title, T4 (task 1).
5. Sizes before and after for the four groups of R8.3, changed size line with reason (task 3).
6. Changed earlier decisions: table "Earlier decisions" of requirements.
7. Unverified: whole list of design "Unverified".

### Requirements to tasks

| Task | Criteria |
| --- | --- |
| 1 | 1.1-1.3, 2.1-2.11, 3.1-3.5, 4.1-4.5, 6.1-6.5 (one image), 7.1-7.5, 8.2 |
| 2 | 4.5 (after Previous/Next), 5.1-5.10, 6.2-6.6, 7.2-7.4 (new buttons), 8.2 (hand-over) |
| 3 | 8.1, 8.3, Constraints: main merged, sizes. Look: 7.1 |

## Tasks

- [x] 1 Image dialog: zoom, move, safe closing, own root
  - Files: web/src/attach/ImageView.tsx, web/src/attach/upload.css, web/src/attach/upload.tsx, web/src/threads/Post.tsx, web/src/attach/AttachmentsCard.tsx, web/src/attach/card.test.tsx, web/src/threads/threads.test.tsx, web/e2e/image-dialog.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: human enlarges any opened image and reaches every part of it, dialog never closes by mistake. Read requirements 1-4, 6, 7, design D1, D2, D4, D5, "Code reuse", C1-C5, C7, "Error handling", "Integration tests". One image only here: Previous/Next, position, status text, `all`, `view.w` and `.px-imgview--set` come in task 2.
  - Steps:
    1. **Before any product edit: defect by hand.** Write uncommitted `web/e2e/repro.spec.ts`, desktop project, prints only, no assertions, must run on old and new code. Image: 2080 x 2823 PNG with lines of 14 px text, made by a screenshot of a `setContent` page at that viewport. Thread post with that image on the fake server, as `image-dialog.spec.ts` does. After each action wait for two animation frames inside the page. Print and take a picture:
       - a. Open from thumbnail: window size, image box, own size, scale.
       - b. Click image at 25 % / 20 %: image box and scale again.
       - c. Press on image, move over the edge, release on scrim at (2, 2): number of dialogs. Closed -> open again.
       - d. Window to 600 px wide: number of dialogs.
       Build unfixed code, run, save output as `repro-before.txt`, pictures and the spec in evidence dir. Expected: b same size as a, c 0 dialogs, d 0 dialogs.
    2. **Red tests.** Write T2 and T4 (below) in `image-dialog.spec.ts`. Run them on unfixed code, save output as `red-before.txt`. Must be red at "dialog is open" for the four rows of T2 that mix inside and scrim, and for T4. Red for another reason, for example missing button -> fix the order of assertions. Row scrim to scrim is green on old code.
    3. `ImageView.tsx`: `openImage(thumb, item, a)` as in C1, without `all`. Exported, `ImageView` itself not. Own root on `document.body`, focus return, guard for a left page or second click. `ImageView` closes when `useRoute().url` changes.
    4. Zoom state as in C2: ref `view` `{ scale, x, y }`, function `show(scale, spot)`, function `zoom(scale, from, to)`. Detail scale = `opening > 1 / 1.5 ? 2 : 1`. Upper limit 2, lower limit opening size. Size set on the element, then scroll position, in one step. No animation. On `load`: `show` with what `view` holds, so zoom and spot survive the Dialog to BottomSheet swap. `resize` listener: same.
    5. Input as in table C3, one handler per event: `upload.test.tsx` forbids the text `.type ===` in this file. Mouse drag captures only after 4 px, click after a drag is skipped. `gesture*` by `addEventListener` with `passive: false`, skipped while two touches count.
    6. Closing guard as in C4: capture listeners on `document` for `pointerdown`, `pointerup`, `click`, scrim looked up at event time. No change in `Dialog.tsx` or `BottomSheet.tsx`.
    7. `Overlay` with `title` full name, `heading` `span.px-imgview__name`, `size="fit"`, `closeOnOutside`, `footer` one `div.px-imgview__bar`. In it the `Button` ghost with text "Zoom in" or "Zoom out", size `sm`, on phone `touch`. Area: `tabIndex` 0 only while image is larger than it, then also `role="group"` and `aria-label="Zoomed image"`, else -1 (C5).
    8. Image fails to load: "Couldn't load this image." in the area, `role="alert"`, no zoom button.
    9. `upload.css`: replace `.px-imgview` by the block in C7, without `.px-imgview--set`.
    10. `upload.tsx`: only the `ImageView` export line becomes `export { openImage } from "./ImageView";`.
    11. `Post.tsx` `Image` and `AttachmentsCard.tsx` `Thumb`: read `e.currentTarget` before `import()`, then `m.openImage(...)`, failed load keeps `toast("error", OPEN_FAILED)`. State, `View` type and unused imports go. Fix the comment above `AttachmentsCard` only if it is wrong now.
    12. `card.test.tsx`, `threads.test.tsx`: the one regex with `setV(() => m.ImageView)` expects `m.openImage(...)` followed by the same toast.
  - Tests, only these, in `image-dialog.spec.ts`. Existing two tests stay unchanged and green:
    1. **T1 zoom and move**, both projects. R2.1-R2.6, R3.1-R3.4, R6.4. Tall image from a post. Click, on phone tap, at a point: own size, same image point under pointer, button "Zoom out". Desktop: drag moves image and keeps zoom, wheel and arrow keys move it, page behind stays, ctrl+wheel stops at 2 x own size and at opening size. Phone: pinch by CDP `Input.dispatchTouchEvent` grows image, `visualViewport.scale` is 1.
    2. **T2 closing**, desktop. R4.1-R4.4. One case per row of table C4: open, click image to zoom, press and release as in the row, first assert dialog open or closed, then for open ones that button says "Zoom out". One case: Escape once while zoomed closes.
    3. **T4 window size**, desktop. R2.9-R2.11, R3.5, R4.5, R7.3, R7.4. Open from a thread post, click image to zoom, window 1440 to 320 px wide. First assert dialog open, then: image still at own size, each control at least 44 x 44, inside window, no two overlap, `scrollWidth` of page not above window width. Escape: focus on thumbnail.
  - Gate: web gates.
  - Acceptance: gates green, size lines reported. T2 and T4 red before and green now, both outputs in evidence dir. `git diff --stat` shows only Files, `upload.tsx` one line. `a11y.spec.ts` case "ImageView: Escape closes" unchanged and green.

- [x] 2 Image dialog: Previous, Next and position for images of one post
  - Deps: 1
  - Files: web/src/attach/ImageView.tsx, web/src/attach/upload.css, web/src/threads/Post.tsx, web/e2e/image-dialog.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: human compares images of one post at the same spot without closing the dialog. Read Requirement 5, 6.2-6.6, 7.2-7.4, 8.2, design D3, C1, C2, C5-C7. Zoom, `show`, `view`, own root and closing guard exist from task 1: use them.
  - Steps:
    1. `openImage(thumb, item, a, all = [a])`. `ImageView` keeps only images of `all` (`display(x) === "image"`), start index = `a`. Focus return still uses opened image `a`, not the one shown last.
    2. `Post.tsx`: `files` = `p.images` mapped to attachments, missing ones dropped. List is drawn from `files`, `files` goes to `openImage`. No filter and no other logic here: this group is near its size limit. `AttachmentsCard.tsx` passes no list, so it stays unchanged.
    3. State `at`. `go(step)` = `(at + step + n) % n`, clears the failed state, sets status text. Nothing else is reset.
    4. Two or more images: in the bar before the zoom button `IconButton` `chevron-left` "Previous image", position "2 of 3", `IconButton` `chevron-right` "Next image". Size `sm`, on phone `touch`. One image: none of them. Buttons stay mounted, so focus stays.
    5. One `role="status"` `.px-sr-only` inside the bar: empty at opening, set only by `go`, for example `direction-B.png, 2 of 3`.
    6. `<img key={a.id}>`, hidden until loaded. `view` gets `w`, width of shown image in pixels. On `load`, table C6: same width -> `show(view.scale, view.x, view.y)`, browser limits spot to lowest part, result goes back to `view`. Other width or not zoomed -> opening size. `scroll` does not write `view` while an image without inline width is in place.
    7. Image fails to load: text of task 1. Previous, Next, Close work, `view` is kept.
    8. `upload.css`: `.px-imgview--set` of C7 with its comment, on the area when there are two or more images. Area keeps its size for every image.
  - Tests, only these, in `image-dialog.spec.ts`:
    1. **T3 several images**, both projects. R4.5, R5.1-R5.10, R6.2, R6.5, R6.6. Post with a file that only downloads and images: two of same width and other height, the second much shorter, one of other width, one broken. Wait for each image by its loaded state. Check: file does not count in position. Next on a zoomed image keeps scale and left-right spot, short image has its bottom edge at bottom of area. Next from there uses the spot now shown. Other width: opening size. Wrap both ways. Dialog name, position, status text. Focus stays on Next. Broken image: text shown, no zoom button, Next works. Tab reaches area when zoomed. Close: focus on first opened thumbnail.
    2. **T4**: its post gets a second image, so Previous, position and Next are checked too. Nothing else changes.
  - Gate: web gates.
  - Acceptance: gates green, size lines reported. T1, T2 unchanged and green. `git diff --stat` shows only Files. Attachments card shows no Previous, Next or position.

- [x] 3 Closing: merge main, sizes, same steps after the fix, full gate
  - Deps: 2
  - Files: web/scripts/size-limits.mjs, web/src/attach/upload.tsx
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Purpose: proof on the state that goes into the PR (R8.1, R8.3, Constraints). Read requirements 8 and Constraints, design "Bundle size" and "Unverified", "PR text" above. `upload.tsx` is in Files only for a merge conflict. Other defect found -> ask, with file and what is wrong.
  - Steps:
    1. **Merge.** `git fetch origin`, `git merge origin/main`, no rebase. Conflict in `upload.tsx` or `size-limits.mjs`: keep both sides. Conflict elsewhere -> ask. Is it_41b769506c in? `git log origin/main --oneline --grep it_41b769506c` shows its merged PR, and `size-limits.mjs` holds `src/message/MessageDialog.tsx > src/attach/upload.tsx`.
       - **Merged:** go on with step 2.
       - **Not merged:** do steps 2 and 4 on this state, mark numbers "provisional", leave `size-limits.mjs` alone. Then `ask` the coordinator: numbers, and "wait for it_41b769506c, or record now?". End your turn. Answer "merged" -> start again at step 1. Answer "record now" -> step 3 with these numbers. No full gate before the answer.
    2. **Sizes.** Before = `origin/main` you merged: `git archive <sha> web | tar -x -C <scratch>/main`, install and `pnpm exec vite build` there, `node scripts/check-size.mjs`. After = same two commands in the checkout. Table: entry, `src/attach/upload.tsx`, `src/threads/ThreadsTab.tsx`, `src/attach/AttachmentsCard.tsx`, each recorded, before, after, difference.
    3. **Record**, ruling of the foreman of 2026-12-20:
       - `src/attach/upload.tsx`: build names it -> set its line to the number the build measured, up to 7500 B.
       - `src/threads/ThreadsTab.tsx`: up to 13336 B (present record 12336 + 1000). Build does not name it up to there, so its line stays.
       - Above one of these, entry over its limit, or any other error of the check, also new `ENTRY_MODULES` or `ENTRY_PRELOADS` lines -> change nothing, ask with numbers. Never cut a function for size.
       - Then `pnpm run build` exits 0. `git diff origin/main --name-only` holds no file of `ENTRY_MODULES` (R8.1).
    4. **Same steps after the fix.** `repro.spec.ts` from evidence dir, unchanged, on this build. Save as `repro-after.txt` with pictures. Expected: a fits the window, b own size, scale 1, text readable in the picture, c and d 1 dialog.
    5. **Look.** Uncommitted spec: dialog with three images, opening size and zoomed, 1440 and 390 px wide, light and dark: pictures, and axe without violations. Compare with table C7.
    6. **Full gate**, once, on the final commit:
       - Web gates with `pnpm run build`, browser tests of both projects.
       - Rust setup: `export PATH="$HOME/.cargo/bin:$PATH"`, `export CARGO_TARGET_DIR=<your scratch dir>/target`, `unset CLAUDE_CONFIG_DIR`, then each name of `env | grep ORCA_` by its own `unset` line. Use another shell for `orca orchestration`.
       - Fakes: `cargo build -p pernix-orca --features fake --bin fake-orca`, `cargo build -p pernix-store --features fake --bins`, `cargo build -p pernix-cli --bin pernix`.
       - `cargo fmt --all --check`
       - `cargo clippy --workspace --all-targets --locked -- -D warnings`
       - `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
       - `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
       - `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
       - `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
       - `cargo test --workspace --all-features --no-fail-fast --locked`
       - `cargo test -p pernix-model -p pernix-orca --locked`
       - Failure in code this branch did not touch: rerun that test once, then report both outputs.
  - Gate: step 6.
  - Acceptance: full gate green on the final commit, its hash in `worker_done`. Merge commit of main in the branch. `git status` clean, no uncommitted spec or picture left in the tree. Evidence dir holds `pr-facts.md` with all seven points of "PR text", both repro outputs, red output, size table, pictures.

## Changelog

- 2026-12-20: first draft.
