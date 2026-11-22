---
status: approved
createdAt: 2026-11-22T07:53:43Z
updatedAt: 2026-11-22T12:37:36Z
approvedAt: 2026-11-22T07:54:57Z
completedAt: 2026-11-22T12:37:36Z
---

# Tasks: CLI

**Spec ID:** 2026-11-22-cli
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar — parsed by scripts/dag/*.sh in the orca-spec-workflow skill. Checkboxes = plan notation, never ticked. Doc FROZEN once approved; runtime state lives in orca (task-list) and docs/specs/<id>/journal.md.
-->

Shape: 1 → {2, 3, 4} (each depends on 1 only, ≤ 2 live) → (5 ∥ 6) → (7 ∥ 8) → 9 → 10. Max 2 live workers. Task 1 (AM1) is the root; every other task depends on it. Task 4 owns every Cargo file and the stub of every `crates/pernix-cli/src` file; later tasks replace only their own files; shared files (`run.rs`, `lib.rs`, `main.rs`, `wire.rs`, `status.rs`, `routes.rs`) are ordered by Deps. Every task runs isolated (own worktree, base = spec branch). Paths are relative to the repo root.

Gate (every task runs it on its head; every command must exit 0; same flags as `.github/workflows/build.yml` cargo job):

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings
cargo clippy -p pernix-orca --lib --locked -- -D warnings
S=$(mktemp -d); env -i PATH="$HOME/.cargo/bin:/usr/bin:/bin" HOME="$S" USERPROFILE="$S" RUSTUP_HOME="$HOME/.rustup" CARGO_HOME="$HOME/.cargo" cargo test --workspace --locked
S=$(mktemp -d); env -i PATH="$HOME/.cargo/bin:/usr/bin:/bin" HOME="$S" USERPROFILE="$S" RUSTUP_HOME="$HOME/.rustup" CARGO_HOME="$HOME/.cargo" cargo test --workspace --all-features --locked
cargo deny --locked check advisories licenses bans
cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans
cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans
git status --porcelain web/   # must print nothing, except web/src/api/RepoRow.ts from task 3 on
```

`env -i` scrubs the environment (incl. `CLAUDE_CONFIG_DIR`, `ORCA_*`) and gives tests a scratch `HOME`. The CLI suite additionally runs `pernix` with `env_clear()` and a PATH of fakes only (`tests/common`).

- [ ] 1 AM1: wire Deserialize, Cow fields, request Serialize, CmdTag::ALL
  - Files: crates/pernix-model/src/lib.rs, crates/pernix-model/src/actor.rs, crates/pernix-model/src/assignment.rs, crates/pernix-model/src/attachment.rs, crates/pernix-model/src/docs.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/flag.rs, crates/pernix-model/src/history.rs, crates/pernix-model/src/id.rs, crates/pernix-model/src/item.rs, crates/pernix-model/src/note.rs, crates/pernix-model/src/pr.rs, crates/pernix-model/src/qa.rs, crates/pernix-model/src/review.rs, crates/pernix-model/src/status.rs, crates/pernix-model/src/text.rs, crates/pernix-model/src/thread.rs, crates/pernix-model/src/time.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/status.rs, crates/pernix-engine/src/kind.rs, crates/pernix-engine/src/derived.rs, crates/pernix-api/src/errors.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/upload.rs, crates/pernix-api/src/sse.rs, crates/pernix-api/src/lib.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: make every `pernix-model::wire` response type decodable (CLI human output, `--json` round trip) without changing a serialized byte or a P5 budget; lands first, every other task builds on it.
  - Refs: design.md "Data Models" > AM1 (incl. foreman condition), DC5; requirements AM1, R14.2, R14.3; engine-api design "Data Models" > Wire, "Performance and allocations" (measured figures).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; every test that runs `pernix` uses `env_clear()` and a scratch PATH holding only the fake gh/git/opener copies of `fake-tool`; the real URL opener (`open`, `xdg-open`, `rundll32`) is never executed in any test or local check. Never connect to the live Orca socket, never invoke the real orca, claude, agy, opencode or gh, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No `Cargo.toml`/`Cargo.lock` change outside task 4. Never raise a P5 alloc/perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `Deserialize` derive on every `wire` response type and every model type they reach (`Op`, `RuleError` + report types, `Attachment*`, `DocState`, `PrState`, `Dependency`, `AssignmentEnd`, `Pause`, `Flag*`, `Outcome`, ...); hand `Deserialize` for `FlagSet` (array) and `PreSet` (name list) mirroring their hand `Serialize`; `deserialize_with = "unhex_u64"` beside each `serialize_with = "hex_u64"`.
    - Borrowed `&'a T` / `&'a [T]` fields of structured types -> `Cow<'a, ...>` exactly as listed in design AM1 (`own_logins` x3, `Applied.events`, `ItemView.{deps, docs, pr, relates_to}`, `HistoryView.op`, `AttachmentView.media`, `PostView.{images, cites}`, `SubmissionView.notes`, `RunView.cases`, `AssignmentView.{end, pause, worktree_fate}`, `MoveVerdictView::Rejected.error`, `EventDetail` `Op` fields, `ErrorDetail::Rule`); `&'a str` fields stay. Construction sites in engine/api wrap with `Cow::Borrowed` (mechanical, no extra clone).
    - `Serialize` derive on `BoardQuery`, `RenderRequest`, `PushPolicyRequest`, `RepoRequest`, `LoginRequest`, `LoginsRequest` (`SessionExchange` unchanged).
    - `CmdTag::ALL: [CmdTag; COUNT]` in declaration order + unit test `ALL[i] as usize == i`.
    - `crates/pernix-model/tests/wire_roundtrip.rs`: for one populated value of every response type, `serde_json::to_vec` -> `serde_json::Value` -> `T::deserialize(&value)` -> `to_vec` equals the first bytes; includes strings with `\n`, `"`, unicode escapes (DC5).
    - Acceptance 1: `cargo xtask gen-ts` then `git status --porcelain web/` prints nothing (TS byte-equal); `cargo test -p pernix-model --features ts` drift test passes.
    - Acceptance 2: `cargo test --release -p pernix-daemon --test alloc --test perf -- --nocapture` passes with every ceiling unchanged (board read 2 allocations, event append 2 per event, `/healthz` 0, SSE fan-out independent of N, item read, unchanged Orca tick 0, command, warm pass). Paste the printed figures in the task report. Never edit a P5 ceiling; ask instead.
    - Gate passes (all commands exit 0).

- [ ] 2 AM2: pernix-api ROUTES table and its two tests
  - Deps: 1
  - Files: crates/pernix-api/src/routes.rs, crates/pernix-api/src/lib.rs, crates/pernix-daemon/tests/routes.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: route table as data so the CLI parity test reads the daemon's own routes (R4.5).
  - Refs: design.md "Data Models" > AM2; requirements R4.1-R4.5; engine-api design "Routes" table.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; every test that runs `pernix` uses `env_clear()` and a scratch PATH holding only the fake gh/git/opener copies of `fake-tool`; the real URL opener (`open`, `xdg-open`, `rundll32`) is never executed in any test or local check. Never connect to the live Orca socket, never invoke the real orca, claude, agy, opencode or gh, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No `Cargo.toml`/`Cargo.lock` change outside task 4. Never raise a P5 alloc/perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `pub enum On { Both, Ui, Cli }`, `pub struct RouteSpec { method, path, on }`, `pub const ROUTES: &[RouteSpec]` with the 20 rows of the P5 Routes table (`/api/session/token` POST and `/api/session` DELETE `Cli`; `/api/session` POST and `/api/events` GET `Ui`; rest `Both`). `router()` unchanged.
    - Source test in `pernix-api` (`routes.rs` `#[cfg(test)]`): every `.route("<p>"` literal in `routes.rs` names a `ROUTES` path with each method chained for it, and every `ROUTES` row appears there.
    - `crates/pernix-daemon/tests/routes.rs` new test `routes_table_matches_listeners`: per row, a request on each listener; `on` allows -> any answer except `not-found` with id `route`; `on` excludes -> exactly that `not-found`.
    - Gate passes (all commands exit 0).

- [ ] 3 AM4: RepoRow.path, regenerated RepoRow.ts
  - Deps: 1
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-engine/src/status.rs, web/src/api/RepoRow.ts, crates/pernix-daemon/tests/sync.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: System status rows carry the clone's main checkout path so `pernix repo login` reads the right clone (D8).
  - Refs: design.md "Data Models" > AM4; requirements AM4, D8, R12.2; engine-api design R15.2 repo rows.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; every test that runs `pernix` uses `env_clear()` and a scratch PATH holding only the fake gh/git/opener copies of `fake-tool`; the real URL opener (`open`, `xdg-open`, `rundll32`) is never executed in any test or local check. Never connect to the live Orca socket, never invoke the real orca, claude, agy, opencode or gh, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No `Cargo.toml`/`Cargo.lock` change outside task 4. Never raise a P5 alloc/perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `wire::RepoRow.path: &'a str` (main checkout), filled in `pernix-engine` `status.rs` from `Slot.path`; `protocol` stays 1.
    - `cargo xtask gen-ts`; the only change under `web/` is `web/src/api/RepoRow.ts` (`git status --porcelain web/` shows exactly that file). Touch nothing else under `web/` and not the web CI job. W1 runs in parallel: whichever PR merges second rebases and reruns `cargo xtask gen-ts`.
    - `crates/pernix-daemon/tests/sync.rs`: assert `/api/system` repo row `path` equals the scratch clone path.
    - TS drift test (`cargo test -p pernix-model --features ts`) passes with the regenerated file.
    - Gate passes (all commands exit 0).

- [ ] 4 CLI pins, manifests, module stubs, fake-tool, test harness
  - Deps: 1
  - Files: Cargo.toml, Cargo.lock, crates/pernix-cli/Cargo.toml, crates/pernix-cli/src/main.rs, crates/pernix-cli/src/lib.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/src/conn.rs, crates/pernix-cli/src/http.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/exit.rs, crates/pernix-cli/src/spawn.rs, crates/pernix-cli/src/login.rs, crates/pernix-cli/src/media.rs, crates/pernix-cli/src/bin/fake-tool.rs, crates/pernix-cli/tests/common/mod.rs, crates/pernix-cli/tests/deps.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: every dependency and manifest change of this spec plus compiling stubs with final signatures, so tasks 5-9 own disjoint files.
  - Refs: design.md "Components and Interfaces" (file table, Command forms), "Dependencies (K18)", DC2, DC7, DC8, Testing (`fake-tool`, harness); requirements R16.4, R17.1, R17.2; P1 `crates/pernix-cli/tests/version.rs`; P3/P4 fake-bin pattern (`crates/pernix-store/Cargo.toml`, `crates/pernix-orca/Cargo.toml`).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; every test that runs `pernix` uses `env_clear()` and a scratch PATH holding only the fake gh/git/opener copies of `fake-tool`; the real URL opener (`open`, `xdg-open`, `rundll32`) is never executed in any test or local check. Never connect to the live Orca socket, never invoke the real orca, claude, agy, opencode or gh, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No `Cargo.toml`/`Cargo.lock` change outside task 4. Never raise a P5 alloc/perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - Pin `clap` (`std`, `derive`, `help`, `usage`, `error-context`, `default-features = false`) in `[workspace.dependencies]`: newest release >= 14 days old with `rust-version <= 1.100`, one-line reason; record the version in the task report. `pernix-cli` normal deps exactly `pernix-model`, `pernix-orca`, `pernix-svc`, `clap`, `serde`, `serde_json`, `getrandom`; feature `fake`; `[[bin]] fake-tool` `required-features = ["fake"]`; self dev-dep with `fake`; dev-deps mirroring `crates/pernix-daemon/Cargo.toml` (`pernix-api`, `pernix-engine`, `pernix-store`, `pernix-orca` `fake`, `hyper` `client`, `hyper-util`, `http-body-util`, `bytes`, `tokio`, `serde_json`).
    - Stubs for every `src/` file of the design file table with final pub signatures (`run`, `Env`, `Cli`, `FORMS`/`Form`, `plan`/`Plan`/`Step`, `Conn`, `request`/`Head`/`read_body`, `code`, `Prog`/`which`/`run`/`open_url`, login `resolve`, media sniff); bodies `todo!()` where not trivial. `main.rs` keeps the `--version`/`-V` fast path byte-identical; `tests/version.rs` stays green.
    - `src/bin/fake-tool.rs`: persona from `argv[0]` basename (`gh`, `git`, `open`, `xdg-open`, `rundll32`); appends one JSON line `{prog, args, env}` (env: `GH_TOKEN` presence, `GH_PROMPT_DISABLED`) to `<exe dir>/calls.jsonl`; answers from `<exe dir>/<prog>.script` lines `<args joined by space>\t<exit>\t<stdout>`; unknown argv exit 2.
    - `tests/common/mod.rs`: `#[path = "../../../pernix-daemon/tests/support/mod.rs"] mod support;` reuse (adjust the relative path to compile); `fn pernix(d: &Daemon, fakes: &Path, args, extra_env) -> Output` running `env!("CARGO_BIN_EXE_pernix")` with `env_clear()`, scratch `HOME`/`USERPROFILE`, `PATH` = fakes dir only, `--data-dir`; `fn fakes(dir, personas)` copies `fake-tool` (ancestor scan like `fake_orca`) under each persona name (`.exe` on Windows); every run asserts the CLI token string is absent from stdout and stderr.
    - `tests/deps.rs`: `crates/pernix-cli/Cargo.toml` `[dependencies]` keys equal the allowed set (R16.4).
    - Gate passes (all commands exit 0).

- [ ] 5 Transport: discovery, token, connect, watchdog, HTTP, exit codes
  - Deps: 4
  - Files: crates/pernix-cli/src/conn.rs, crates/pernix-cli/src/http.rs, crates/pernix-cli/src/exit.rs, crates/pernix-cli/tests/transport.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: reach the CLI listener, check protocol, read full responses under the timeout contract, map exit codes.
  - Refs: design.md DC1, DC3, DC4, DC6, "Components" (`conn.rs`, `http.rs`, `exit.rs`), Error Handling table, Testing > `transport.rs`; requirements R1, R14.1, R14.4, R15.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; every test that runs `pernix` uses `env_clear()` and a scratch PATH holding only the fake gh/git/opener copies of `fake-tool`; the real URL opener (`open`, `xdg-open`, `rundll32`) is never executed in any test or local check. Never connect to the live Orca socket, never invoke the real orca, claude, agy, opencode or gh, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No `Cargo.toml`/`Cargo.lock` change outside task 4. Never raise a P5 alloc/perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `conn.rs`: `data_dir` (`--data-dir`, else `HOME`/`USERPROFILE` + `.pernix`), listener path (`run/pernixd.sock`; Windows name from `run/pipe`), token (64 hex into stack), connect (unix `UnixStream`; Windows `OpenOptions` read+write + `security_qos_flags(SECURITY_IDENTIFICATION)`, `ERROR_PIPE_BUSY` (231) retried every 10 ms until timeout), `SUN_LEN` overflow -> unreachable with reason. `PROTOCOL` const + test `== pernix_api::PROTOCOL`; test default data dir `== pernix_engine::DataDir::from_home()`.
    - Watchdog (DC6): one thread armed at connect, `AtomicU8 {Armed, Disarmed, Fired}`; watchdog `CAS Armed->Fired` then one stderr line + `exit(3)`; main `CAS Armed->Disarmed` after the last body byte, before any stdout/`-o` byte, parks if it lost.
    - `http.rs`: request head from a stack cursor, bodies `Empty | Json | File(len)` (file via `io::copy`); head parse in a 4 KiB stack buffer (status, case-insensitive `content-length`, `content-type`; missing length or > 4 KiB head -> internal); `read_body` reads exactly `Content-Length` into one presized `Vec` (DC4). `/healthz` first on the keep-alive connection; app/protocol mismatch -> exit 4 before any mutation.
    - `exit.rs`: exhaustive `ErrorKind` -> code table of requirements R15 plus local codes 1-5; unit test per row.
    - `tests/transport.rs`: no daemon -> exit 3 one line naming the path and `pernix daemon status`; stub listener answering `/healthz` `protocol: 999` -> exit 4, stub saw no second request; stub never answers (`--timeout 1`) -> exit 3 with key; stub sends head `Content-Length: 4096` + 2048 bytes then stalls, with `--json` and with `item download -o P` -> exit 3, stdout empty, `P` not created; unit tests for head parse and request golden bytes.
    - Gate passes (all commands exit 0).

- [ ] 6 Command tree, forms table, plans, media; parity test
  - Deps: 4, 2
  - Files: crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/media.rs, crates/pernix-cli/tests/parity.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: every route and every `CmdTag` as a command form, turned into pure `Plan`s; K14 parity enforced.
  - Refs: design.md DC2, DC9, DC10, DC11, "Command forms (flag shapes)" table, composite list, `media.rs`; requirements Command map, R3, R4, R5-R9, R11-R13 (flag shapes); AM2 `ROUTES`.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; every test that runs `pernix` uses `env_clear()` and a scratch PATH holding only the fake gh/git/opener copies of `fake-tool`; the real URL opener (`open`, `xdg-open`, `rundll32`) is never executed in any test or local check. Never connect to the live Orca socket, never invoke the real orca, claude, agy, opencode or gh, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No `Cargo.toml`/`Cargo.lock` change outside task 4. Never raise a P5 alloc/perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `cli.rs`: clap derive tree of every form in design "Command forms" with global `--json`, `--data-dir`, `--timeout` (30 s), `--key` (1-32 `[A-Za-z0-9_-]`); enum flags parsed through each type's serde `Deserialize` from the kebab string (one generic value parser); usage errors print clap's first message line only, exit 2.
    - `forms.rs`: `FORMS` one row per command word path (+ one per `item edit` group) with route and `CmdTag`.
    - `build.rs`: `plan(&Cmd, &Global, &Env) -> Result<Plan, Usage>`; P2 parsers for ids, `GitSha`, `ContentHash`, `LineRange`, `AgentName`, `ModelName`, `IdemKey`; `Via` (no claim -> `cli`, claim -> required `--via verbal|auto-approve`); claim header only when all three `ORCA_*` set and non-empty; `X-Pernix-Agent` only when `PERNIX_AGENT` and `PERNIX_MODEL` both set (D7); composite plans per design list.
    - `media.rs`: magic bytes PNG/JPEG/GIF/WebP, SVG refusal, `.md` -> `text/markdown`, else `application/octet-stream`; `IMAGE_MAX`/`FILE_MAX` pre-check.
    - Unit tests: per `FORMS` row with a tag, sample args -> `Mutate` step on `POST /api/items/{id}/commands` (`/api/items` for `Create`) with body `kind` == tag (R4.6); invalid flag values -> usage; `--key` of 33 chars -> usage; key derivation inputs; media table at limit and +1.
    - `tests/parity.rs` (R4): `ROUTES` rows `on != Ui` each have >= 1 `FORMS` row; `on == Ui` rows equal exactly `{POST /api/session, GET /api/events}` with their reasons; every `CmdTag::ALL` in exactly one row; every `FORMS.route` in `ROUTES`; walk `Cli::command()` leaves <-> `FORMS` (`help`, `--version` local-only); failures name the route, tag or command.
    - Gate passes (all commands exit 0).

- [ ] 7 Run plans, output, wiring; command, claim, upload, notes, markdown, system tests
  - Deps: 5, 6, 3
  - Files: crates/pernix-cli/src/run.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/lib.rs, crates/pernix-cli/src/main.rs, crates/pernix-cli/tests/commands.rs, crates/pernix-cli/tests/claims.rs, crates/pernix-cli/tests/uploads.rs, crates/pernix-cli/tests/notes.rs, crates/pernix-cli/tests/markdown.rs, crates/pernix-cli/tests/system.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: execute plans against the daemon and print `--json` bodies or human text; end-to-end tests of every non-spawning form.
  - Refs: design.md DC4, DC5, DC9-DC11, "Human output" table, Error Handling, Testing (`commands.rs`, `claims.rs`, `uploads.rs`, `notes.rs`, `markdown.rs`, `system.rs`); requirements R2, R3, R5-R11, R14.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; every test that runs `pernix` uses `env_clear()` and a scratch PATH holding only the fake gh/git/opener copies of `fake-tool`; the real URL opener (`open`, `xdg-open`, `rundll32`) is never executed in any test or local check. Never connect to the live Orca socket, never invoke the real orca, claude, agy, opencode or gh, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No `Cargo.toml`/`Cargo.lock` change outside task 4. Never raise a P5 alloc/perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `run.rs`: steps in order over one connection, ids/hashes fed forward (created id, staged hash, resolved attachment id, current doc hash, agent/model fill for `item edit`); keys `<base>` / `<base>-<n>`; composite failure line names created ids/staged hashes and the rerun form; transport loss after a mutation names the key. Login and open steps call `login::resolve` / `spawn::open_url` signatures from task 4 (task 8 fills them).
    - `out.rs`: `--json` = final body + LF, stdout only for daemon bodies (local failures: stderr one line, stdout empty); human formatters per design table decoded via `serde_json::Value` then `T::deserialize(&value)`; markdown source by default, `--html`/render forms print daemon html bytes unchanged; `wire::Error` -> stderr `<kind>: <message>` + detail lines (precondition failures, not-verified reason, handle, data age).
    - `lib.rs`/`main.rs`: `run(args, &Env, stdout, stderr) -> u8`; `Env` read once in `main`.
    - `tests/commands.rs`: every `FORMS` row happy path through the binary + one rejection with its exit code; each `--json` output decoded into its wire type and re-encoded equal (R14.2); same `--key` rerun prints `(replay)`, no new event; composite rerun (`item create --attach a --attach b`, second file removed, rerun with `--key` after restoring it -> create + first attach replay, second applies).
    - `tests/claims.rs`: full fake `ORCA_*` with a fake-runtime terminal -> history channel `cli-terminal`; `PERNIX_AGENT`/`PERNIX_MODEL` set -> model recorded, unset -> `unknown`; partial env -> no claim -> `outside_peer()` -> `cli-human`; `unreadable_peer()` -> exit 13 `peer-unknown`; unknown/stale handle -> exit 13 with data age.
    - `tests/uploads.rs`: image and file at limit and over (exit 17, nothing staged), magic mismatch and SVG (exit 2), `thread open --image` -> post images with origin, `item download` bytes equal, `doc upload`, `review record`, `qa run`.
    - `tests/notes.rs`: `item note` add/edit/delete; `item notes <id> design.md` lines `design.md:3`, `design.md:7-9` + excerpt + body; newest version by name, `--version` older; `request-changes` prints submission, count, gate change, read command; terminal item -> exit 10.
    - `tests/markdown.rs` (R10.3): P5 sanitizer corpus + line-span fixture: `pernix render F` stdout == `html` of `POST /api/render` on the UI listener; `pernix item render` == `.../rendered` on UI; `item show --html` description == `description_html`.
    - `tests/system.rs`: `pernix system` prints every block incl. per-section path and age and repo `path`, needs-credentials command; `repo push`, `repo sync`, `orca read-now`, `daemon status`.
    - Gate passes (all commands exit 0).

- [ ] 8 Spawn sites and login resolution (units)
  - Deps: 4, 3
  - Files: crates/pernix-cli/src/spawn.rs, crates/pernix-cli/src/login.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: the only process spawns of `pernix` (AM3) and storage §5 login resolution in the caller's process.
  - Refs: design.md DC7, DC8, "Login resolution", "Spawn sites (AM3)" incl. foreman condition, Error Handling (`gh` rows); requirements R12, R13, AM3, D6, D8.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; every test that runs `pernix` uses `env_clear()` and a scratch PATH holding only the fake gh/git/opener copies of `fake-tool`; the real URL opener (`open`, `xdg-open`, `rundll32`) is never executed in any test or local check. Never connect to the live Orca socket, never invoke the real orca, claude, agy, opencode or gh, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No `Cargo.toml`/`Cargo.lock` change outside task 4. Never raise a P5 alloc/perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `spawn.rs`: `enum Prog { Gh, Git, Opener }` + `Prog::ALL`; `which(name)` scans `PATH` entries only (Windows `name.exe`), never system dirs; one `Command::new` call site; stdin null; `try_wait` poll 10 ms, kill on timeout (gh 15 s, git 5 s); gh env adds `GH_PROMPT_DISABLED=1`, `GH_NO_UPDATE_NOTIFIER=1`, `NO_COLOR=1`; `open_url` spawns `open` / `xdg-open` / `rundll32 url.dll,FileProtocolHandler <url>` without waiting; missing opener = no-op.
    - `login.rs`: `resolve(spawner, row) -> Result<login, Local>` over a spawner trait: accounts from `gh auth status --hostname github.com --json hosts`; s2 `git -C <path> config --local --get user.name` vs account logins (ASCII case-insensitive); s3 `git -C <path> config --local --get remote.origin.url` -> github.com owner/repo -> per account `gh auth token --hostname github.com --user <l>` then `gh api repos/<o>/<r> --jq .permissions.push` with `GH_TOKEN` in the child env only (token bytes zeroed after); one `true` wins, several -> active if among them else first; s4 active. `gh` missing/failing/no `--json` -> `Local` naming `--login`.
    - Unit tests over a scripted spawner: s2 hit, s3 single/several/none, s4 fallback, non-GitHub remote skips s3, gh failure; source test: `std::process`/`Command::new` appear only in `src/spawn.rs`, exactly one `Command::new`, `Prog::ALL.len() == 3`.
    - Never run the real `gh`, `git` against a real repo, or any real opener; unit tests use the scripted spawner only.
    - Gate passes (all commands exit 0).

- [ ] 9 Login, session, spawned-set integration tests
  - Deps: 7, 8
  - Files: crates/pernix-cli/src/run.rs, crates/pernix-cli/tests/login.rs, crates/pernix-cli/tests/session.rs, crates/pernix-cli/tests/spawned.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: prove login bind, `pernix open` and the AM3 spawn set end to end with fakes only.
  - Refs: design.md DC7, DC8, "Login resolution", "Spawn sites (AM3)", Testing (`login.rs`, `session.rs`, `spawned.rs`); requirements R12, R13, AM3.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; every test that runs `pernix` uses `env_clear()` and a scratch PATH holding only the fake gh/git/opener copies of `fake-tool`; the real URL opener (`open`, `xdg-open`, `rundll32`) is never executed in any test or local check. Never connect to the live Orca socket, never invoke the real orca, claude, agy, opencode or gh, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No `Cargo.toml`/`Cargo.lock` change outside task 4. Never raise a P5 alloc/perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `run.rs`: only wiring fixes needed to connect task 8's `login::resolve` / `spawn::open_url` (no new behaviour).
    - `tests/login.rs`: fake `gh` + fake `git` scripts: s2, s3 (`GH_TOKEN` present only on `gh api` lines of `calls.jsonl`, never in stdout/stderr), s4; `--login` -> no `calls.jsonl`; `gh` absent from the scratch PATH -> exit 5, daemon unchanged; `needs-login` repo joins the board after bind; bound repo -> prints login, no spawn; `logins set` with and without args; P5 `nospawn` test stays green.
    - `tests/session.rs`: `pernix open` with the fake opener persona -> stdout URL, one opener line in `calls.jsonl` with the same URL; `--no-browser` -> no line; no opener on PATH -> exit 0; `session revoke` count.
    - `tests/spawned.rs`: across login and open runs, `calls.jsonl` holds only `gh`, `git config --local --get` and opener lines; runs of every other form leave no `calls.jsonl`.
    - The real opener is never executed: every run uses `tests/common` (scratch PATH of fakes only).
    - Gate passes (all commands exit 0).

- [ ] 10 K18: alloc and perf tests, re-measure with the real binary, record figures, full run
  - Deps: 9
  - Files: crates/pernix-cli/tests/alloc.rs, crates/pernix-cli/tests/perf.rs, docs/specs/2026-11-22-cli/design.md
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: assert the CLI hot-path budgets and record measured figures (record-only amendment).
  - Refs: design.md "Performance and allocations (K18, R16)" (hot-path table, Budgets), Testing > Performance tests; requirements R16.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default). Tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; every test that runs `pernix` uses `env_clear()` and a scratch PATH holding only the fake gh/git/opener copies of `fake-tool`; the real URL opener (`open`, `xdg-open`, `rundll32`) is never executed in any test or local check. Never connect to the live Orca socket, never invoke the real orca, claude, agy, opencode or gh, never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote, bind listeners to loopback on ephemeral ports only. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog (sudo, osascript, security, sfltool). No real user name, home path, private repo name or token-shaped literal in committed files. CI: GitHub refuses the macOS jobs for billing; do not rerun refused jobs. Commits without co-author lines.
  - Worker rules: no subagents or helper workers. Write only files in Files. No `Cargo.toml`/`Cargo.lock` change outside task 4. Never raise a P5 alloc/perf ceiling; if one cannot hold, `orca orchestration ask`. Run the Gate. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps / acceptance:
    - `tests/alloc.rs` (counting allocator, thread-local, file-level `#![allow(unsafe_code)]` with reason): `pernix_cli::run` in-process against the in-process daemon, counting the calling thread after clap parse: `item show --json` <= 10, `item move --json` <= 14, equal counts for a 2 KiB and a 200 KiB item body; clap parse of the largest form (`qa run` with 8 `--case`) <= 1500.
    - `tests/perf.rs`: release ceilings of the design Budgets table (median of 50 spawns each: `--version` <= 5 ms, `item show --json` <= 15 ms, `item move --json` <= 70 ms; in-process `daemon status` CLI side <= 1 ms); prints every figure plus human-mode decode allocations; debug asserts 10x.
    - Run `cargo test --release -p pernix-cli --test alloc --test perf -- --nocapture` on this host; add a "Measured figures (record-only, <date>)" subsection under design.md "Performance and allocations" with each row's measured value and the host. design.md is approved: if the hook blocks the edit, `orca orchestration ask` the coordinator to reopen it; never change a status yourself; change nothing else in design.md.
    - Full run: the whole Gate on the task head, plus `cargo test --release -p pernix-daemon --test alloc --test perf -- --nocapture` (P5 ceilings unchanged); report summed test totals and every command's exit code.
    - Gate passes (all commands exit 0).
