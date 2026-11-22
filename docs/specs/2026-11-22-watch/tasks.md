---
status: approved
createdAt: 2026-11-22T15:27:57Z
updatedAt: 2026-11-22T20:35:23Z
approvedAt: 2026-11-22T15:30:54Z
completedAt: 2026-11-22T20:35:23Z
---

# Tasks: watch

**Spec ID:** 2026-11-22-watch
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar — parsed by scripts/dag/*.sh in the orca-spec-workflow skill. Checkboxes = plan notation, never ticked. Doc FROZEN once approved; runtime state lives in orca (task-list) and docs/specs/<id>/journal.md.
-->

Shape: 1 → (2 ∥ 3) → 4 (after 2) → 5 (after 3, 4) → 6. Max 2 live workers: 2 and 3 run together, then 3 and 4. Task 1 owns every Cargo file and every generated `web/src/api/` file before task 6. Task 5 couples `ROUTES`/`router()` with the clap `watch` subcommand, `FORMS` and `parity.rs`, because the parity test fails if either lands alone. Every task: tests first, isolated worktree (base = spec branch), paths relative to repo root.

Gate (every task runs it on its head; every command exits 0; same flags as `.github/workflows/build.yml` cargo job):

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings
cargo clippy -p pernix-orca --lib --locked -- -D warnings
S=$(mktemp -d); env -i PATH="$HOME/.cargo/bin:/usr/bin:/bin" HOME="$S" USERPROFILE="$S" RUSTUP_HOME="$HOME/.rustup" CARGO_HOME="$HOME/.cargo" cargo test --workspace --locked; rm -rf "$S"
S=$(mktemp -d); env -i PATH="$HOME/.cargo/bin:/usr/bin:/bin" HOME="$S" USERPROFILE="$S" RUSTUP_HOME="$HOME/.rustup" CARGO_HOME="$HOME/.cargo" cargo test --workspace --all-features --locked; rm -rf "$S"
cargo test -p pernix-orca --all-features --locked
cargo deny --locked check advisories licenses bans
git diff --name-only main -- web/   # only the 8 generated files of task 1 (from task 1 on), nothing else
df -g . | tail -1                   # stop and report if free space < 8 GiB
```

`env -i` scrubs `CLAUDE_CONFIG_DIR` and `ORCA_*` and gives tests a scratch `HOME`.

- [ ] 1 Foundation: wire types, inbox fields, event Meta, board matcher, Cargo, TS
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-orca/src/snapshot.rs, crates/pernix-orca/src/schema.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/board.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/Cargo.toml, crates/pernix-cli/Cargo.toml, crates/pernix-api/Cargo.toml, crates/pernix-daemon/Cargo.toml, Cargo.lock, web/src/api/EventIdent.ts, web/src/api/WatchLine.ts, web/src/api/MailView.ts, web/src/api/WatchState.ts, web/src/api/WatchHello.ts, web/src/api/WatchAck.ts, web/src/api/EventView.ts, web/src/api/index.ts
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: shared types and seams every later task builds on; no behaviour change.
  - Refs: design.md "Components and Interfaces" (rows wire.rs, pernix-orca, events.rs, board.rs), "Data Models" > Wire, "Dependencies", "Inbox probe facts"; requirements R1.4, R6.6, R9.6.
  - Standing rules (verbatim): Rust toolchain under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. No live-Orca access of any kind (no socket, no orca CLI, no Orca app bundle read). Never invoke the real orca, claude, agy, opencode or gh; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys; never push to a real remote; listeners on loopback ephemeral ports only. Never drive the human's desktop or browser; no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. One build target dir (repo target/); delete temp files you own when done; stop and report if free disk < 8 GiB. pnpm only for JS (never npm/npx); web/ owned by board-ui (W2): only generated web/src/api files via cargo xtask gen-ts. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. Never raise a P4/P5/P6 alloc or perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `pernix-model::wire`: `EventIdent { item, key: IdemKey, group: u16 }` (Copy); `EventView.thread: Option<ThreadId>` (`skip_serializing_if = "Option::is_none"`, default on decode); `WatchLine`, `MailView`, `WatchState` (all variants incl. `Resumed { since, items, threads, board, sample }`), `WatchHello` (hex `watch`), `WatchAck` exactly as design "Wire"; Serialize + Deserialize + ts; round-trip cases in `wire_roundtrip.rs`.
    - `pernix-orca`: `Message.subject: Option<Box<str>>`, `Message.read: Option<bool>`; `MESSAGE` table `opt("subject", Ty::StrN(PATH), 6)`, `opt("read", Ty::Num, 7)` (`read` = num != 0); update `inbox_drops_and_ignored_fields` (body still ignored, `read` now counted); P4 zero-allocation unchanged-tick test untouched and green.
    - `events.rs`: `Meta { id: EventIdent, actor: ActorKey, thread: Option<ThreadId>, audience: Audience, at: Millis }` (Copy, no alloc); `append` also returns `Meta` and the frame `Bytes`; `view` fills `thread` for `ThreadOpened`, `Post`, `ThreadResolved`, `ThreadReopened`. `core.rs` callers adapt mechanically (no watch logic yet).
    - `board.rs`: `pub fn matches(&Index, &Entry, &BoardQuery) -> bool` extracted from `Core::board`; `Core::board` uses it; existing board tests green.
    - Cargo: `pernix-cli` gains `libc` (cfg unix) and `windows-sys` (cfg windows, `Win32_System_Console`) from existing workspace pins; `pernix-engine` gains feature `seams = []` (test seams `CrashAt`, `max_hold`); dev-deps the later daemon/cli tests need (e.g. `pernix-engine` `seams` from `pernix-daemon`, `pernix-cli` dev-deps), no new crate; `cargo deny` green.
    - `cargo xtask gen-ts`: commit exactly the 8 files in Files; TS drift test green; no other web/ change.
    - P5 `pernix-daemon` alloc/perf tests unchanged and green (event append still 2 per event).
    - Gate passes.

- [ ] 2 Watch journal with crash recovery
  - Deps: 1
  - Files: crates/pernix-engine/src/journal.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/tests/journal.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: durable watch state (DW5) that survives torn writes and interrupted compaction without a lost or duplicate delivery.
  - Refs: design.md DW5, "Data Models" > Engine state, Journal lines (incl. "Crash safety (gate C3)"), Error Handling journal rows, Testing `journal.rs`; requirements R5.8-R5.10.
  - Standing rules (verbatim): Rust toolchain under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. No live-Orca access of any kind (no socket, no orca CLI, no Orca app bundle read). Never invoke the real orca, claude, agy, opencode or gh; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys; never push to a real remote; listeners on loopback ephemeral ports only. Never drive the human's desktop or browser; no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. One build target dir (repo target/); delete temp files you own when done; stop and report if free disk < 8 GiB. pnpm only for JS (never npm/npx); web/ owned by board-ui (W2): only generated web/src/api files via cargo xtask gen-ts. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `journal.rs`: every op of design "Journal lines" incl. `succ`, `wt` on `key`, `used`; `Journal::load(path) -> (State, Reset)` folds in order; torn last line ignored; unparseable middle line -> rename `watch.jsonl.bad-<ms>`, empty state, reset flag; leftover `watch.jsonl.tmp` deleted first; `append(&[Op])` = one `write` of complete lines from a reused buffer; `rewrite` = tmp, fsync, rename, file mode 0600; retention at compaction (30 d `used`, never-armed keys from `key` time, orphaned keys same rule; delivered/done of items absent from a given id set; mail ids 7 d).
    - `State` holds the fold (keys, subs, delivered, `Complete`, mail done/pending, gap, reset, orphan links) as plain data; no tokio, no Orca types.
    - Tests (`tests/journal.rs`, under `seams`): fold of each op; corrupt middle -> reset; retention; compaction round trip equal; gate C3: torn last ack line then the same ack re-appended -> applied once; `CrashAt::{TmpWritten, Synced, Renamed}` each followed by load -> delivered sets and pending mail equal to the pre-compaction fold, no acked identity lost, none duplicated; leftover tmp removed.
    - `lib.rs`: `pub mod journal;` only.
    - Gate passes.

- [ ] 3 CLI watch loop library and building blocks
  - Deps: 1
  - Files: crates/pernix-cli/src/watch.rs, crates/pernix-cli/src/line.rs, crates/pernix-cli/src/sig.rs, crates/pernix-cli/src/http.rs, crates/pernix-cli/src/spawn.rs, crates/pernix-cli/src/exit.rs, crates/pernix-cli/src/lib.rs, crates/pernix-cli/src/bin/fake-tool.rs, crates/pernix-cli/tests/watch_loop.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: everything `pernix watch` does on the client side, as a library entry tested against a stub server; not yet a clap command (task 5 wires it).
  - Refs: design.md DW9, DW10, "Line format", "CLI loop", "CLI usage" (incl. mail note, gate C4), "Exit codes", Performance rows "CLI ...", Error Handling; requirements R6, R8, R10, R11.3; cli design DC3, DC7, `fake-tool`.
  - Standing rules (verbatim): Rust toolchain under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. No live-Orca access of any kind (no socket, no orca CLI, no Orca app bundle read). Never invoke the real orca, claude, agy, opencode or gh; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys; never push to a real remote; listeners on loopback ephemeral ports only. Never drive the human's desktop or browser; no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. One build target dir (repo target/); delete temp files you own when done; stop and report if free disk < 8 GiB. pnpm only for JS (never npm/npx); web/ owned by board-ui (W2): only generated web/src/api files via cargo xtask gen-ts. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No Cargo change (task 1 owns them; missing dep -> `orca orchestration ask`). Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `line.rs`: human and `--json` formatter for event, mail, state lines exactly per "Line format" (identity `<key>/<group>` on every event line, `th=`, foreman `*`, `| read:` suffix, CR/LF/TAB -> space, 200-char cuts, every `WatchState` text incl. `Resumed` with `+<k> more`); `--json` splices the frame's `EventView` bytes; golden unit tests for every form.
    - `http.rs`: chunked transfer decoding (`Head.len: Option<u64>`, `Chunked<R: Read>`); existing length-body callers unchanged; tests for split chunks, extensions, trailer, bad size.
    - `sig.rs`: SIGTERM/SIGINT/SIGHUP flag via `libc::sigaction` without `SA_RESTART`; Windows `SetConsoleCtrlHandler`; `#![allow(unsafe_code)]` with reason.
    - `spawn.rs`: `Prog::Agy` (`agy`, PATH only, 10 s deadline). `fake-tool.rs`: persona `agy` (`agentapi send-message <cid> <line>`, scripted exit). `exit.rs`: `Local::Replaced = 6` + test.
    - `watch.rs`: `pub fn run(env, opts, out, err) -> u8` per "CLI loop": healthz, arm request with claim headers, SSE frame reader, burst with 50 ms read timeout, dedupe ring 4096, pending acks resent before re-arm, `POST /api/watch/acks` on a second keep-alive connection, backoff 2..60 s with one outage line, 180 s read timeout, `Replaced` -> exit 6, signals -> finish write, acks within 2 s, `stopped by` line, exit 128+signo, EPIPE -> exit 1 without ack, `--agy` send + 2 retries then ack, usage checks of "CLI usage" table done in a pure `WatchOpts::validate` (exit 2 cases) with unit tests.
    - `tests/watch_loop.rs`: stub server on a unix socket in a scratch dir (Windows: pipe or skipped with reason) serving scripted `/healthz`, SSE frames and recording acks: burst coalescing, dedupe after reconnect, pending ack resend, outage/ok lines once, protocol mismatch exit 4, replaced exit 6, SIGTERM exit 143 with acks sent, EPIPE, `--agy` argv via fake `agy` in `calls.jsonl`, bad `ANTIGRAVITY_CONVERSATION_ID` exit 2.
    - `lib.rs`: `pub mod line; pub mod sig; pub mod watch;`.
    - Gate passes.

- [ ] 4 Engine watch registry, auto-watch, sliced replay, mail
  - Deps: 1, 2
  - Files: crates/pernix-engine/src/watch.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/orca.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/tests/watch.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: daemon-side watch semantics inside `Core`: keys, subscriptions, self-exclusion, delivered sets, replay in bounded slices, mail.
  - Refs: design.md DW1-DW4, DW7, DW8, DW11, "Watch interface", "Data Models" > Engine state, "Algorithms" (Watcher key incl. orphan rule gate C6, Auto-watch incl. Q1, Match, Replay incl. boundary gate C2, Mail), Performance daemon rows; requirements R2-R5, R7, R11.5.
  - Standing rules (verbatim): Rust toolchain under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. No live-Orca access of any kind (no socket, no orca CLI, no Orca app bundle read). Never invoke the real orca, claude, agy, opencode or gh; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys; never push to a real remote; listeners on loopback ephemeral ports only. Never drive the human's desktop or browser; no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. One build target dir (repo target/); delete temp files you own when done; stop and report if free disk < 8 GiB. pnpm only for JS (never npm/npx); web/ owned by board-ui (W2): only generated web/src/api files via cargo xtask gen-ts. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No Cargo change. Never raise a P5 alloc/perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `watch.rs`: `Watch::{load, arm_begin, arm_slice, arm_finish, auto, dispatch, mail, ack}` per "Watch interface" on top of `journal::State`; pure `matches`; `resolve` (pane, pty, handle; handle reuse -> new key; orphan predecessor -> `succ` + `Resumed` frame once); `Live` with `Replaying { todo, got, held }` / `Streaming`, `sent` ring 256, channel 64, stall -> drop `Live`; `max_hold` counter under feature `seams`.
    - `core.rs`: `Core { watch }` loaded from `<data>/watch.jsonl`; `command`/`create` call `watch.auto` after save, before `publish`; `publish` and the `fold_fetch` merge loop call `watch.dispatch`; `watch_arm_begin/slice/finish`, `watch_ack`, `watch_orca` methods (item loads via `Core::load`; slices stop after the item crossing 4 ms).
    - `orca.rs`: `Shared.orca_changed: Notify`, notified when `TERMINALS|INBOX|RUNS|WORKERS` changed; unchanged tick still allocation-free (P4/P5 tests green).
    - `tests/watch.rs` (engine-level, scratch store, fake terms): `matches` table; resolve incl. churn, reuse, orphan cases of design Testing (same worktree + old terminal gone -> `Resumed` once; still listed / other worktree / human / no subs -> none); auto-watch table incl. Q1 targets, rejected command adds nothing; replay boundary cases (event on item in `todo` found by slice; on loaded item -> `held`; new / auto-watched item during replay -> `held`; ack between slices drops frame; each exactly once); merge-arrived identity once across two clones; mailbox map (`run:`, `dispatch:`, bare handle), heartbeat and type filter, first-arm `read` filter, gap flag, once per id across `Watch::load`.
    - Gate passes.

- [ ] 5 Stream and ack routes, `pernix watch` command, end-to-end, alloc and perf
  - Deps: 3, 4
  - Files: crates/pernix-api/src/routes.rs, crates/pernix-api/src/watch.rs, crates/pernix-api/src/sse.rs, crates/pernix-api/src/lib.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/src/watch.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-cli/tests/watch.rs, crates/pernix-cli/tests/alloc.rs, crates/pernix-cli/tests/perf.rs, crates/pernix-cli/tests/common/mod.rs, crates/pernix-engine/src/watch.rs, crates/pernix-engine/src/core.rs, crates/pernix-daemon/tests/watch_alloc.rs, crates/pernix-daemon/tests/watch_perf.rs, crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/support/world.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: wire the daemon routes and the clap command together (parity forces one task) and prove every requirement end to end, incl. K18 budgets and gate conditions C2-C6.
  - Refs: design.md DW6, DW8, DW11, "Arm query", "Line format", "CLI usage" (flag table, `--help` text incl. mail note), "CLI loop", "Exit codes", "Performance and allocations" (table and Tests), "Testing Strategy" > Integration, "Protocol"; requirements R2-R12; cli design parity, `tests/common`; engine-api design SSE frame.
  - Standing rules (verbatim): Rust toolchain under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. No live-Orca access of any kind (no socket, no orca CLI, no Orca app bundle read). Never invoke the real orca, claude, agy, opencode or gh; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys; never push to a real remote; listeners on loopback ephemeral ports only. Never drive the human's desktop or browser; no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. One build target dir (repo target/); delete temp files you own when done; stop and report if free disk < 8 GiB. pnpm only for JS (never npm/npx); web/ owned by board-ui (W2): only generated web/src/api files via cargo xtask gen-ts. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files; engine `watch.rs`/`core.rs` only for defects found here. No Cargo change. Never raise a P5/P6 ceiling or a budget of design.md; if one cannot hold, `orca orchestration ask` with the measured numbers. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `routes.rs`: `GET /api/events` `On::Both` (UI branch unchanged; CLI branch -> `watch::arm`); `POST /api/watch/acks` `On::Cli`; `ROUTES` rows; `PROTOCOL` stays 1.
    - `pernix-api/src/watch.rs`: arm query parse (bad value -> `bad-request` with field), `arm_begin` then one `spawn_blocking` per `arm_slice` then `arm_finish`, stream body (`sse` body with keepalive 60 s, hello/ev/mail/state frames), ack handler (journal write before 204, unknown sid -> `not-found` id `watch`), Orca-change task calling `core.watch_orca`. `sse.rs`: keepalive as argument, UI 15 s unchanged. `lib.rs`: spawn the Orca-change task.
    - `cli.rs`: `watch` subcommand with exactly the "CLI usage" synopsis and flags; `--help` prints the synopsis, the flag table, the line-format table and the mail note ("Mail lines appear up to 10 s after Orca stores the message (up to 5 s while the board UI is open). Watching adds no Orca calls."). `forms.rs`: rows `watch`/`stream` -> `GET /api/events`, `watch`/`ack` -> `POST /api/watch/acks`. `run.rs`: dispatch to `watch::run`. `parity.rs`: `UI_ONLY` = `[POST /api/session]`.
    - `crates/pernix-cli/tests/watch.rs` (binary + in-process daemon + fake runtime + fake `agy`): every Integration case of design "Testing Strategy" incl. orphaned key (`Resumed` once, then never), arm during writes (300 items, posts at start/middle/end of `todo` and on a new item, each printed once), ack loss with daemon kill before 204 (seam), mail lines with heartbeat suppressed and `--mail` without claim exit 2, `--help` text contains the mail note, `--json` lines decode to `WatchLine`; P5 SSE `events` tests unchanged and green.
    - Alloc/perf (release asserts, debug 10x): `crates/pernix-cli/tests/alloc.rs` CLI rows of the K18 table; `crates/pernix-cli/tests/perf.rs` idle watch CPU < 6 ms over 60 s and RSS < 5 MB (macOS `proc_pid_rusage`, Linux `/proc`; Windows not run); `crates/pernix-daemon/tests/watch_alloc.rs` dispatch totals equal for N = 1, 8, 32, idle 0, ack handler counts; `crates/pernix-daemon/tests/watch_perf.rs` 300-item board arm with concurrent `item show`: `max_hold` <= 5 ms (gate C2), `item show` p99 during arm <= idle p99 + 5 ms. (Daemon tests sit in `pernix-daemon/tests` beside the P5 alloc/perf tests to reuse `support/world.rs`; design names `pernix-api/tests`; task 6 records the location.) Paste every printed figure in the task report.
    - Gate passes; `git diff --name-only main -- web/` lists only task 1's 8 files.

- [ ] 6 Generated types, full suite, K18 figures
  - Deps: 5
  - Files: web/src/api/EventIdent.ts, web/src/api/WatchLine.ts, web/src/api/MailView.ts, web/src/api/WatchState.ts, web/src/api/WatchHello.ts, web/src/api/WatchAck.ts, web/src/api/EventView.ts, web/src/api/index.ts, docs/specs/2026-11-22-watch/design.md
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: final regeneration and evidence: generated TS current, whole workspace green, measured K18 figures recorded.
  - Refs: design.md "Wire" (generated file list, gate C5), "Performance and allocations", "Testing Strategy"; requirements R9.6, R11.2; README "approved gate" (record-only amendment loop).
  - Standing rules (verbatim): Rust toolchain under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*. No live-Orca access of any kind (no socket, no orca CLI, no Orca app bundle read). Never invoke the real orca, claude, agy, opencode or gh; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys; never push to a real remote; listeners on loopback ephemeral ports only. Never drive the human's desktop or browser; no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. One build target dir (repo target/); delete temp files you own when done; stop and report if free disk < 8 GiB. pnpm only for JS (never npm/npx); web/ owned by board-ui (W2): only generated web/src/api files via cargo xtask gen-ts. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. Never flip any doc to `approved`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `cargo xtask gen-ts`; `git diff --name-only main -- web/` lists only the 8 files in Files; TS drift test green; no hand edit under web/.
    - Full Gate on the spec branch head; record each command's exit code and the summed test totals in the task report.
    - Release figures on this host: `cargo test --release -p pernix-cli --test alloc --test perf -- --nocapture`, `cargo test --release -p pernix-daemon --test watch_alloc --test watch_perf --test alloc --test perf -- --nocapture`; every design budget holds (else `orca orchestration ask` with numbers, change nothing).
    - design.md record-only amendment: status-only downgrade `approved` -> `pending-review` (one edit), then add "Measured figures (record-only)" under "Performance and allocations" with each K18 row's measured value, the arm `max_hold`, idle CPU and RSS, host and commit sha, and the daemon alloc/perf test location (`pernix-daemon/tests/watch_alloc.rs`, `watch_perf.rs`); change nothing else; leave `pending-review` for the coordinator.
    - Gate passes.
