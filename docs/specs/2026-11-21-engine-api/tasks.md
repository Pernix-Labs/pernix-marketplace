---
status: approved
createdAt: 2026-11-21T15:58:07Z
updatedAt: 2026-11-21T19:43:05Z
approvedAt: 2026-11-21T16:03:08Z
completedAt: 2026-11-21T19:43:05Z
---

# Tasks: Engine and API

**Spec ID:** 2026-11-21-engine-api
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar — parsed by scripts/dag/*.sh in the orca-spec-workflow skill. Checkboxes = plan notation, never ticked. Doc FROZEN once approved; runtime state lives in orca (task-list) and docs/specs/<id>/journal.md.
-->

Shape: 1 → 2 → 3 → (4 ∥ 5) → (6 ∥ 7) → (8 ∥ 9) → 10 → (11 ∥ 12) → 13 → 14. Max 2 parallel (live worker cap). Every task runs isolated (own worktree, base = spec branch). Task 1 owns every Cargo file; task 3 owns the stub of every engine/api/daemon module, later tasks replace only their own files. Merged-crate amendments (tasks 1, 2) come first. Paths are relative to the repo root.

Gate (every task runs it; every command must exit 0):

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
S=$(mktemp -d); env -i PATH="$HOME/.cargo/bin:/usr/bin:/bin" HOME="$S" USERPROFILE="$S" RUSTUP_HOME="$HOME/.rustup" CARGO_HOME="$HOME/.cargo" cargo test --workspace --all-features --locked
cargo deny --locked check advisories licenses bans
cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans
cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans
(cd web && npm ci && npm run typecheck && npm run lint && npm test)   # tasks 9 and later
```

`env -i` scrubs the environment (incl. `CLAUDE_CONFIG_DIR`, `ORCA_*`) and gives tests a scratch `HOME`.

- [ ] 1 Pins, manifests, model and rules amendments
  - Files: Cargo.toml, Cargo.lock, crates/pernix-model/Cargo.toml, crates/pernix-rules/Cargo.toml, crates/pernix-store/Cargo.toml, crates/pernix-engine/Cargo.toml, crates/pernix-api/Cargo.toml, crates/pernix-daemon/Cargo.toml, crates/pernix-model/src/lib.rs, crates/pernix-model/src/history.rs, crates/pernix-model/src/id.rs, crates/pernix-model/src/text.rs, crates/pernix-model/src/time.rs, crates/pernix-model/src/command.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/flag.rs, crates/pernix-model/src/actor.rs, crates/pernix-model/src/attachment.rs, crates/pernix-model/src/docs.rs, crates/pernix-model/src/item.rs, crates/pernix-model/src/note.rs, crates/pernix-model/src/pr.rs, crates/pernix-model/src/qa.rs, crates/pernix-model/src/review.rs, crates/pernix-model/src/status.rs, crates/pernix-model/src/thread.rs, crates/pernix-model/src/assignment.rs, crates/pernix-model/src/wire.rs, crates/pernix-store/src/bin/fake-credential-helper.rs, crates/pernix-rules/src/board.rs, crates/pernix-rules/src/transition.rs, crates/pernix-rules/src/lib.rs, crates/pernix-rules/tests/support/mod.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: land every new pin and every crate manifest change of this spec (no later task touches Cargo files), plus the P2 amendments the engine builds on.
  - Refs: design.md "Dependencies (K18)", "Components and Interfaces" > `pernix-model` (P5 amendments), `pernix-rules` (P5 amendment), DE7, "Amendments to merged specs"; requirements R4.12, R11.4; P1 design D1, D3, pin rule; P2 design D3, D9.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - Add every crate of design "Dependencies" to `[workspace.dependencies]` (`=x.y.z`, `default-features = false`, one-line reason; newest release >= 14 days old with `rust-version <= 1.100`, record versions in the PR body). Add normal/dev/optional edges to the six crate manifests exactly as the table says, incl. `pernix-model` feature `ts` (optional `ts-rs`), `pernix-store` feature `fake` + `[[bin]] name = "fake-credential-helper"`, `required-features = ["fake"]`, with a placeholder `fn main() {}` at `crates/pernix-store/src/bin/fake-credential-helper.rs` (task 2 replaces it).
    - `pernix-model`: `Channel` enum (`Ui, CliHuman, CliTerminal, System, Unknown`, kebab serde), `Event.channel`, `History::append(at, actor, channel, key, fp, op)`; serde derives and hand impls (Id, InlineStr, GitSha, ContentHash, Millis) per design; `wire.rs` holds the full wire DTO set of design "Wire (`pernix-model::wire`)" (request, response, view, event, error, system-status types) with serde derives, so task 3 stubs can return them; no ts-rs attributes here (task 9); `size_of::<Event>() <= 128` still asserted.
    - `pernix-rules`: `Ctx.channel`, `Stamp.channel`, every `History::append` call passes it; test support `Ctx` helpers use `Channel::Ui`; all existing P2 tests pass unchanged otherwise.
    - `cargo deny` pure check stays green for model and rules.
    - Gate passes.

- [ ] 2 Store amendments: channel field, source, sweep, credential filter, PROMPTING
  - Deps: 1
  - Files: crates/pernix-store/src/lines.rs, crates/pernix-store/src/index.rs, crates/pernix-store/src/repo.rs, crates/pernix-store/src/remote.rs, crates/pernix-store/src/git.rs, crates/pernix-store/src/error.rs, crates/pernix-store/src/merge.rs, crates/pernix-store/src/lib.rs, crates/pernix-store/src/bin/fake-credential-helper.rs, crates/pernix-store/tests/fixtures/lines.jsonl, crates/pernix-store/tests/credentials.rs, crates/pernix-store/tests/format.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: P3 changes listed in design "Components and Interfaces" > `pernix-store` (P5 amendments) and DE10.
  - Refs: design.md DE10, `pernix-store` amendments table, `PROMPTING` table and its test paragraph (Testing > `credentials.rs`), R13; P3 design D1, D3, D5, D8, D13; requirements R4.12, R9.4, R13.1-R13.4.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `history.jsonl` `"ch"` after `"a"`, missing -> `Channel::Unknown`; `lww` lines `System`; regenerate golden `tests/fixtures/lines.jsonl`.
    - `Index::source(ix) -> u16`; `Repo::sweep_staging(older_than)`.
    - `GitEnv.credential_filter`; network jobs read helpers with `git config --null --get-regexp '^credential\.(.+\.)?helper$'`, then `-c credential.helper=` + re-add of each non-filtered helper with its context; `PROMPTING` constant table (`osxkeychain`, `libsecret`, `gnome-keyring`, `gh` with `EnvSet(["GH_TOKEN","GITHUB_TOKEN"])` bypass over the job's effective env); `StoreError::CredentialsNeeded { remote, op, filtered }` when auth fails after filtering.
    - `fake-credential-helper` bin (records argv and env to a file named after its own file name, answers no credential).
    - `tests/credentials.rs`: git-behaviour test (`-c credential.helper=` clears a URL-scoped helper on this git), table-driven `prompting_table` (one row per entry + control `pernixtest`; gh as `!gh auth git-credential` and `!<abs>/gh auth git-credential`, with `GH_TOKEN`, with `GITHUB_TOKEN`, with neither), coverage test that every `PROMPTING` name has a row. Remote: local HTTP stub on `127.0.0.1:0` answering 401; scratch PATH holds the fake helper copies.
    - Gate passes.

- [ ] 3 Engine, api, daemon module stubs and test support
  - Deps: 2
  - Files: crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/board.rs, crates/pernix-engine/src/verify.rs, crates/pernix-engine/src/channels.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/kind.rs, crates/pernix-engine/src/derived.rs, crates/pernix-engine/src/sched.rs, crates/pernix-engine/src/status.rs, crates/pernix-engine/src/logins.rs, crates/pernix-engine/src/roots.rs, crates/pernix-engine/src/orca.rs, crates/pernix-engine/src/clock.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/listen.rs, crates/pernix-api/src/auth.rs, crates/pernix-api/src/peer/mod.rs, crates/pernix-api/src/peer/macos.rs, crates/pernix-api/src/peer/linux.rs, crates/pernix-api/src/peer/windows.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/sse.rs, crates/pernix-api/src/markdown.rs, crates/pernix-api/src/upload.rs, crates/pernix-api/src/errors.rs, crates/pernix-api/src/headers.rs, crates/pernix-daemon/src/main.rs, crates/pernix-daemon/tests/support/mod.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: compiling stubs with the final signatures of every module (bodies `todo!()`), so tasks 4-10 own disjoint files.
  - Refs: design.md "Components and Interfaces" (engine, api, daemon tables), "Data Models", sequence diagram; P1 test hygiene `crates/pernix-daemon/tests/version.rs`; P3 `crates/pernix-store/tests/support/` Scratch; P4 `fake::FakeRuntime`.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - Every type and fn named in the design tables exists with its signature; `pernixd --version` unchanged.
    - `tests/support/mod.rs`: `Daemon` helper per design Testing intro (scratch dir, `GitEnv`, `FakeRuntime`, fake orca path, UI `127.0.0.1:0`, CLI socket/pipe under scratch, bare remotes, injected `Clock`/`Entropy`, hyper client over TCP/unix/pipe); one smoke test that builds it and is `#[ignore]` until task 10.
    - Gate passes.

- [ ] 4 Engine core: command path, board, derived, events, channels, kinds
  - Deps: 3
  - Files: crates/pernix-engine/src/core.rs, crates/pernix-engine/src/board.rs, crates/pernix-engine/src/derived.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/kind.rs, crates/pernix-engine/src/channels.rs, crates/pernix-engine/src/clock.rs, crates/pernix-engine/src/logins.rs, crates/pernix-engine/src/roots.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: command path, `IndexBoard`, warm pass, derived refresh, identity `seen` diff, event log ring + broadcast, `CHANNELS` table, Op -> kind map, login and repo-root files.
  - Refs: design.md DE1-DE5, DE7, DE9, engine table rows for these files, "Event kinds", "SSE frame", Error Handling table; requirements R1, R2, R3.1-R3.4, R3.9, R4.12-R4.14, R6.7 (engine side), R9.3, R9.5, R10 (engine side: R10.1-R10.6; design carries R10 under DE9 generic command route, "Event kinds" rows `note` and `changes-requested`, R3.9 audience rule and Testing > `notes.rs`).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - Unit tests per design Testing > Unit for `channels.rs`, `kind.rs`, `board.rs` (property test vs `counts_toward_cap`); core tests over scratch repos: apply/save/event order, rejected and save-failure leave state unchanged, `IdCollision` retry, create replay after restart via `creates`, merge-arrived events once per identity (fast-forward shift case).
    - R10 (K25): `AddNote` / `EditNote` / `DeleteNote` / `RequestChanges` go through the command path to P2 rules; `Core::notes` returns number, file, line range, excerpt (those source lines of that attachment version), author, at, body, state, submission id, drafts only to their author; `RequestChanges` emits exactly one `changes-requested` event whose detail names item, attachment, file name, submission id, note count and `read: "pernix item notes <item id> <file name>"`; on a Spec doc the doc gate change shows in the same `Applied` and event, on a custom file no gate change; draft-note events carry `Audience::Author` (R3.9); notes on an old version stay readable by attachment id; Done/Abandoned item -> `ItemTerminal`. Unit tests for each.
    - R9.3, R9.5: post images and `AddAttachment` reference staged hashes and land in one attachment list with origin thread/post.
    - Gate passes.

- [ ] 5 Markdown renderer and uploads
  - Deps: 3
  - Files: crates/pernix-api/src/markdown.rs, crates/pernix-api/src/upload.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: one renderer (sanitize, URL allowlist, attachment images, line spans, cache) and upload checks.
  - Refs: design.md DE11, "Markdown output", api table rows; requirements R8, R9.1, R9.2.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - Sanitizer corpus, line spans for headings/lists/tables/code/footnotes, UI/CLI byte equality, cache cap; magic bytes per type, mismatch, SVG, cap + 1.
    - Gate passes.

- [ ] 6 Actor verification, Orca thread, scheduler, system status
  - Deps: 4
  - Files: crates/pernix-engine/src/verify.rs, crates/pernix-engine/src/orca.rs, crates/pernix-engine/src/sched.rs, crates/pernix-engine/src/status.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: claim rules a/b with `TermIndex`, foreman roots, `Via` consistency, Orca `step` publish, per-repo schedule, System status model.
  - Refs: design.md "Actor resolution (R4)", Orca thread paragraph, Scheduler paragraph, `RepoState`; requirements R4.2-R4.6, R12, R13.3 (`CredentialsNeeded` -> `push-needs-credentials` / `fetch-needs-credentials` with the manual command), R14, R15.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - Unit tests per design for `verify.rs` and `sched.rs` (sweep hourly, `older_than = now - 24 h`); `orca::step` against `FakeRuntime` publishes only on change.
    - Gate passes.

- [ ] 7 Peer classification
  - Deps: 5
  - Files: crates/pernix-api/src/peer/mod.rs, crates/pernix-api/src/peer/macos.rs, crates/pernix-api/src/peer/linux.rs, crates/pernix-api/src/peer/windows.rs, crates/pernix-api/tests/peer_live.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: uid-first ancestry walk, session-leader fallback, Windows basename/install-dir rules, install-dir resolution.
  - Refs: design.md "Peer classification (R4.7-R4.11)", DE6, residual risk paragraph, Testing > `peer/mod.rs` bullets and "Peer live checks"; requirements R4.7-R4.11.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - All injected-table cases of design Testing incl. the four ruling cases by name: `plain_shell_root_login_unreadable_is_human`, `orca_terminal_orca_env_stripped_is_refused`, `foreign_uid_boundary_ends_walk`, `unreadable_is_refused`; install-dir resolution tests; `#[ignore]` `peer_live_chain` printing pid, uid, basename, verdict.
    - `unsafe` only in `peer/macos.rs`, `peer/windows.rs` with file-level allow + reason and `// SAFETY:` per block.
    - Gate passes.

- [ ] 8 Auth, listeners, headers, errors
  - Deps: 6, 7
  - Files: crates/pernix-api/src/auth.rs, crates/pernix-api/src/listen.rs, crates/pernix-api/src/headers.rs, crates/pernix-api/src/errors.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: CLI token, open tokens, sessions, Host/Origin, own accept loops for TCP/unix/pipe with `ConnInfo`, UI rebind retry, security headers, error -> status map.
  - Refs: design.md DE8, DE12, routes notes, error mapping, Daemon data-dir files; requirements R5, R6.5.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - Unit tests per design Testing > `auth.rs`; socket 0600 in 0700 dir, pipe owner-only DACL + reject remote.
    - Gate passes.

- [ ] 9 TS generation from wire DTOs
  - Deps: 4
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/tests/ts.rs, web/src/api/, xtask/src/main.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: add `#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export, export_to = "web/src/api/"))]` to every wire type (task 1 wrote the types and serde derives; change no field), generate `web/src/api/`, drift test, `cargo xtask gen-ts`.
  - Refs: design.md "Wire (`pernix-model::wire`)", Testing > `ts.rs`; requirements R11; P1 D1.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `ts.rs` (feature `ts`) compares generated files with `web/src/api/`, `#[ignore] write_ts` writes them; header line "generated by ... do not edit"; web job (`tsc`, biome) passes on the files.
    - Gate passes.

- [ ] 10 Routes, SSE, daemon wiring
  - Deps: 8, 9
  - Files: crates/pernix-api/src/routes.rs, crates/pernix-api/src/sse.rs, crates/pernix-api/src/lib.rs, crates/pernix-engine/src/lib.rs, crates/pernix-daemon/src/main.rs, crates/pernix-daemon/tests/support/mod.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: route table, SSE replay/resync/keepalive, `pernixd run` start order, shutdown, net thread, Orca thread, scheduler task.
  - Refs: design.md Routes table, "SSE frame", Daemon section; requirements R3.5-R3.8, R5, R6, R7, R9.6, R9.7, R10.2, R10.3 (routes: `GET /api/items/{id}/attachments/{at}/notes`, `/rendered`, note kinds and `RequestChanges` via `POST /api/items/{id}/commands`), R12, R16.4.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - Un-ignore the support smoke test; `/healthz` pre-encoded. (The `nospawn` source test is task 11's.)
    - Route tests: `/healthz` on both listeners without auth returns `app`, `version`, `protocol`, `pid`, `boot`, `ui` and touches no store (R7); notes route returns drafts only to their author and serves excerpts (R10.2); attachment serving headers per R9.6.
    - Gate passes.

- [ ] 11 Integration tests over HTTP
  - Deps: 10
  - Files: crates/pernix-daemon/tests/commands.rs, crates/pernix-daemon/tests/auth.rs, crates/pernix-daemon/tests/actors.rs, crates/pernix-daemon/tests/events.rs, crates/pernix-daemon/tests/attachments.rs, crates/pernix-daemon/tests/notes.rs, crates/pernix-daemon/tests/sync.rs, crates/pernix-daemon/tests/nospawn.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: end-to-end coverage of R17.4 through real listeners.
  - Refs: design.md Testing > Integration (each file's bullet), requirements R17, R9, R10, R15 (assertions below).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `notes.rs` (R10, K25): over HTTP, add/edit/delete notes on a markdown attachment version; drafts invisible to another actor; Request Changes on a Spec doc -> doc gate `changes-requested` in the response and one SSE `changes-requested` event with item, attachment, file, submission, note count and `pernix item notes <id> <file>`; on a custom file -> notes sent, no gate change; agent draft-note events absent from UI streams; new file version keeps old notes readable; Done item -> `ItemTerminal`, reads still work.
    - `sync.rs` also asserts `GET /api/system` repo rows and states (R15.1, R15.2) and that the body holds no token, cookie or session id (R15.3).
    - `nospawn.rs`: fails when `std::process` appears in `crates/pernix-engine/src` or `crates/pernix-api/src`.
    - Every bullet of design Integration for these files; `attachments.rs` 23 h accepted / 25 h `upload-expired`; no real-OS case expects `Human` (design `actors.rs`).
    - Gate passes.

- [ ] 12 Allocation and performance tests
  - Deps: 10
  - Files: crates/pernix-daemon/tests/alloc.rs, crates/pernix-daemon/tests/perf.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: K18 budgets of design Performance table as tests.
  - Refs: design.md "Performance and allocations (K18, R16)", Testing > Performance tests; requirements R16.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - Counting allocator per P2/P3/P4 pattern; exact bounds per row; fan-out N = 1/8/32 equal; release ceilings when `cfg!(not(debug_assertions))`, 10x in debug; print every figure.
    - Gate passes.

- [ ] 13 MT-PEER-1 case file and MT-PEER-2 recorded run
  - Deps: 7, 10
  - Files: docs/test-cases/product/MT-PEER-1-human-terminal-cli.md, docs/specs/2026-11-21-engine-api/mt-peer-2.md
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: write the human's manual case and run MT-PEER-2 for real from this worker's Orca terminal.
  - Refs: design.md Testing > "Peer live checks", Rulings (MT-PEER-1); requirements R4.7-R4.11.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - MT-PEER-1 file: id, marked "human, at first daemon run", preconditions (Terminal.app or iTerm, chain through root-owned `/usr/bin/login`), command `cargo test -p pernix-api --test peer_live -- --ignored --exact peer_live_chain --nocapture`, expected `Outside`, where to record. Do not run it.
    - MT-PEER-2: run the same command from this Orca terminal under the Gate's `env -i` scrub (so `ORCA_*` stripped in the test process); expected `Inside`; paste chain and verdict into `mt-peer-2.md` for the PR body. Not CI.
    - Gate passes.

- [ ] 14 Record measured K18 figures (record-only amendment)
  - Deps: 11, 12
  - Files: docs/specs/2026-11-21-engine-api/design.md
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: record the measured Performance-table figures on this host.
  - Refs: design.md "Performance and allocations", "Amendments to merged specs"; docs/specs/README.md frontmatter rules (approved file: status-only downgrade, edit, coordinator re-flips).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never connect to the live Orca socket, never invoke the real orca, claude, agy or opencode, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No dependency or `Cargo.toml`/`Cargo.lock` change outside task 1. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - Run `cargo test --release -p pernix-daemon --test perf -- --nocapture` and `--test alloc`; status-only edit `approved` -> `pending-review`; add "Measured figures (record-only, <date>)" under Performance with each row's figure; bump `updatedAt`; list them for the PR body. Never flip to `approved`.
    - Gate passes.
