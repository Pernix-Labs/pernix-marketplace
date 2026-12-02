# Evidence: First fetch off the core lock (task 5)

Local evidence on macOS for G5, R6.7 and R6.9. The PR-head Build pipeline on macOS, Linux and Windows is coordinator closeout and is not recorded here.

## Environment

- macOS 27.2.1, arm64. rustc 1.100.0, cargo 1.100.0, git 2.54.0 (Apple Git-157).
- `pmset -g batt` before every job: `67%; AC attached; not charging`.
- `CARGO_TARGET_DIR=<scratch>/target` (a fresh mktemp dir), `CLAUDE_CONFIG_DIR` and every `ORCA_*` variable unset by explicit `unset` lines. Every command ran under `caffeinate -i -s timeout <seconds>`.

## Gates on the spec branch

HEAD `e7897fe00f1cbe7faa0a523117748695ac609085` for every row.

| # | Command | Timeout | Exit | Duration | Result |
|---|---------|---------|------|----------|--------|
| 1 | `cargo clean -p pernix-store -p pernix-engine -p pernix-api -p pernix-daemon -p pernix-orca` | 300 s | 0 | 0 s | clean |
| 2 | `cargo fmt --all --check` | 300 s | 0 | 2 s | no diff |
| 3 | `cargo build -p pernix-orca --features fake --bin fake-orca` | 1200 s | 0 | 2 s | built |
| 4 | `cargo build -p pernix-store --features fake --bins` | 1200 s | 0 | 11 s | fake-gh, fake-upload-pack, fake-credential-helper built |
| 5 | `cargo build -p pernix-cli --bin pernix` | 1200 s | 0 | 14 s | built |
| 6 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 1800 s | 0 | 16 s | no warnings |
| 7 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 1800 s | 0 | 19 s | no warnings |
| 8 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 900 s | 0 | 3 s | no warnings |
| 9 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 900 s | 0 | 1 s | no warnings |
| 10 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` (compile only) | 900 s | 0 | 2 s | no warnings |
| 11 | `cargo test -p pernix-store --locked` | 1200 s | 0 | 95 s | 273 passed, 0 failed, 2 ignored (23 test binaries) |
| 12 | `cargo test -p pernix-engine --locked` | 1200 s | 0 | 59 s | 382 passed, 0 failed, 0 ignored (19 test binaries) |
| 13 | `cargo test -p pernix-daemon --locked` (full suite, includes `tests/sync.rs`, R6.9) | 2400 s | 0 | 296 s | 232 passed, 0 failed, 5 ignored (48 test binaries) |

Rows 6-10 are the clippy lines of `.github/workflows/build.yml` `cargo` job, lines 41-45.

## New tests by name

HEAD `e7897fe0`, same environment.

| Command | Exit | Duration | Tests |
|---------|------|----------|-------|
| `cargo test -p pernix-daemon --locked --test first_fetch` | 0 | 3 s | 5 passed: `held_remote_smoke` (T0), `bind_and_add_hang_daemon_answers` (T1), `startup_fetch_hang_daemon_ready` (T2), `failed_first_fetch_is_fetch_failing` (T3), `removed_while_pending_drops_fold` (T4) |
| `cargo test -p pernix-store --locked --lib -- repo::tests::begin_ repo::tests::finish_` | 0 | 1 s | 5 passed (task 1): `begin_with_local_branch_opens_with_open_spawns`, `begin_needing_fetch_fetches_nothing_and_binds`, `begin_refuses_as_open`, `finish_adopts_remote_branch`, `finish_after_failed_fetch_creates` |
| `cargo test -p pernix-engine --locked --test core -- first_fetch pending_slot failed_first_fetch` | 0 | 1 s | 4 passed (task 3): `pending_slot_queues_once_and_refuses_writes`, `failed_first_fetch_opens_fetch_failing`, `failed_first_fetch_and_finish_reports_both`, `first_fetch_folds_once_across_remove_and_readd` |

## Red on `2068e40f` (G5, R6.7)

Setup in a mktemp scratch dir: `git clone --no-hardlinks <this repo> red`, `git checkout 2068e40f` (HEAD `2068e40f3204fde9cdfecddebe3f98f7e8c825c0`). Copied in the test side only: `crates/pernix-store/src/bin/fake-upload-pack.rs`, the `fake-upload-pack` `[[bin]]` entry of `crates/pernix-store/Cargo.toml`, `crates/pernix-daemon/tests/support/held.rs`, the `pub mod held;` line of `crates/pernix-daemon/tests/support/mod.rs`, and `crates/pernix-daemon/tests/first_fetch.rs`. Separate `CARGO_TARGET_DIR=<scratch>/target-red`. `fake-orca`, the `pernix-store` fake bins and `pernix` were built there first (all exit 0).

The overlay did not compile as copied. Two product APIs are missing at `2068e40f`, both called in the `seeded_remote` fixture: `Core::first_jobs` (`first_fetch.rs:121`) and `Core::fold_first` (`first_fetch.rs:122`). With coordinator approval (msg_5006e2a690f9), the scratch copy only dropped the seed loop. At `2068e40f`, `Core::open` already runs the first fetch inline, so the seed `Core` reaches the same state. Exact diff applied to the scratch copy:

```diff
--- crates/pernix-daemon/tests/first_fetch.rs
+++ crates/pernix-daemon/tests/first_fetch.rs
@@ -118,9 +118,6 @@
     };
     let mut core = Core::open(cfg, &[root], 7);
     let now = clock.now();
-    for (job, key) in core.first_jobs() {
-        core.fold_first(&key, job.run(), now);
-    }
     let html: Arc<str> = Arc::from("<p>x</p>");
     let mut render = move |_: &str, _| Arc::clone(&html);
     let c = CreateItem {
```

No product code was ported, and nothing from the scratch clone was committed. Each run was `cargo test --locked -p pernix-daemon --test first_fetch -- --exact <name>` under `timeout 900`. `PROC_WAIT` is 30 s.

| Test | Exit | Duration | Result |
|------|------|----------|--------|
| T0 `held_remote_smoke` | 0 | 3 s | passed (1 passed, 0 failed) |
| T1 `bind_and_add_hang_daemon_answers` | 101 | 32 s | FAILED at the `PROC_WAIT` ceiling on the bind request |
| T2 `startup_fetch_hang_daemon_ready` | 101 | 31 s | FAILED at the `PROC_WAIT` ceiling on ready |

T1 failure lines:

```text
thread 'bind_and_add_hang_daemon_answers' panicked at crates/pernix-daemon/tests/first_fetch.rs:76:10:
no answer within PROC_WAIT: Elapsed(())
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 32.09s
```

A rerun with `RUST_BACKTRACE=1` (exit 101, 32 s) places the panic in `within(...)` called at scratch `first_fetch.rs:283`, the `.await` of `POST /api/repos/login {repo: r2}`. So the fixture had passed: both `seeded_remote` calls, both `held_clone` calls, daemon start and the earlier `create` of `c1` all succeeded. The bind blocked on the first fetch under the core lock.

T2 failure lines:

```text
thread 'startup_fetch_hang_daemon_ready' panicked at crates/pernix-daemon/tests/first_fetch.rs:376:10:
start waited on the first fetch: Timeout
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 30.77s
```

Line 376 is `rx.recv_timeout(PROC_WAIT).expect("start waited on the first fetch")`. `seeded_remote` and `held_clone` had passed, and `pernix_api::start` did not return because `Core::open` was blocked on the held fetch.

R6.7: both failures ended at their ceiling, not by a hang or the outer `timeout`. The test process exited in about 32 s, and the drop guards released the held fakes. No `fake-upload-pack` or `fake-orca` process was left afterwards (`pgrep` empty).

## Not run

- Optional Linux check in a `p91-*` ubuntu:24.04 container: not run. No container was created.
