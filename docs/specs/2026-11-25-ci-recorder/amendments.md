# Amendments to requirements.md: ci-recorder

**Spec ID:** 2026-11-25-ci-recorder
**Requirements:** [requirements.md](./requirements.md)

Record-only. Amends approved requirements.md under foreman ruling msg_657ea138764a (2026-11-25); no criterion text changed.

## Amendments

- **A1** (foreman ruling msg_657ea138764a, 2026-11-25): R3.1/R3.3 and D8 'on change' narrowed: record-ci is issued only when the aggregate ci changes, a check newly reaches fail, or all checks become terminal; intermediate per-job progress while ci stays running is not recorded (about 3-4 records per CI run per item).
- **A2** (same ruling): D7 auth failure from a stalled token read backs off 30 min doubling to 6 h, reset only by a successful token read (RK1 residual accepted, O1).
