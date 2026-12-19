# Defect

Task 1 red test, commit 18908b3e (no file under `crates/` differs between 833d7ff3 and c727a139; the red test is on 18908b3e):

Command: `cargo test -p pernix-daemon --test actors changed_agent_goes_on -- --ignored --nocapture`

Read (`GET /api/board`, unchanged claim of handle a1 after the row moved to d4):

```
read 403 {"kind":"not-verified","detail":{"not-verified":{"reason":"no-row","dataAgeMs":0}},"message":"actor not verified"}
```

Write (`open-thread`, same claim):

```
write 403 {"kind":"not-verified","detail":{"not-verified":{"reason":"no-row","dataAgeMs":0}},"message":"actor not verified"}
```

Failing assert: `assert_eq!(board.status, 200, "read after the change")` at `crates/pernix-daemon/tests/actors.rs:944`, left 403, right 200.

## TC1 on unfixed code

Commands, under `caffeinate -i -s timeout 1800 bash <scratch>/tc1.sh`. The script sets `OLD` to the checkout of `$BASE`, then runs:

```
case_dir $OLD
bash -c '. $K/lib; up; item a1; agent a1 a1 /bin/bash $K/go.sh d4 d5 d6; down'
```

`$BASE` = `27d375d81dd751e8eb53ad0c18fcf619a729958a` (`git merge-base HEAD origin/main`).

Output:

```
<scratch>/c.QUOu
One: assignment started by term_00000000-0000-4000-8000-0000000000a1
One: assignee term_00000000-0000-4000-8000-0000000000a1
One: Planned -> InProgress
One: TestCases uploaded  at_38032cb11f
One: TestCases submitted
One: TestCases approved
One: branch feat/x
One: pushed 0101010
One: InProgress -> CodeReview
One: review round 1 opened
--- handle a1 -> d4
[read] exit 13
not-verified: actor not verified
  reason: no-row
  data age 0s
[write] exit 13
not-verified: actor not verified
  reason: no-row
  data age 0s
[self-review-old] exit 13
One: review round 1 pass
[self-review-new] exit 0
not-verified: actor not verified
  reason: no-row
  data age 0s
[self-qa] exit 13
One: thread opened: theirs
pernix: not verified: actor not verified
not-verified: actor not verified
  reason: no-row
  data age 0s
[drain1] exit 13
pernix: not verified: actor not verified
not-verified: actor not verified
  reason: no-row
  data age 0s
[drain2] exit 13
--- handle -> d5
[read2] exit 13
--- pernixd restart
[read3] exit 13
--- handle -> d6 while pernixd is down
not-verified: actor not verified
  reason: no-row
  data age 0s
[write4] exit 13
rule: round 1 already has a report
done before the failure: staged sha256:b9e68e1bea3e5b19ca6b2f98b73a54b73daafaa250484902e09982e07a12e733; rerun with --key <key>
[other-review] exit 10
['a1', 'b2', 'c3', 'd4'] {'at': 1797643040058, 'reason': 'dropped', 'cause': None}
--- item linked to c3
One: assignment started by term_00000000-0000-4000-8000-0000000000c3
One: assignee term_00000000-0000-4000-8000-0000000000c3
not-verified: actor not verified
  reason: no-row
  data age 0s
[push] exit 13
tc1 script exit 0
```

Compared with `Expected` of TC1: every exit code matches (`read`, `write`, `self-review-old`, `self-qa`, `drain1`, `drain2`, `read2`, `read3`, `write4`, `push` exit 13; `self-review-new` exit 0 with `One: review round 1 pass`; `other-review` exit 10).

Difference: `reason: no-row` is printed for `write`, `self-review-old`, `self-qa`, `drain1`, `drain2`, `write4` and `push`, but not for `read`, `read2` or `read3`. The kit's `show()` sends stdout to `/dev/null`, and the refusal text goes to stdout, so the reason of those three is not in the output. Their exit codes are 13. The kit is not changed.

# Cause

Checked against `38fd16da`:

- `crates/pernix-engine/src/verify.rs:124`: `let Some(row) = t.row(claim.handle.as_str()) else {`. The row lookup uses the claim's handle only.
- `crates/pernix-api/src/routes.rs:605` (`verified`) calls `verify_claim` at `routes.rs:607`, which does that same handle-only lookup.

# Fix

- The old handle stays the agent identity: a changed agent keeps its item, claims and reviews under its first handle.
- A new handle is accepted only after the agent process, its start time and its `incarnationId` match the recorded identity.
- Identities are kept in a local file, `identities.json`, in the data dir.
- Claim lookups read the current Orca rows, not only the claim's handle.
- A refused agent gets the refusal text of design.md, Error handling.
- The foreman manual, the coordinator resume and the pernix skill give the restart steps.
- Local file only: no shared data change, and an older pernixd ignores it.

# Size cap

- Foreman manual cap: 29400 bytes (`tests/unit/pernix-manuals.test.mjs:161`), from 28400 on main (`27d375d8`).
- Reason: the restart steps of this spec, plus the role agent and note lines of it_0c94d99892.
- Largest emitted file: `pernix/agy/agents/pernix-foreman.md`, 29399 bytes. The others: `pernix/agents/pernix-foreman.md` 29235 bytes, `pernix/opencode/agents/pernix-foreman.md` 29198 bytes.

# After the fix

Step 2, `cargo test -p pernix-daemon --test actors changed_agent_goes_on -- --nocapture`, on branch head `81c76ae773a7a4cc6d1c4737166c353b063c2444`:

```
     Running tests/actors.rs (<scratch>/target/debug/build/pernix-daemon/655c2e33b0cde623/out/actors-655c2e33b0cde623)

running 1 test
pernixd: terminal term_00000000-0000-4000-8000-0000000000a1 now has handle term_00000000-0000-4000-8000-0000000000d4
pernixd: terminal term_00000000-0000-4000-8000-0000000000a1 now has handle term_00000000-0000-4000-8000-0000000000d5
test seat::changed_agent_goes_on ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 22 filtered out; finished in 1.45s
```

The test prints no read or write reply. Its first `read` and `write` replies are in the TC2 output below.

## TC2 changed worker goes on

Commands, under `caffeinate -i -s timeout 1800 bash <scratch>/tc2.sh`. The script sets `NEW` to a build of branch head `81c76ae773a7a4cc6d1c4737166c353b063c2444`, then runs:

```
case_dir $NEW
bash -c '. $K/lib; up; item a1; agent a1 a1 /bin/bash $K/go.sh d4 d5 d6; down'
grep 'now has handle' $Q/pernixd.log
grep -c '"at"' $Q/data/identities.json
```

Output:

```
<scratch>/c.C2ub
One: assignment started by term_00000000-0000-4000-8000-0000000000a1
One: assignee term_00000000-0000-4000-8000-0000000000a1
One: Planned -> InProgress
One: TestCases uploaded  at_dd41ba4074
One: TestCases submitted
One: TestCases approved
One: branch feat/x
One: pushed 0101010
One: InProgress -> CodeReview
One: review round 1 opened
--- handle a1 -> d4
[read] exit 0
One: thread opened: mine
[write] exit 0
rule: actor is not independent: same agent as the Implementer
done before the failure: staged sha256:b9e68e1bea3e5b19ca6b2f98b73a54b73daafaa250484902e09982e07a12e733; rerun with --key <key>
[self-review-old] exit 10
rule: actor is not independent: same agent as the Implementer
done before the failure: staged sha256:b9e68e1bea3e5b19ca6b2f98b73a54b73daafaa250484902e09982e07a12e733; rerun with --key <key>
[self-review-new] exit 10
rule: actor is not independent: same agent as the Implementer
done before the failure: staged sha256:b9e68e1bea3e5b19ca6b2f98b73a54b73daafaa250484902e09982e07a12e733; rerun with --key <key>
[self-qa] exit 10
One: thread opened: theirs
it_095d32ec23 thread-open GU00brQtxiu8MdC11PFaig/0 by=term_00000000-0000-4000-8000-0000000000c3 th=th_b56358bea0 One: thread opened: theirs
pernix: caught up
[drain1] exit 0
pernix: caught up
[drain2] exit 0
--- handle -> d5
[read2] exit 0
--- pernixd restart
[read3] exit 0
--- handle -> d6 while pernixd is down
One: thread opened: again
[write4] exit 0
One: review round 1 pass
[other-review] exit 0
['a1', 'b2', 'c3'] None
--- item linked to c3
One: assignment ended: superseded
One: assignment started by term_00000000-0000-4000-8000-0000000000c3
One: assignee term_00000000-0000-4000-8000-0000000000c3
rule: role AG may not perform RecordPush
[push] exit 10
pernixd: terminal term_00000000-0000-4000-8000-0000000000a1 now has handle term_00000000-0000-4000-8000-0000000000d4
pernixd: terminal term_00000000-0000-4000-8000-0000000000a1 now has handle term_00000000-0000-4000-8000-0000000000d5
pernixd: terminal term_00000000-0000-4000-8000-0000000000a1 now has handle term_00000000-0000-4000-8000-0000000000d6
1
tc2 script exit 0
```

Compared with `Expected` of TC2: matches. `read`, `write`, `read2`, `read3`, `write4`, `other-review` exit 0. `self-review-old`, `self-review-new`, `self-qa` exit 10 with `actor is not independent: same agent as the Implementer`. `drain1` exit 0 with one `thread-open` line ending `One: thread opened: theirs`, no line for `mine`, no `worker terminal gone`, then `pernix: caught up`. `drain2` exit 0 with only `pernix: caught up`. Actors `['a1', 'b2', 'c3'] None`. `push` exit 10 with `role AG may not perform RecordPush`. Three `now has handle` lines for d4, d5, d6. `identities.json` holds one `"at"` entry.

## Red test

`changed_agent_goes_on` in `crates/pernix-daemon/tests/actors.rs` (module `seat`).

- Red at task 1, commit `18908b3e`: `#[ignore = "red until task 5 of 2026-12-18-orca-restart-identity"]`, failing assert at `actors.rs:944`, 403 against 200.
- Green now, branch head `81c76ae773a7a4cc6d1c4737166c353b063c2444`: no `ignore` attribute, passes (step 2 output above).

# Unverified

- H1 Restart replaces a handle: human only, R9.3. Not run.
- H2 Agent follows its manual: human only, R9.3. Not run.
- H3 Doorbell after restart: human only, R9.3. Not run.
- H4 New agent in old shell: human only, R9.3. Not run.
- H5 Sleep and window reload: human only, R9.3. Not run.
- `opencode` and `agy` process lookup on a real agent: not run.
- Linux process reads: CI tests own process only. Not run here.
- Linux tests: not compiled or run here. CI runs them.
- Windows: clippy only (see Gates). CI runs the tests.
- Real-Orca use of `assigneePaneKey` after a release: not run.

# Release notes

- On Windows Pernix cannot prove that an agent is the same after Orca gave its terminal a new handle, so it refuses every such agent. Start a new session in a new terminal.
- An Orca restart can make pernix worker sweep close the terminal of a finished doc author whose handle was replaced. The doc itself is safe. Known limit, found by reading the code, not tested.

# Gates

Branch head `81c76ae773a7a4cc6d1c4737166c353b063c2444`, worktree clean at start and end. Power: AC, 80 %. Target dir is a scratch dir per run (`CARGO_TARGET_DIR=<scratch>/target`), `ORCA_*` and `CLAUDE_CONFIG_DIR` unset by name.

1. `cargo clean -p` for pernix-api, pernix-cli, pernix-daemon, pernix-engine, pernix-model, pernix-orca, pernix-rules, pernix-store, pernix-svc, xtask: exit 0 each.
2. `cargo build -p pernix-orca --features fake --bin fake-orca`: exit 0.
3. `cargo build -p pernix-store --features fake --bins`: exit 0.
4. `cargo build -p pernix-cli --bin pernix`: exit 0.
5. `cargo fmt --all`: exit 0, no diff.
6. `cargo fmt --all --check`: exit 0.
7. `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 0.
8. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`: exit 0.
9. `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`: exit 0.
10. `cargo clippy -p pernix-orca --lib --locked -- -D warnings`: exit 0.
11. `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`: exit 0.
12. `cargo clippy --workspace --all-targets --all-features --locked --keep-going --target x86_64-pc-windows-msvc -- -D warnings`: exit 0.
13. `cargo build --locked -p pernix-store --features fake --bin fake-upload-pack`: exit 0.
14. `cargo test --workspace --all-features --no-fail-fast`: exit 0. 2645 passed, 0 failed, 17 ignored.
15. `cargo test -p pernix-model -p pernix-orca --locked`: exit 0. 328 passed, 0 failed.
16. `timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs`: exit 0. 470 passed, 0 failed.
17. `timeout 120 node scripts/build.mjs --check`: exit 0.
18. Step 2 test (`changed_agent_goes_on`): ok, see After the fix.
19. TC1 and TC2: see Defect and After the fix. TC1 differs from Expected on the reason text of three labels (see Defect). TC2 matches.
