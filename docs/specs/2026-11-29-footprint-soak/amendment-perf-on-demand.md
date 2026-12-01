# Amendment: perf and soak workflow on demand

Human ruling 2026-12-01 (via the coordinator, after `docs/research/2026-12-01-nightly-perf.md`), quoted:

> "the tests either pass or they do not for each new build. why do we need to rerun the same job every night on the same build?"

> "I don't mind running the GH workflow before a release or a merge in order to measure Linux and Windows. But it doesn't need to run every night for sure"

Superseded:

- **R4.8, C10, D6, Q7, `amendment-soak-once.md`, closeout FU4.** `.github/workflows/nightly.yml` is now `.github/workflows/perf.yml`, named "Perf and soak (manual)". It runs on `workflow_dispatch` only and has no schedule; FU4 (turn the schedule on) is withdrawn. One job per OS runs the perf steps, the web perf step and, on macOS and Linux, the long soak (Windows skips it, R4.5). The soak report still prints to the job log and is uploaded when the job fails.
- **Bounds on hosted runners.** The workflow alone sets `PERNIX_PERF_REPORT`. With it, the soak's RSS, RSS growth, steady CPU mean and last CPU window bounds are report-only: each prints measured value, bound and ratio in the job summary table, and a miss is marked MISS without failing the job. Run-validity checks still fail: judged window, own vs outside RSS agreement, breach checks, load errors.
- **Where the bounds are enforced.** `cargo xtask perf` on the development Mac runs the same long soak command with the bounds enforced, before each tag (`docs/test-cases/product/MT-REL-1-first-tag.md` step 3).

Unchanged: bounds, durations (40 s short, 1800 s long), warm-up, report format, the short soak serial step in `build.yml`, R4.1-R4.7.
