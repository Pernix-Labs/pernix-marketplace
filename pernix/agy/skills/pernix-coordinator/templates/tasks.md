---
status: draft
createdAt: YYYY-MM-DDTHH:MM:SSZ
updatedAt: YYYY-MM-DDTHH:MM:SSZ
approvedAt: null
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: <spec title>

**Spec ID:** YYYY-MM-DD-<kebab-slug>

## All tasks

[Spec-wide gate and environment rules, folded into every worker brief. Repo-wide rules belong in the repo standards file, not here.]

- Gate: [the default gate every task runs]

## Tasks

Grammar: a task line `- [ ] <n> <title>`, then indented fields `Deps`, `Files`, `Agent`, `Verify`, `Isolation`, then indented body lines. List a `Gate:` body line only where it differs from All tasks.

- [ ] 1 <title>
  - Files: path/to/file.rs, path/to/test.rs
  - Agent: any
  - Verify: standard
  - Purpose: [what the task delivers] (R1.1, R1.2)
  - Steps:
    1. [step]
  - Acceptance: [observable end state]

- [ ] 2 <title>
  - Deps: 1
  - Files: path/to/other.rs
  - Agent: any
  - Verify: standard
  - Purpose: [what the task delivers] (R2.1)
  - Gate: [only what differs from All tasks]

## Changelog

- YYYY-MM-DD: [one line per revision]
