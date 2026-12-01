# pernix-marketplace

The Pernix Labs plugin marketplace for Claude Code, with generated OpenCode and
Antigravity CLI (agy) assets.

## Plugins

| Name | Description |
|------|-------------|
| `pernix` | Pernix: Agent Mission Control |

## Install

```shell
/plugin marketplace add Pernix-Labs/pernix-marketplace
/plugin install pernix@pernix-labs
```

To install for Claude Code, OpenCode and agy in one step, run `sh scripts/install.sh`
from a clone (`--help` lists `--plugin`, `--dir` and ref options).

For local testing from a clone:

```shell
/plugin marketplace add ./pernix-marketplace
```

## Development

Requires Node.js 22.18+ and jq. Edit `src/<plugin>/`, then regenerate the
checked-in Claude, OpenCode (`<plugin>/opencode/`) and agy (`<plugin>/agy/`)
trees. CI runs the tests and fails on generated-output drift.

```sh
node scripts/build.mjs
node scripts/build.mjs --check
node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs
```

The Pernix app lives in the Cargo workspace (`crates/`, `xtask/`, toolchain pinned
in `rust-toolchain.toml`) and `web/` (Node version in `web/.nvmrc`). Prerequisites:
rustup (installs the toolchain from `rust-toolchain.toml`) and cargo-deny 0.20.2.
CI also runs these on Linux, macOS and Windows:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings
cargo clippy -p pernix-orca --lib --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo test -p pernix-model -p pernix-orca --locked
PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --include-ignored --test-threads=1
cargo deny --locked check advisories licenses bans
cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans
cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans
cd web && pnpm install --frozen-lockfile && pnpm run typecheck && pnpm run lint && pnpm test && pnpm run build && pnpm run e2e:install && pnpm run e2e
```

## Release

Timing, memory and soak budgets do not gate pull requests. Before tagging, run the release gate
on the development Mac (the host the budgets are defined for) in a quiet run, with the
approved ceilings enforced. It takes about 40 minutes, most of it the 30 min soak, and needs
the Playwright browser from `pnpm run e2e:install`:

```sh
cargo xtask perf
```

To measure Linux and Windows before a release or a merge, start the manual workflow. On those
hosted runners time and memory misses are reported, not failed (job summary table per OS);
counts still fail:

```sh
gh workflow run perf.yml --ref <branch>
```

Then follow `docs/test-cases/product/MT-REL-1-first-tag.md`.
