# Defect

Reproduced on unfixed code: no file under `crates/` differs between 833d7ff3 and c727a139 (task 7 changed docs and node sources only). The commit that adds this file and the red test sits on c727a139.

Command: `cargo test -p pernix-daemon --test actors changed_agent_goes_on -- --ignored --nocapture`

Read (`GET /api/board`, unchanged claim of handle a1 after the row moved to d4):

```
read 403 {"kind":"not-verified","detail":{"not-verified":{"reason":"no-row","dataAgeMs":0}},"message":"actor not verified"}
```

Write (`open-thread`, same claim):

```
write 403 {"kind":"not-verified","detail":{"not-verified":{"reason":"no-row","dataAgeMs":0}},"message":"actor not verified"}
```

Failing assert: `assert_eq!(board.status, 200, "read after the change")` at `crates/pernix-daemon/tests/actors.rs:932`, left 403, right 200.

# Cause

- `crates/pernix-engine/src/verify.rs:124` looks up the claim by handle only (`t.row(claim.handle)`).
- `crates/pernix-api/src/routes.rs:605` (`verified`, which calls `verify_claim` at line 607) repeats the same lookup.

# Fix

pending task 8

# After the fix

pending task 8

# Red test

`changed_agent_goes_on` in `crates/pernix-daemon/tests/actors.rs` (module `seat`). Marked `#[ignore = "red until task 5 of 2026-12-18-orca-restart-identity"]`.

# Unverified

pending task 8

# Release notes

pending task 8

# Gates

pending task 8
