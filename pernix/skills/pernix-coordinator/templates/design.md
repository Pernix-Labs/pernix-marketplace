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

# Design: <spec title>

**Spec ID:** YYYY-MM-DD-<kebab-slug>
**Requirements:** [requirements.md](./requirements.md)

## Overview

[The approach in a few sentences.]

## Code reuse

- **[Existing code]** (`path/to/file.rs:123`): [how it is used or extended]

## Components and interfaces

### <Component>

- **Purpose:** [what it does]
- **Interfaces:** [public functions, commands, endpoints]

## Data and wire changes

[Stored data, wire formats, protocol changes. Say "None" only if there are none.]

## Error handling

| Case | Result |
| --- | --- |
| [case] | [result] |

## Unit tests

- [What is tested, where]

## Integration tests

- [What is tested, where]

## End-to-end tests

[Only when the item has no QA. With QA, delete this section: the test-cases doc covers it.]

## Open questions

1. **Q1.** [Question.] O1: [option]. O2: [option].

## Changelog

- YYYY-MM-DD: [one line per revision]
