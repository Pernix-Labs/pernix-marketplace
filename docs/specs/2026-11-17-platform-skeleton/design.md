---
status: approved
createdAt: 2026-11-17T07:57:50Z
updatedAt: 2026-11-17T08:27:03Z
approvedAt: 2026-11-17T08:02:00Z
---

# Design: Platform skeleton

**Spec ID:** 2026-11-17-platform-skeleton
**Requirements:** [requirements.md](./requirements.md)
**Author:** architect worker, task_27e9f1ff0b5b

## Overview

Build and CI frame for Pernix (breakdown P1). Virtual cargo workspace at repo root beside generator tree, 9 `pernix-*` crates + `xtask`, `web/` Vite + Preact + TS, three CI jobs. Zero third-party Rust crates in P1 (R2.6). Everything later specs inherit is fixed here once: toolchain, edition, lints, release profile, crate graph, `cargo deny` configs, CI job ids.

Inputs: charter K18 (perf, heap), proposal §1.8, §4 row P1, `architecture.md` §3, §9, §11. Where `architecture.md` and proposal disagree, proposal wins (in-memory index, no SQLite index).

## Code Reuse Analysis

### Existing Components to Leverage
- **`.github/workflows/build.yml`**: new jobs `cargo`, `web` added to same file, same workflow name `Build pipeline`, same trigger `[push, pull_request]`. Job `check` untouched (NG8). Same action majors (`actions/checkout@v4`, `actions/setup-node@v4`).
- **Node `22.18.0`** from job `check`: `web/.nvmrc` carries same value (R7.3).
- **`src/pernix/VERSION`** (`0.0.1`): source of `[workspace.package] version`. `xtask` test asserts equality at compile time (R1.6).
- **`tests/helpers/isolated-env.mjs`**: pattern for sandboxed child env (scratch `HOME`, no `CLAUDE*`/`ORCA_*`). Rust bin tests apply same rule with `Command::env_clear()` (stricter: nothing inherited).
- **`.gitignore`**: extended, not replaced.
- **`scripts/lib/frontmatter.mjs` hand parser**: not used in P1. Noted for P3 (flat YAML frontmatter without a YAML crate, see informative table).

### Integration Points
- **Generator** (`scripts/build.mjs`): scans `src/<plugin>/`, writes `<repo>/<plugin>/` (`pernix/`). New top-level dirs `crates/`, `xtask/`, `web/`, `.cargo/` collide with neither. Root cargo dir must never be named `pernix/`.
- **Platform rustup**: GitHub runners ship rustup. CI installs toolchain from `rust-toolchain.toml`, no toolchain action (R8.5).

## Architecture

### Repo layout added by P1

```
Cargo.toml              virtual manifest: members, [workspace.package], [workspace.lints], profiles
Cargo.lock              committed (R2.5)
rust-toolchain.toml     channel = "1.100.0", components rustfmt + clippy, profile minimal
clippy.toml             avoid-breaking-exported-api = false
deny.toml               cargo deny: advisories, licenses, bans (whole workspace)
deny-pure.toml          cargo deny: bans for pernix-model / pernix-rules roots only (R1.5)
.cargo/config.toml      [alias] xtask
.gitattributes          eol=lf for new paths only
crates/pernix-{model,rules,store,orca,svc,engine,api}/   lib: Cargo.toml + src/lib.rs
crates/pernix-daemon/   bin pernixd: Cargo.toml + src/main.rs + tests/version.rs
crates/pernix-cli/      bin pernix:  Cargo.toml + src/main.rs + tests/version.rs
xtask/                  bin xtask:   Cargo.toml + src/main.rs + tests/cli.rs
web/                    package.json, package-lock.json, .nvmrc, tsconfig.json, biome.json,
                        vite.config.ts, index.html, src/{main.tsx,app.tsx,app.test.tsx},
                        scripts/{check-dist.mjs,check-dist.test.mjs}
```

No `rustfmt.toml`: rustfmt defaults, style edition follows `edition = "2024"` (R3.3).

### Crate dependency graph (R1.4, binding)

Layered. Edge only points to a lower layer. P1 manifests declare exactly these edges as `path` deps (`pernix-x = { path = "../pernix-x" }`, internal crates never go through `[workspace.dependencies]`, which holds third-party only).

```mermaid
graph TD
  subgraph L4 binaries
    daemon[pernix-daemon<br/>bin pernixd]
    cli[pernix-cli<br/>bin pernix]
  end
  subgraph L3
    api[pernix-api]
  end
  subgraph L2
    engine[pernix-engine]
  end
  subgraph L1
    rules[pernix-rules]
    store[pernix-store]
  end
  subgraph L0
    model[pernix-model]
    orca[pernix-orca]
    svc[pernix-svc]
  end
  xtask[xtask<br/>no internal deps]
  rules --> model
  store --> model
  engine --> model
  engine --> rules
  engine --> store
  engine --> orca
  api --> model
  api --> engine
  daemon --> api
  daemon --> engine
  daemon --> store
  daemon --> orca
  daemon --> svc
  cli --> model
  cli --> orca
  cli --> svc
```

| Crate | Layer | Deps | Role (later spec) | Async / I/O | May spawn processes |
|---|---|---|---|---|---|
| `pernix-model` | L0 | none | ids, Item, Status, Event, Actor, **wire DTOs** (P2, P5) | no (R1.5) | no |
| `pernix-orca` | L0 | none | runtime socket/pipe client, own Orca wire types, CLI fallback, CLI writes (P4, P11) | yes | **yes** |
| `pernix-svc` | L0 | none | paths, launchd/Task Scheduler/systemd, single instance, swap (P8) | yes | **yes** |
| `pernix-rules` | L1 | model | transitions, gates, immutability, tasks parser (P2, P12) | no (R1.5) | no |
| `pernix-store` | L1 | model | file format, `.pernix` worktree, index, sync (P3) | yes | no (see OQ2) |
| `pernix-engine` | L2 | model, rules, store, orca | commands, event log, subscriptions, liveness (P5, P7) | yes | no |
| `pernix-api` | L3 | model, engine | HTTP server, auth, SSE, watch stream, embedded SPA (P5, P10) | yes | no |
| `pernix-daemon` | L4 | api, engine, store, orca, svc | `pernixd` wiring, scheduler, footprint (P5, P8, P14) | yes | no |
| `pernix-cli` | L4 | model, orca, svc | `pernix` commands, HTTP client, `watch`, `item start` (P6, P7, P11) | yes | via `orca`, `svc` only |
| `xtask` | — | none | build web, TS gen, release packaging (P5, P9) | yes | yes (dev tool, not shipped) |

Decisions:
- **D1 Wire DTOs live in `pernix-model`, CLI never links `pernix-api`.** Request, response and event types are plain serde data, pure. CLI gets them from `model`, so `pernix` binary does not compile or link axum, engine, store or rules. Keeps CLI start-up and size small (every agent call runs it). Rejected: `cli → api` with a `server` feature, because workspace builds unify features and CLI would compile the server anyway. K14 route-parity test (P6) takes `pernix-api` as a `dev-dependency` of `pernix-cli` or lives in `pernix-daemon` tests, so no normal edge is added.
- **D2 `pernix-orca` and `pernix-svc` at L0 with no internal deps.** Orca reader keeps own Orca types, engine maps them (architecture §14 C4 depends on C1 only). Lets P4 and P8 test against fakes without model churn.
- **D3 Edge changes.** A later spec adds an edge only to a lower layer, stated in its design.md. Upward or same-layer edges need a design ruling. `model` and `rules` stay pure (enforced by `deny-pure.toml`).
- **D4 Process spawning** only in `pernix-orca`, `pernix-svc` (and `xtask`, never shipped). Per requirements NFR.

### Workspace manifest

```toml
[workspace]
resolver = "3"                     # MSRV-aware resolution against rust-version
members = ["crates/*", "xtask"]

[workspace.package]
version = "0.0.1"                  # == src/pernix/VERSION (R1.6)
edition = "2024"
rust-version = "1.100.0"           # == rust-toolchain.toml (R2.2)
license = "LicenseRef-Proprietary" # see OQ1
repository = "https://github.com/Pernix-Labs/pernix-marketplace"
publish = false

# [workspace.dependencies] absent in P1: no member uses a third-party crate (R2.3, R2.6).
# First spec that adds one creates the table, entry `name = { version = "=x.y.z", default-features = false }`.
```

`members = ["crates/*", "xtask"]`: R1.1 exact list holds because `crates/` holds exactly the 9 crates. A stray dir under `crates/` without `Cargo.toml` breaks the build loudly, which is wanted.

Each member manifest:

```toml
[package]
name = "pernix-store"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
repository.workspace = true
publish.workspace = true

[lints]
workspace = true

[dependencies]
pernix-model = { path = "../pernix-model" }
```

Bin crates add `[[bin]] name = "pernixd"` / `name = "pernix"`, `path = "src/main.rs"`.

### Lints (R3.1, G6)

`[workspace.lints.rust]`

| Lint | Level | Reason |
|---|---|---|
| `unsafe_code` | deny | R3.1. `deny`, not `forbid`, so P4's counting `GlobalAlloc` test and P8's Windows DACL / named-pipe calls can `#[allow]` locally with a comment. |
| `elided_lifetimes_in_paths` | warn | Borrowed parse (arch §9.2) shows in signatures as `Row<'_>`. Reader sees which types borrow and which own. |

`[workspace.lints.clippy]`, each `warn` (CI `-D warnings` makes them errors). Clippy's default `perf` group already covers `redundant_allocation`, `box_collection`, `large_enum_variant`, `unnecessary_to_owned`, `iter_overeager_cloned`, `useless_vec`. Groups `pedantic`/`nursery`/`restriction` are not enabled whole: too much style noise for a perf bar. Only these named lints:

| Lint | Group | Catches |
|---|---|---|
| `redundant_clone` | nursery | clone of value never used again: needless heap copy |
| `implicit_clone` | pedantic | `to_owned()`/`to_vec()` on owned value: hidden clone |
| `assigning_clones` | pedantic | `a = b.clone()` instead of `a.clone_from(&b)`: drops reusable buffer |
| `inefficient_to_string` | pedantic | `to_string()` on `&&str`: goes through `Display`, extra work |
| `needless_pass_by_value` | pedantic | owned param only read: forces caller clone |
| `large_types_passed_by_value` | pedantic | memcpy of large structs per call |
| `trivially_copy_pass_by_ref` | pedantic | `&u64`-like params: indirection for nothing |
| `large_stack_arrays` | pedantic | huge stack frames, stack overflow risk on current_thread runtime |
| `large_futures` | pedantic | oversized futures copied on every move (tokio tasks) |
| `unused_async` | pedantic | `async fn` with no `.await`: state machine for nothing |
| `unnecessary_box_returns` | pedantic | `-> Box<T>` forces heap allocation on caller |
| `linkedlist` | pedantic | heap node per element, cache misses |
| `stable_sort_primitive` | pedantic | `sort()` on primitives allocates merge buffer, `sort_unstable` does not |
| `unnecessary_join` | pedantic | `collect::<Vec<String>>().join("")`: intermediate Vec |
| `format_collect` | pedantic | `map(format!).collect::<String>()`: one String per item |
| `format_push_string` | pedantic | `s += &format!(..)`: temp String, use `write!` |
| `needless_collect` | nursery | `collect()` then iterate or `len()`: needless Vec |
| `or_fun_call` | nursery | `unwrap_or(String::new())`/`unwrap_or(vec![])` evaluates eagerly |
| `rc_buffer` | restriction | `Arc<String>`/`Arc<Vec<T>>`: double indirection, use `Arc<str>`/`Arc<[T]>` (interner, arch §9.4) |
| `clone_on_ref_ptr` | restriction | forces `Arc::clone(&x)`: cheap refcount clones read differently from deep clones in review |

`clippy.toml`: `avoid-breaking-exported-api = false`. Default `true` makes `needless_pass_by_value`, `trivially_copy_pass_by_ref`, `large_types_passed_by_value`, `rc_buffer`, `linkedlist`, `unnecessary_box_returns` skip `pub` items. All crates are internal (`publish = false`), and cross-crate `pub` API is exactly where pass-by-value cost hides.

Not enabled, with reason: `unused_crate_dependencies` (fires on every P1 path dep and on dev-deps in tests), `unwrap_used`/`print_stdout` (hygiene, not perf; binaries print by design), `large_include_file` (P10 embeds `dist/` on purpose).

Nursery lints can false-positive. A spec hitting one uses a local `#[expect(clippy::x, reason = "...")]`, never a workspace-level allow.

### Profiles (R3.4)

```toml
[profile.release]
lto = "thin"
codegen-units = 1
strip = true
panic = "abort"
```

Matches arch §9.9. Deviation: §9.9 says "for `pernixd`", profile keys are workspace-wide (cargo has no per-package `panic`/`lto`), so `pernix` and `xtask` get the same. Fine for both: abort shrinks binaries, no code relies on unwinding. Test profile ignores `panic`, tests still unwind. Dev profile untouched.

### Toolchain (R2.1)

```toml
[toolchain]
channel = "1.100.0"
components = ["rustfmt", "clippy"]
profile = "minimal"
```

1.100.0 = current stable (released 2026-11-12). If a 1.100.x point release ships before P1 merges, implementer may take it, both files changed together (R2.2).

### Binaries (R4)

Both `main.rs` same shape, std only, ~15 lines:

```rust
use std::io::Write;
use std::process::ExitCode;

const VERSION_LINE: &str = concat!("pernixd ", env!("CARGO_PKG_VERSION"), "\n");

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next()) {
        (Some(a), None) if a == "--version" || a == "-V" => {
            match std::io::stdout().lock().write_all(VERSION_LINE.as_bytes()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            }
        }
        _ => {
            let _ = std::io::stderr().write_all(b"usage: pernixd --version\n");
            ExitCode::from(2)
        }
    }
}
```

- Version line built at compile time (`concat!`), one `write_all`, no `format!`.
- `write_all` not `println!`: `pernixd --version | head -c0` gives exit 1, not a panic (abort in release).
- `args_os`, not `args`: non-UTF-8 argument gives usage + exit 2, not a panic.
- No config, files, sockets, processes (R4.5). Duplication between the two `main.rs` (~10 lines) accepted: a shared crate for it would add an edge the graph does not want.

### xtask (R6)

`.cargo/config.toml`:

```toml
[alias]
xtask = "run --quiet --locked --package xtask --"
```

`xtask/src/main.rs`: `--help`/`-h` print usage to stdout, exit 0. No argument or any other argument: usage to stderr, exit 2. Usage lists no subcommands yet (`usage: cargo xtask <command>` + `commands: (none yet)`). No side effects (R6.3).

### Web scaffold (R7)

| File | Content |
|---|---|
| `package.json` | `"private": true`, `"type": "module"`, exact-pinned deps, scripts below |
| `.nvmrc` | `22.18.0` |
| `tsconfig.json` | `strict`, `noEmit`, `jsx: "react-jsx"`, `jsxImportSource: "preact"`, `module: "ESNext"`, `moduleResolution: "bundler"`, `target`/`lib` ES2022 + DOM, `skipLibCheck`; `include: ["src", "vite.config.ts"]` |
| `vite.config.ts` | `defineConfig` from `vitest/config`; `build.outDir = "dist"`, `test.environment = "node"`, `test.include = ["src/**/*.test.tsx", "scripts/**/*.test.mjs"]`. No plugins. |
| `biome.json` | `linter.rules.preset: "recommended"` (Biome 2.6.8 key), formatter on (space indent, `lineWidth: 100`, `lineEnding: "lf"`), `vcs` git with `useIgnoreFile` and `root: ".."` (repo-root `.gitignore`) |
| `index.html` | `<div id="app">`, module script `/src/main.tsx`. No external link, no font URL. |
| `src/app.tsx` | `export function App()` -> `<main><h1>Pernix</h1><p>Agent Mission Control</p></main>` (placeholder only, R7.7) |
| `src/main.tsx` | `render(<App />, document.getElementById("app")!)` |
| `src/app.test.tsx` | `renderToString(<App />)` contains `Pernix` (R7.4) |
| `scripts/check-dist.mjs` | exports `findExternalRefs(text)`, scans `dist/**/*.{html,css}` and fails on `src=`/`href=`/`url(`/`@import` pointing at `http:`, `https:` or `//` (R7.5). JS not scanned: preact bundles `http://www.w3.org/2000/svg` as a namespace string, not a fetch. |
| `scripts/check-dist.test.mjs` | `findExternalRefs` cases: CDN script, protocol-relative link, CSS `url(https:..)`, `@import`, local refs pass, SVG namespace string passes |

Scripts:

```json
"typecheck": "tsc",
"lint": "biome check .",
"test": "vitest run",
"build": "vite build && node scripts/check-dist.mjs"
```

Vite transforms JSX itself using tsconfig `jsxImportSource`, so no `@preact/preset-vite`. That preset needs `@babel/core` as peer (whole Babel tree) for HMR and devtools aliasing a placeholder does not need. W1 may add it.

### CI (R8)

Same file `.github/workflows/build.yml`. Job ids and display names fixed (R8.7):

| Job id | Display name | Runs on |
|---|---|---|
| `check` | (unchanged) | `ubuntu-24.04` |
| `cargo` | `cargo (${{ matrix.os }})` | matrix `ubuntu-24.04`, `macos-15`, `windows-2025` |
| `web` | `web (${{ matrix.os }})` | same matrix |

Branch protection names: `check`, `cargo (ubuntu-24.04)`, `cargo (macos-15)`, `cargo (windows-2025)`, `web (…)` same three. Runner images pinned by version, not `-latest`, so an image roll does not change check names or toolchain host silently.

Both matrix jobs: `strategy.fail-fast: false` (R8.4), `defaults.run.shell: bash` (Git Bash on Windows, one script text for all legs).

`cargo` steps, in order:

1. `actions/checkout@v4`
2. `rustup toolchain install` — no argument: installs channel + components from `rust-toolchain.toml` (rustup ≥ 1.28, preinstalled on all three images) (R8.5).
3. `Swatinem/rust-cache@v2` — key includes `rustc -vV` and `Cargo.lock` hash (NFR cache). After step 2 so it hashes the pinned rustc.
4. `taiki-e/install-action@v2` with `tool: cargo-deny@0.20.2` — prebuilt binary, seconds. Rejected: `cargo install cargo-deny` (minutes per leg), `EmbarkStudios/cargo-deny-action` (Docker, Linux only).
5. `cargo fmt --all --check`
6. `cargo clippy --workspace --all-targets --locked -- -D warnings`
7. `cargo test --workspace --locked`
8. `cargo deny` (R8.2, R1.5):
   ```sh
   cargo deny --locked check advisories licenses bans
   cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans
   cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans
   ```
   cargo-deny 0.20.2 takes `--config` as a top-level flag, before the `check` subcommand.

`web` steps: `actions/checkout@v4`; `actions/setup-node@v4` with `node-version-file: web/.nvmrc`, `cache: npm`, `cache-dependency-path: web/package-lock.json`; then in `working-directory: web`: `npm ci`, `npm run typecheck`, `npm run lint`, `npm test`, `npm run build` (R7.2, R8.3).

Later specs add steps inside `cargo`/`web` or new jobs (P9 `release.yml`, P14 `nightly.yml`). They never rename these three.

### cargo deny configs

`deny.toml` (root, cargo-deny default lookup, so local `cargo deny check` = CI):

```toml
[graph]
all-features = true

[advisories]
version = 2
yanked = "deny"

[licenses]
version = 2
allow = ["MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause",
         "BSD-3-Clause", "ISC", "Zlib", "Unicode-3.0"]
unused-allowed-license = "allow"   # P1 has no third-party crate yet
[licenses.private]
ignore = true                      # workspace crates are publish = false

[bans]
multiple-versions = "warn"
wildcards = "deny"
allow-wildcard-paths = true        # internal path deps carry no version
```

`deny-pure.toml` (R1.5):

```toml
[graph]
all-features = true                # feature-gated optional deps count too
exclude-dev = true                 # R1.5 covers normal deps only; proptest etc. stay allowed

[bans]
deny = [
  # async runtimes and reactors
  "tokio", "mio", "async-std", "smol", "async-io",
  # network and HTTP
  "hyper", "axum", "tower", "reqwest", "socket2",
  # fs watch, IPC, git, database
  "notify", "interprocess", "git2", "gix", "rusqlite",
]
```

With `--manifest-path` pointing at a member, cargo-deny roots the graph at that crate alone, so the ban applies to `model`/`rules` and their transitive normal deps only. Other crates may use these. This list is the "crates design.md lists as I/O" of R1.5. A spec adding an I/O crate to the workspace adds it here too.

### Repo hygiene

- `.gitignore` adds `/target/`, `/web/node_modules/`, `/web/dist/` (R7.6).
- `.gitattributes` (new, scoped to P1 paths so plugin tree checkout is unchanged, NG8):
  ```
  /crates/** text=auto eol=lf
  /xtask/** text=auto eol=lf
  /web/** text=auto eol=lf
  /.cargo/** text=auto eol=lf
  /Cargo.toml text eol=lf
  /Cargo.lock text eol=lf
  /*.toml text eol=lf
  ```
  Windows runner (`core.autocrlf=true`) then checks out LF, so `cargo fmt --check` and `biome check` see the same bytes as Linux (R8.6). Existing tree is all LF in index (checked: `git ls-files --eol`).

## Components and Interfaces

### C1 Root workspace files
- **Purpose:** single source for members, package metadata, lints, profiles, toolchain, deny configs.
- **Files:** `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `clippy.toml`, `deny.toml`, `deny-pure.toml`, `.cargo/config.toml`, `.gitattributes`, `.gitignore`.
- **Dependencies:** none.

### C2 Library stubs (7)
- **Purpose:** fixed name, path, edges for `pernix-model`, `-rules`, `-store`, `-orca`, `-svc`, `-engine`, `-api`.
- **Interfaces:** none. `src/lib.rs` = crate doc line + `use pernix_x as _;` per graph edge + one test module. No placeholder API (NFR).
- **Dependencies:** path deps per graph. Each edge referenced as `use pernix_x as _;` so `cargo::unused_dependencies` stays on.

### C3 Binaries `pernixd`, `pernix`
- **Purpose:** version probe for install/bootstrap specs (R4).
- **Interfaces:** argv `--version` | `-V` -> stdout `<name> 0.0.1\n`, exit 0. Else stderr usage line, exit 2.
- **Dependencies:** path deps per graph, referenced only as `use pernix_x as _;` at top of `main.rs`.

### C4 xtask
- **Purpose:** home for P5/P9 build commands (R6).
- **Interfaces:** `cargo xtask --help` exit 0, else exit 2.

### C5 Web scaffold
- **Purpose:** green tooling for W1 (R7).
- **Interfaces:** npm scripts `typecheck`, `lint`, `test`, `build`.

### C6 CI jobs
- **Purpose:** gate every later P/W PR the same way (R8).
- **Interfaces:** job ids `cargo`, `web`, display names above.

## Dependencies and why (G6)

### P1, binding

Rust runtime and dev deps: **none** (R2.6). Tests use std only (`std::process::Command`, `std::env::temp_dir`), so no `tempfile`/`assert_cmd`.

Web (`web/package.json`, exact pins = versions current on 2026-11-17; implementer may take a newer patch at implementation, still exact):

| Package | Pin | Kind | Why | Rejected |
|---|---|---|---|---|
| `preact` | `11.2.0` | dep | 4 KB gz runtime, signals-friendly (arch §4 O1). Payload is what the daemon serves from memory. | React (≈45 KB gz), Rust/WASM UI (0.5-2 MB, arch §4 O3) |
| `vite` | `8.3.8` | dev | bundler + dev server, native JSX transform, no Babel. Node `^22.12` ok with `22.18.0`. | webpack (config weight), esbuild alone (no dev server/HTML pipeline) |
| `typescript` | `7.0.2` | dev | `tsc` for typecheck only (Vite does not typecheck). TS 7 is the native compiler: typecheck in a fraction of TS 5 time on every CI leg. | TS 5.x (JS compiler, slower) |
| `@biomejs/biome` | `2.6.8` | dev | lint + format in one native binary, one config, one dep. Has hooks rules. | ESLint 9 + typescript-eslint + react-hooks plugin + Prettier (4+ packages, JS, slower) |
| `vitest` | `5.1.0` | dev | test runner sharing Vite config/transform, so JSX setup is written once. | Jest (separate transform config), node:test (no TSX transform) |
| `preact-render-to-string` | `6.8.3` | dev | R7.4 render without browser and without DOM emulation. | `@testing-library/preact` + `happy-dom`/`jsdom` (DOM emulation, W1 adds when it tests interaction) |

CI tools: `cargo-deny 0.20.2` (2026-07-09, prebuilt via `taiki-e/install-action@v2`), `Swatinem/rust-cache@v2`. Reasons in CI section. `0.21.0` (2026-11-16) not used yet: absent from install-action's prebuilt manifest and ships no `x86_64-apple-darwin` asset. Move to it once the manifest lists it.

### P2-P14 planned set (informative, not binding on versions or final choice)

Each spec makes the call and pins. Rows record the K18 reasoning to start from.

| Crate | Spec | Features / config | Why (alloc / runtime) | Rejected |
|---|---|---|---|---|
| `serde`, `serde_json` | P2, P4, P5 | `derive`, `std`; no `preserve_order` | borrowed deserialize (`#[serde(borrow)] &str`) into typed structs, no `Value` trees (arch §9.2) | `simd-json` (needs `&mut` buffer + unsafe, gains small at our sizes) |
| `proptest` | P2 dev | `std` only | invariant tests in pure crates (arch §11) | `quickcheck` (weaker shrinking) |
| `tokio` | P4, P5 | `rt`, `net`, `io-util`, `time`, `sync`, `macros`; **no** `rt-multi-thread` | `current_thread` runtime, no worker pool (arch §9.1). Named pipes built in (`tokio::net::windows`). | `async-std`/`smol` (smaller ecosystem for hyper/axum), multi-thread runtime (threads + work-stealing overhead at < 0.15 % CPU target) |
| `bytes` | P4, P5 | — | serialize event once, share `Bytes` across all SSE/watch subscribers (arch §9.5); reused read buffers (§9.2) | `Vec<u8>` clones per subscriber |
| `hyper`, `axum` | P5 | `http1`, `server`, `tokio`; axum without `default` | one router, two listeners (arch D2). HTTP/1.1 only: loopback, no TLS. | `actix-web` (own runtime, multi-thread), `warp` (filter type bloat, slow builds) |
| `compact_str` | P2/P3 | — | ids and short fields inline ≤ 24 B, no heap (arch §9.4) | `smol_str` (immutable only), `String` everywhere |
| hash for change detection | P4 | — | 64-bit hash of kept fields, compared in place (arch §9.3). Evaluate `foldhash`/`rustc-hash` (no per-process seed cost) vs `ahash` | SipHash (std default, DoS-resistant but slower; inputs are trusted) |
| `notify` | P3 | default backend only | FSEvents / ReadDirectoryChangesW / inotify, no repo polling (arch §9.6) | polling scan |
| `pulldown-cmark` | P5 | `html`; `simd` off | pull parser, low alloc, GFM tables/tasks/footnotes | `comrak` (AST alloc per node) |
| sanitizer | P5 | — | `ammonia` pulls `html5ever` (large tree, heavy alloc). Evaluate first: escape all raw HTML events in pulldown-cmark + URL-scheme allowlist on links/images, no sanitizer crate | `ammonia` if raw HTML must pass |
| `clap` | P6 | `std`, `derive`, `help`, `usage`, `error-context`; no `color`, `suggestions` | 1:1 commands with routes, generated help agents read. Start-up cost ~ms. | `lexopt`/`pico-args` (hand-written help for ~40 commands) |
| TS type gen | P5 | dev / `xtask` only | generate `web/src/api/` from model DTOs. `ts-rs` vs `specta`: pick in P5. Never a runtime dep. | hand-written TS (drifts) |
| git access | P3 | — | daemon commits, pushes, fetches `pernix` branch. `git2` (libgit2 C, own credential path), `gix` (push incomplete), or `git` CLI (user's credential helpers; but spawns, see OQ2). Decided in P3. | — |
| YAML frontmatter | P3 | — | flat frontmatter only: hand parser like `scripts/lib` does, no YAML crate | `serde_yaml` (unmaintained), `serde_yml` |
| local state db | P7 | — | `~/.pernix/state.db` (watch cursors, bindings). `rusqlite` `bundled` vs append-only file. Decide in P7 on measured need. | — |
| `windows-sys` | P8 | only needed `Win32_*` features | DACL, Task Scheduler, single-instance mutex. Thin, no runtime cost. | `windows` crate (heavier COM wrappers, slower builds) |
| `sha2` | P3, P9 | — | Done seal, release checksums | `ring` (C/asm build on all targets) |
| `include_bytes!` via `xtask`-generated table | P10 | — | embed `dist/` with zero crate | `rust-embed`, `include_dir` |
| `mimalloc` | P14 | — | only on measured gain over system allocator (arch §9.8) | — |
| `dhat` | P14 dev | — | heap profiling bench job (arch §9.8) | — |

## Data Models

None. P1 adds no types. Wire DTOs land in `pernix-model` from P2/P5 (D1).

## Error Handling

### Error Scenarios
1. **Bad argument to `pernixd`/`pernix`/`xtask`.**
   - **Handling:** usage line to stderr, exit 2.
   - **User Impact:** scripts and bootstrap distinguish misuse (2) from failure (1).
2. **stdout closed while printing version.**
   - **Handling:** `write_all` error -> exit 1. No panic.
   - **User Impact:** none beyond exit code.
3. **`Cargo.lock` out of date.**
   - **Handling:** `--locked` fails the cargo step (R2.5).
   - **User Impact:** PR red until lock committed.
4. **I/O crate reaches `pernix-model`/`pernix-rules`.**
   - **Handling:** `deny-pure.toml` bans step fails, names the crate and path.
   - **User Impact:** PR red (R1.5).
5. **Unknown lint name after toolchain bump.**
   - **Handling:** `unknown_lints` warns -> `-D warnings` fails clippy. Bump PR renames the lint in the same change.
6. **External URL in `web/dist`.**
   - **Handling:** `check-dist.mjs` lists file + reference, exit 1, `npm run build` fails (R7.5).

## Testing Strategy

### Unit Testing

| Member | Test | Asserts |
|---|---|---|
| 7 lib crates | `src/lib.rs` `#[cfg(test)]` `fn crate_name()` | `env!("CARGO_PKG_NAME") == "pernix-x"` (R5.1; harness exists for later specs) |
| `xtask` | `src/main.rs` `fn version_matches_plugin()` | `include_str!("../../src/pernix/VERSION").trim() == env!("CARGO_PKG_VERSION")` (R1.6, compile-time read, no fs at runtime). P9 may change the sync rule. |
| web | `src/app.test.tsx` | root renders, contains `Pernix` (R7.4) |
| web | `scripts/check-dist.test.mjs` | `findExternalRefs` cases listed above |

### Integration Testing

`crates/pernix-daemon/tests/version.rs`, `crates/pernix-cli/tests/version.rs`, `xtask/tests/cli.rs`. Each spawns `env!("CARGO_BIN_EXE_<name>")` through one local helper:

```rust
fn run(args: &[&str]) -> std::process::Output {
    let home = std::env::temp_dir().join(format!("pernix-test-{}-{}", std::process::id(), args.join("_")));
    std::fs::create_dir_all(&home).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_pernixd"))
        .args(args)
        .env_clear()                 // no CLAUDE_CONFIG_DIR, no ORCA_*, nothing inherited (R5.3)
        .env("HOME", &home)
        .env("USERPROFILE", &home)   // harmless off Windows
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&home);
    out
}
```

Cases per binary: `--version` and `-V` -> exit 0, stdout exactly `pernixd 0.0.1\n` (built from `CARGO_PKG_VERSION`), stderr empty. No args and `--bogus` -> exit 2, stdout empty, stderr one line. xtask: `--help` exit 0, `bogus` exit 2.

No test invokes `claude`, `agy`, `opencode`, `orca`, a browser, or anything that can raise an OS dialog (R5.4).

### End-to-End Testing

CI itself: all 7 legs (`check` + 3 `cargo` + 3 `web`) green on the P1 PR alone (R8.8). One-off manual proof for R1.5, not committed: add `tokio` as a normal dep of `pernix-model` on a scratch branch, confirm the `deny-pure.toml` step fails, drop the branch. Record the result in the PR body.

## Risks

- **RSK1** `rustup toolchain install` with no argument needs rustup ≥ 1.28. If a runner image ships older, step fails loudly. Fallback: `rustup show` (implicit install).
- **RSK2** `env_clear()` on Windows removes `SystemRoot`. A std-only exe that opens no sockets starts without it. If the Windows leg fails on it, re-add only `SystemRoot`, record why.
- **RSK3** npm lockfile from macOS must list Linux/Windows optional binaries (rollup/Vite, Biome, TS 7 native). Generate `package-lock.json` from a clean `npm install` (no prior `node_modules`), else `npm ci` on other OSes misses the native package.
- **RSK4** Nursery lints (`redundant_clone`, `needless_collect`, `or_fun_call`) may false-positive in later crates. Local `#[expect]` with reason, per Lints section.
- **RSK5** `cargo deny` fetches advisory DB on every leg. A GitHub outage reds CI with no code cause. Accepted: rerun.

## Open questions

1. [x] **OQ1 license.** R1.3 needs `license`. Repo is private with no LICENSE file, so design sets `LicenseRef-Proprietary` + `publish = false` (matches today). Non-blocking. Human may name a real license any time; one-line change in `[workspace.package]`. OQ1 foreman: LicenseRef-Proprietary + publish=false stands (private repo).
2. [x] **OQ2 git spawning (for P3, non-blocking for P1).** NFR allows only `pernix-orca`/`pernix-svc` to spawn. If P3 picks the `git` CLI (user credential helpers, hooks off), `pernix-store` becomes a spawner. P3's design either picks a library or amends this rule with a ruling. OQ2 foreman: left to the store spec (P3).

## Links

- Requirements: [requirements.md](./requirements.md)
- Proposal §1.8, §4 (P1 row): `claude-marketplace/.orca-spec-foreman/pernix/proposal.md`
- Architecture §3, §9, §11: `claude-marketplace/.orca-spec-foreman/pernix/research/architecture.md`
- Charter K18: `claude-marketplace/.orca-spec-foreman/plan.md`
- Designs: `design/INDEX.md` (not used by P1, R7.7)
