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
node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs
```
