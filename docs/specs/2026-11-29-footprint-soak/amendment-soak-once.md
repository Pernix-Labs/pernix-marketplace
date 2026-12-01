# Amendment: short soak once per CI job

Human ruling 2026-12-01 (via the coordinator, timing-test audit `docs/research/2026-12-01-timing-tests.md`, row T19): approve M7, "short soak runs only in its serial PERNIX_SOAK_CPU step instead of 3 times per job".

`design.md:247` put the short soak (C9) in `cargo test --workspace` for memory and RSS agreement and in the serial `PERNIX_SOAK_CPU=1` step for CPU (DQ3 (b)). The build job ran it three times on macOS and Linux: in `cargo test --workspace --locked`, in `cargo test --workspace --all-features --locked`, and in the serial step. The serial step asserts the same memory, RSS-agreement and growth bounds as the workspace runs, plus CPU.

Now:

- `soak`, `soak_reports_child_death` and `soak_reports_start_death` carry `#[ignore]`, so `cargo test --workspace` skips them. The Windows `soak` stub (prints the R4.5 skip) is not ignored.
- `build.yml` runs them once per cargo job, serial, memory and CPU: `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --include-ignored --test-threads=1`.
- `nightly.yml` long soak adds `--include-ignored`, runs at 03:00 UTC as well as on manual dispatch, and uploads the soak report when it fails.

Unchanged: bounds, durations (40 s short, 1800 s long), warm-up, report format, the Windows skip, R4.1-R4.8.

Saved: about 85 s per macOS and Linux cargo job (two 41-49 s runs of the binary).
