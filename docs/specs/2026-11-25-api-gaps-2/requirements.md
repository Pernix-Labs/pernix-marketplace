---
status: approved
createdAt: 2026-11-25T04:09:01Z
updatedAt: 2026-11-25T04:14:30Z
approvedAt: 2026-11-25T04:14:30Z
---

# Requirements: API gaps 2 (thread, review, QA and document data the merged web specs lack)

**Spec ID:** 2026-11-25-api-gaps-2
**Author:** architect worker, task_aa80e9ffb5d7

## Introduction

Plan P58, spec B of the api-gaps split (api-gaps ruling Q1). One PR, `crates/` + `Cargo.toml`/`Cargo.lock` + regenerated `web/src/api/*.ts` (`cargo xtask gen-ts`) only. Adds the API data each merged web spec shipped without, listed below with owner api-gaps-2. Each datum served over HTTP and CLI, pinned by a Rust test. UI switch = later web spec (api-switch owns hand-written `web/` now).

Contracts built on: model-rules (`ROUND_CAP`, review and QA rules, `check_title`, `check_reason`, `check_qa_case_path`), store (JSONL line DTOs with `deny_unknown_fields`, `threads/<th>.jsonl`), engine-api (`wire.rs` views, `Core::item_view` per viewer, `ROUTES`, `PROTOCOL = 2`, markdown `Mode.lines`, K18 budgets), cli (every route a command, typed `--json`), watch (journal damage handling), api-gaps (R12 compat rules, rulings Q2, Q3, Q9, Q10, Q13).

### Source list (verbatim)

| # | Text (verbatim) | Source |
|---|---|---|
| S1 | "**DV1** Code Review rows and reports omit finding counts. Owner: api-gaps-2 (seam `reports/model.ts` `roundRow`)." | `docs/specs/2026-11-24-docs-reports-ui/closeout.md:236` |
| S2 | "**DV2** Round cap banner ordinal from `rejections`, no cap value. Owner: api-gaps-2 (seam `item/confirm.tsx` `capText`)." | `docs/specs/2026-11-24-docs-reports-ui/closeout.md:237` |
| S3 | "**DV3** QA phase 1 shows overall `caseVerdict` and cases file, no per-case review table. Owner: api-gaps-2 (seam `reports/QaCard.tsx` phase 1)." | `docs/specs/2026-11-24-docs-reports-ui/closeout.md:238` |
| S4 | "**DV7** Gutter numbers per daemon block (`data-l` from-to), not per source line. Owner: api-gaps-2. Note for api-gaps-2: the daemon marks depth-0 blocks only; per-line `data-l` marks would allow a per-line gutter; seam `annotate/blocks.ts` `parseBlocks` (accepted msg_810a92f71a67)." | `docs/specs/2026-11-24-docs-reports-ui/closeout.md:242` |
| S5 | "The DS3 api-gaps title seam is `title.ts` `titleOf`." | `docs/specs/2026-11-23-threads-docs-ui/closeout.md:42` |
| S6 | "**DV1** No Unread row/post state (D2, Q5a; owner api-gaps)." | `docs/specs/2026-11-23-threads-docs-ui/design.md:289` |
| S7 | "**DV3** Thread title = first line of first post; New thread has no Title field (D11, Q2; owner api-gaps)." | `docs/specs/2026-11-23-threads-docs-ui/design.md:291` |
| S8 | "Deferred to spec api-gaps-2: threads-docs-ui DV3 / D11 / Q2 (thread title), DV1 / D2 / Q5a-d (unread, finding count, round cap, per-case verdicts)." | `docs/specs/2026-11-23-api-gaps/requirements.md:34` |
| S9 | "Dropped: F2 (restore quarantine `why`) [...] F4-F6: spec api-gaps-2." / "its store format changes under Q3 are F4 (`threads/<th>.jsonl` open line title), F5 (review round finding count), F6 (QA case review per-case verdicts)." | `docs/specs/2026-11-23-api-gaps/requirements.md:255`, `:283` |
| S10 | Requirement 10 (thread title) and Requirement 11 (unread, finding count, round cap, per-case QA verdicts), text moved verbatim, plus "Rulings that apply to spec api-gaps-2" Q9, Q10, Q13. | `docs/specs/2026-11-23-api-gaps/requirements.md:281-318` |
| S11 | `amendments.md`: no item assigned to api-gaps-2 (checked; its deviations are record-only for spec A). | `docs/specs/2026-11-23-api-gaps/amendments.md` |

S5-S7 say owner "api-gaps"; spec A deferred them here (S8). The threads-docs-ui closeout assigns nothing else. api-gaps `design.md` has no "Dropped: F4-F6" line; the line is in its `requirements.md:255` (S9).

### Deviation -> requirement -> seam

| Req | Closes | Seam (later web spec) |
|---|---|---|
| R1 | S5, S7, S10 R10 | `web/src/threads/title.ts` `titleOf` |
| R2 | S6, S10 R11.1-R11.4, Q9 | none yet (threads-docs-ui: "no seam needed now") |
| R3 | S1, S10 R11.5, Q13 | `web/src/reports/model.ts` `roundRow` |
| R4 | S2, S10 R11.6 | `web/src/item/confirm.tsx` `capText` |
| R5 | S3, S10 R11.7-R11.8, Q10 | `web/src/reports/QaCard.tsx` phase 1 |
| R6 | S4 | `web/src/annotate/blocks.ts` `parseBlocks` |
| R7 | cross-cutting (CLI flags S10 R10.6, R11.9; compat Q2, Q3) | none |

## Alignment with Product Vision

- K13: threads named by topic (R1); unread marks (R2).
- K5: review rounds carry finding counts (R3); round cap shown (R4).
- K6: phase 1 case review per case (R5).
- K25: annotation gutter per source line (R6).
- K14: every new request field and route has a CLI flag or command (R7).
- K18: per-viewer unread and per-line marks within stated budgets (NFR).
- Ruling 2026-11-17 "Approved": designs 2.1 (screen 05 Unread row and post state, 06 "Round cap 3" and "3 findings", 06 case table "Case review" column, 14 source line numbers). Rulings > designs > proposal.

## Goals

- **G1.** Every R1-R6 datum served by the daemon, reachable over HTTP and CLI, each pinned by a Rust test.
- **G2.** `web/src/api/*.ts` regenerated, committed, drift check green; additive only: no existing generated type renamed, removed or narrowed; web typecheck, lint, unit, build, e2e green with no hand-written `web/` file changed.
- **G3.** Item files written before this spec load and seal-check `Match` unchanged; files written by this spec round-trip byte-stable; absent new keys mean today's meaning (api-gaps Q3).
- **G4.** Unread marks never reach repo files, history, watch or sync (Q9).
- **G5.** `PROTOCOL` stays 2 unless a wire type changes incompatibly; design.md says which and why.

## Non-goals

- **NG1.** Hand-written files under `web/`. api-switch owns `web/` except `web/src/api`; UI switches = later web spec.
- **NG2.** Release (P9), starting workers (P11), role changes.
- **NG3.** Case title in the API (Q10: "case title stays out of the API"; folder derivable from the case path).
- **NG4.** Daemon parsing review or QA report markdown for counts or verdicts (Q13).
- **NG5.** Unread on the board, in watch output or in `/api/events` frames. Not in S1-S11; designs show Unread on thread rows and posts only (05).
- **NG6.** Who records CI (P60), threads-docs-ui DV2/DV4-DV6/DV8, docs-reports-ui DV4-DV6/DV8. Other owners.
- **NG7.** Store format version marker, version bump or backfill (api-gaps Q3).

## Requirements

### Requirement 1: Thread title (S5, S7; api-gaps R10)

**User Story:** As the human, I want to name a thread when I open it, so that the list reads by topic.

#### Acceptance Criteria

1. WHEN `open-thread` carries a title THEN the thread SHALL store it in the `threads/<th>.jsonl` open line (F4) and `ThreadView.title` SHALL return the trimmed title.
2. IF the title is empty after trim, over 120 chars, or has control chars THEN `open-thread` SHALL be refused 422 with the `check_title` text rule (`TextField::Title`); nothing SHALL change.
3. IF `open-thread` carries no title THEN `ThreadView.title` SHALL be `null`.
4. WHEN a thread stored before this spec (open line without title) is read THEN `ThreadView.title` SHALL be `null` and its file SHALL stay byte-unchanged.
5. IF `reply` carries a title THEN it SHALL be refused 422; nothing SHALL change.
6. WHEN `open-thread` is replayed with the same idempotency key and a different title THEN the replay SHALL be refused as a key reuse (title in the fingerprint).
7. WHEN `pernix thread open` runs with `--title <text>` THEN the request SHALL carry the title, and `pernix item show` text output SHALL print it on the thread line.

### Requirement 2: Per-viewer unread (S6; api-gaps R11.1-R11.4, Q9)

**User Story:** As the human or an agent, I want threads and posts with posts I have not read marked, so that I see what is new.

#### Acceptance Criteria

Unread (Q1): a post by another actor that the viewer has not marked read. Read for a viewer = at or before the viewer's mark in that thread, or at or before the upgrade baseline (R2.11). A viewer's own posts are never unread. Viewer = the identity the API already resolves for the request (`Core::item_view` viewer). Marks are kept per viewer; agents get no marks unless design.md shows a need, and design.md states the decision and what an agent viewer gets in `unread` and from mark-read.

1. WHEN a viewer reads an item THEN each `ThreadView` SHALL carry `unread` for that viewer: true IF the thread has an unread post for that viewer.
2. WHEN a viewer reads an item THEN each `PostView` SHALL carry `unread` for that viewer: true IF the post is unread for that viewer.
3. WHEN one viewer's mark moves THEN no other viewer's `unread` values SHALL change (per-viewer marks, Q9).
4. WHEN the viewer marks a thread read (new route `POST /api/items/{id}/threads/{th}/read`, both listeners, and CLI `pernix thread read`) without `upTo` THEN the mark SHALL move to the thread's newest post and `unread` SHALL be false for that viewer.
5. WHEN the daemon restarts THEN every read mark SHALL be as before the restart.
6. WHEN a viewer posts in a thread (`open-thread` or `reply`) THEN the thread SHALL be read for that viewer up to that post.
7. WHEN a mark moves THEN no history event, no watch hit and no `/api/events` frame SHALL be produced.
8. WHEN a mark moves THEN no file under any repo's `.pernix/` worktree SHALL change and no git commit SHALL be made (Q9 condition test).
9. WHEN marks are written THEN they SHALL be written only under the daemon data dir, atomically (tmp + rename).
10. IF the marks file is damaged at open THEN the daemon SHALL move it aside, report it as the watch journal reports damage, and start with every thread read up to its newest post.
11. WHEN the daemon first opens a data dir without a marks file (first run after upgrade) THEN every existing post SHALL be read for every viewer, including viewers first seen later. This baseline applies once, at upgrade; there is no per-viewer first-open baseline.
12. IF the mark-read route names an unknown item or thread THEN it SHALL be refused 404 with the existing not-found variant; nothing SHALL change.
13. WHEN a viewer reads a thread it never marked read and never posted in THEN every post by another actor created after the upgrade baseline (R2.11) SHALL be unread for that viewer and `ThreadView.unread` SHALL be true (a human sees an agent's question in a thread the human never opened).
14. WHEN mark-read carries `upTo` (a post id; route body and CLI `--up-to <post>`, Q2) THEN the mark SHALL move to that post, and posts after it SHALL stay unread for that viewer.
15. IF `upTo` names a post at or before the viewer's current mark THEN the mark SHALL not move (never backwards).
16. IF `upTo` names a post not in the thread THEN mark-read SHALL be refused with an existing variant named in design.md; nothing SHALL change.
17. IF the marks file is damaged at open THEN item reads, `open-thread` and `reply` SHALL succeed as with an undamaged file (marks reset per R2.10).

### Requirement 3: Review finding count (S1; api-gaps R11.5, Q13)

**User Story:** As the human, I want each Code Review round to show how many findings it had, so that I see why an item moved back.

#### Acceptance Criteria

1. WHEN `record-review` carries a finding count THEN the round SHALL store it (F5) and `RoundView.findings` SHALL return it.
2. IF `record-review` carries no finding count, or the round was stored before this spec THEN `RoundView.findings` SHALL be `null`.
3. WHEN `record-review` is replayed with the same key and a different count THEN the replay SHALL be refused as a key reuse.
4. WHEN `pernix review record` runs with `--findings <n>` THEN the request SHALL carry the count.

### Requirement 4: Round cap value (S2; api-gaps R11.6)

**User Story:** As the human, I want the cap shown with the round count, so that the banner says "round 3 of 3".

#### Acceptance Criteria

1. WHEN `ItemView` is served THEN `ReviewView.cap` and `QaView.cap` SHALL equal `pernix_rules::ROUND_CAP`, the value `held` applies.
2. WHEN `pernix item show` prints the Review and QA lines THEN each SHALL include `cap <n>`.

### Requirement 5: Per-case QA verdicts (S3; api-gaps R11.7-R11.8, Q10)

**User Story:** As the human, I want the phase 1 case review per case, so that I see which cases the reviewer rejected and why.

#### Acceptance Criteria

1. WHEN `record-case-review` carries per-case verdicts (case path, `Verdict`, optional note) THEN QA state SHALL store them (F6) and `QaView.caseReviews` SHALL return them in request order.
2. IF `record-case-review` carries no per-case verdicts, or was stored before this spec THEN `QaView.caseReviews` SHALL be empty and `QaView.caseVerdict` SHALL be as today.
3. IF a per-case path is not in the case paths of the current `record-qa-cases` THEN `record-case-review` SHALL be refused 422; nothing SHALL change.
4. IF a per-case path appears twice THEN `record-case-review` SHALL be refused 422; nothing SHALL change.
5. IF a per-case note fails the `check_reason` text rule THEN `record-case-review` SHALL be refused 422; nothing SHALL change.
6. WHEN `record-qa-cases` records a new case set THEN `QaView.caseReviews` SHALL be empty (as `case_review` is reset today).
7. WHEN `record-case-review` is replayed with the same key and different per-case verdicts THEN the replay SHALL be refused as a key reuse.
8. WHEN `pernix qa case-review` runs with a repeatable per-case flag (syntax in design.md) THEN the request SHALL carry each case's path, verdict and note.
9. IF `record-case-review` carries per-case verdicts AND any is `changes-requested` AND the overall verdict is `pass` THEN it SHALL be refused 422 with an existing variant named in design.md; nothing SHALL change (Q4).
10. IF `record-case-review` carries no per-case verdicts THEN any overall verdict SHALL be accepted as today.

### Requirement 6: Per-source-line marks in rendered documents (S4)

**User Story:** As the human annotating a document, I want a line number per source line, so that the gutter matches the lines my note covers.

#### Acceptance Criteria

Paragraph marks (Q3 O2) are conditional: they hold only if design.md shows R6.6 and the render budget (NFR) can both be met. IF design.md shows they cannot THEN the design gate returns to Q3 O1 with the reason, and R6.1 and R6.6 drop paragraphs.

1. WHEN a markdown attachment is rendered with lines (`GET .../attachments/{at}/rendered`) THEN each list item, table row, blockquote child block, each line of a code block and each source line of a paragraph SHALL carry its own source line range in a per-line mark attribute distinct from `data-l` (name in design.md).
2. WHEN a document is rendered with lines THEN the depth-0 `<div data-l="from-to">` wrappers SHALL be byte-identical to today's output for the same source (current `parseBlocks` unchanged).
3. WHEN a document is rendered without lines (descriptions, posts, `/api/render`) THEN the output SHALL carry no per-line mark.
4. WHEN a rendered document is sanitised and served THEN every per-line mark SHALL survive in the HTML the CLI and UI receive, and raw HTML in the source SHALL still render as text.
5. WHEN the CLI renders an attachment as HTML THEN its output SHALL carry the same per-line marks as the HTTP response.
6. WHEN a paragraph is rendered with lines THEN its output with every per-line attribute removed SHALL be byte-identical to today's output for the same source.

### Requirement 7: Compatibility, CLI and generated types (cross-cutting)

**User Story:** As the api-switch web spec, I want the new data added without breaking the types I compile against, so that both specs merge in either order.

#### Acceptance Criteria

1. WHEN types are regenerated THEN every new wire field SHALL be TS-optional and every existing generated type SHALL keep its fields, names and unions (api-gaps Q2); no new member SHALL be added to an exhaustively-switched union.
2. WHEN a refusal is added THEN it SHALL reuse an existing `RuleError`/`ApiError` variant; design.md SHALL name each.
3. WHEN item files written before this spec (main-era fixtures: thread open line, review round, QA case review) are loaded THEN they SHALL load and seal-check `Match`.
4. WHEN a file written by this spec is loaded and written again THEN it SHALL round-trip byte-stable.
5. WHEN `pernix_api::ROUTES` is checked THEN the new mark-read route SHALL be served on both listeners and have a CLI command (route-to-CLI test).
6. WHEN `pernix item show --json` runs THEN its output SHALL carry `title`, `unread`, `findings`, `cap` and `caseReviews` exactly as the HTTP `ItemView`.
7. WHEN `PROTOCOL` is checked THEN it SHALL stay 2 unless design.md names a wire type that changes incompatibly.

## Non-Functional Requirements

### Code Architecture and Modularity
- Rules own validation (title, finding count, per-case paths and notes); store owns F4-F6 line formats; engine owns read marks (data dir) and per-viewer views; api maps the route; cli maps flags. Read marks are not a `Command` (no history, no idempotency key).

### Performance (K18)
- Item read with unread for one viewer: allocations ≤ today's measured 870 + bound named in design.md; time within the api-gaps release ceiling (≤ 5 ms, 211 events).
- Mark read: no git work, one atomic data-dir write; ceiling in design.md.
- Rendering with per-line marks: within the engine-api markdown budget; design.md states the measured delta.

### Security
- Per-line marks are daemon-written attributes with numeric values only; raw HTML in sources stays text (R6.4).
- Read marks hold actor identities and post ids only; never written to repo files, logs sent anywhere or fixtures (Q9).

### Reliability
- Marks file atomic write; damage moved aside and reported, never blocks reads or posts (R2.9, R2.10, R2.17).
- Old builds read F4-F6 lines as `Corrupt` (unreadable, no write, nothing lost); accepted, nothing released (api-gaps Q3).

### Usability
- Every new datum on HTTP and CLI (K14). CLI text output adds title, unread and cap where it already prints threads, Review and QA; findings and per-case verdicts are `--json` only (text output lists no rounds or cases today).

## Store format changes (Q3)

Absent key = today's meaning; no backfill; no version marker.

- **F4** `threads/<th>.jsonl` open line: `title` (R1).
- **F5** review round: finding count (R3).
- **F6** QA case review: per-case verdicts; current case paths stored where R5.3 can check them (today only in the `qa-cases` history op).
- Read marks: daemon data dir only, not a store format (R2).

## Notes for design

- design.md SHALL list every store-format field added, with one example line each.
- design.md SHALL state `PROTOCOL` stays 2 or why it changes (R7.7), and flag any generated-type rename or removal (none expected).
- design.md SHALL name the existing variant each new refusal reuses (R7.2).
- design.md SHALL state K18 ceilings for item read with unread, mark read and rendering with per-line marks, measured on this host.
- design.md SHALL say how `PostView.unread` is computed without a per-post allocation and how per-viewer views stay out of any shared cache.
- design.md SHALL decide whether agents get marks (R2 rule) and name the variants R2.16 and R5.9 reuse.
- design.md SHALL hold a text tables note for the web spec naming the R5.9 refusal code.
- design.md SHALL show whether paragraph marks meet R6.6 and the render budget, or return Q3 to O1 with the reason.

## Deviations from inherited requirement text

- **DR1** api-gaps R11 split into R2 (unread), R3 (finding count), R4 (cap), R5 (per-case); R10 is R1.
- **DR2** R2.2 `PostView.unread` added beyond R11.1: design 05 shows an Unread post state (S6 "row/post state").
- **DR3** R2.10-R2.11 and R2.7 "no `/api/events` frame" added from ruling Q9 and K15.
- **DR4** R5.3 "recorded case paths" read as the paths of the current `record-qa-cases`; R5.5 note rule (`check_reason`) and R5.6 reset added.
- **DR5** R6 marks use a new attribute, not `data-l` as S4 says, so today's `parseBlocks` (reads `data-l` on depth-0 children) keeps working (G2). Paragraph source lines also marked (Q3 O2, conditional, R6.6).
- **DR6** R4 serves the cap on the item view only; not in `/api/system`.
- **DR7** Findings and per-case verdicts are CLI `--json` only (Usability).

DR5-DR7 accepted (foreman msg_d2f8359a3897).

## Size and split

Estimate 12-14 tasks: R1 (rules + store F4 + wire + CLI), R2 (marks file, per-viewer view, route + CLI, upgrade and damage), R3, R4, R5 (store F6 + rules + CLI), R6 (renderer), compat fixtures, gen-ts, budgets, closeout. Under 15: no split proposed. If design lands above 15, split O1: R2 alone as its own spec.

## Traceability (merge gate)

Each criterion R1.1-R7.7 maps to one Rust test; tasks.md names test and file per criterion; closeout holds the requirement-to-test table; a criterion without a test says why.

Verdict ask needs the requirement-to-test table and an independent review.

## Standing rules (every task)

Tests use scratch HOME and scratch data dirs, never `~/.pernix`, never a real service manager (service tripwire green), never the human repos, gh auth, SSH keys or a push to a real remote. Every gate run has a hard timeout. One shared `CARGO_TARGET_DIR`; `cargo clean -p <member>` before each gate run; after `cargo clean -p pernix-orca`, `cargo build -p pernix-orca --features fake --bin fake-orca`. Env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset ORCA_*` names; never the live Orca socket, real `orca`, `claude`, `agy`, `opencode`, never `~/.gitconfig`; loopback ephemeral ports only. No desktop or browser driving, no sudo/osascript/security/sfltool. No real user name, home path, private repo name or token-shaped literal in committed files. pnpm only; check-pm green; web stays Preact. Stop under 8 GiB free; delete temp files before worker_done. Rust under `~/.cargo/bin`. No co-author lines; ≤ 8 new generated `web/src/api/*.ts` files per commit, else escalate; a refused commit -> ask. Write only `crates/`, `Cargo.toml`, `Cargo.lock`, generated `web/src/api/*.ts` and this spec dir.

## Rulings (requirements gate, foreman msg_d2f8359a3897)

Approved, no split.

1. [x] **Q1 Unread for a viewer with no marks.** Unread = a post by another actor the viewer has not marked read. Upgrade baseline once: everything existing is read (R2.11). No per-viewer first-open baseline: a never-opened thread shows its other-actor posts unread (R2.13). Marks per viewer identity as the API resolves it; no agent marks unless design needs them (R2 rule, R2.3). A damaged marks file never blocks reads or posts (R2.17).
2. [x] **Q2 Mark-read race.** O1: optional `upTo` post id on route and CLI; mark moves to it, never backwards (R2.4, R2.14-R2.16).
3. [x] **Q3 Per-line granularity.** O2: paragraph source lines also marked, if rendered bytes are unchanged apart from the new attribute and within the render budget (R6.1, R6.6). If design shows it cannot: O1 with the reason at the design gate.
4. [x] **Q4 Overall vs per-case verdict.** O2: refuse overall `pass` when a sent case is `changes-requested`, only when per-case data is sent; calls without it unchanged (R5.9, R5.10). Refusal code in the design.md text tables note for the web spec.
