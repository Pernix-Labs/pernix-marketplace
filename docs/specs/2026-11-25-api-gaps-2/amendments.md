# Amendments: api-gaps-2

Record-only. Measured by task 9 on 2026-11-25. Host class: Apple M1 Pro, macOS, shared dev machine (load average about 6.5), release build, scrubbed env, scratch HOME and data dirs.

## A1 Budgets measured (design "Budgets")

| Operation | Allocations (debug, `--test alloc`) | Release time (`--test perf`) | Ceiling |
|---|---|---|---|
| Item read with unread, human viewer (211-event item + agent thread, 214 events at read) | human 896 == agent 896 | 0.43 ms | ≤ 5 ms, human == agent allocs |
| Mark read, 1 000 marks | 896 at 1 000 marks == 896 at 10 000 marks (load 891 + 5) | 6.4 ms (mean of 20) | ≤ 20 ms, load + ≤ 8 (A2) |
| Human post incl. marks write, 1 000 marks | not counted | 16.1 ms (mean of 20) | ≤ 50 ms |
| Render with lines, 64 KiB mixed | not counted | 1.71 ms (mean of 400) | ≤ 3 ms |
| Render with lines, 1 MiB mixed | not counted | 31.7 ms (mean of 30) | ≤ 60 ms |
| Render without lines | unchanged | no code path change (R6.3) | unchanged |
| Daemon open, `reads.json` with 10 000 marks (`Reads::load`) | not counted | 2.5 ms | ≤ 20 ms |

Debug ceilings stay 10x. No ceiling was raised.

## A2 Mark read allocation bound replaced

Design bound "load + one marks JSON `String`" is replaced by "load + ≤ 8, constant in the mark count" (coordinator ruling, task 9). Before the fix `Reads::save` built a `serde_json::Value` tree, about 4 allocations per mark: 4 900 allocations at 1 000 marks against a bound of 892. `Reads::save` now serializes the sorted mark tuples directly into one buffer. `reads.json` bytes are unchanged. The fixed cost is the sorted marks `Vec`, the JSON buffer, and the tmp and target `PathBuf`s in `write_atomic`. Measured: load 891 + 5 = 896 at both 1 000 and 10 000 marks. Asserted in `reads_rows_meet_their_bounds` (`crates/pernix-daemon/tests/alloc.rs`).

## A3 Render delta with lines

Mixed doc per the design prototype note (heading, 3-line paragraph, nested and task list, 2-row table, fenced code, blockquote with list and rule, ordered list), repeated to size.

| Size | Without lines | With lines | Time delta | HTML delta | Design delta |
|---|---|---|---|---|---|
| 64 KiB | 0.76 ms, 134 453 B | 1.71 ms, 245 326 B | +126 % | +82 % | +82 % time, +41 % HTML |
| 1 MiB | 13.8 ms, 2 148 372 B | 31.7 ms, 4 073 392 B | +129 % | +90 % | +77 % time, +44 % HTML |

The deltas exceed the design's estimates. This doc renders faster without lines than the prototype doc did (0.76 ms against 1.03 ms at 64 KiB) and gets more marks per byte, which raises the percentages. Absolute times stay within the ceilings.

## A4 Quiet-machine recheck

`unchanged_orca_steps_and_healthz_allocate_nothing` run alone (`--exact`): passed, unchanged orca step x100 = 0 allocs, 0 reallocs; healthz body x100 = 0 allocs, 0 reallocs. The machine was not idle (load average about 6.5); the test passed regardless.

## A5 Final drift

`cargo xtask gen-ts` then `git status --porcelain web/`: empty.
