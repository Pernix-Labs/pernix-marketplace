# Pernix

**Agent Mission Control: run a team of coding agents from one board, and step in only where your judgment counts.**

Pernix turns work for coding agents into items on a board. You say what you need. A foreman agent creates and starts the items, a coordinator agent drives each one through spec, code, review, QA and pull request, and the board shows where every item stands. Pernix stops at the gates you keep for yourself, such as approving a design or letting a PR merge, and collects them on one page, Needs you.

Without it, running several agents at once means watching terminals, relaying answers between them and checking by hand that each change was reviewed and tested. With Pernix the agents report to the board, the daemon wakes them when something changes, and its rules refuse a move that skips a gate.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/board-dark.png">
  <img src="docs/images/board-light.png" alt="The Pernix board: items in Draft, Planned, Specifying, In Progress and Code Review columns, each card with its agent, flags such as Waiting on you and Blocked, and the state of its spec docs.">
</picture>

Pernix is a local daemon (`pernixd`), a CLI (`pernix`), a web app, and a plugin for Claude Code, OpenCode and Antigravity (agy). Agents run in terminals and worktrees of Orca, a multi-agent IDE. This repo holds all of it and is the plugin marketplace you install it from.

## Contents

- [Why Pernix](#why-pernix)
- [How it works](#how-it-works)
- [Install](#install)
- [First steps](#first-steps)
- [Documentation](#documentation)
- [Development](#development)
- [Release](#release)

## Why Pernix

- **One contact.** You talk to the foreman, by chat or by a message from the web app. It creates items, starts them, answers the coordinators and brings you only what needs you.
- **Gates that hold.** Spec docs wait for your approval unless you put them in the item's Auto Approve set. Code Review and QA are done by an agent other than the one that wrote the code. The daemon merges a PR only when the review verdict is approved on the current head, CI is green and the merge is permitted.
- **Nothing gets lost.** Agents wait for events instead of polling. When an event arrives for an agent that is not watching, the daemon wakes it with one Orca message, and `pernix watch --drain` replays what it missed.
- **Your choice of agent.** Each role's agent, model and effort is set per item, per project or globally, from the agents Orca reports. For OpenCode, Codex and Antigravity you can also save your own model names (`pernix settings models add`, or Settings in the web app).
- **History in git.** Items, docs, threads and project rulings are files on a `pernix` branch of each repo, committed by the daemon and pushed to the repo's remote while push is on (`pernix repo push <repo> on|off`).
- **Desktop and phone.** The web app runs on loopback. Add a Tailscale or Wi-Fi address and pair your phone to approve docs, reply and permit merges from it.

## How it works

An item is a **Spec** (a feature that needs requirements and design), a **Task** (a change small enough to just do) or a **Spike** (research that ends in a report). An item moves through these columns:

Draft → Planned → Specifying (Spec only) → In Progress → Code Review → QA (unless skipped) → PR → Done

A Spike goes from Planned to In Progress to Done, with no branch, review or PR.

| Role | What it does |
|---|---|
| You | Write or ask for items, approve docs outside Auto Approve, answer threads, permit merges. |
| Foreman | Your single contact across items. Starts items, decides within its authority, never writes specs or code. |
| Coordinator | One per Spec or Task. Starts the workers below and moves the item through its gates. |
| Product, Architect, QA, Team lead | Write a Spec's `requirements.md`, `design.md`, `test-cases.md` and `tasks.md`. |
| Workers | Orca agents in their own worktrees. For a Spec, the coordinator turns the approved tasks into parallel Orca tasks. |
| Reviewer and QA | Independent agents that record a Code Review verdict and a QA run against the current head. |
| `pernixd` | Keeps the board, enforces the rules, rings agents, records CI from GitHub and merges. |

Each item page shows its docs and their gates, threads, review and QA reports, history and the agents assigned to it.

![An item page: a Spec in Specifying that waits on you, with requirements approved and design pending review, a Review design button beside the title, the tabs, and the item's details and approvals.](docs/images/item.png)

<img align="right" width="260" src="docs/images/phone-needs-you.png" alt="Needs you on a phone: a merge waiting for permission with an Approve 1 merge button, a thread waiting for your reply and a design doc waiting for approval.">

**Needs you** lists everything that waits on you, grouped by reason: docs to approve, merges to permit, threads where it is your turn. Messages to the foreman and your turns in threads come first, then the rest, oldest first. On a phone the same pages fit one column, with the navigation at the bottom.

To reach the web app from a phone, add an address the daemon also listens on, then open the one-use pairing link on the phone:

```sh
pernix settings listen add <address>
pernix open --addr <address>
```

A Tailscale address works as is. Any other address needs `--allow-unencrypted`.

<br clear="right">

## Install

Install the plugin in Claude Code:

```shell
/plugin marketplace add Pernix-Labs/pernix-marketplace
/plugin install pernix@pernix-labs
```

To install it for Claude Code, OpenCode and agy in one step, run `sh scripts/install.sh` from a clone (`--help` lists `--plugin`, `--dir` and ref options). For local testing from a clone:

```shell
/plugin marketplace add ./pernix-marketplace
```

At the start of each agent session the plugin installs or upgrades `pernix` and `pernixd` from the current release and registers the daemon to start at login. Releases are built for macOS, Linux and Windows, on x86_64 and arm64. Pernix needs Orca running on the same computer.

## First steps

1. Check the daemon and open the web app:

   ```sh
   pernix daemon status
   pernix open
   ```

2. Add your repo to Orca (`orca repo add --path <repo>`). It appears under Repos on the System page. When it shows "Not on the board", bind the GitHub login the daemon uses for that repo:

   ```sh
   pernix repo login <repo>
   ```

3. Start the foreman in an Orca terminal in that repo. The web app's "Start a foreman" card shows the command for each installed agent:

   | Agent | Command |
   |---|---|
   | Claude Code | `claude --agent pernix:pernix-foreman` |
   | OpenCode | `opencode`, then type `/agents` and pick `pernix-foreman` |
   | Antigravity | `agy --agent pernix-foreman` |

   Codex cannot be a foreman: it gets no wake messages.

4. Press **New item** and tell the foreman what you need, or create the item yourself. Then follow it on the board and act on Needs you.

To bring existing `docs/specs` folders onto the board, see `pernix migrate --help`.

## Documentation

- [`pernix` skill](pernix/skills/pernix/SKILL.md): every CLI command agents use, the gates and the exit codes. `pernix --help` and `pernix <command> --help` list the rest.
- [Foreman manual](pernix/agents/pernix-foreman.md) and [coordinator manual](pernix/skills/pernix-coordinator/SKILL.md): how the agents run items.
- [`docs/architecture/`](docs/architecture/): store, assignee start, spec engine, watch doorbell, quiet items, CI recorder, GitHub CI, listen addresses, project store, migrate and the plugin.
- [`docs/specs/`](docs/specs/): the requirements, design and tasks behind each feature.
- [`docs/test-cases/product/`](docs/test-cases/product/): manual checks for install, service, upgrade and release.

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

On macOS and Windows CI skips five allocation test binaries (see `build.yml`). Pull requests run
one seed (`PERNIX_TEST_ONE_SEED=1`) of the clone-conflict test `s01_disjoint_items_never_lww`
(`crates/pernix-store/tests/d1.rs`), pushes all three. The `mobile` Playwright project runs only
the specs that branch on the phone, plus a smoke set (`web/playwright.config.ts`).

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
