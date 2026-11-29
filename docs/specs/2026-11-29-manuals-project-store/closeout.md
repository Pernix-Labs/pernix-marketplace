Record of shipped state against [requirements.md](./requirements.md), [design.md](./design.md) and [tasks.md](./tasks.md) (approved, frozen). Where they differ, this file describes what shipped.

# Closeout: 2026-11-29-manuals-project-store

Base: main `f54aab3`. Sources: requirements, design, tasks, [journal.md](./journal.md) (rulings and verifier notes), `git diff f54aab3..HEAD`. `F` = `pernix-foreman` agent, `C` = `pernix-coordinator` skill, `S` = `pernix` skill.

## 1. What shipped

| Task | Commit | Change |
|---|---|---|
| 1 | `fbe1f8f1` | `tests/helpers/cli-forms.mjs`: `formArgs()` (required flags, `required_unless_present` groups, positional counts per form, parent `global = true` flags and positionals passed down) and `checkArgs(cmd)`; `formFlags()` now built from `formArgs()`, so every `project *` form has `--project`. Tests `formArgs reads clap requirements`, `required args per form`. No manual change. |
| 2 | `60d34a79` | S: new `## Project`, create refusal and retype rule in `## Items`, `## Reach` and exit rows 4 and 16 name `pernix` and `pernixd` and project entries. VERSION `0.0.5`, manifests regenerated. `M1_SHA` pin of `src/pernix/skills/pernix/SKILL.src.md` moved to the new bytes. |
| 3 | `c37ada37` | F: new `## Project data` (reads per item, ruling and context writes, legacy `foreman.md` copy), `foreman.md` run id only, human-only list, exit 4 thread, fresh read before `gh pr merge`, create and retype pointer lines, start sweep takes pending docs now in `autoApprove`. C `## Load first` gains `project`. Role table F rows. |
| 4 | `11265cb2` | C: reads rulings and charter at `## Start` and before each review, A goal line, cap ruling from the project, `## Foreman` takes forwarded rulings, `## Never` project-store writes, `dag` override by foreman or human, product-change lead sentence. Role table C rows. |

No change under `crates/`, `web/`, `Cargo.*`, `xtask/`, `scripts/`.

## 2. Requirement to test

Every test name was confirmed with `grep "test('<name>'"` in its file. Files are under `tests/unit/`: `M` = `pernix-manuals.test.mjs`, `K` = `pernix-skill.test.mjs`.

| Req | Final section | Test | File |
|---|---|---|---|
| R1.1 | S `## Project` | `project section`, `sections in order` | K |
| R1.2 | F `## Project data` | `foreman reads project data per item` | M |
| R1.3 | F `## Project data`, C `## Start`, S `## Project` | `foreman reads project data per item`, `coordinator reads rulings and charter`; `project section` | M; K |
| R1.4 | F `## Gates` | `gates read against project rulings and charter`, `auto approve rule` | M |
| R1.5 | C `## Start`, `## Spec phases` step 2 | `coordinator reads rulings and charter` | M |
| R1.6 | C `## Spec phases` | `architect goal names project rulings` | M |
| R1.7 | F, C `## Reaching the human` | `standing human ruling defined`, `product change defined verbatim` | M |
| R1.8 | C `## Hard rules` 2 | `cap ruling from the project or the item` | M |
| R1.9 | F `## Project data` (names `pernix project show --project <key>`) | `charter conflict goes to the human` | M |
| R1.10 | S `## Project` | `project section` (needle `who changed what; not an event feed`, DV4) | K |
| R2.1 | F `## Watch lines` `thread-open`, `## Board state` | `rulings recorded by scope` | M |
| R2.2 | F `## Project data` | `rulings recorded by scope` | M |
| R2.3 | F `## Project data`, S `## Project` | `context add and rm`; `project section` (S full forms) | M; K |
| R2.4 | C `## Never`, `## Foreman` | `coordinator writes nothing to the project store`; role table C rows | M |
| R2.5 | F `## Project data` | `rulings recorded by scope` | M |
| R2.6 | F `## Board state` | `foreman.md holds only the run id`, `foreman state file is foreman.md only` | M |
| R2.7 | S `## Project` | `project section` | K |
| R3.1 | F `## Board state` | `foreman.md holds only the run id`, `foreman state file is foreman.md only` | M |
| R3.2 | F `## First action`, `## Resume` | `foreman.md holds only the run id`, `run id from foreman.md` | M |
| R3.3 | F `## Project data` | `legacy foreman.md lines copied once, never edited` | M |
| R4.1 | F `## Reaching the human` | `human-only actions listed and never run`, `foreman never edits human settings` | M |
| R4.2 | S `## Project` | `project section` | K |
| R4.3 | C `## Never` | `coordinator writes nothing to the project store` | M |
| R4.4 | F `## Reaching the human` | `human-only actions listed and never run` | M |
| R4.5 | F, C, S | `human-only actions listed and never run` | M |
| R5.1 | F `## PR verdict` | `merge permission line` | M |
| R5.2 | F `## PR verdict` | `merge read right before gh pr merge` | M |
| R5.3 | F, C | `auto values read only from item json` | M |
| R5.4 | F, C, S | `no default words` | M |
| R6.1 | F, C, S | `no auto flag on a create line` | M |
| R6.2 | S `## Items`, F `## Board state` pointer | `create and retype refusals stated`; `items section` | M; K |
| R6.3 | S `## Items`, F `## Board state` pointer | `create and retype refusals stated`; `items section` | M; K |
| R6.4 | S `## Items`, F `## Board state` pointer | `create and retype refusals stated`; `items section` | M; K |
| R7.1 | S `## Reach` | `pernix and pernixd upgraded together`, `reach section` | K |
| R7.2 | S `## Exit codes` row 4 | `pernix and pernixd upgraded together` | K, M |
| R7.3 | F `## Reaching the human` | `pernix and pernixd upgraded together` | M |
| R7.4 | F, C, S | `no protocol number`, `pernix and pernixd upgraded together` | M, K |
| R7.5 | `src/pernix/VERSION` | `version bumped to 0.0.5` | M |
| R8.1 | S `## Project`, F `## Project data` | `project section`; `no plan, registry, log, held or old script names` | K; M |
| R8.2 (amended, DV8; clarified, DV12) | S `## Project`, F `## Project data`, `## Gates`, `## PR verdict`, C `## Start`, `## Spec phases` step 2 | `project section`; `foreman reads project data per item`, `unknown project data holds Auto gates`, `coordinator reads rulings and charter`, `no manual says a project read exits 18` | K; M |
| R8.3 | S `## Project`, F `## Project data` | none, by construction: both read the store on demand and name no pre- or post-cutover state; `project section` asserts `never ask the human to migrate` | K |
| R9.1 | C `## Watch lines` `dag` | `dag override by foreman or human` | M |
| R9.2 | S `## Exit codes` row 16 | `exit 16 names project entries` | K |
| R9.3 | F `## Starting items` | `pending doc picked up by the start sweep` | M |
| R9.4 | this file, section 3 | n/a | n/a |
| R10.1 | F, C, S | `every command is a CLI form`, `flags checked per form`, `every flag is a declared long flag`, `required args per form` | M, K |
| R10.2 | F, C, S | `required args per form`, `formArgs reads clap requirements` | M |
| R10.3 | F, C, S | `exit codes match exit.rs families`; `exit codes match exit.rs` | M; K |
| R10.4 | F, C | `role table: each command allowed for its role and status`, `role table covers every state-changing command` | M |
| R10.5 | F, C, S | `no default words`, `no auto flag on a create line`, `no protocol number` | M |
| R11.1 | all | full `tests/unit` run (gate) | all |
| R11.2 | S source | `M1 files unchanged` | M |
| R11.3 | VERSION, manifests | `version bumped to 0.0.4`, `version bumped to 0.0.5` | M |
| R11.4 | F, C, S | `sections in order`, `each SKILL.md at most 16384 bytes`; `each manual file at most 24000 bytes` (DV2) | K; M |
| R11.5 | tests | none, by construction: text reads only, `isolatedEnv` scratch HOME for the `build.mjs --check` spawn | n/a |
| R11.6 | F, C, S | `no monitor, watcher, timer or polling words`, `every pernix watch uses --drain or --help`; `no monitor or re-arm words` | M; K |
| R12.1 | gate | gate in each task body, run by each impl worker and verifier | n/a |
| R12.2 | evidence | `evidence-local.md` (section 8) | n/a |
| R12.3 | this file | n/a | n/a |

## 3. F1-F15

| Id | Final section | Test |
|---|---|---|
| F1 | F `## Board state` (format block run id only), `## Project data` (legacy copy), `## First action` steps 2-4, `## Resume` restart step 2; `## Discipline` unchanged | `foreman.md holds only the run id`, `legacy foreman.md lines copied once, never edited`, `foreman state file is foreman.md only`, `run id from foreman.md` |
| F2 | F `## Gates` | `gates read against project rulings and charter`, `auto approve rule` |
| F3 | F `## Watch lines` `thread-open`, `## Project data` | `rulings recorded by scope` |
| F4 | F and C `## Reaching the human` product-change lead sentence | `standing human ruling defined` |
| F5 | C `## Start`, `## Spec phases` (goal line, step 2) | `coordinator reads rulings and charter`, `architect goal names project rulings` |
| F6 | C `## Watch lines` `dag` | `dag override by foreman or human` |
| F7 | F `## PR verdict` merge bullet | `merge read right before gh pr merge`, `merge permission line` |
| F8 | F `## Reaching the human` human-only bullet (Gates Never line kept) | `human-only actions listed and never run` |
| F9 | F `## Reaching the human` human-only bullet and exit 4 line; meaning in S `## Exit codes` row 4 | `human-only actions listed and never run`, `pernix and pernixd upgraded together` |
| F10 | S `## Items` (rule), F `## Board state` (pointer) | `create and retype refusals stated`, `items section`, `no auto flag on a create line` |
| F11 | S `## Reach`, `## Exit codes` row 4 | `pernix and pernixd upgraded together` |
| F12 | S `## Exit codes` row 16 | `exit 16 names project entries` |
| F13 | S `## Project` | `project section`, `sections in order` |
| F14 | C `## Hard rules` 2 | `cap ruling from the project or the item` |
| F15 | F `## Starting items` | `pending doc picked up by the start sweep` |

## 4. Rulings applied

- **Q1 O1.** `.pernix-foreman/foreman.md` = `# Pernix foreman` + `foreman run: <run id>`; `charter:` and `## Standing rulings` dropped from the format.
- **Q2 O2 (a)-(d).** Legacy rulings copied verbatim with original `--given` date, rerun-safe against `--all` (retired never re-added), `foreman.md` never edited, one message to the human, several projects -> ask.
- **Q2(a) O1.** No date on a legacy line -> no `--given` (copy date), message says the original date is unknown.
- **Q3 O1.** C ends every A `--goal` with the project rulings read line; workers get none (FU3).
- **Q4 O2.** Start sweep takes `waiting-foreman` entries with a `pending-review` gate now in `autoApprove`, on existing wakes only, no timer or loop.
- **Q5 O1.** Required args checked by a text parse of `cli.rs` (`formArgs`, `checkArgs`); limit in section 6.
- **R5.** Fresh `pernix item show <id> --json` right before `gh pr merge` approved as within the merge rule.
- **R6.** Retype rule written from `fields.rs` (any own Auto Approve or Auto Merge value, on, off or none), not from one example.
- **DD4.** Trim outer whitespace of both quotes before compare, add the trimmed text; both needles tested.
- **DD9.** Refused or unparseable read before merge -> no merge, said on the item's thread.
- **Size O2.** Generic project-store facts live once in S `## Project`; F and C name only their own actions.
- **Size O4.** Retype rule and exit 4 meaning moved to S; F keeps trigger and pointer lines; foreman-only cap = largest emit rounded up to the next 100 B, max 25 000.

## 5. Deviations from design

- **DV1. Size O4 moved rule text to S.** The retype refusal rule and the create refusal text live in S `## Items`; the exit 4 meaning lives in S `## Exit codes` row 4. F `## Board state` keeps two pointer lines (`the \`pernix\` skill, Items`), F `## Reaching the human` points to `the \`pernix\` skill, Exit codes`. Task 3 Files widened to `src/pernix/skills/pernix/SKILL.src.md`, its three emitted copies and `tests/unit/pernix-skill.test.mjs` (journal 12:49:37Z). `create and retype refusals stated` asserts the rule in S and the pointer in F; `items section` (K) gained the rule needles.
- **DV2. Foreman-only size cap 25 000 B.** R11.4's 24 000 B holds for C files; F's three emits are capped at 25 000 B (agy 24 991 rounded up per O4, at the 25 000 maximum; was 24 400 before DV8-DV10, 24 800 after them by foreman msg_e1c5aa8369ef, 25 000 after DV11-DV13 by msg_e1c5aa8369ef and msg_58cd3011ca57). Test `each manual file at most 24000 bytes` keeps its name and asserts 25 000 for the foreman files. Final bytes measured with `wc -c` after DV11-DV13:

  | File | Bytes |
  |---|---|
  | `src/pernix/agents/pernix-foreman.src.md` | 24 834 |
  | `pernix/agents/pernix-foreman.md` (claude) | 24 827 |
  | `pernix/opencode/agents/pernix-foreman.md` | 24 790 |
  | `pernix/agy/agents/pernix-foreman.md` | 24 991 |
  | `pernix` skill, source and each emit | 8 884 |
  | `pernix/skills/pernix-coordinator/SKILL.md` (claude, = source) | 16 963 |
  | `pernix/opencode/skills/pernix-coordinator/SKILL.md` | 16 942 |
  | `pernix/agy/skills/pernix-coordinator/SKILL.md` | 16 942 |

- **DV3. F exit 4 line tightened from DD12.** Shipped (with the DV9 exception): `` `pernix item list --json` or any `pernix` command exit 4, except `pernix worker dispose` and `pernix worker rm-worktree` (live dispatch, [C traffic](#c-traffic)): the `pernix` skill, Exit codes; a thread asking the human to upgrade `pernix` and `pernixd` together. No retry, no install. `` No `(protocol mismatch)` parenthetical; it points to S Exit codes.
- **DV4. `history is not an event feed` not its own test.** Its needle `who changed what; not an event feed` sits inside S `project section` (K).
- **DV5. `every flag is a declared long flag` (K) imports `declaredFlags`.** The local copy in `tests/unit/pernix-skill.test.mjs` missed enum variant fields; it now imports `declaredFlags` from `tests/helpers/cli-forms.mjs`.
- **DV6. `pernix and pernixd upgraded together` is two tests.** One in K (S Reach, row 4, every S `upgrad` line), one in M (F exit 4 line, S row 4, every F `upgrad` line). Design named one test "(S + F)".
- **DV7. `create and retype refusals stated` also pins the code rule.** It asserts the `crates/pernix-rules/src/fields.rs` `EditType` condition text (Spec to One-Off with `auto_approve.is_some() || auto_merge.is_some()`), so a rule change breaks the test.
- **DV8. Review fix D1: project reads exit 0, R8.2 amended by the revision route.** `project_view` (`crates/pernix-engine/src/project.rs`) answers a known project with exit 0 and a view carrying `repos` and `unreadable` (`ProjectView`, `crates/pernix-model/src/wire.rs`); exit 18 comes only from writes. Amended R8.2, approved by foreman msg_e1c5aa8369ef: reads exit 0 for a known project; `repos` 0 or non-empty `unreadable` = project data unknown, the foreman says so in any verdict and does not treat rulings as empty; exit 18 only on writes. S `## Project` says so and names `pernix project show --project <key> --json` (the rulings JSON is the bare rulings array, so it carries neither field). F `## Project data` reads that view too; on unknown data it says so in any verdict and on the item's thread, never auto-approves or merges on the strength of no rulings, and acts on item-level facts only. Tests: `project section` (K, needles and exit 18 only on the write line), `foreman reads project data per item`, `no manual says a project read exits 18` (M).
- **DV9. Review fix D2: exit 4 exception.** F `## Reaching the human` exit 4 line and S `## Exit codes` row 4 name `pernix worker dispose` and `pernix worker rm-worktree`, where 4 is a live dispatch (`Worker::LiveDispatch`, `crates/pernix-cli/src/exit.rs`). Tests: `pernix and pernixd upgraded together` (K and M).
- **DV10. Review note N1: charter conflict read.** F `## Project data` charter-conflict line names `pernix project show --project <key>`. Test: `charter conflict goes to the human`.
- **DV11. Review nit N2: empty view qualified.** S `## Project`: the empty view (exit 0, go on with the item) applies only with `repos` at least 1 and no `unreadable`; else the unknown-data line applies. `M1_SHA` pin of `src/pernix/skills/pernix/SKILL.src.md` moved to the new bytes. Test: `project section` (K, needle `empty view, exit 0, with \`repos\` at least 1 and no \`unreadable\``).
- **DV12. Review nit N4: unknown data holds Auto gates (R8.2 clarified, stricter).** Foreman msg_58cd3011ca57: while project data is unknown (`repos` 0 or non-empty `unreadable`) the foreman does not approve a document under Auto Approve and does not merge under Auto Merge, because a standing ruling it cannot read may forbid it. It says so once on the item's thread, leaves the gate waiting and reads again on its next wake; a human approval or merge grant is unaffected. This replaces DV8's "act on item-level facts only" in F `## Project data`; F `## Gates` and `## PR verdict` gain one pointer line each. Test: `unknown project data holds Auto gates`; `foreman reads project data per item` needle shortened.
- **DV13. Review nit N3: coordinator names unknown rulings.** Foreman msg_58cd3011ca57: C `## Start` also reads `pernix project show --project <key> --json`; `repos` 0 or non-empty `unreadable` -> C says in its review note (`## Spec phases` step 2) that project rulings were unknown. Test: `coordinator reads rulings and charter`.

## 6. Q5 limit

The command check is a text parse of `crates/pernix-cli/src/cli.rs`, not real clap. It reads the derive's current text style (`pub enum|struct X {` closed by `}` at column 0, one field per line, attributes as written today). It checks required flags, `required_unless_present` pairs and positional counts only. It does not check value parsers, enum values, `requires`, `conflicts_with`, optional-value `num_args`, or anything clap derives at run time. A new attribute style can make it misread; the self-check test `formArgs reads clap requirements` catches that only on the forms it names.

Latent helper gaps from the task 1 verifier (none has a site in `cli.rs` today):

- `visit()` no longer merges `#[command(flatten)]` inside an inline variant body.
- `structFields` does not carry a flattened struct's `global = true` flags or positionals into `inherit`.
- The `doc submit` self-check asserts a positionals problem, not `count < min`.

## 7. Still open

- **FU3.** Rulings in dispatch prompts (NG2). Needs engine work. Workers still get no rulings.
- **Code-test gap (crates out of scope).** `fm_edit_type_refused_over_own_value` (`crates/pernix-rules/tests/fields.rs`) covers own On values only. Own `none` (Auto Approve) and `off` (Auto Merge) are refused by the same `is_some()` but untested.
- **Copied legacy rulings show `by` = foreman.** The CLI cannot set source `migrated`; the quote, `--given` date and the message to the human carry the provenance.
- **Foreman size.** F agy emit is 9 B under its 25 000 B cap, the O4 maximum. Any later foreman text needs a new size ruling.
- **Pre-existing skip.** `real binaries` in `tests/unit/adapters.test.mjs` is env-gated (needs `PERNIX_TEST_REAL_BIN_DIR`), present on main before this spec.
- **Stale text in `crates/` and `web/`.** None found for this spec's changes.

## Evidence

See evidence-local.md (local CI and Linux ubuntu:24.04 non-root), written after the independent review.
