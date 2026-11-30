# Amendments: release-bootstrap

**Spec ID:** 2026-11-26-release-bootstrap
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

Record-only. `requirements.md`, `design.md` and `tasks.md` are approved and frozen, so changes after approval are listed here. Where this file and a frozen doc disagree, this file wins.

## AM1 Release host is this repository (human ruling 2026-11-30)

Ruling, quoted:

> Human ruling 2026-11-30: releases are published to pernix-marketplace's own GitHub Releases page, not to a second repository. The repository is public now, so plain curl downloads work from it. This supersedes requirement R1.10's default host in docs/specs/2026-11-26-release-bootstrap (ruling Q11 was made while the repository was private).

This is option (b) of requirements Q1, which Q1 (a) had set aside while the repository was private.

Superseded text:

- **R1.10, Q1 (a), design DR6.** The release host is `Pernix-Labs/pernix-marketplace`, not `Pernix-Labs/pernix-releases`. The URL base is still defined in exactly one place: `release.yml` top-level `env: RELEASE_REPO: ${{ github.repository }}`, passed to `cargo xtask manifest --url-base`. `url_base_single_place` now fails when `/releases/download/` appears in any other committed source, script or workflow line, or when the old repo name or secret name appears outside `docs/`.
- **R1.7, design DR7.** There is no `PERNIX_RELEASES_TOKEN` secret. Top-level `permissions` stays `contents: read`. The `publish` job alone sets `permissions: contents: write` and passes the built-in `GITHUB_TOKEN` as `GH_TOKEN` to its one `gh release create` step. Every other job stays read-only and secretless. `publish` still has no checkout, no cargo and no toolchain.
- **R1.9.** The tag exists when the workflow runs. `gh release create` runs with `--verify-tag`, so it attaches the release to that tag and aborts if the tag is missing. It never creates or moves a tag.
- **R10.2.** The first-tag checklist (`docs/test-cases/product/MT-REL-1-first-tag.md`) no longer creates a repo or a secret. Its first step is the version bump.
- **ci-evidence.md U2.** The unproven item is now "release upload to `Pernix-Labs/pernix-marketplace` with the built-in `GITHUB_TOKEN`". `ci-evidence.md` stays as recorded at its commit.
- **Security, publish token (requirements.md:264).** "publish token scoped to the release repo only (Q1 (a))" is replaced by: each job gets its own built-in `GITHUB_TOKEN`; only `publish` has `contents: write`, on this repository; every other job has `contents: read`.
- **NG10 (requirements.md:67).** There is no release repo or token secret to create. NG10 still excludes running the release workflow, pushing a tag and creating a GitHub release.
- **MT-REL-1 step numbers.** Dropping the old step 1 (create the release repo and secret) moved every later step up by one. `ci-evidence.md:1372` "MT-REL-1 step 7" uses the old numbering and means the current step 6 (pin the release in the plugin).
