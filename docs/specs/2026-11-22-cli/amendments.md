# Amendments to design.md: cli

**Spec ID:** 2026-11-22-cli
**Design:** [design.md](./design.md)

Record-only. design.md stays as it is.

## Amendments

- **A1** (foreman ruling msg_8793e9192889, 2026-12-19, item it_f18cf41106): the three places that name clap parse with `qa run` and 8 `--case` at 1500 allocations (design.md lines 288, 306 and 373) now read 1700 allocations in a release build. Reason: measured 1657 before the item and 1672 with it, because clap builds the whole tree per parse and later items added flags. Debug budget 1800 (measured 1706). The 300 µs limit is unchanged.
