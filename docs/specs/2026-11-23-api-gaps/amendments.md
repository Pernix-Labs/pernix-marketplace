# Shipped amendments to design.md: api-gaps (spec A)

**Spec ID:** 2026-11-23-api-gaps
**Design:** [design.md](./design.md)

Record-only. `design.md` is approved and frozen, so measured figures and shipped refinements are listed here. Three deviations below depart from requirement text (R3.8, R9.1, R13.2) and need a human re-gate.

## Budgets measured (task 15)

Host: Apple M1 Pro, macOS, release build. Times from `cargo test -p pernix-daemon --release --test perf -- --nocapture`, allocations from `--test alloc` on the same host. Debug ceilings are 10x. 300-item fixture, the first item with 200 extra events.

| Operation | Allocations measured (bound) | Time measured (release ceiling) |
|---|---|---|
| Board read, 300 items, Human viewer, with moves | 2 allocs, 0 reallocs (≤ 2) | 0.35 ms (≤ 4 ms); body 318,343 B (≤ 400 KB) |
| Board read, 300 items, agent viewer | not counted (design lists heaps, no bound) | `board_begin` 0.15 ms, max `board_load` slice 4.1 ms (each ≤ 5 ms); 8 slices, 32 ms total (≤ 400 ms) |
| Search, 300 items | 2 allocs, 7 `ids` growth reallocs (≤ 3) | 0.067 ms (≤ 1 ms) |
| Item read with locks + prUrl (warm, 211 events, PR #7) | 870 = today 868 + 2 (≤ today + 2) | 0.38 ms (≤ 5 ms) |
| Item read, tampered item (10 paths) | not counted | 23 ms (≤ 40 ms) |
| Show changes, 10 changed paths (item.md + 9 files of 40 KiB) | not counted | 38 ms (≤ 100 ms); body 385,559 B (≤ 512 KiB) |
| Restore, 10 paths | not counted | 43 ms (≤ 500 ms) |
| Warm pass, 300 items (`Core::open` incl. repo open and scan) | not counted | 207 ms (≤ 300 ms) |
| Unchanged Orca tick (x100) | 0 allocs, 0 reallocs (0) | unchanged |

"Today" for the item read row is the store load (864) + history order `Vec` + `Vec<HistoryView>` + 1 per non-empty view collection the PR item carries (assignments, actors). The two new allocations are the `locks` `Vec` and the `prUrl` `String`.

## Shipped amendments

- **AA1 `Repo::ensure_machine` (task 5).** The default machine name is written by `Repo::ensure_machine(seed: [u8; 2])` when `pernix.machine` is unset, called by the engine in `open_slot` with 2 bytes from `cfg.entropy`. Same behaviour as DS11 `RepoOpts.machine_seed`, without touching every `RepoOpts` literal.
- **AA2 R9 header test path (task 13).** The attachment header test lives in `crates/pernix-daemon/tests/attachment_headers.rs` (the in-process `support::Daemon` serves `router()` over loopback; `router()` is not public in `pernix-api`). Replaces the design's `pernix-api/tests` path.
- **AA3 Budget rows placement (task 15).** Search, item read with locks + prUrl, tampered read, show changes and restore are asserted in `crates/pernix-daemon/tests/perf.rs` and `alloc.rs` through `Core`, not over HTTP. The tampered fixture is a local hand-edit commit in the data worktree, not a foreign clone.

## Deviations (record-only)

- **R3 record-ci System-only.** `record-ci` stays `System`-only, so `checks` and `runUrl` are stored and served but no HTTP or CLI caller can record them, and the `pr ci --check`/`--run-url` flags (R3.8) were not added (foreman ruling O1: who records CI is an open product decision).
- **Op::PrCi boxing.** `Op::PrCi` holds `Box<Vec<Check>>` and `Box<String>` to keep `Event` at 128 bytes or less; the JSON and TS shapes are unchanged.
- **R9 SVG.** The existing API refuses SVG uploads with 422, so the R9 test serves SVG bytes staged as `text/xml` (attachment).
- **R13.2 / DS16 create deps.** On create a dep on a terminal target is accepted and a duplicate dep replaces the first, same as `add-dependency`.
- **DS3 search fold.** The fold is per-char `char::to_lowercase` on the needle, description and title.
- **Store F2 dropped.** The quarantine reason (F2) was dropped because restore refuses unclean item dirs.
- **Restore re-check.** Restore re-checks every sealed item of the repo, not only the restored one (shortcut).
- **DS6 seal path included (review 1).** `seal::paths` includes the `seal` file, so a tampered or deleted seal is listed and restored; show changes gives it no text. Sealed-tree paths with an empty, `.` or `..` component are refused (R4.8).
- **DS9 not-tampered (review 1, review 2).** Restore and show changes answer `not-tampered` only when the seal check is `Match` (sealed and matching, or never sealed); a deleted seal with a sealing commit is restored, and a terminal item with no seal and no sealing commit is `seal-source-missing`. The unclean check also refuses ignored files in the item dir.
- **DS6 seal source (review 2).** The source is the newest store commit (`Pernix-Store: 1`) that added `seal`, not the newest add: a seal deleted and re-added by hand (a revert) still restores from the store commit.
- **DS9 failed restore (review 2).** A restore write that fails puts the item dir back to its committed state and drops the intent. At open, a killed restore is finished only when every edit in the item dir is its own; a path added or edited after the kill is reported `unclean` and the intent dropped without writing.
- **Refusal texts (review 2).** `not-tampered`: "this item is not tampered (never sealed, or it matches its seal); nothing to restore". `unclean` ends "Commit or discard the local edit, or delete it if git ignores it, then restore." A sealed-tree path with an empty, `.` or `..` component is `corrupt` (500), not `git` (503 retry).
- **Seal after merge.** After a merge an item's seal reads `unchecked` until restart (existing store behaviour).
