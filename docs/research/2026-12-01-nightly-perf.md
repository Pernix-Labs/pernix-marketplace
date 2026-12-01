# Nightly perf failures: cause analysis (2026-12-01)

Question (coordinator, 2026-12-01): the first nightly run (manual dispatch on `main`, run 46585900506, head `74b6c56a`) failed in all three `perf` jobs. Why does a helper test panic inside the perf binary, by how much does each failing budget miss, is the ceiling a product requirement for the user's machine class, runner or regression, and which option fits each test.

## Sources

- Nightly job logs: ubuntu 142431607306, macOS 142431607427, windows 142431607500 (`gh api repos/Pernix-Labs/pernix-marketplace/actions/jobs/<id>/logs`).
- Pre-#53 pull request cargo logs: runs 46570778689 (jobs 142406838087, 142406885280, 142406901991) and 46540743016 (jobs 142278450842, 142278451182, 142278451277).
- Local: Apple M1 Pro dev Mac, release, the `nightly.yml` commands at `bd97beaa` (only a test-race fix and a plugin pin after `74b6c56a`), scratch `CARGO_TARGET_DIR`. Host load average 5-17 from other work during the runs.

## F. Findings

- F0. Every approved budget is defined for the dev Mac, and the specs assign CI to debug at 10x. `docs/specs/2026-11-22-cli/design.md:283` "Budgets (release, this host; CI debug asserts 10x)". `docs/specs/2026-11-22-watch/requirements.md:210` (R11.4) "A release test SHALL measure both on this host ... debug asserts 10x", with the host named at `docs/specs/2026-11-22-watch/design.md:419` (Apple M1 Pro). `docs/specs/2026-11-23-api-gaps/design.md:233` "release ceilings asserted by `perf.rs` ... debug at 10x as today", measured on Apple M1 Pro (`docs/specs/2026-11-23-api-gaps/amendments.md:10`). `docs/specs/2026-11-21-engine-api/design.md:353` "Budget (release, dev Mac)". PR #53 (`docs/research/2026-12-01-timing-tests.md` section P1, human-approved) made the dev-Mac release ceilings a hard nightly gate on GitHub-hosted runners for all three OS. No approved doc asks for that. On the dev Mac every budget passes in a quiet run.
- F1. `common::calls_skips_incomplete_trailing_line` does not fail. Every log prints `test common::calls_skips_incomplete_trailing_line ... ok` right after the panic text. `crates/pernix-cli/tests/common/mod.rs:144:42` is `.expect("calls.jsonl line")` in `calls()`. The test (`crates/pernix-cli/tests/common/mod.rs:149`) calls `calls()` on a malformed line inside `std::panic::catch_unwind` on purpose (`:155`), and the default panic hook prints the message before `catch_unwind` catches it. It is a plain `#[test]`, not `#[ignore]` or `should_panic`, and needs no fixture. It runs in the perf binary because every CLI test binary includes `mod common;`. The same panic and `ok` pair appears in every pre-#53 PR log, once per CLI binary. No defect.
- F2. Watch idle RSS, ubuntu: 5,668,864 B vs 5,242,880 B (+425,984 B, +8.1%). Ceiling: R11.4 "CLI RSS < 5 MB" (`docs/specs/2026-11-22-watch/design.md:408`). Same commit: macOS runner 2,114,432 B, dev Mac 2,097,536 B. The cause is the metric, not the runner and not a regression. Linux reads `/proc` `VmHWM` (peak total resident, including file-backed pages of the binary and libc). macOS reads `ri_lifetime_max_phys_footprint` (excludes clean file pages). `docs/specs/2026-11-22-watch/design.md:413` names both. The Linux branch never ran in release before #53 (debug ceiling 50 MiB). Precedent: idle `pernixd` is also larger on Linux, 6.4 MB vs 4.9 MB on macOS (`docs/specs/2026-11-29-footprint-soak/evidence-local.md`, M2). Runner speed cannot change RSS. Open product question: if R11.4 "RSS" means what `ps` and `top` show, Linux misses 5 MB.
- F3. Item read, tampered (10 paths), macOS: 48.34 ms vs 40 ms (+20.9%). Ceiling: `docs/specs/2026-11-23-api-gaps/design.md:241` "<= 40 ms", recorded 23 ms (`docs/specs/2026-11-23-api-gaps/amendments.md:18`). Dev Mac, mean of 5 as on the runner: 46.1 ms under load, then 23.9, 23.7 and 23.4 ms in three quieter runs. No regression. The row is load-sensitive: 3 git spawns per read, and the mean of only 5 reads lets one slow spawn dominate. Other rows in the same runner job match the dev-Mac record (command 12.8 vs 12.2 ms, board read 0.38 vs 0.35 ms). Cause: noisy shared runner.
- F4. `clap_parse_time`, windows: 420.3 µs vs 300 µs (+40%). Ceiling: `docs/specs/2026-11-22-cli/design.md:288` "<= 1500 allocations, <= 300 µs", recorded 81 µs (`:306`). Same commit: ubuntu 166.8 µs, macOS 147.6 µs, dev Mac 99.4 µs. Pure in-process CPU and allocator work (about 1036 allocations per parse), 2.5x slower on the Windows runner than on the ubuntu runner. Cause: runner and platform allocator. The allocation half of the budget is already gated on every pull request (`crates/pernix-cli/tests/alloc.rs:263`).
- F5. `pernix --version` wall, windows: 6.74 ms vs 5 ms (+34.8%). Ceiling: `docs/specs/2026-11-22-cli/design.md:287` "<= 5 ms", recorded 2.46 ms (`:305`). Same commit: ubuntu 0.53 ms, macOS 3.18 ms, dev Mac 2.38 ms. `--version` is the pre-clap fast path (`:88`), and a std-only binary measured 3.01 ms on the dev Mac (`:261`), so the cost is OS process creation, not our code. Cause: Windows process spawn on the runner.
- F6. No pre-#53 runner baseline exists. PR CI ran these tests in debug without `--nocapture`, so passing tests printed nothing: the six pre-#53 cargo logs contain zero `ceiling` lines. The only baselines are the design records and the local runs. Neither shows a regression.
- F7. Coverage gap. Each step stopped at its first failure. ubuntu and windows never ran the CLI alloc idle, daemon perf, store perf or engine replay steps. macOS never ran `watch_perf`, store perf or engine replay. The windows `budgets` test stopped at its first row, so show, move and status were not measured. The macOS daemon `budgets_over_300_items` stopped at the tampered row, so show changes, restore and the render rows were not measured.
- F8. Load noise also trips other rows locally. One dev-Mac rerun at load average 17 failed the unchanged `board_load` slice assert (`crates/pernix-daemon/tests/perf.rs:272`, <= 5 ms). The next rerun passed.

## O. Options and the signal each keeps

| ID | Option | Signal kept | Changes an approved requirement or design |
|---|---|---|---|
| O1 | Runner-scaled ceilings: a reference workload in the same job (std-only spawn for spawn rows, a CPU loop for parse), assert the ratio | relative regression on every OS; loses the absolute check | yes: test method of the approved designs |
| O2 | Count work instead of time (allocations, git spawns) | deterministic, safe on any runner; exists for clap (`crates/pernix-cli/tests/alloc.rs:263`); fits the tampered read (design says 3 git spawns); not spawn wall time or RSS | adding a count assert: no; replacing a time ceiling: yes |
| O3 | Absolute ceilings report-only on hosted runners, enforced by a local `cargo xtask perf` on the dev Mac before each release | the requirement exactly as approved ("on this host") | yes: reverses #53's nightly enforcement. `cargo xtask perf` does not exist (`xtask/src` has `main.rs`, `release.rs`). No self-hosted runner exists |
| O4 | Per-OS ceilings recorded from runner measurements | enforcement on every OS | yes: budget numbers. Precedent: footprint-soak Linux-only growth bound (`docs/specs/2026-11-29-footprint-soak/closeout.md:53`) |
| O5 | Same RSS quantity on both OS: Linux private or anonymous memory (`smaps_rollup` `Private_Dirty` or `RssAnon`) to match macOS phys footprint | R11.4 intent (our process's own memory) | yes: `docs/specs/2026-11-22-watch/design.md:413` names `VmHWM`; needs a product ruling on what R11.4 "RSS" means |
| O6 | Nightly hygiene: `--no-fail-fast` and run each perf step after an earlier failure; median of more samples for the tampered row, 40 ms kept | every measurement visible on every OS | no |

## R. Recommendation per test

| Test | OS | Recommendation |
|---|---|---|
| watch idle RSS | ubuntu | O5; O4 if R11.4 is ruled to mean total RSS |
| item read, tampered (10 paths) | macOS | O2 (3 git spawns per read) plus O6 median; the time ceiling stays |
| `clap_parse_time` | windows | O3; the allocation count (O2) is already gated on every pull request |
| `pernix --version` and the other spawn rows of `budgets` | windows | O3; O1 with a std-only spawn reference if nightly enforcement on hosted runners is wanted |
| all perf steps | all | O6 |

## P. What this pull request does

Superseded by the human ruling of 2026-12-01: `nightly.yml` is now `.github/workflows/perf.yml` ("Perf and soak (manual)"), manual dispatch only, with time and memory ceilings report-only on hosted runners; `cargo xtask perf` enforces them on the dev Mac before each tag. See `docs/specs/2026-11-29-footprint-soak/amendment-perf-on-demand.md`.

Approved by the coordinator on 2026-12-01: O6 and the additive O2 assert. No ceiling, metric or enforcement changes. O1, O3, O4 and O5 wait for the human ruling.

- `.github/workflows/nightly.yml`: every `perf` job `cargo test` step has `--no-fail-fast` and `if: ${{ !cancelled() }}`, so one miss no longer hides the other steps. `tests/unit/build-workflow.test.mjs` pins both.
- `crates/pernix-daemon/tests/perf.rs` tampered row: median of 21 reads instead of a mean of 5, ceiling still 40 ms. It also asserts 63 git spawns over the 21 reads (3 per read, `docs/specs/2026-11-23-api-gaps/design.md:241`), counted by the store's existing spawn counter, now readable through `pernix_store::testing::git_spawns()`.
- Local release run (dev Mac, load average about 17): 63 git spawns over 21 reads, median 28.2 ms (ceiling 40 ms), test ok.
