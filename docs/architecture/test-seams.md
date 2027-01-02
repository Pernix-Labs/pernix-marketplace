# Test scope and test seams

Rules that keep the test suites short, and the test-only surface that lets a test shrink a bound instead of waiting it out. Production builds pass `None`, leave the switch unset or build without the feature, so nothing here changes the product.

Spec: [2026-12-23-faster-tests](../specs/2026-12-23-faster-tests/design.md). CI jobs: [GitHub CI](github-ci.md).

## Scope

| Rule | Where | What |
|---|---|---|
| Phone project | `web/playwright.config.ts` | Project `mobile` runs a spec only when its source matches `isMobile`, `viewportSize()` or `project.name`, plus the named set `board`, `item`, `nav`, `form-create`, `project-history`, `foreman`. `perf.spec.ts` never. A new spec that branches on the phone joins by itself; one that detects the phone layout from the page at run time must be added to the named set by hand. |
| axe | `web/e2e/axe.spec.ts` | Light scans run the WCAG 2.1 A and AA tags, dark scans `color-contrast` only. Page scans run on the phone only for `MOBILE_PAGES` (`/board`, the item page). A test not built for the phone starts with `test.skip(isMobile, "same screen as desktop (A10)")`. The others run on both projects. |
| No fixed waits | `web/e2e/clock.ts` | `advance` moves `page.clock` past a debounce. `settled` sends a `/healthz` barrier and waits until the fake server saw it, so a request the page sent earlier is already recorded. |
| Allocation binaries | `.github/workflows/build.yml` | The nextest filter skips `pernix-daemon::alloc`, `watch_alloc`, `idle_allocs`, `pernix-cli::alloc` and `pernix-store::alloc` outside Linux. Local runs keep them on every OS. |
| d1 seeds | `crates/pernix-store/tests/d1.rs` | `PERNIX_TEST_ONE_SEED=1` (set by `build.yml` on pull requests) runs the first seed only. Empty or unset runs all seeds. |

## Seams

| Seam | Where | What |
|---|---|---|
| Prepared world | `crates/pernix-store/src/testutil.rs` `Scratch::copy_of` | Copies a template scratch root with mtimes and rewrites the template root in copied files outside `objects/` (native, `/` and escaped backslash forms). Used by tests that build a world per case in a loop (`index_behind.rs`, `bootstrap.rs`, engine `core.rs`, CLI `expert.rs`), never by a single-world test. |
| Event ring | `Core::seam_ring_cap` (engine `seams`) -> `EventLog::set_cap` | Shrinks the replay ring before any stream opens. |
| Watch stall | `pernix_api::Opts::stall`, `support::Daemon::stall` | `None` = `sse::STALL`. |
| Service hang bounds | `pernix_svc::Bounds::FAST`, `PERNIX_TEST_SVC_FAST` | Read only in `fake` builds of `pernix` (`crates/pernix-cli/src/svc.rs`). Graceful and manager 1 s, kill 2 s, identity and poll as `DEFAULT`. |
| Git busy ladder | `pernix_store::seam_short_busy_ladder` (store `seams`, turned on by engine `seams`) | Thread-local: the same 6 retries with 1 ms sleeps, other test threads keep the real ladder. |
| Agents of a run | `pernix_api::Opts::assist_hook` (`assist::Hook`), `Running::assist_hook` | The agents pernixd may start itself (expert form, chat titles, sign-in checks) and the run limit. `Opts` sets it before any lane or route runs, `Running::assist_hook` replaces it later. `support::Daemon::start` passes an empty list at every start, also after a restart, so no test finds the computer's own `claude`. A hook set only on `Running` comes too late: a lane may have looked already. `None` = `PATH`, then `HOME`. |
| `PATH` of test children | `support::child_path`, `child_vars` (`crates/pernix-daemon/tests/support/mod.rs`) | A real `pernixd` or `pernix` that a test starts gets only `/usr/bin:/bin:/usr/sbin:/sbin` on Unix, so it finds no agent program of the person. Windows keeps the inherited `PATH`. |
| Help | `Opts::help_text`, `help_folder`, `help_windows` | Not test-only: `pernixd` passes the shipped text, `~/.pernix-help` and `cfg!(windows)`. Tests pass a short text, a folder in the scratch dir, and `true` to play Windows on any system. |
| Help lane | `Running::help_progress`, `help_kick`, `orca_up`, `orca_read_since` | Let a test wait until the lane looked at a new Orca read, without a fixed wait. |
