# Amendment: watchdog CPU limit 0.2 % of a core

Human ruling 2026-11-30: "Raise the CPU limit to 0.2%. No other changes."

The watchdog CPU limit on the 15 min average goes from 0.15 % (1 500 ppm) to 0.2 % (2 000 ppm) of one core. The defining constant is `LIMIT_CPU_PPM` in `crates/pernix-engine/src/meter.rs`. The daemon log line, the System page footer and the soak breach check read the limit as served, so their text follows.

Unchanged: memory limit 40 MB, 2-sample hold, step-down ladder, restore timing, soak bounds (0.37 % release, 3.7 % debug, growth bounds), PROTOCOL 5, wire shape (`FootprintLimits.cpuPpm` stays `u32`, so old and new bodies decode), UI layout.

AR D9 (`claude-marketplace/.orca-spec-foreman/pernix/research/architecture.md:37-38`) lives outside this repo. The coordinator amends it.

## Tests

- New `meter::tests::cpu_limit_two_tenths_percent`: a 15 min average of 0.19 % (1 900 ppm) over 20 samples never breaches. 0.21 % (2 100 ppm) starts the breach on the second sample over, as before. At the old 1 500 limit the 0.19 % half fails.
- Updated the asserted served limit and the derived text: `meter.rs` `two_over_then_two_under_ends_and_keeps`, `pernix-api` log line test, `wire_roundtrip.rs`, `pernix-daemon/tests/system.rs`, `pernix-cli/tests/system.rs`, the web fake `web/e2e/fake/fixtures.ts`, `web/src/system/footprint.test.ts`, `web/e2e/system.spec.ts`. The slowed fixture (0.21 %) stays over the new limit, so the over and slowed cases keep their margin.

## Acceptance (macOS, branch `avataraps/watchdog-cpu-limit`)

Cargo target dir `$HOME/orca/workspaces/pernix-marketplace/.cargo-target/watchdog-limit`. pnpm 12.18.0 from the cached corepack copy, store and cache in a mktemp scratch dir (`pnpm store path` printed the scratch path), `pnpm_config_verify_deps_before_run=false`. `~/Library/pnpm/store/v11/index.db` stat (mtime size inode) `1795970041 16187392 32540672` before and after every pnpm call.

| Command | Exit | Last lines |
|---|---|---|
| `cargo fmt --check` | 0 | (no output) |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | `Finished dev profile [unoptimized + debuginfo] target(s) in 18.15s` |
| `cargo test --workspace --locked` | 0 | 182 result lines, 2161 passed, 0 failed, 5 ignored (all on main: `peer_live_chain`, `procargs_child`, `hot_path_uncaptured`, `generate_item_sealed`, `hold_child`). Last: `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s` |
| `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1` (build.yml step, `PERNIX_SOAK_SECS` unset: 40 s) | 0 | `test soak ... ok`, `test soak_reports_child_death ... ok`, `test soak_reports_start_death ... ok`, `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 61.43s` |
| `pnpm install --frozen-lockfile` | 0 | `Done in 10s using pnpm v12.18.0` |
| `pnpm run lint` | 0 | `Checked 586 files in 134ms. No fixes applied.` |
| `pnpm run typecheck` | 0 | `$ tsc` (no errors) |
| `pnpm test` (vitest) | 0 | `Test Files 90 passed (90)`, `Tests 1415 passed (1415)` |
| `pnpm run build` (includes `check-size`) | 0 | `41076 entry (budget 41085)`: entry 41 076 B gzip, under 41 085 |
| `pnpm run e2e:install` (headless shell into `web/.cache`) | 0 | `FFmpeg (playwright ffmpeg v1013) downloaded to .../web/.cache/ms-playwright/ffmpeg-1013` |
| `pnpm run e2e e2e/system.spec.ts e2e/axe.spec.ts` | 0 | `209 passed (50.2s)`, `5 skipped`. The skips are on main: `test.skip(!isMobile)` in `system.spec.ts:387` and `mobileOnly` in `axe.spec.ts:348` on the desktop project |
