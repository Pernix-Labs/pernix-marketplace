---
status: approved
createdAt: 2026-11-22T07:48:22Z
updatedAt: 2026-11-22T12:26:08Z
approvedAt: 2026-11-22T12:26:08Z
---

# Design: CLI

**Spec ID:** 2026-11-22-cli
**Requirements:** [requirements.md](./requirements.md)

## Overview

`pernix` = one short-lived, single-threaded, blocking process per call. No async runtime, no HTTP crate.

Call = parse args (clap) -> discover data dir -> read `cli.token` -> connect CLI listener (std `UnixStream` / pipe opened as `File`) -> `GET /healthz` (protocol check) -> request(s) on the same keep-alive connection -> read full body, then write it to stdout (`--json`) or decode into `pernix-model::wire` and print text -> exit code from `ErrorKind` table.

Only extra processes: `gh`, `git config --local --get`, URL opener (AM3), each from one module, each resolved on `PATH` only.

## Code Reuse Analysis

### Existing Components to Leverage
- **`pernix-model`**: `CommandKind`, `CreateItem`, `Command*` args, `NewPost`, `NewAttachment`, `MediaType`, `IMAGE_MAX`, `FILE_MAX`; parsers (`parse_idem_key`, id parsers, `GitSha`, `ContentHash`, `LineRange`, `AgentName`, `ModelName`) for flag validation; `wire::*` request DTOs (already `Deserialize`, CLI only serializes them: `Serialize` derive added where missing, AM1) and response DTOs (decode, AM1); `CmdTag` (+ `ALL`, AM1).
- **`serde` value names**: every enum flag (`Status`, `ItemType`, `Effort`, `Until`, `Verdict`, `PrVerdict`, `EndReason`, `DocKind`, `Via`, ...) parsed through its own `Deserialize` from the kebab string (one generic clap value parser over `serde::de::value::StrDeserializer`). No name list duplicated in the CLI.
- **`pernix-api`** (dev-dependency only, P1 D1): `ROUTES` (AM2) for parity, `PROTOCOL` for the protocol-constant test, `start(Opts)` + `Opts.procs` for in-process daemons.
- **`pernix-engine`** (dev-dependency): `DataDir::from_home()` equality test (R1.6).
- **`pernix-daemon/tests/support`**: `Scratch`, `Daemon`, `outside_peer()`, `unreadable_peer()`, `fake_orca()`, `world.rs` helpers (`orca_world`, `one_repo`, `fixture`). Included by `#[path = "../../pernix-daemon/tests/support/mod.rs"] mod support;` from `crates/pernix-cli/tests/`: same relative fixture paths (`CARGO_MANIFEST_DIR/../../tests/fixtures`), no copy, no new crate. Dev-dependencies mirror `pernix-daemon`'s.
- **Fake-binary pattern** (P3 `fake-credential-helper`, P4 `fake-orca`): `pernix-cli` feature `fake`, `[[bin]] fake-tool` `required-features = ["fake"]`, self dev-dependency with `fake`, located by ancestor scan of the test exe.
- **Counting allocator** pattern of `crates/pernix-daemon/tests/alloc.rs` (thread-local count, file-level `#![allow(unsafe_code)]` with reason).
- **P5 markdown corpus** (`crates/pernix-api` markdown tests): same inputs reused for R10.3.
- **`xtask gen-ts`**: regenerates `web/src/api/RepoRow.ts` after AM4; nothing else under `web/` changes.

### Integration Points
- **CLI listener** (P5 design Daemon): `<data>/run/pernixd.sock`; Windows pipe name read from `<data>/run/pipe`; `<data>/cli.token` = 64 hex chars, sent trimmed as `X-Pernix-Token`.
- **Headers** (P5 Actor resolution): `X-Pernix-Terminal`, `X-Pernix-Agent`, `Idempotency-Key`.
- **Routes**: P5 table, unchanged paths and bodies; `RepoRow` gains `path` (AM4).
- **P7**: adds `pernix watch` as a new form in the same table; removes the `GET /api/events` exemption.
- **P11**: extends `item start` with the `worker-start` run (receipt flags stay).
- **P8**: may replace the data-dir default; the CLI calls one function `data_dir()`.

## Architecture

```mermaid
graph TD
  main[main.rs: --version fast path, run, ExitCode]
  cli[cli.rs: clap derive tree]
  tbl[forms.rs: FORMS table: words, route, CmdTag, flag group]
  build[build.rs: parsed args -> Plan of Steps]
  run[run.rs: execute Plan, key derivation, file refs]
  conn[conn.rs: discover, token, connect, watchdog]
  http[http.rs: HTTP/1.1 write, head parse, full body read]
  out[out.rs: --json passthrough, human text]
  exit[exit.rs: ErrorKind -> code]
  spawn[spawn.rs: gh, git, opener]
  login[login.rs: storage §5 resolution]
  model[pernix-model: wire, CommandKind, parsers]
  main --> cli --> build
  tbl --> build
  build --> run --> conn --> http
  run --> out --> exit
  run --> login --> spawn
  run -->|pernix open| spawn
  build & out & login --> model
```

One round trip (`pernix item move it_x --to qa --json`):

```mermaid
sequenceDiagram
  participant P as pernix
  participant D as pernixd CLI listener
  P->>P: clap parse, Plan [Command Move]
  P->>P: data_dir, read cli.token (stack buf), key = random 22 chars
  P->>D: connect (unix socket / pipe), arm watchdog
  P->>D: GET /healthz (keep-alive)
  D-->>P: {app, protocol, ...} decoded borrowed from stack buf
  P->>P: app == "pernix" && protocol == PROTOCOL else exit 4
  P->>D: POST /api/items/it_x/commands, token, claim?, Idempotency-Key, body
  D-->>P: status + Content-Length + wire::Applied
  P->>P: read full body into presized Vec, disarm watchdog (CAS)
  P->>P: write body + LF to stdout, exit 0 (or ErrorKind code)
```

### Design decisions

- **DC1 Blocking std I/O, hand-written HTTP/1.1 client, no tokio/hyper.** Requests are fixed-shape (method, path, ≤ 6 headers, `Content-Length` body); responses from P5 always carry `Content-Length` (bodies are built in full; SSE is not reachable from the CLI). ~150 lines in `http.rs`. Rejected: `hyper` client + tokio `current_thread` (runtime init, more allocations per request, larger binary, no gain for one request), `ureq` (no unix socket or pipe transport).
- **DC2 clap derive** (P1 pin row). Measured on a 60-subcommand mock (below): 72 µs, ≤ 897 allocations per parse. Gives per-command `--help` (R Usability) and the subcommand tree the parity test walks. Rejected: `lexopt` (hand-written help for ~60 forms). Usage errors print clap's first message line only and exit 2 (keeps P1 `tests/version.rs`: one stderr line, code 2). `pernix --version` / `-V` keep the existing pre-clap fast path.
- **DC3 Protocol check = `/healthz` first, same connection.** Costs one extra round trip (~12 µs socket + 13 ns daemon, P5 measured) and needs no API change. Rejected: protocol response header (amends every P5 response, R1.5 then only checkable after a mutation was sent). `PROTOCOL` is a CLI const; a test asserts it equals `pernix_api::PROTOCOL`.
- **DC4 Full body before any output byte.** After the head is parsed, the whole body is read into one `Vec` allocated once at exactly `Content-Length` (never grows: 1 allocation for any body size, R16.2 buffer rule = "one buffer, presized, no growth"). Only then is the watchdog disarmed (DC6) and the first stdout/`-o` byte written. So a timeout or transport loss can never leave a partial body on stdout or in the `-o` file (R14.1, R14.4). `--json` writes that buffer unchanged + LF; human mode decodes it (DC5). Memory peak = one body: ≤ 1 MiB JSON (P5 cap), ≤ `IMAGE_MAX` for `item download`. Rejected: `io::copy` straight to stdout (0 body allocations, but a mid-stream timeout leaves a partial wire body with exit 3).
- **DC5 Human decode via `serde_json::Value`, then `T::deserialize(&value)`.** `&'de Value` hands out borrowed `&str` for every string, escaped ones included, so wire `&'a str` fields stay as they are (direct `from_slice` into `&'a str` fails on any escaped string: titles, bodies with `\n`). Costs one allocation per JSON node, human mode only (not the hot path, printed by the perf test, not asserted). Fields serde cannot borrow at all (`&'a [T]`, `&'a T` of structured types) become `Cow<'a, …>` (AM1).
- **DC6 One watchdog thread for the request timeout, all OSes.** Armed at connect; covers connect, every request write, response head and full body read of every step. State `AtomicU8 { Armed, Disarmed, Fired }`: the watchdog wakes at the deadline and does `CAS Armed -> Fired`, and only on success prints its one stderr line and calls `exit(3)`; the main thread does `CAS Armed -> Disarmed` after the last body is fully read and before writing any stdout or `-o` byte, and on failure (watchdog won) parks until the exit lands. Exactly one side wins, so exit 3 always means stdout is empty. Output writing after disarm is not under the timeout (a blocked stdout reader is the caller's choice). Same code path on unix and Windows (pipe `File` has no read timeout), so macOS/Linux runs exercise the Windows path. Cost: one thread spawn (~15 µs, counted in the budget). Rejected: socket timeouts on unix + watchdog on Windows (two paths, Windows untested locally).
  Record-only: `gh`/`git` spawns run with the watchdog disarmed (each under its own kill deadline); the re-arm after them gets only the remaining budget, so daemon I/O before and after a spawn shares one `--timeout`.
- **DC7 Programs resolved on `PATH` only.** `spawn::which(name)` scans `PATH` entries (Windows: `name.exe`), never system dirs, and runs the absolute path. With a scratch-only `PATH`, a test can never reach the real `gh`, `git`, `open`, `xdg-open` or `rundll32` (Windows `CreateProcess` would otherwise search `System32` before `PATH`). Missing opener = "no opener" (R13.1); missing `gh` = exit `local` (R12.4).
- **DC8 Every CLI test runs `pernix` with `env_clear()` and `PATH` = one scratch dir of fakes.** Fakes record each invocation; any spawn of another program fails with not-found and the test sees it. This is the "nothing else spawned" proof of AM3, together with the source test (Testing).
- **DC9 Composite plans are data.** `build.rs` turns parsed args into `Plan { steps: [Step; ≤ N] }`, `Step = Read(route) | Upload(path) | Mutate(route, body-template)`. Pure: unit tests assert route, tag and body per form without a daemon (R4.6). `run.rs` executes steps in order, feeding ids/hashes from earlier steps (created item id, staged hash, resolved attachment id, current doc hash).
- **DC10 Keys.** Base key = `--key K` (1-32 `[A-Za-z0-9_-]`, else usage) or 16 bytes `getrandom` base64url (22 chars, stack). Single-mutation plans send the base key. Plans with several mutations send `<base>-<n>` for mutation `n` (1-based, ≤ 999), so the same `--key` replays the done prefix (R3.2). Uploads are not keyed (staging is content-addressed, a re-upload yields the same hash).
- **DC11 File refs.** `at_<10 hex>` used as is; otherwise one `GET /api/items/{id}` and the newest `AttachmentView` (max `at`, then list order) whose `name` equals the argument; `--version <at>` overrides. `notes`, `note`, `request-changes`, `render` require `media == markdown` (else `bad-request`-style usage error, exit 2).

## Components and Interfaces

### `crates/pernix-cli`

| File | Purpose |
|---|---|
| `src/main.rs` | `--version`/`-V` fast path (unchanged bytes); else `pernix_cli::run(std::env::args_os(), &Env::from_os(), &mut stdout, &mut stderr) -> u8` |
| `src/lib.rs` | `run`, `Env { home, userprofile, path, orca_terminal_handle, orca_pane_key, orca_worktree_id, pernix_agent, pernix_model }` (read once; tests pass their own) |
| `src/cli.rs` | clap derive: `Cli { global: Global, cmd: Cmd }`, `Global { json, data_dir, timeout (30 s), key }`, groups `item thread doc review qa pr repo logins session orca system daemon open render` |
| `src/forms.rs` | `pub const FORMS: &[Form]`, `Form { words: &[&str], route: Option<(&str, &str)>, tag: Option<CmdTag>, group: Option<&str> }`; one row per command word path, plus one per `item edit` flag group |
| `src/build.rs` | `fn plan(&Cmd, &Global, &Env) -> Result<Plan, Usage>`; flag parsing via model parsers; `Via` choice (R6.3) |
| `src/run.rs` | executes `Plan`; key derivation (DC10); file refs (DC11); composite failure report (R5.2) |
| `src/conn.rs` | `data_dir(&Env)` (`--data-dir`, else `HOME`/`USERPROFILE` + `.pernix`); `listener(&Path)`; `token(&Path) -> [u8; 64]`; `connect() -> Conn` (unix `UnixStream`; Windows `OpenOptions` read+write, `security_qos_flags(SECURITY_IDENTIFICATION)`, `ERROR_PIPE_BUSY` (231) retried every 10 ms until timeout); watchdog (DC6) |
| `src/http.rs` | `request(&mut Conn, Method, path, &Headers, Body) -> Head` (`Body = Empty | Json(&[u8]) | File(&mut File, len)`); head parsed from a 4 KiB stack buffer (status, `content-length`, `content-type`); `read_body` (exactly `Content-Length` bytes into one presized `Vec`) |
| `src/out.rs` | `--json` passthrough + LF; human formatters per response type (table below); error lines |
| `src/exit.rs` | `fn code(ErrorKind) -> u8` exhaustive (R15); local codes |
| `src/spawn.rs` | the only `std::process` user: `enum Prog { Gh, Git, Opener }`, `which`, `run(Prog, args, env_add, timeout) -> Output` (stdin null; `try_wait` poll every 10 ms; kill on timeout), `open_url(url)` (spawn, no wait) |
| `src/login.rs` | storage §5 steps 2-4 over `spawn` (below) |
| `src/media.rs` | magic bytes (PNG `89 50 4E 47 0D 0A 1A 0A`, JPEG `FF D8 FF`, GIF `GIF87a`/`GIF89a`, WebP `RIFF....WEBP`), SVG refusal, `.md` -> `text/markdown`, else `application/octet-stream`; size pre-check vs `IMAGE_MAX`/`FILE_MAX` |
| `src/bin/fake-tool.rs` | feature `fake`: test fake for `gh`, `git`, `open`, `xdg-open`, `rundll32` (Testing) |

### Command forms (flag shapes)

Global: `--json`, `--data-dir P`, `--timeout S`, `--key K` (mutating forms). `F` = path, `-` = stdin. Enum values = serde kebab names. `<file>` = File ref.

| Form | Flags -> request |
|---|---|
| `item create` | `--type` `--title` `--project` `--repo` (required), `--status draft\|planned` (default `draft`), `--description-file F`, `--agent`, `--model`, `--effort`, `--auto-approve <docs\|none>`, `--auto-merge`, `--relates-to ID`…, `--quote`, `--attach F`… -> `CreateItem`, then per `--attach` upload + `AddAttachment` |
| `item list` | `--project`, `--repo` -> `GET /api/board` |
| `item show <id>` | `--html` -> `GET /api/items/{id}` |
| `item move <id>` | `--to` (required), `--reason`, `--quote`, `--superseded-by`, `--pr` -> `Move` |
| `item start <id>` | `--human`, or `--dispatch --task --worktree --handle --agent --model`; `--capacity-override R` -> `Start` (`foreman: false`, daemon derives) |
| `item override <id>` | `--reason` -> `Override` |
| `item edit <id>` | `--title`; `--description-file F`; `--agent`/`--model` (`none` clears; one given -> other filled from current item, one read); `--effort <e\|none>`; `--type` -> one command per group, order Title, Description, AgentModel, Effort, Type |
| `item dep add\|rm <id> <target>` | `--until start\|implement\|merge` (add, default `start`) |
| `item skips <id>` | `--skip <stages\|none>` `--reason` -> `SetSkips` |
| `item auto-approve <id> <docs\|none>` | -> `SetAutoApprove` |
| `item auto-merge <id> on\|off` | -> `SetAutoMerge` |
| `item attach <id> F` | upload + `AddAttachment` |
| `item upload <id> F` | -> uploads route, prints `Staged` |
| `item download <id> <file>` | `-o P`, `--version` -> bytes to `P` or stdout; `--json` = usage error |
| `item render <id> <file>` | `--version` -> `.../rendered`; human prints `html` field bytes |
| `item notes <id> <file>` | `--version`, `--html` -> `.../notes` |
| `item note <id> [<file>]` | `--lines A-B --body-file F` (add, needs `<file>`) \| `--edit NOTE --body-file F` \| `--delete NOTE` |
| `item request-changes <id> <file>` | `--version` -> `RequestChanges` |
| `item branch <id> <name>`, `item pushed <id> <sha>` | -> `RecordBranch`, `RecordPush` |
| `item cleanup <id>` | `--fate removed\|kept:<why>`… (record order) -> `RecordCleanup` |
| `item end <id>` | `--reason done\|dropped\|failed\|superseded`, `--cause` -> `EndAssignment` |
| `item pause <id>`, `item resume <id>` | pause: `--sha`, `--note` |
| `item ruling <id>` | `--quote` -> `RecordRuling` |
| `doc upload <id> <doc> F` | upload + `UploadDoc` |
| `doc submit <id> <doc>` | -> `SubmitDoc` |
| `doc approve <id> <doc>` | `--hash` (default: hash of `DocState.current` from one item read), `--via verbal\|auto-approve` (required iff a claim is sent; no claim -> `cli`), `--quote` |
| `thread open <id>` | `--body S` \| `--body-file F`, `--needs-reply`, `--cite ID`…, `--image F`… -> uploads + `OpenThread` |
| `thread reply <id> <thread>` | same post flags -> uploads + `Reply` |
| `thread resolve <id> <thread>` | `--note` ; `thread reopen <id> <thread>` |
| `review record <id> F` | `--verdict pass\|changes-requested` -> upload + `RecordReview` |
| `qa cases <id> F` | `--path P`… -> upload + `RecordQaCases` |
| `qa case-review <id> F` | `--verdict` -> upload + `RecordCaseReview` |
| `qa run <id> F` | `--head SHA`, `--case NAME=pass\|blocked\|fail:code\|fail:case\|fail:env`…, `--waive NAME=FOLLOWUP:REASON`… -> upload + `RecordRun` |
| `qa waive <id>` | `--run N --case NAME --follow-up ID --reason R` -> `WaiveCase` |
| `pr grant-merge\|revoke-merge <id>` | -> `GrantMerge`, `RevokeMerge` |
| `pr ci <id>` | `--head SHA --ci pending\|green\|red:own\|red:infra\|red:flake` |
| `pr conflict <id> on\|off`, `pr merged <id> <sha>`, `pr verdict <id> <v>` | -> `RecordConflict`, `RecordMerged`, `RecordVerdict` |
| `repo push <repo> on\|off`, `repo sync <repo>` | push-policy, sync routes |
| `repo login <repo>` | `--login L` -> login route (Login resolution) |
| `logins set [L…]` | -> `PUT /api/logins`; no args -> every gh account |
| `orca read-now`, `system`, `daemon status`, `session revoke` | their routes |
| `open` | `--no-browser` -> token route, print URL, opener |
| `render F` | `--item ID` -> `POST /api/render`; prints `html` bytes |

Composite forms (DC9): `item create --attach`, `item attach`, `item edit` (≥ 2 groups or agent/model fill), `item notes|note|request-changes|render|download` by name, `doc upload`, `doc approve` without `--hash`, `thread open|reply --image`, `review record`, `qa cases|case-review|run`, `repo login` (system read).

### Human output

| Response | Text |
|---|---|
| `Board` | one line per entry: `id  type  status  age  title  [assignee · model]  flags(kind age)…  [ro]`; `error` entries end with `! <error>` |
| `ItemView` | header block (id, type, status since, title, project/repo/login, agent/model/effort, assignee); `Description` (source; `--html` -> `description_html` bytes); deps; attachments (`at_… name size kind origin`); docs + gates; review/QA/PR; assignments; threads (`t_… open\|resolved`, posts with author, time, source); history (`UTC time  actor  channel  kind`); flags; moves (`to: allowed\|needs …\|rejected: …`) |
| `Applied` | one line per `EventView.summary`; `(replay)` suffix when `replayed`; create prints the new id first |
| `Notes` | per note: `<file>:<from>[-<to>]  #<n>  <author>  <time>  <state>`, excerpt lines prefixed `> `, then body source (`--html`: `body_html`) |
| `Staged` | `hash size [lines] media` |
| `SystemStatus` | blocks daemon / orca (state, versions, CLI-routed `method (reason, floor Ns)`, sections `name path age`) / sync / repos (`name project login push fetch items state`, needs-credentials adds `  run: <command>`) |
| `Health` | `pernix <version> protocol <n> pid <pid> boot <hex> ui <state>` |
| others | one line from their fields |
| `wire::Error` (stderr) | `<kind>: <message>`, then detail lines: `PreconditionReport` failures one per line; `not-verified` reason, handle, `data age Ns` |

Times: ages (`45s`, `12m`, `6h`, `3d`) against `Board.at` / local clock for since/flag fields; history and post times UTC ISO 8601 to the second. No colour, no control codes.

### Login resolution (`login.rs`, R12)

```
repo login <repo> [--login L]
  L given            -> POST /api/repos/login {repo, login: L}
  GET /api/system -> row (repo) else not-found exit 16
  row.login is Some  -> print "bound: <login>", exit 0 (no gh, no POST)
  accts = gh auth status --hostname github.com --json hosts     (login, active per account)
  s2: name = git -C <row.path> config --local --get user.name;  acct with login == name (ASCII case-insensitive)
  s3: url  = git -C <row.path> config --local --get remote.origin.url; if github.com owner/repo:
        per acct: tok = gh auth token --hostname github.com --user <login>
                  gh api repos/<owner>/<repo> --jq .permissions.push   (env GH_TOKEN=tok)
        exactly one "true" -> it; several -> the active one if among them, else first in gh order
  s4: active acct
  -> POST /api/repos/login {repo, login}
logins set (no args) -> PUT /api/logins {logins: all accts}
```

`gh` env additions: `GH_PROMPT_DISABLED=1`, `GH_NO_UPDATE_NOTIFIER=1`, `NO_COLOR=1`; stdin null; timeout 15 s per call; `git` timeout 5 s, `--local` only (never reads `~/.gitconfig`). Token bytes live only in the child env of the `gh api` call and are zeroed after (`Vec` overwritten). `gh` without `auth status --json` (older than the version that added it) -> exit `local` naming `--login`.

### Spawn sites (AM3)

| `Prog` | Command | Forms |
|---|---|---|
| `Gh` | `gh auth status …`, `gh auth token …`, `gh api …` | `repo login` (no `--login`), `logins set` (no args) |
| `Git` | `git -C <path> config --local --get <key>` | `repo login` s2, s3 |
| `Opener` | macOS `open <url>`, Linux `xdg-open <url>`, Windows `rundll32 url.dll,FileProtocolHandler <url>` | `open` without `--no-browser` |

The opener gets the one-time URL in argv (visible only to the same user; it expires in 60 s, one use). Nothing else spawns.

Only `pernix open` without `--no-browser` opens a URL, through `spawn.rs` `Prog::Opener`; it is the only code path in `pernix` that can show a window. Foreman condition (design approval): the real opener program is never executed in any test or local check; only `fake-tool` under the opener's name runs (DC7, DC8).

## Data Models

### Amendments (AM1-AM4, accepted at requirements; exact shape)

**AM1 `pernix-model`**
- `Deserialize` derive on every `wire` response type and every model type they reach (`Op`, `RuleError` and its report types, `Attachment*`, `DocState`, `PrState`, `Dependency`, `AssignmentEnd`, `Pause`, `Flag*`, `Outcome`, …). Hand `Deserialize` for `FlagSet` (array) and `PreSet` (name list), mirroring their hand `Serialize`; `deserialize_with = "unhex_u64"` beside `serialize_with = "hex_u64"`.
- Field changes, borrowed reference -> `Cow<'a, T>` (serialize identical; ts-rs maps `Cow<T>` as `T`): `own_logins` (3 types), `Applied.events`, `ItemView.{deps, docs, pr, relates_to}`, `HistoryView.op`, `AttachmentView.media`, `PostView.{images, cites}`, `SubmissionView.notes`, `RunView.cases`, `AssignmentView.{end, pause, worktree_fate}`, `MoveVerdictView::Rejected.error`, `EventDetail` `Op` fields, `ErrorDetail::Rule`. Construction sites in `pernix-engine`/`pernix-api` wrap in `Cow::Borrowed` (mechanical). `&'a str` fields unchanged (DC5).
- `Serialize` derive on request DTOs the CLI sends that lack it (`BoardQuery`, `RenderRequest`, `PushPolicyRequest`, `RepoRequest`, `LoginRequest`, `LoginsRequest`; `SessionExchange` stays as is, CLI never sends it).
- `CmdTag::ALL: [CmdTag; COUNT]`, order of declaration, test `ALL[i] as usize == i`.
- Proof: `cargo test -p pernix-model --features ts` drift test passes with no change under `web/` from AM1; round-trip test (Testing).
- Foreman condition (design approval): AM1 is its own task and lands first. Acceptance = TS byte-equality (no change under `web/` from AM1) + the P5 alloc and perf tests (`crates/pernix-daemon/tests/alloc.rs`, `perf.rs`) passing with their ceilings unchanged: board read 2 allocations, event append 2 per event, `/healthz` 0, SSE fan-out independent of N, and every other P5 row. A P5 ceiling is never raised to fit AM1; if one cannot hold, the implementer asks the coordinator.

**AM2 `pernix-api`**
```rust
pub enum On { Both, Ui, Cli }
pub struct RouteSpec { pub method: &'static str, pub path: &'static str, pub on: On }
pub const ROUTES: &[RouteSpec] = &[ /* 20 rows = P5 Routes table; session token/revoke Cli, exchange and events Ui */ ];
```
`router()` unchanged. Two tests keep table and router equal: (a) source test in `pernix-api`: every `.route("<p>"` literal in `routes.rs` names a `ROUTES` path and each method listed for it, and vice versa; (b) `crates/pernix-daemon/tests/routes.rs`: per row, request on each listener; `on` allows -> any answer except `not-found` with id `route`; `on` excludes -> exactly that `not-found` (what `only()` and `fallback` answer).

**AM3 P1 D4**: `pernix-cli` spawns exactly `Prog::{Gh, Git, Opener}` from `src/spawn.rs` (tests below). P1 crate table row `pernix-cli` "may spawn": `via orca, svc` -> `via orca, svc; gh, git config, URL opener (P6 spawn.rs)`.

**AM4 `wire::RepoRow.path: &'a str`** (main checkout), filled by `pernix-engine` `status.rs` from `Slot.path`; `protocol` stays 1 (additive). `cargo xtask gen-ts` rewrites `web/src/api/RepoRow.ts` only; the PR diff under `web/` is that one file. Whichever of P6 / W1 merges second rebases and reruns `cargo xtask gen-ts`.

### CLI-internal

```rust
enum Step { Read(Route), Upload { item: Ref, path: PathBuf }, Mutate { route: Route, body: BodyT } }
struct Plan { steps: Vec<Step> }   // 1 allocation, counted below
struct Head { status: u16, len: u64, json: bool }
enum Local { Usage, Unreachable, Protocol, Local, Internal }   // exit 2, 3, 4, 5, 1
```

## Performance and allocations (K18, R16)

Measured inputs (record, 2026-11-22, Apple M1 Pro, macOS 27.2, release `lto=thin`, `codegen-units=1`, scratch bench outside the repo):

| Probe | Result |
|---|---|
| `/usr/bin/true` spawn+exit via harness (median of 300) | 2.32 ms |
| std-only `--version` binary (median of 300) | 3.01 ms, 9 allocations (std runtime init) |
| clap 4.6.9 derive, 60-subcommand mock, `item show it_… --json` | process 2.87 ms (within noise of std-only); parse 72 µs mean of 1000; 849-897 allocations |
| unix socket connect + 90 B request + 2 KiB response (median of 1000) | 11-12 µs, p99 25-28 µs, 1 allocation (path `CString`) |
| P5 daemon side (engine-api measured figures) | `/healthz` 13 ns, item read 0.34 ms, command 12.2 ms |

Hot path, our code, after clap parse (`item show <id> --json`):

| Step | Allocations | Why |
|---|---|---|
| data dir | 2 | `HOME` `OsString`, `PathBuf::join` |
| token | 1 | path join; contents into `[u8; 64]` stack |
| listener path | 1 | join (Windows: + read of `run/pipe` into stack) |
| connect | 1 | std `CString` of the socket path (Windows: UTF-16 path `Vec`) |
| watchdog | ≤ 3 | thread spawn (`Thread` handle, name-less, stack via mmap not counted) |
| healthz | 0 | request head written from a stack `[u8; 1024]` cursor; body ≤ 256 B into stack, `Health` borrowed |
| request | 0 | head from stack cursor; GET has no body |
| response | 1 | head into 4 KiB stack buffer; body into one `Vec` of exactly `Content-Length` (DC4), no growth |
| plan | 1 | `Plan.steps` `Vec` |
| **total** | **≤ 10** | count independent of body size (one presized body buffer) |

`item move <id> --to qa --json`: + `Box<str>` per string flag (reason, quote) + 1 body `Vec` (reserve 256) -> **≤ 14**. Key: stack. Human mode: + one per JSON node (DC5) + formatting `String`s; printed only.

Budgets (release, this host; CI debug asserts 10x):

| Metric | Budget | Basis |
|---|---|---|
| `pernix --version` wall, median of 50 spawns | ≤ 5 ms | 3.01 ms measured |
| clap parse, largest form (`qa run` with 8 `--case`) | ≤ 1500 allocations, ≤ 300 µs | 897 / 72 µs on mock |
| post-parse allocations, `item show --json` | ≤ 10 | table |
| post-parse allocations, `item move --json` | ≤ 14 | table |
| CLI-side time, `pernix daemon status` in-process via `run` (daemon side 13 ns) | ≤ 1 ms | 2 × 12 µs socket + parse + thread spawn |
| `pernix item show <id> --json` wall vs test daemon, median of 50 | ≤ 15 ms | ~3 ms spawn + 0.34 ms read |
| `pernix item move … --json` wall, median of 50 | ≤ 70 ms | P5 command ≤ 50 ms ceiling + spawn |

Implementation re-measures every row with the real binary and records the figures here as a record-only amendment and in the PR body (P4/P5 practice).

### Measured figures (record-only, 2026-11-22)

Host: Apple M1 Pro, macOS 27.2.1, rustc 1.100.0, release. `cargo test --release -p pernix-cli --test alloc --test perf -- --nocapture` (task 10).

Prerequisite: `cargo build --release -p pernix-orca --features fake --bin fake-orca` (the test daemon spawns the release `fake-orca`).

| Metric | Budget | Measured |
|---|---|---|
| `pernix --version` wall, median of 50 spawns | ≤ 5 ms | 2.46 ms |
| clap parse, `qa run` with 8 `--case` | ≤ 1500 allocations, ≤ 300 µs | 1036 allocations (61 reallocs), 81 µs mean of 1000 |
| post-parse allocations, `item show --json` | ≤ 10 | 9 (2 reallocs), equal for a 3.4 KiB and a 206 KiB body |
| post-parse allocations, `item move --json` | ≤ 14 | 13 (2 reallocs), `--reason` and `--quote` set |
| CLI-side time, `pernix daemon status` in-process via `run` | ≤ 1 ms | 146 µs median of 50 (incl. clap parse) |
| `pernix item show <id> --json` wall, median of 50 | ≤ 15 ms | 3.28 ms |
| `pernix item move … --json` wall, median of 50 | ≤ 70 ms | 15.7 ms |

`item show --json` per step: plan 1, data dir 1 (`--data-dir`), listener 1, token 1, watchdog 4 (`Arc` state 1, thread spawn 3), response body 1. Key (keyed plans only), watchdog line and request path live on the stack. `item move --json` adds 4 (string flags, request body, idempotency key). Human mode (printed only): 216 post-parse allocations, 205 above `--json` (decode + formatting).

libtest output capture adds 2 allocations to every `thread::spawn` on the spawning thread (11 for `item show` when captured). The real binary has no capture, so `alloc.rs` runs the hot-path rows in a child of the test binary with `--nocapture`. P5 daemon `alloc` and `perf` rows unchanged and green.

## Error Handling

### Error Scenarios

| Scenario | Handling | Exit / output |
|---|---|---|
| Socket/pipe missing, refused, `ERROR_PIPE_BUSY` past timeout | `Local::Unreachable` | 3: `pernixd not reachable at <path>; check: pernix daemon status` |
| Socket path over `SUN_LEN` (104 B macOS, 108 Linux) | std `InvalidInput` -> unreachable with reason | 3: `… socket path too long (<n> bytes)` |
| Any other connect or token error (a sandbox denying the connect: `PermissionDenied`) | `Local::Unreachable` | 3: `pernixd not reachable at <path>: <reason>; next: …` (amended 2026-12-07, v0.0.8 e2e R4-5) |
| Token file missing or not 64 hex | unreachable (daemon not initialized) | 3 |
| Watchdog fires (connect through last body byte) | wins the CAS, `exit(3)` from watchdog thread; stdout and `-o` file untouched (DC4, DC6) | 3: `no answer within <S>s`; mutating: `; rerun with --key <K>` |
| Transport loss after a mutation was sent | same line with key | 3 |
| `/healthz` protocol or app differs | stop before any mutation | 4: `protocol mismatch: pernix <a>, pernixd <b>` |
| HTTP ≥ 400 with JSON `wire::Error` | decode kind | table code; `--json` prints body |
| HTTP status/body not decodable | `Local::Internal` | 1 |
| Rule rejection | report lines | 10 |
| `not-verified` | reason, handle, data age | 13 |
| Local file unreadable/unwritable | `Local::Local` | 5 |
| Upload over limit, SVG, non-image `--image` | before sending | 17 (size), 2 (type) |
| `gh` missing / not logged in / `--json` unsupported / timeout | nothing sent | 5: `… ; pass --login <login>` |
| Composite step `n` fails | prior steps stay; stderr names created ids / staged hashes and the rerun form | code of step `n` |
| File name matches no attachment | | 16 |
| Opener missing or fails | URL already printed | 0 |
| Partial `ORCA_*` env | no claim; daemon decides | daemon's answer |

## Testing Strategy

Every test that runs the binary: `Command::new(env!("CARGO_BIN_EXE_pernix"))`, `env_clear()`, `HOME`/`USERPROFILE` = scratch home, `PATH` = scratch `bin` holding only fakes (DC8), `--data-dir` = the in-process daemon's data dir. Claim cases add fake `ORCA_*`/`PERNIX_*` values only to that child. Daemon: `support::Daemon` with `procs = outside_peer()` (claim-less -> `cli-human`) or `unreadable_peer()` (refusal), P4 fake runtime, scratch repos and local bare remotes (R17.1, R17.2).

**`fake-tool`** (feature `fake`): `argv[0]` basename picks the persona (`gh`, `git`, `open`, `xdg-open`, `rundll32`). Appends one JSON line `{prog, args, env: {GH_TOKEN?, GH_PROMPT_DISABLED?}}` to `$FAKE_DIR/calls.jsonl` (`FAKE_DIR` = dir of the exe), answers from `$FAKE_DIR/<prog>.script`: lines `<args joined by space>\t<exit>\t<stdout>`; unknown argv -> exit 2. Copied by tests under each persona name (`.exe` on Windows). Never a real program.

### Unit Testing (`src/*`, pure)
- `exit.rs`: every `ErrorKind` -> its code (exhaustive match), local codes.
- `build.rs`: per `FORMS` row with a `CmdTag`, sample args -> `Plan` whose `Mutate` step targets `POST /api/items/{id}/commands` (or `/api/items` for `Create`) and whose body `kind` equals the tag (R4.6); usage errors per invalid flag (bad id, `IdemKey`, `LineRange`, `GitSha`, enum value); `--key` length 33 -> usage.
- `run.rs`: key derivation (`<base>`, `<base>-1..n`); File ref newest-wins and `--version`; `Via` selection.
- `http.rs`: head parse (status, `content-length` case-insensitive, missing length -> internal), head > 4 KiB -> internal; request bytes golden.
- `media.rs`: magic bytes per type, mismatch, SVG, `.md`, size cap at limit and +1.
- `login.rs` over a scripted spawner: s2 hit, s3 single/several/none push, s4 fallback, non-GitHub remote skips s3.
- `conn.rs`: `PROTOCOL == pernix_api::PROTOCOL`; `data_dir` default == `pernix_engine::DataDir::from_home()` for the same `HOME`.
- `spawn_sites` (source test, AM3): `std::process` and `Command::new` appear only in `src/spawn.rs`, exactly one `Command::new` call, and `Prog` has exactly 3 variants (`Prog::ALL.len() == 3`).

### Integration Testing (`crates/pernix-cli/tests/*.rs`, 3 OSes)
- `parity.rs` (R4): `ROUTES` rows with `on != Ui` each have ≥ 1 `FORMS` row; `on == Ui` rows equal exactly `{POST /api/session: "UI-only token exchange (P5 R5.7)", GET /api/events: "UI-only SSE in P5; P7 adds the CLI stream"}`; every `CmdTag::ALL` in exactly one `FORMS` row; every `FORMS.route` in `ROUTES`; walk `Cli::command()` subcommands: every leaf word path has a `FORMS` row and vice versa (`help` and `--version` listed as local-only). Each failure names the route, tag or command.
- `commands.rs`: every `FORMS` row happy path through the binary, and one rejection each with its exit code (rule 10, not-found 16, bad-request 15, …); `--json` output decoded into its wire type and re-encoded equal (R14.2); replay with the same `--key` prints `(replay)` and no new event; composite rerun (`item create --attach a --attach b`, kill-free: second attach made to fail by removing the file, rerun with `--key` -> create and first attach replay, second applies).
- `claims.rs`: full `ORCA_*` env with a fake-runtime terminal -> history channel `cli-terminal`, actor handle; `PERNIX_AGENT`/`PERNIX_MODEL` set -> model recorded; unset -> no `X-Pernix-Agent`, model `unknown`; partial env -> no claim -> `outside_peer` -> `cli-human`; `unreadable_peer` -> exit 13 with `peer-unknown`; stale/unknown handle -> exit 13 with data age printed.
- `uploads.rs`: image/file at limit and over (over: exit 17, daemon `calls`/staging untouched), magic mismatch, SVG; `thread open --image` -> post images with origin; `item download` bytes equal source; `doc upload`, `review record`.
- `notes.rs`: `item note` add/edit/delete; `item notes <id> design.md` text lines `design.md:3`, `design.md:7-9`, excerpt, body; newest version by name, `--version` older; `request-changes` prints submission, count, gate change, read command; terminal item -> exit 10.
- `markdown.rs` (R10.3): for each P5 corpus input and a line-span fixture, `pernix render F` stdout == `html` of `POST /api/render` on the UI listener; `pernix item render` == `.../rendered` on UI; `--html` on `item show` == `description_html`.
- `system.rs`: `pernix system` prints every section incl. per-section path and age, repo states incl. needs-credentials command; `repo push`, `repo sync`, `orca read-now`, `daemon status`.
- `login.rs`: fake `gh` + fake `git` scripts: s2, s3 (`GH_TOKEN` seen only on `gh api` calls in `calls.jsonl`, never in stdout/stderr), s4; `--login` -> `calls.jsonl` empty; `gh` absent from `PATH` -> exit 5, daemon unchanged; `needs-login` repo joins the board after bind; `logins set` with and without args; P5 `nospawn` stays green.
- `session.rs`: `pernix open` with fake opener -> stdout URL, `calls.jsonl` has one opener line with the same URL; `--no-browser` -> no line; no opener on `PATH` -> exit 0; `session revoke` count. The real opener is unreachable by construction (DC7, DC8).
- `transport.rs`: no daemon -> exit 3 line; protocol mismatch via a stub listener answering `/healthz` with `protocol: 999` -> exit 4 and the stub saw no second request; watchdog with a stub that never answers (`--timeout 1`) -> exit 3 with key; stub sends head (`Content-Length: 4096`) + 2048 body bytes then stalls, with `--json` and with `item download -o P` (`--timeout 1`) -> exit 3, stdout empty, `P` not created; token never in stdout/stderr of any test (helper asserts on every run: token string absent).
- `spawned.rs` (AM3): across `login.rs`, `session.rs` runs, `calls.jsonl` holds only `gh`, `git config --local --get`, opener lines; every other form's run leaves no `calls.jsonl`.
- Hygiene (R17.4, R17.6): no real `gh`/`git`/opener/`orca`/`claude`/`agy`/`opencode`/browser; UI listener `127.0.0.1:0`; committed fixtures hold no real names, paths, repo names or token-shaped literals.

### Performance tests
- `alloc.rs` (counting allocator, thread-local, `#![allow(unsafe_code)]` with reason): `pernix_cli::run` in-process against the in-process daemon; counts the calling thread from after clap parse to exit: `item show --json` ≤ 10, `item move --json` ≤ 14; same counts with a 2 KiB and a 200 KiB item body (one presized buffer, independent of size, R16.2); clap parse of the largest form ≤ 1500.
- `perf.rs`: release ceilings of the Budgets table (median of 50 spawns each), prints every figure and human-mode decode allocations; debug 10x.

### End-to-End Testing
UI flows are W-specs. The CLI suite above is the CLI end-to-end suite (binary against a real in-process daemon). Windows is covered by the CI Windows leg (named pipe); locally Windows is cross-clippy only.

## Dependencies (K18)

Pinned `=x.y.z`, `default-features = false`, reason line, in `[workspace.dependencies]`; implementer pins the newest release ≥ 14 days old with `rust-version <= 1.100` and records it.

| Crate | Features | Kind | Reason | Rejected |
|---|---|---|---|---|
| `clap` | `std`, `derive`, `help`, `usage`, `error-context` | normal (cli) | DC2, P1 pin row; MIT/Apache | `lexopt`, `pico-args` |
| `serde_json` | existing pin | normal (cli) | request bodies, human decode (DC5) | `simd-json` |
| `getrandom` | existing pin | normal (cli) | idempotency keys (DC10) | `rand` |
| `pernix-api`, `pernix-engine`, `pernix-store`, `pernix-orca` (`fake`), `hyper` (`client`), `hyper-util`, `http-body-util`, `bytes`, `tokio` | as `pernix-daemon` dev-deps | dev (cli) | in-process daemon and `support` reuse | own test daemon |

Not linked by `pernix`: `pernix-api`, `pernix-engine`, `pernix-store`, `pernix-rules`, axum, hyper, tokio, pulldown-cmark (R16.4). Test `deps.rs` reads `crates/pernix-cli/Cargo.toml` `[dependencies]` keys and allows only `pernix-model`, `pernix-orca`, `pernix-svc`, `clap`, `serde`, `serde_json`, `getrandom`. `deny.toml` licenses already allow MIT/Apache-2.0.

## Amendments to merged specs (record, P6 changes)

- **P1**: D4 / crate table spawn cell for `pernix-cli` (AM3); `clap` pin row becomes binding with the pinned version.
- **P2 model**: AM1 (`Deserialize`, `Cow` fields, `Serialize` on request DTOs, `CmdTag::ALL`).
- **P5 api/engine**: AM2 `ROUTES` + tests; AM4 `RepoRow.path` filled in `status.rs`; `Cow::Borrowed` at view construction sites (AM1).
- **web/**: only `web/src/api/RepoRow.ts`, regenerated (AM4).
- **K18 figures**: measured numbers recorded here at implementation (record-only).

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-17-platform-skeleton/` (D1, D4, pin rows, test hygiene helper), `docs/specs/2026-11-17-model-rules/` (parsers, `CommandKind`), `docs/specs/2026-11-17-store/` (NG4 CLI items, DC3 own logins), `docs/specs/2026-11-21-engine-api/` (Routes, error mapping, Actor resolution, Daemon files, test support, measured figures)
- Research: claude-marketplace `.orca-spec-foreman/pernix/research/storage.md` §5 (login resolution), `architecture.md` §5, §9, §10.5
- Designs: `design/screens/item/build/p14_annotate.py` (CLI notes), `p5_threads.py`, `design/screens/board/build/notes.py` (07), `design/screens/system/build.py` (12, 13), `design/build/sheets_c.py` (daemon unreachable)
