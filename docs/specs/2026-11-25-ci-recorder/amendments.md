# Amendments to requirements.md: ci-recorder

**Spec ID:** 2026-11-25-ci-recorder
**Requirements:** [requirements.md](./requirements.md)

Record-only. Amends approved requirements.md under foreman ruling msg_657ea138764a (2026-11-25); no criterion text changed.

## Amendments

- **A1** (foreman ruling msg_657ea138764a, 2026-11-25): R3.1/R3.3 and D8 'on change' narrowed: record-ci is issued only when the aggregate ci changes, a check newly reaches fail, or all checks become terminal; intermediate per-job progress while ci stays running is not recorded (about 3-4 records per CI run per item).
- **A2** (same ruling): D7 auth failure from a stalled token read backs off 30 min doubling to 6 h, reset only by a successful token read (RK1 residual accepted, O1).
- **A3** (human ruling, Q1/Q2 thread, relayed by foreman msg_496f5c00b3c6, 2026-11-25; verbatim: "Q1 O1 / Q2 O1 / Pernix cannot merge through the board until billing is fixed. I accept this."): Q1 resolved as option (b): a PR head with no checks at all records `pending` until 10 minutes have passed with no check appearing, then `green`; the 10 minutes are measured from when the recorder first saw that PR head with zero checks (recorder state, engine clock); if a check appears later, `ci` follows that check (running/pending, then its result). Q2 resolved as option (a): every check on the head counts; one failing check means red; no branch-protection read. Billing case (every job refused) stays red by design; the human accepts that no item merges through the board until billing is fixed. Implemented by task 10 in `map::aggregate` (`counts`, `zero_checks`) plus the zero-checks first-seen time in `rec.rs`.
- **A4** (2026-12-17, PR #162, review round 2 open point R4): a killed token read is state `gh-stalled`, retried after 1 min and doubling per stall to 6 h. This replaces the 30 min to 6 h wait of A2 and D7 for stalls only; a first sign-in failure keeps its ladder. The `gh auth login` advice (`ci-auth`) needs three sign-in failures without a good read, and three stalls in a row raise `ci-stalled`, which gives no sign-in advice. Implemented in `pernix-engine/src/ci/rec.rs` (`STALL_BASE`, `STALL_PERSIST`).
- **A5** (2026-12-26, it_80e0f27af1, PR #281; human ruling on thread th_b6ba581240, verbatim: "Yes start it"): A3 now holds only for a repo without CI. A PR head with zero checks turns `green` after the 10 minutes only when the repo is known to have no CI (no check recorded or seen on any of its PRs, and no workflow file for pull requests). A repo with CI stays `pending`. A repo not known yet, also when GitHub cannot be asked, stays `pending`. A PR that conflicts with its base stays `pending`. Merge, approval and merge permission accept a green without checks only in a repo known to have no CI.
