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

# Requirements: <spec title>

**Spec ID:** YYYY-MM-DD-<kebab-slug>

## Introduction

[What changes and why, in a few sentences.]

## Facts

[Current behavior the requirements build on, each with a `file:line` ref.]

- **F1.** [Fact] (`path/to/file.rs:123`)

## Goals

- **G1.** [Outcome, stated as a verifiable end state.]

## Non-goals

- **NG1.** [Excluded item. Reason.]

## Requirements

### Requirement 1: <name>

1. WHEN [event] THEN [system] SHALL [response]
2. IF [precondition] THEN [system] SHALL [response]

Cite criteria as `R<n>.<m>` (R1.2 = requirement 1, criterion 2).

## Constraints

[One list. Only constraints that apply; no "none" lines.]

- [Constraint]

## Open questions

1. **Q1.** [Question.] O1: [option]. O2: [option].

## Changelog

- YYYY-MM-DD: [one line per revision]
