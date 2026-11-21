---
status: approved
createdAt: 2026-11-17T16:28:28Z
updatedAt: 2026-11-17T20:02:14Z
approvedAt: 2026-11-17T16:32:43Z
completedAt: 2026-11-17T20:02:14Z
---

# Tasks: Orca reader

**Spec ID:** 2026-11-17-orca-reader
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar — parsed by scripts/dag/*.sh in the orca-spec-workflow skill. One task:

  - [ ] <coord> <title>          coord = 1, 2.1, 4.1.2 … unique, dotted numeric
                                 (indented here so the parser never reads this example as a task)
  - Deps: 1, 2.1                 optional; coords this task waits on; absent = root
  - Files: src/a.ts, src/b.ts    declared write-set; tasks sharing a file MUST be dep-ordered
  - Agent: any                   optional, default any = claude:opus:medium; any | claude[:model[:effort]] | codex[:model[:effort]] | cursor[:model] | opencode
                                 opencode uses its configured model; per-task OpenCode models are not supported by worker-start.
                                 Valid combos: scripts/dag/agent-matrix.sh list
  - Verify: standard             optional; standard | none | <custom instruction line>. default standard
  - Isolation: worktree          optional; task runs in fresh child worktree, merged back on done
  - <body: purpose, leverage, acceptance criteria — self-contained; worker sees ONLY this + docs refs>

Checkboxes = plan notation, never ticked. Doc FROZEN once approved; runtime state lives in
orca (task-list) and docs/specs/<id>/journal.md.
-->

Shape: 1 → (2 ∥ 3) → (4 ∥ 5) → (6 ∥ 7) → (8 ∥ 9) → 10 → 11 → 12 → 13 → 14. Max 2 parallel. Parallel tasks run isolated (own worktree, base = spec branch) because they compile the same crate at the same time. Task 1 owns every shared file: root `Cargo.toml`, `Cargo.lock`, `crates/pernix-orca/Cargo.toml`, `src/lib.rs` (until task 10), `src/error.rs`, `src/method.rs`, `src/snapshot.rs`, `tests/support/mod.rs`, and a compiling stub with the final signature of every other module (`todo!()` bodies). Later tasks replace their own stubs only. No later task adds a dependency or touches `Cargo.toml`/`Cargo.lock`. Task 11 is the only task that contacts the live Orca runtime or runs the real `orca`.

Paths below are relative to the repo root; `src/` and `tests/` mean `crates/pernix-orca/src/` and `crates/pernix-orca/tests/`. Fixtures live at repo root `tests/fixtures/orca/` (tests reach them via `concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/orca")`).

Gate (every task runs it; every command must exit 0):

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings
cargo clippy -p pernix-orca --all-targets --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings   # if the target is installed (task 1)
S=$(mktemp -d); env -i PATH="$HOME/.cargo/bin:/usr/bin:/bin" HOME="$S" USERPROFILE="$S" RUSTUP_HOME="$HOME/.rustup" CARGO_HOME="$HOME/.cargo" cargo test --workspace --locked
cargo deny --locked check advisories licenses bans
cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans
cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans
```

`env -i` scrubs the whole environment, including `CLAUDE_CONFIG_DIR` and `ORCA_*`, and gives tests a fresh scratch `HOME`, so no default discovery path can reach the live runtime. Tests always pass an explicit `Config` (temp user-data dir, fake CLI path).

- [ ] 1 Pins, crate manifest, shared types, stubs, test support
  - Files: Cargo.toml, Cargo.lock, crates/pernix-orca/Cargo.toml, crates/pernix-orca/src/lib.rs, crates/pernix-orca/src/error.rs, crates/pernix-orca/src/method.rs, crates/pernix-orca/src/snapshot.rs, crates/pernix-orca/src/json.rs, crates/pernix-orca/src/schema.rs, crates/pernix-orca/src/discovery.rs, crates/pernix-orca/src/transport/mod.rs, crates/pernix-orca/src/transport/unix.rs, crates/pernix-orca/src/transport/pipe.rs, crates/pernix-orca/src/client.rs, crates/pernix-orca/src/cli.rs, crates/pernix-orca/src/route.rs, crates/pernix-orca/src/schedule.rs, crates/pernix-orca/src/reader.rs, crates/pernix-orca/src/fake/mod.rs, crates/pernix-orca/src/fake/script.rs, crates/pernix-orca/src/fake/server.rs, crates/pernix-orca/src/fake/pipe_server.rs, crates/pernix-orca/src/bin/fake-orca.rs, crates/pernix-orca/src/bin/record-orca-fixtures/main.rs, crates/pernix-orca/src/bin/record-orca-fixtures/sanitize.rs, crates/pernix-orca/tests/support/mod.rs, crates/pernix-orca/tests/smoke.rs
  - Agent: any
  - Verify: standard
  - Purpose: land the one new crate dependency, the manifest with features and bins, the fixed vocabulary (errors, `Method` table, snapshot types) and compiling stubs, so tasks 2-13 own disjoint files.
  - Refs: design.md "Dependencies (K18, R9.6)", DD6, DD9, "Public API (`lib.rs`)", "Modules", "Data Models" (all subsections), "State (`route.rs`)" (types only), "Error Handling" (`ReadError`, `ErrorKind`), "CLI fallback cost (R5.10)" (`Snapshot::ages`, `Degraded.cli` with floor), "Fake runtime and fake CLI" (self dev-dep, `required-features`), "Amendments to merged specs (record)"; requirements R2.7, R3.1, R3.2, R3.4, R3.5, R7.1-R7.4, R8.1, R8.5, R9.6. P1 `docs/specs/2026-11-17-platform-skeleton/` (pin rule R2.3, lint table, crate layers D2, D4). Existing: `crates/pernix-orca/Cargo.toml`, `src/lib.rs` (P1 stubs); counting allocator pattern `crates/pernix-rules/tests/alloc.rs`; store `tests/support` pattern in `crates/pernix-store/tests/support/`.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Pin `windows-sys`: newest 0.61.x published ≥ 14 days ago whose `rust-version` ≤ 1.100 (design names `=0.61.2`; check with `curl -s -A pernix-build https://crates.io/api/v1/crates/windows-sys/<ver>`). Root `[workspace.dependencies]`: `windows-sys = { version = "=x.y.z", default-features = false, features = [...] }` with a one-line reason comment; features per design table plus `Win32_Security` (needed by the `CreateFileW`/`CreateNamedPipeW` signatures); any further feature the compile needs: add and name it in worker_done.
    2. `crates/pernix-orca/Cargo.toml`: `[features] fake = []`, `record = ["dep:serde_json", "dep:sha2"]`; optional `serde_json`, `sha2` (`workspace = true`); `[target.'cfg(windows)'.dependencies] windows-sys = { workspace = true }`; `[dev-dependencies]` `proptest`, `serde_json`, `sha2` (workspace) and `pernix-orca = { path = ".", features = ["fake"] }`; `[[bin]] name = "fake-orca"`, `required-features = ["fake"]`; `[[bin]] name = "record-orca-fixtures"`, `path = "src/bin/record-orca-fixtures/main.rs"`, `required-features = ["record"]`. No internal crate dependency (L0). `cargo build --workspace --all-targets` once without `--locked` so `Cargo.lock` gains only these trees. Never `cargo update`.
    3. `rustup target add x86_64-pc-windows-msvc` for the Gate's Windows clippy line; if it fails, report it and continue (CI covers Windows).
    4. Full code: `error.rs` (`ReadError`, `ErrorKind`, `ProtocolReason`, `JsonType` incl. `TooDeep`/`TooLong`/`TooMany`), `method.rs` (`Method` enum of the 9 table methods + CLI `status` probe row, `ALL`, socket name, `&'static [u8]` params, tier, timeout, CLI argv, `cli_full`, miss codes, CLI-mode floor 300/600/1800 s, `from_name` → `NotAllowed`; unit tests for R3.2 and R3.5 exactly as design "Unit Testing" bullet `method.rs`), `snapshot.rs` (every row type, `Section`, `Partial`, `Path`, `Sections` bitset, `Snapshot` with an empty constructor, `Snapshot::ages(now_ms)` returning a `Copy` array, unit tests), `route.rs` public types only (`OrcaState`, `Reason`; `Display`/`Debug` print no token), `Secret` in `discovery.rs` with redacted `Debug`.
    5. Stubs with final signatures (`todo!()` bodies, `#[allow(dead_code)]` where needed) for every other module in Files, per design "Modules", "Public API", "Tick flow". Raw-call APIs for the recorder behind `#[cfg(feature = "record")]`: `client::Client::call_raw(Method, params: &[u8]) -> Result<&[u8], ReadError>` and `cli::Cli::run_raw(Method, full: bool) -> Result<Vec<u8>, ReadError>`. `unsafe` only in `transport/pipe.rs`, `fake/pipe_server.rs` (file-level `#![allow(unsafe_code)]` + reason line) and later `tests/alloc.rs`.
    6. `tests/support/mod.rs`: scratch dir helper, fixture dir path, `fake_cli(dir, cfg_lines) -> PathBuf` that copies `env!("CARGO_BIN_EXE_fake-orca")` to `<dir>/bin/orca[.exe]` with `fake-orca.cfg` beside it. `tests/smoke.rs`: asserts the `fake-orca` bin path exists (proves `required-features` activates through the self dev-dep; if not, drop `required-features` from that bin, keep the bin std-only, and say so in worker_done).
    7. Run the Gate. One commit with all Files.
  - Acceptance: Gate passes. `cargo tree -p pernix-model -e normal` and `-p pernix-rules -e normal` unchanged. `cargo tree -p pernix-orca -e normal` shows no third-party crate on macOS. worker_done names the pinned `windows-sys` version and features.

- [ ] 2 Zero-allocation JSON scanner
  - Deps: 1
  - Files: crates/pernix-orca/src/json.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: the tick-path parser: pull scanner over `&[u8]`, spans, caps to `Shape`, malformed bytes to `Protocol`, `unescape`, never panics (DD2 foreman conditions).
  - Refs: design.md DD2 (all conditions a-d), DD3, "Error Handling", "Unit Testing" bullets `json.rs` (table, robustness, differential); requirements R2.3, R4.7, R9.1, R9.5. `error.rs` types exist (task 1).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Implement per the task-1 stub signatures: one `str::from_utf8` check per line, `u64` bitset depth stack (depth > 64 → `Shape` `TooDeep`), number tokens ≤ 32 bytes (else `Shape` `TooLong`), byte-span tokens with strings kept escaped, `skip_value`, object/array iteration helpers, `unescape(span) -> Result<Box<str>, _>` (all escapes, surrogate pairs, lone surrogate → `Protocol`), `parse_i64`. No `unsafe`, no `unwrap`/indexing panics on input-derived values, checked position arithmetic.
    2. In-file tests: token table; proptest robustness (random byte vectors 0-64 KiB and mutations of inline Orca-shaped sample documents: flip, insert, delete, truncate, duplicate span; must return `Ok` or a typed error, never panic); proptest differential vs `serde_json::from_slice::<serde_json::Value>` per design bullet (escapes, surrogates, numbers at limits incl. `i64::MIN`/`i64::MAX`/`u64::MAX`/`-0`/exponents/32-byte tokens, duplicate keys, nesting to 64; inputs past caps asserted `Shape`).
    3. Run the Gate. One commit. (Zero-allocation proof of the scan runs in task 13.)
  - Acceptance: Gate passes. `grep -n "unsafe\|unwrap()" crates/pernix-orca/src/json.rs` shows no `unsafe` and no `unwrap()` outside `#[cfg(test)]`. worker_done states proptest case counts.

- [ ] 3 Scheduler and routes (pure)
  - Deps: 1
  - Files: crates/pernix-orca/src/schedule.rs, crates/pernix-orca/src/route.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: pure tier timing, bands, gates, backoff, CLI-mode floors, per-method route transitions and `OrcaState` derivation.
  - Refs: design.md "Tick flow", "State (`route.rs`)", state diagram, "Protocol contract" detection table, "CLI fallback cost (R5.10)" (floors, not shortened by band, gate or `read_now`), DD8, "Unit Testing" bullets `schedule.rs`, `route.rs`; requirements R4.4, R5.3, R5.6 (as amended), R5.7, R6.1-R6.8, R8.1-R8.4. `Method`, `Reason`, `OrcaState`, `Sections` exist (task 1).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `schedule.rs`: due times per tier, T0 band (10 s unwatched, 2 s hot, 5 s watched; rungs `[2, 5, 10, 20, 60, 120]`, never < 2 s), T1 gate and fallback cadence, terminal.show gate (lastOutputAt moved, state changed, 60 s), T2/T2r/T2b cadences, `status.get` every 5th T0, Unavailable backoff 2..120 s reset on success, `read_now` (all due, ≥ 2 s apart), re-probe marks all due, CLI-mode floors per method (never shortened). No allocation, no clock reads: `now_ms` in, due times out.
    2. `route.rs`: `Route` transitions (3 transport failures → `Cli`, `Shape` → `Cli` until re-probe, socket retry after 60 s, `--full` omission, `terminal.show` off 60 s, CLI shape failure, `CliNotFound`), DD8 probe decision, `derive() -> OrcaState` per design (partial → `Degraded`), `state_changed` detection.
    3. In-file tests: every bullet of design `schedule.rs` and `route.rs` incl. fully CLI-routed spawns/min ≤ 0.94 over a simulated hour and `Display`/`Debug` free of a planted token.
    4. Run the Gate. One commit.
  - Acceptance: Gate passes. worker_done states simulated spawns/min for the fully CLI-routed hour.

- [ ] 4 Method schemas: check+hash pass and build pass
  - Deps: 2
  - Files: crates/pernix-orca/src/schema.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: static per-method shapes, pass 1 (types, row drops, caps, kept-field hashes, order-normalized section compare), pass 2 (owned rows) for every table method.
  - Refs: design.md DD3, DD10, "Schemas" table (every row, incl. CLI `status` and `workerList` `scope.source`), string and row caps, blocked-flag rule, "Snapshot" (row types, fields not kept), "Unit Testing" bullet `schema.rs`; requirements R3.3, R4.1-R4.7, R7.3-R7.6, R9.1. `json.rs` (task 2), `snapshot.rs` and `method.rs` (task 1) exist.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Static schema per method (R/W/O, types, caps). Pass 1: walk result spans, kept spans into a stack array per object, hash with `std::hash::DefaultHasher::new()` into a caller-owned `Vec<u64>` (cleared, capacity kept), `sort_unstable`, compare with stored hashes; returns unchanged/changed + drop counts + partial + `Shape` with path (path string built only on failure). Duplicate kept key → row drop (W) or `Shape` (R); duplicate unknown key ignored. Pass 2: build owned rows (`unescape`, `pane_key = tabId:leafId`, blocked flag + source, inbox newest).
    2. In-file tests with inline JSON in the shapes of design "Schemas": each method R/W/O case, wrong types, all rows bad → `Shape`, caps → `Shape` or row drop, order-insensitive compare, ignored fields (`preview`, `title`, ...) never change the hash, build pass equals expected rows, concise `runList` rows → `Shape`, `scope.source != "all"` on CLI → `Shape`.
    3. Run the Gate. One commit.
  - Acceptance: Gate passes. worker_done lists test count per method.

- [ ] 5 Discovery and transports
  - Deps: 2
  - Files: crates/pernix-orca/src/discovery.rs, crates/pernix-orca/src/transport/mod.rs, crates/pernix-orca/src/transport/unix.rs, crates/pernix-orca/src/transport/pipe.rs, crates/pernix-orca/src/fake/pipe_server.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: find the runtime like the Orca CLI, trust check, and connect/write/read one line with a deadline and no allocation on unix socket and named pipe.
  - Refs: design.md DD4, DD5 (token pre-escape), DD6 (incl. SAFETY rule), DD7, "Envelope and discovery", "Protocol contract" items 1, 2, 6, "Unit Testing" bullet `discovery.rs`; requirements R1.1-R1.3, R1.5, R2.2, R2.5, R2.6, R9.5. `json.rs` exists (task 2).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `discovery.rs`: user-data dir resolution (caller path, `ORCA_USER_DATA_PATH`, darwin/win32/linux defaults incl. `XDG_CONFIG_HOME`) from an injected env map; parse `orca-runtime.json` (`transports[]` or legacy `transport`, `websocket` ignored); `Secret` token pre-escaped; Windows endpoint cached as NUL-terminated UTF-16; DD7 trust check via owner uid of the discovery file; reasons `DiscoveryMissing`, `DiscoveryInvalid`, `NoLocalTransport`, `UntrustedSocketDir`.
    2. `transport/unix.rs`: `UnixStream::connect`, per-read `set_read_timeout`/`set_write_timeout` with remaining deadline, `write_all`, read into the caller's reused buffer until `\n`, keepalive lines skipped by the caller-supplied predicate, compaction with `copy_within`, 16 MiB cap → `TooLarge` + shrink to 1 MiB.
    3. `transport/pipe.rs` (Windows): `CreateFileW` overlapped, reused manual-reset event, `ReadFile`/`WriteFile` + `WaitForSingleObject(remaining)`, timeout → `CancelIoEx` + `GetOverlappedResult`, `ERROR_PIPE_BUSY` → `WaitNamedPipeW` once. Every `unsafe` block has a `// SAFETY:` comment. `fake/pipe_server.rs`: synchronous `CreateNamedPipeW` server primitive for tests and the fake (accept, read line, write bytes, disconnect; stop by dummy connect).
    4. Tests: discovery table (all paths, all reasons, legacy, untrusted dir via chmod 0o755 on unix); transport against an in-test `UnixListener` (unix) or `pipe_server` (Windows, `#[cfg(windows)]`): keepalives, timeout, close mid-line, cap, multi-chunk line.
    5. Run the Gate (incl. the Windows clippy line). One commit.
  - Acceptance: Gate passes. `grep -c "SAFETY:" crates/pernix-orca/src/transport/pipe.rs crates/pernix-orca/src/fake/pipe_server.rs` ≥ number of `unsafe` blocks in each. worker_done notes whether the Windows clippy line ran.

- [ ] 6 NDJSON client
  - Deps: 5, 4
  - Files: crates/pernix-orca/src/client.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: one call = request build without allocation, envelope parse, id and `_meta.runtimeId` checks, error classification, rediscover-and-retry once.
  - Refs: design.md DD5, "Envelope and discovery", "Protocol contract" items 2-4, detection table rows for transport/protocol/remote/auth/runtimeId, "Error Handling"; requirements R1.4, R2.1 (as amended: string id), R2.2-R2.6, R3.4, R4.6, R8.5. `discovery.rs`, `transport/*` (task 5), `json.rs`, `schema.rs` types exist.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `Client::call(method, dyn_param) -> Result<Span-of-result, ReadError>`: request line `{"id":"p<n>","authToken":…,"method":…,"params":…}` into the reused request buffer (stack-rendered counter, static params, validated `term_`+UUID handle, cursor span verbatim), envelope via `json.rs` (`ok`, `id`, `result`, `error.code`/`message`, `_meta.runtimeId`), keepalive predicate, `Protocol` reasons, `Remote` with token-scrubbed capped message, miss codes flagged, auth codes (`unauthorized`, `invalid_auth*`) and connect failures and `runtimeId` change → rediscover + retry once within the remaining deadline; `runtime_changed` flag returned for re-probe. `call_raw` under `record`.
    2. In-file tests against an in-test `UnixListener` (unix) / `pipe_server` (Windows): success, keepalive, wrong id, non-JSON, `ok:false`, auth rejection then success after rewritten discovery file, `runtimeId` change, timeout, handle validation rejects non-UUID handle before sending, token absent from every error `Display`/`Debug`.
    3. Run the Gate. One commit.
  - Acceptance: Gate passes. worker_done states test count.

- [ ] 7 Fake runtime and fake CLI
  - Deps: 5
  - Files: crates/pernix-orca/src/fake/mod.rs, crates/pernix-orca/src/fake/script.rs, crates/pernix-orca/src/fake/server.rs, crates/pernix-orca/src/bin/fake-orca.rs, crates/pernix-orca/tests/fake.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: test doubles every later task uses: socket/pipe fake runtime with scripts, fake `orca` executable with argv log.
  - Refs: design.md "Fake runtime and fake CLI (R10.1-R10.3)", "Fixtures and recording" (file layout `<version>/<method>.json`, `cli/<method>.json`), DD9; requirements R10.1-R10.3, R10.8. `json.rs` (task 2), `transport/*`, `fake/pipe_server.rs`, `discovery.rs` (task 5) exist.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `FakeRuntime::start(fixtures_dir)`: temp user-data dir, `orca-runtime.json`, unix socket `<tmp>/o.sock` (std `UnixListener`) or pipe `\\.\pipe\pernix-fake-<pid>-<n>`, one server thread, request parsed with `json.rs`, token check, envelope with current `runtimeId`, `calls()` log. `Script`: `Fixture`, `Bytes`, `Error`, `Delay`, `Keepalives`, `CloseMid`, `WrongId`, `NotJson`; globals `set_runtime_id`, `set_app_version`, `reject_token`, `stop`/`resume`, `rewrite_discovery`. Drop stops the thread and removes the temp dir.
    2. `bin/fake-orca.rs` (std only): reads `fake-orca.cfg` beside `current_exe()` (`argv<TAB>fixture-path<TAB>exit`, `reject-full`, `sleep-ms <n>`), appends argv and env var names to `fake-orca.log`, prints the fixture, exit 2 on unknown argv.
    3. `tests/fake.rs`: fake answers a raw transport call with a fixture and each script variant; fake CLI via `tests/support::fake_cli` prints, logs argv and env names, rejects `--full` when told, sleeps.
    4. Run the Gate. One commit.
  - Acceptance: Gate passes on this machine; Windows pipe paths compile under the Windows clippy line. worker_done states test count.

- [ ] 8 CLI fallback runner
  - Deps: 7
  - Files: crates/pernix-orca/src/cli.rs, crates/pernix-orca/tests/cli_spawn.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: the only spawner: resolve `orca`, run table argv with fixed env, deadline, output cap, `--full` retry, envelope parse.
  - Refs: design.md "CLI fallback cost (R5.10)" (child paragraph: `Command`, `cli_env`, scoped reader thread, `try_wait` poll, kill, `CREATE_NO_WINDOW`, `rejectsFull`), DD8, "Unit Testing" bullet `cli.rs`; requirements R5.1, R5.2, R5.4, R5.5, R5.6, R5.9. `method.rs` argv (task 1), `json.rs`, fake CLI (task 7) exist.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `Cli`: resolve (config path, in-process PATH scan with `orca.exe` only on Windows, macOS app paths), cache, re-resolve on not-found/spawn failure; argv from `method.rs` (`--full` unless `no_full`, `--cursor=<v>`, page params); `env_clear` + `cli_env`; stdin null, stderr null; scoped stdout reader capped 16 MiB; `try_wait` every 10 ms to the 15 s deadline (configurable), kill + wait; envelope parse; `rejects_full` → rerun without flag and report it; errors `CliNotFound`, `CliSpawn`, `CliTimeout`, `CliTooLarge`, `CliBadOutput`. `run_raw` under `record`.
    2. In-file unit tests: argv per method, PATH scan on temp dirs, app path order, `rejects_full` cases. `tests/cli_spawn.rs` with the fake CLI: success envelope, `ok:false`, `--full` rejected → rerun, timeout kill within deadline + 1 s, output cap, logged env names == `cli_env` names, no caller-identity vars.
    3. Run the Gate. `grep -rln "std::process::Command\|process::Command" crates/pernix-orca/src` lists `cli.rs` only (fake bin excluded: it spawns nothing). One commit.
  - Acceptance: Gate passes. worker_done states test count and the grep result.

- [ ] 9 Fixture recorder and sanitizer (code only, no live run)
  - Deps: 6
  - Files: crates/pernix-orca/src/bin/record-orca-fixtures/main.rs, crates/pernix-orca/src/bin/record-orca-fixtures/sanitize.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: the one-shot recorder binary and its sanitizer, unit-tested on synthetic input; task 11 runs it.
  - Refs: design.md "Fixtures and recording (R10)" (layout, recorder steps, every sanitizer rule, denylist format), DD9, "Protocol contract" item 5 (CLI status shape); requirements R10.4-R10.7. `Method::from_name`, `Client::call_raw` (task 6), `Cli::run_raw` signature (task 1; behavior lands in task 8) exist. Port of `claude-marketplace/tests/helpers/record-orca-fixtures.mjs` (read-only reference).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess. This task writes the recorder but must not run it against the live runtime.
  - Steps:
    1. `main.rs`: args `--out <repo fixtures dir> [--dry-run]`; discovery like the reader; method names via `Method::from_name`; socket reads per design (terminal.show ≤ 5 handles, workerList all pages, runList first page); CLI reads with and without `--full`; raw output only under `$TMPDIR/pernix-orca-raw-<pid>/`, removed at exit; sanitize in memory; abort writing if any real value's salted hash survives; writes `<appVersion>/…`, `cli/…`, `manifest.json`, merges `denylist.json`.
    2. `sanitize.rs`: every rule of design "Sanitizer" with one mapping table per run (consistent joins: handle, pane key, worktree id, repo id, pty id), UUID-shaped handle placeholders, token-like rule, salted SHA-256 denylist.
    3. In-file tests on synthetic Orca-shaped `serde_json::Value`s with planted home paths, user names, repo names, titles, tokens, cursors: all replaced, joins preserved, handles pass the `term_`+UUID check, denylist hit aborts.
    4. Run the Gate. One commit.
  - Acceptance: Gate passes (incl. `--all-features` clippy). worker_done states test count; confirms no live run.

- [ ] 10 Reader: tick, snapshots, state, lib facade
  - Deps: 3, 4, 6, 8
  - Files: crates/pernix-orca/src/reader.rs, crates/pernix-orca/src/lib.rs, crates/pernix-orca/tests/reader.rs
  - Agent: any
  - Verify: standard
  - Purpose: `Reader` ties schedule, routes, client, CLI and schemas into `tick` with hash-gated snapshots and typed state.
  - Refs: design.md "Public API (`lib.rs`)", "Tick flow" (steps 1-9), DD3, DD4, DD8, "Snapshot", "State", "CLI fallback cost" (floors, paging one page per CLI slot, `Snapshot::ages`), "Error scenarios" 1-8; requirements R1-R8 (all). `schedule.rs`, `route.rs` (task 3), `schema.rs` (task 4), `client.rs` (task 6), `cli.rs` (task 8), fake (task 7) exist.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `Reader::new` (allocates every reusable buffer: 1 MiB response, request, cursor, per-section hash vecs, `ShowEntry` vec), `set_watched`, `read_now`, `next_due`, `tick`, `snapshot`, `state`, `stats`, `last_error`. Tick flow exactly per design; paged reads; T1 gate; terminal.show gate; re-probe on `appVersion`/`runtimeId`/`runtimeProtocolVersion` change; new `Arc<Snapshot>` only on change, sharing untouched sections. `lib.rs`: final re-exports, `Config::from_env` (env read once).
    2. `tests/reader.rs` against `FakeRuntime` with inline `Script::Bytes` results (no live data): first tick fills every section, unchanged tick → `Unchanged`, one changed row → only that section changes, order shuffle → unchanged, `set_watched` bands, T1 gating, `terminal.show` only when `ps` lacks `agentWait`, Orca closed → `Unavailable` + 0 CLI spawns, socket down + fake CLI reachable → `Degraded` all-CLI with floors, shape drift → CLI route → `Degraded`, CLI also drifted → `Unsupported`, re-probe on version change, `read_now`, `Snapshot::ages`.
    3. Run the Gate. One commit.
  - Acceptance: Gate passes. `grep -rn "todo!" crates/pernix-orca/src` is empty. worker_done states test count.

- [ ] 11 Record live fixtures (only live task), drift set, fixture check
  - Deps: 9, 10
  - Files: tests/fixtures/orca, crates/pernix-orca/tests/fixtures.rs, crates/pernix-orca/src/bin/record-orca-fixtures/main.rs
  - Agent: any
  - Verify: standard
  - Purpose: the one read-only contact with the live Orca runtime on this Mac: record, sanitize, commit fixtures; synthesize drift files; prove sanitization in CI; one live healthy reader session.
  - Refs: design.md "Fixtures and recording (R10)" (layout, recorder, sanitizer, fixture check), "End-to-End Testing", "Protocol contract" item 3, "CLI fallback cost" (measurement paragraph: CPU of one real `orca` read per method), "Performance and allocations" (live per-tick time); requirements R3.5, R10.4-R10.7, D6. Recorder (task 9), `Reader` (task 10) exist.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess. THIS is the one fixture-recording task: live contact is allowed only through the recorder binary and `/usr/bin/time -l orca <table argv>` (step 2), read-only table methods and table CLI argv only, never `worker-start`, `terminal send`, `orchestration check`, `--ack` or any write.
  - Steps:
    1. Add `--session <n>` to the recorder: runs a `Reader` against the live runtime for n ticks (forced due), reports state, CLI spawn count, median tick ms; nothing written to the repo. Add `--time-cli`: runs each CLI-capable table argv once through `Cli::run_raw` and reports wall ms.
    2. `cargo run -p pernix-orca --features record --bin record-orca-fixtures -- --dry-run --out tests/fixtures/orca` with the real HOME (only this step and the next use the real environment). Inspect the dry-run report. Then run without `--dry-run`. Then `--session 100` and `--time-cli`. For child CPU, run `/usr/bin/time -l <resolved orca> <table argv> --json > /dev/null` once per CLI-capable method (read-only argv from `method.rs` only) and note user+sys.
    3. Review every written file by eye for private data (repo names, paths, titles, user names, tokens, message text); any doubt → do not commit, ask.
    4. Synthesize the drift files of design "Fixtures and recording" from the recorded set (no live data added), each with a one-line provenance note in `manifest.json`.
    5. `crates/pernix-orca/tests/fixtures.rs`: R10.7 check over every file under `tests/fixtures/orca/` (home-path patterns, `authToken`, current `USER`/`USERNAME` ≥ 3 chars, token-like rule, salted denylist hashes).
    6. Run the Gate (scratch env; no live contact). One commit: fixtures, `denylist.json`, `tests/fixtures.rs`, recorder change. Raw output dir deleted (`ls $TMPDIR | grep pernix-orca-raw` empty).
  - Acceptance: Gate passes. `git show --stat HEAD` lists only Files. worker_done body: recorded Orca version, file count, live session result (state, spawns = 0, median tick ms), CLI wall/CPU per method (for the record-only amendment).

- [ ] 12 Fixture-based integration suite and fixes
  - Deps: 11
  - Files: crates/pernix-orca/tests/drift.rs, crates/pernix-orca/tests/cli_routing.rs, crates/pernix-orca/tests/allowlist.rs, crates/pernix-orca/tests/fuzz.rs, crates/pernix-orca/src/json.rs, crates/pernix-orca/src/schema.rs, crates/pernix-orca/src/client.rs, crates/pernix-orca/src/cli.rs, crates/pernix-orca/src/route.rs, crates/pernix-orca/src/schedule.rs, crates/pernix-orca/src/reader.rs, crates/pernix-orca/src/discovery.rs, crates/pernix-orca/src/fake/mod.rs, crates/pernix-orca/src/fake/script.rs, crates/pernix-orca/src/fake/server.rs
  - Agent: any
  - Verify: standard
  - Purpose: prove every requirement against the recorded 1.4.259 fixtures and drift set on the fake runtime and fake CLI; fix defects test-first.
  - Refs: design.md "Integration Testing" (`reader.rs` fixture rows, `cli.rs`, `allowlist.rs`), "Error scenarios", "Protocol contract" detection table, DD2 (robustness over fixture mutations), "CLI fallback cost" (floors); requirements R1-R8, R10.4. Fixtures (task 11), whole crate (tasks 1-10).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `tests/drift.rs`: every recorded method → expected typed snapshot; every drift file → its row drops, `Partial`, `Shape`, miss code or state; keepalive, `CloseMid`, `WrongId`, `TooLarge` + shrink, token rejected → rediscover, `runtimeId` change → re-probe, `appVersion` change → re-probe.
    2. `tests/cli_routing.rs`: shape drift → CLI route → `Degraded`; CLI concise output → `Unsupported` unless `--full`; `--full` rejected → rerun; socket down + CLI reachable → all-CLI with floors 300/600/1800 s on a scripted clock; discovery missing → 0 spawns; stale discovery file → one CLI probe per backoff step; healthy session → 0 spawns (R5.8).
    3. `tests/allowlist.rs`: one scripted session through every tier and fallback; fake `calls()` and fake CLI log hold only table methods and argv; none takes or acks mail (R3.2, R3.5).
    4. `tests/fuzz.rs`: proptest mutations (flip, insert, delete, truncate, duplicate span) of every recorded fixture through scanner, schema passes and envelope parse: never panics, typed result.
    5. A failing test is a defect: fix minimally in the listed `src/` files, each fix preceded by its failing test; list every fix (file, cause) in worker_done. A fix that would change a requirement or design decision: stop and ask.
    6. Run the Gate. One commit with all touched Files.
  - Acceptance: Gate passes. worker_done lists test counts per file and every src fix.

- [ ] 13 Zero-allocation tick proof and perf
  - Deps: 12
  - Files: crates/pernix-orca/tests/alloc.rs, crates/pernix-orca/tests/perf.rs, crates/pernix-orca/src/json.rs, crates/pernix-orca/src/schema.rs, crates/pernix-orca/src/client.rs, crates/pernix-orca/src/transport/unix.rs, crates/pernix-orca/src/transport/pipe.rs, crates/pernix-orca/src/reader.rs, crates/pernix-orca/src/schedule.rs, crates/pernix-orca/src/snapshot.rs
  - Agent: any
  - Verify: standard
  - Purpose: prove K18: 0 heap allocations per unchanged tick on every tier, exact bound on a changed tick, measured tick time and CLI-mode spawn rate (R9).
  - Refs: design.md "Performance and allocations (K18, R9)", DD1-DD6, "Integration Testing" bullets `alloc.rs`, `perf.rs`, "CLI fallback cost" (measurement paragraph); requirements R9.1-R9.5, NFR Performance. Counting allocator: `crates/pernix-rules/tests/alloc.rs` (thread-local count, copy it). Fixtures (task 11).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `tests/alloc.rs` (`#![allow(unsafe_code)]` + one-line reason): `FakeRuntime` on the 1.4.259 fixtures with `worktree.ps` served from the `ps-no-agentwait` drift file (so gated `terminal.show` runs); 3 warm-up ticks; 100 unchanged ticks with a scripted clock that makes T0, T1, T2, T2r, T2b, `status.get` and `terminal.show` each due at least once → 0 allocations and 0 reallocations on the test thread (fake server thread excluded by the thread-local counter); one changed terminal row → exactly the design bound.
    2. `tests/perf.rs` (prints, not gating): median unchanged tick time on the fake; fully CLI-routed spawns/min over a scripted hour with the fake CLI (must be ≤ 0.94).
    3. Any allocation found: fix in the listed `src/` files (reuse buffers, avoid formatting on the hot path), test-first; list every fix. A fix that changes a design decision: stop and ask.
    4. Run the Gate. Then `cargo test --release -p pernix-orca --test perf -- --nocapture` once. One commit with all touched Files.
  - Acceptance: Gate passes; CI will run `alloc.rs` on macOS, Linux, Windows. worker_done: allocations per unchanged tick (0), changed-tick count vs bound, median tick µs, CLI-mode spawns/min, every src fix.

- [ ] 14 Final gate, coverage audit, push, CI green
  - Deps: 13
  - Files: docs/specs/2026-11-17-orca-reader/coverage.md
  - Agent: any
  - Verify: standard
  - Purpose: prove the PR merges and passes alone and is assisted-review-ready: fmt, clippy `-D warnings`, `cargo test --workspace`, deny-pure green, requirement coverage, CI green on all legs (G1-G5).
  - Refs: requirements.md (all R and D), design.md "Testing Strategy", "Dependencies (K18, R9.6)", "Amendments to merged specs (record)"; P1 design "CI" (jobs `check`, `cargo`, `web`, legs ubuntu-24.04, macos-15, windows-2025).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Never connect to the live Orca socket or invoke the real orca CLI except in the one fixture-recording task. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Run the Gate. Then `cargo test --release -p pernix-orca --test perf -- --nocapture` (record figures).
    2. `grep -rn "todo!\|unimplemented!\|dbg!" crates/pernix-orca` finds nothing. `grep -rln "unsafe" crates/pernix-orca` = `src/transport/pipe.rs`, `src/fake/pipe_server.rs`, `tests/alloc.rs` only, each `unsafe` block with `// SAFETY:`. `grep -rln "process::Command" crates/pernix-orca/src` = `cli.rs` only. `cargo tree -p pernix-model -e normal` and `-p pernix-rules -e normal` show no third-party crate. `git diff main --stat -- crates/pernix-model crates/pernix-rules crates/pernix-store` empty.
    3. Coverage audit: map every acceptance criterion R1.1-R10.8 and decisions D1-D6 to at least one test in `docs/specs/2026-11-17-orca-reader/coverage.md`, one line each: `R<n>.<m> — <test file>::<test name>`. A criterion without a test: stop and ask (the fix belongs to the owning task).
    4. Commit `coverage.md`. Push the spec branch, never `main`, no PR (C opens it): `GIT_TERMINAL_PROMPT=0 GIT_SSH_COMMAND="ssh -o BatchMode=yes" git push -u origin HEAD`. If push or `gh` needs credentials or a prompt, stop and ask.
    5. `gh run list --branch <branch> --workflow "Build pipeline"`, then `gh run watch <id> --exit-status`. A red leg: `gh run view <id> --log-failed`, report via `orca orchestration ask` with the failing lines. Do not fix code here.
  - Acceptance: Gate passes locally. Push run on the final commit has all 7 legs green: `check`, `cargo (ubuntu-24.04)`, `cargo (macos-15)`, `cargo (windows-2025)`, `web (ubuntu-24.04)`, `web (macos-15)`, `web (windows-2025)`. worker_done body = run URL + final SHA + count of criteria mapped + perf and live figures from tasks 11 and 13 (for the PR body and the record-only design amendment), with `--report-path docs/specs/2026-11-17-orca-reader/coverage.md`.
