# Baseline: drag flake and DocHead 320 px (task 2)

Code at `7a7174f556a8c47433f8387a51599d38c85d44c1` (main). The worktree was fast-forwarded to `9c5dbef3` (spec docs only, `git diff --stat 7a7174f 9c5dbef3` touches only `docs/specs/2026-11-29-web-w5/`). Linux ran a clean clone checked out at `7a7174f`, porcelain empty. Run 2026-11-29 07:01-07:09 UTC. Evidence for D14 and D15 (R8, R9.1, R9.2).

## 1. Drag 50x (`e2e/drag.spec.ts:581`, "entries without moves read the item once per gesture")

| Platform | Passed | Failed | Failing assertion | Actual |
|---|---|---|---|---|
| macOS | 46 | 4 | `drag.spec.ts:592` `expect(itemReads(fake, e.id)).toBe(2)` | 3 in all 4 (repeats 11, 23, 27, 36) |
| Linux (`ubuntu:24.04`) | 39 | 11 | `drag.spec.ts:592` `expect(itemReads(fake, e.id)).toBe(2)` | 3 in all 11 |

Stop rule: reproduced on both platforms, so task 12 proceeds. One later full Linux `pnpm run e2e` (1173 passed, 0 failed) passed `:581` once.

Command: `timeout 3600 pnpm -C web run e2e e2e/drag.spec.ts:581 --repeat-each=50 --project=desktop --reporter=list` after `pnpm -C web run build`. Two deviations from the task text. (1) The literal `--` after `e2e` was dropped: `scripts/e2e.mjs` passes it to Playwright as-is, the file filter is then ignored and all 1262 tests run (first attempt, stopped). (2) `web/dist` must exist, because the fake serves it, so the build runs first. `--reporter=list` only changes output. 5 workers, `retries: 0`. Durations: 12.0 s macOS, 12.2 s Linux.

Cause hypothesis against D15. Every failure is one extra read (3 vs 2), never a missing one, and always at line 592, after `commands == 1` is seen. The code matches the D15 leading hypothesis. The fake's `move()` emits the status event on `setTimeout(0)` (`web/e2e/fake/server.ts:209`). The second gesture's `readPath()` subscription in `web/src/move/flow.ts` calls `read()` on every `ev` for its item until `close()`. When that event arrives before the gesture closes, it adds a GET, so the count is 3. The D15 alternative, a late first-gesture read after Escape, is unlikely. The test polls the first read to 1 before Escape, `close()` drops the subscription, and gesture 1 sends no command, so no event for the item follows. Not confirmed with request timestamps: that is D15 step 2, in task 12.

### After task 12 (fix on `c72edde8`)

Cause, confirmed (race): the gesture's own move event triggers a third read before `close()`. Temporary fake timestamps (not committed) on the macOS 50x showed the sequence `POST /api/items/<id>/commands`, fake `REPLY`, fake `EMIT` of the status `ev` within 1 ms, then the extra `GET /api/items/<id>` 11-20 ms after the `EMIT`. With a 300 ms hold before the assertion, 32 of 50 repeats reached 3, so the read is not a mid-flight count but a wasted GET for the gesture's own applied move. Fix in `web/src/move/flow.ts` `readPath()`: `read()` does nothing once the gesture has a send (`s.sends.size > 0`), for `ev` and resync alike. Unit test in `web/src/move/flow.test.ts` fails without the fix.

| Platform | Passed | Failed |
|---|---|---|
| macOS | 50 | 0 |
| Linux (`ubuntu:24.04`, user `ci`) | 50 | 0 |

Same command as the baseline, after `pnpm -C web run build`. `retries: 0`, no wait lengthened, no skip, fixme or slow. Linux: a clone of `c72edde8` with the task 12 diff applied, `docker run -d --pull never` (same image digest), no `-e`, `-v`, socket or credentials, pnpm through the `/home/ci/bin/pnpm` wrapper (container `pnpm.mjs` sha256 equals the host's). Entry 41083 -> 41083 B on both platforms. macOS full `pnpm run e2e`: 1272 passed, 0 failed.

## 2. DocHead overflow at 320 px (`/items/<SPEC>/docs?doc=design`)

Throwaway Playwright probe (not committed), desktop project settings. It sets the viewport to 1440, 393 and 320 in turn, as `a11y.spec.ts:813` does, waits for `.px-mhead` and `.px-docs__body h1`, then lists every element with `getBoundingClientRect().right > innerWidth`. Used fonts come from CDP `CSS.getPlatformFontsForNode`.

| Platform | innerWidth | scrollWidth | `a11y.spec.ts:813` |
|---|---|---|---|
| macOS | 320 | 320 | not run separately |
| Linux | 320 | 320 | pass 1/1, 30/30 (`--repeat-each=30`), 20/20 after adding `build-essential pkg-config`, and pass in the full e2e run |

Elements past 320 px. All sit inside an `overflow-x: auto` strip, so none adds to `scrollWidth`. No `.px-dochead*` element passes 320 on either platform.

| Element | Clip ancestor | macOS right / width | Linux right / width | flex-wrap | white-space | min-width | Used font macOS | Used font Linux |
|---|---|---|---|---|---|---|---|---|
| `a.px-tabs__tab` ("Reports 3") | `.px-tabs.px-tabs--touch` | 357.1 / 77.7 | 332.3 / 72.1 | nowrap | normal | auto | (children) | (children) |
| `span.px-tabs__label` | same | 357.1 / 77.7 | 332.3 / 72.1 | nowrap | normal | auto | .SF NS Bold | WenQuanYi Zen Hei |
| `span.px-tabs__count` ("3") | same | 353.1 / 7.2 | 328.3 / 7.2 | nowrap | normal | auto | Menlo | Liberation Mono |
| `a.px-docswitch__tab` ("T Tasks") | `.px-docswitch` | 359.4 / 84.1 | 349.4 / 83.5 | nowrap | normal | auto | .SF NS | WenQuanYi Zen Hei |

Fonts. Computed `font-family` is `system-ui, -apple-system, "Segoe UI", Roboto, sans-serif` on body and tabs, and `ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace` on counts. `document.fonts` is empty on both, so no web font is loaded. Linux `fc-match` resolves sans-serif and system-ui to WenQuanYi Zen Hei, not DejaVu, which is not installed. Container font packages come from `playwright install-deps chromium`: fonts-freefont-ttf, fonts-ipafont-gothic, fonts-liberation, fonts-noto-color-emoji, fonts-tlwg-loma-otf, fonts-unifont, fonts-wqy-zenhei. `build-essential pkg-config` added no font package.

Correction (task 14 rework, from task 11). The Method line in section 3 records task 2's container apt set as `curl git ca-certificates xz-utils` only, so the `build-essential pkg-config` statements above are not backed by that method. Task 11 installed the precedent set (`build-essential`, `pkg-config`), which pulled `fonts-dejavu-core`, so DejaVu Sans resolved. Task 11's worker reported (worker_done msg_1f44a9a5ae8d) that the precedent method reproduced the overflow 3/3 filtered at both `7a300eb` and `7a7174f` (desktop fails, scrollWidth 325 at 320, mobile passes) and in one full run at each.

Cause, in one line: not reproduced. At `7a7174f` neither platform overflows at 320 px, and no DocHead element passes the viewport.

Design gate D14: there is no overflow to attribute to font metrics. Linux text is narrower than macOS (WenQuanYi Zen Hei vs SF), the opposite of the D14 "DejaVu is wider" premise. The F7 record (325 px in `docs/specs/2026-11-29-auto-approve-default/evidence-local.md` step 61, at `0eb04e1`, with web code identical to `7a7174f`) had the same image digest, node, Playwright and chromium build. This run found no difference that explains it. The coordinator rules whether task 11 changes code.

## 3. Environment

| Item | macOS | Linux container |
|---|---|---|
| OS | macOS 27.2.1 (26B131), arm64 | Ubuntu 24.04.5 LTS, aarch64 |
| node | v22.18.0 | v22.18.0 (nodejs.org linux-arm64 tarball, SHASUMS256 `OK`) |
| pnpm | 12.18.0 (scratch wrapper on corepack `pnpm.mjs`) | 12.18.0 (scratch wrapper, see below) |
| Playwright | 1.65.0, chromium_headless_shell-1254 | 1.65.0, chromium_headless_shell-1254 |
| Docker | 29.9.2 (build a82e528), server linux aarch64 | |
| Image | | `ubuntu:24.04` `sha256:9c7f200c07e3d4a03e7249d2c16bf66a51120fb876aa2242cf31451412543289`, `--pull never` |

- Host pnpm: `pnpm.mjs` sha256 `00a71c6390b24fe710a6ef4cb2947bb3eb0148697e6d2cd58dd2a05e32d23666` before the run. The after value is in worker_done.
- Container method. `timeout 30 docker info` succeeded. One container ran with `docker run -d --pull never`, with no `-e`, `-v`, socket or credentials. As root: `apt-get install curl git ca-certificates xz-utils`, then user `ci` (uid 1001). As `ci`: the node tarball, then `corepack install -g pnpm@12.18.0`. Its `bin/pnpm.mjs` sha256 equals the host's. `/home/ci/bin/pnpm` is the two-line wrapper `exec node /home/ci/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs "$@"`. The corepack pnpm shim never ran. The clean clone went in with `docker cp` and `chown -R ci:ci`. Then `pnpm install --frozen-lockfile`, `e2e:install`, `build`, and `install-deps chromium` as root. Runs used `docker exec -u ci` with `env -i HOME=/home/ci PATH=… CI=true`.
- `pmset -g batt`: AC attached, 55 %, not charging, at 07:01 and 07:09 UTC.
- Free disk (`df -g .`): 115 GiB at start, 112 GiB with the container running.
