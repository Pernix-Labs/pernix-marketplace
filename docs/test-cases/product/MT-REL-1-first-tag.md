# MT-REL-1 First tagged release

- **ID:** MT-REL-1
- **Kind:** manual product case. Steps 1-7 are the foreman's: releases and the self-update after a release are the foreman's (project ruling). Step 8 is the human's. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-26-release-bootstrap (requirements R1, R3.4, R10.1, R10.2; design.md "Closeout (R10)"; amendments.md AM1).
- **Automated coverage:** static and local only: `tests/unit/release-workflow.test.mjs`, `xtask/src/release.rs` unit tests, `tests/integration/bootstrap.test.mjs`, evidence E1-E7 in `docs/specs/2026-11-26-release-bootstrap/ci-evidence.md`. Nothing ran on GitHub.

## Preconditions

1. GitHub Actions billing works for the Pernix source repo (macOS and Windows runners start).
2. A plain Terminal.app or iTerm window on the Mac (arm64) at the root of a Pernix checkout on `main`, `gh` logged in with rights to merge PRs and push tags on `Pernix-Labs/pernix-marketplace`. The repo is public, so the release assets download with plain `curl`; the Release workflow publishes them there with the built-in `GITHUB_TOKEN` (no secret to create).
3. The Rust toolchain is on `PATH` (`export PATH="$HOME/.cargo/bin:$PATH"`). `X.Y.Z` below is the new version, greater than the current `[workspace.package] version` in `Cargo.toml`. Step 3 also needs Node.js 22.18+, pnpm through corepack and the Playwright browser (`cd web && pnpm install --frozen-lockfile && pnpm run e2e:install`).
4. No Pernix login service in this macOS account: `launchctl print gui/$(id -u)/io.github.pernix-labs.pernixd` prints `Could not find service`. Step 8 registers the real service under that label.

## Steps

1. Bump the workspace version.

   ```sh
   git switch -c release-vX.Y.Z
   sed -i '' 's/^version = "[0-9.]*"/version = "X.Y.Z"/' Cargo.toml
   cargo update --workspace
   cargo test -p xtask --locked
   git commit -am "chore: release vX.Y.Z"
   git push -u origin release-vX.Y.Z
   gh pr create --fill
   ```

   Expected: `git diff main -- Cargo.toml` shows only the `version = "X.Y.Z"` line; `Cargo.lock` changes only the workspace crates' versions; xtask tests pass (`manifest_version_not_above_workspace` included).

   Undo: `gh pr close --delete-branch`.

2. Merge the PR after CI is green.

   ```sh
   gh pr merge --squash --delete-branch
   git switch main && git pull --ff-only
   grep '^version' Cargo.toml
   ```

   Expected: `version = "X.Y.Z"` with its trailing comment.

   Undo: `git revert` the merge commit in a new PR (only before step 4).

3. Run the release gate on this Mac, quiet (no other builds or tests running, on AC power). About 40 minutes; the 30 min soak is the last step.

   ```sh
   uptime
   cargo xtask perf; echo "exit $?"
   ```

   Expected: `exit 0`: every time, memory and count ceiling met at its approved value. Record the load average. A failure ends with `xtask: perf: N of 11 steps failed:` and the failing commands: record their output; rerun once when the load average was high, else fix in a new PR and restart at step 1. Linux and Windows figures (report-only) come from `gh workflow run perf.yml --ref main`.

   Undo: none (it writes only build output: `target/`, `web/node_modules`, `web/dist`).

4. Tag and push.

   ```sh
   git tag vX.Y.Z && git push origin vX.Y.Z
   ```

   Expected: `* [new tag] vX.Y.Z -> vX.Y.Z`.

   Undo (only if step 5 failed and nothing was published): `git push --delete origin vX.Y.Z && git tag -d vX.Y.Z`.

5. Watch the Release run.

   ```sh
   gh run watch "$(gh run list --workflow Release --limit 1 --json databaseId -q '.[0].databaseId')" --exit-status; echo "exit $?"
   ```

   Expected: jobs `tag` and `web`, six `build` jobs (`aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`, `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`), `assemble` and `publish` all green, `exit 0`. A failed build job means `publish` is skipped and nothing is released: record the failing job's log, undo step 4, fix, restart at step 1 with a new version or the same one.

   Undo: none (read only).

6. Verify the release assets.

   ```sh
   R=$(mktemp -d) && gh release download vX.Y.Z --repo Pernix-Labs/pernix-marketplace --dir "$R"
   ls "$R" | wc -l
   (cd "$R" && shasum -a 256 -c SHA256SUMS)
   ```

   Expected: `14` (12 binaries `pernix-X.Y.Z-<target>[.exe]` and `pernixd-X.Y.Z-<target>[.exe]`, `SHA256SUMS`, `manifest.txt`); 12 lines ending `: OK`, no `FAILED`.

   Undo (bad release): each line runs on its own; `--cleanup-tag` already deletes the remote tag, so line 2 pushes a delete only if the tag is still there.

   ```sh
   gh release delete vX.Y.Z --repo Pernix-Labs/pernix-marketplace --yes --cleanup-tag
   git ls-remote --exit-code origin refs/tags/vX.Y.Z && git push --delete origin vX.Y.Z
   git tag -d vX.Y.Z
   ```

7. Pin the release in the plugin (normal PR, R3.4).

   ```sh
   git switch -c manifest-vX.Y.Z
   v=$(cat src/pernix/VERSION) && echo "${v%.*}.$((${v##*.} + 1))" > src/pernix/VERSION
   cargo xtask manifest --sums "$R/SHA256SUMS" --version X.Y.Z --url-base https://github.com/Pernix-Labs/pernix-marketplace/releases/download/vX.Y.Z --out src/pernix/bin/manifest.txt
   diff src/pernix/bin/manifest.txt "$R/manifest.txt" && echo same
   node scripts/build.mjs && node scripts/build.mjs --check
   cargo test -p xtask --locked
   git add src/pernix/VERSION src/pernix/bin/manifest.txt tests/unit/pernix-guard-adapters.test.mjs tests/unit/pernix-manuals.test.mjs pernix && git commit -m "chore(plugin): pin release vX.Y.Z"
   git push -u origin manifest-vX.Y.Z && gh pr create --fill
   ```

   Also replace the `src/pernix/bin/manifest.txt` sha256 pin in `tests/unit/pernix-guard-adapters.test.mjs` and `tests/unit/pernix-manuals.test.mjs` with the new manifest hash, and commit both files with the pin.

   Expected: `same`; `src/pernix/VERSION` and the generated `plugin.json` versions are one patch higher, so installed plugins refresh (release-bootstrap Q2); `--check` prints `clean (...)`; `committed_manifest_parses` and `manifest_version_not_above_workspace` pass. Merge after CI is green, then `git switch main && git pull --ff-only`.

   Undo: `gh pr close --delete-branch` before merge; after merge, revert in a new PR (the empty manifest makes the bootstrap do nothing again).

8. Fresh scratch HOME bootstrap on the Mac (last step; real launchd, human only).

   ```sh
   S=$(mktemp -d)
   HOME=$S sh pernix/bin/pernix-bootstrap; echo "exit $?"
   HOME=$S "$S/.local/bin/pernixd" --version
   launchctl print gui/$(id -u)/io.github.pernix-labs.pernixd | grep 'state ='
   ```

   Expected: `pernix: installed X.Y.Z; add ~/.local/bin to PATH`, `exit 0`; `pernixd X.Y.Z`; `state = running`. Running the bootstrap line again prints nothing and exits 0 (up to date). Record any Gatekeeper prompt (none expected: `curl` downloads carry no quarantine flag).

   Undo:

   ```sh
   HOME=$S "$S/.local/bin/pernix" daemon uninstall; echo "exit $?"
   launchctl print gui/$(id -u)/io.github.pernix-labs.pernixd
   rm -rf "$S" "$R"
   ```

   Expected: `unregistered launchd io.github.pernix-labs.pernixd` among the output lines, `exit 0`; then `Could not find service`.

## Record

Paste per step: the command, the exit status and the expected-output lines into `docs/specs/2026-11-26-release-bootstrap/journal.md` under an "MT-REL-1" heading with the date, the tag, the Release run URL and the macOS version. Remove user names and home paths before pasting. Move each item this case proves off the unproven list in `ci-evidence.md` ("Closeout (R10)").
