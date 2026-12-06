---
status: draft
createdAt: YYYY-MM-DDTHH:MM:SSZ
updatedAt: YYYY-MM-DDTHH:MM:SSZ
approvedAt: null
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: <spec title>

**Spec ID:** YYYY-MM-DD-<kebab-slug>

## Preconditions

- [Setup shared by every case]

## Cases

### TC1 <flow title>

Covers: R1.1-R1.3

1. [Action]
2. [Action]

Expected: [observable result]

### TC2 <flow title>

Covers: R2.1

1. [Action]

Expected: [observable result]

## Changelog

- YYYY-MM-DD: [one line per revision]
