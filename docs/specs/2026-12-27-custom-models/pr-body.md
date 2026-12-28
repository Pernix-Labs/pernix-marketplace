# Add your own models for agents like OpenCode, Codex and Antigravity

Item it_55cd94a589. Spec: `docs/specs/2026-12-27-custom-models`. Requirements and design approved (C1 O1, C2 O1).

## Summary

Own-model agents are OpenCode, Codex and Antigravity. Each has one name pattern in Pernix code. A person saves names per agent once, and every model place offers them.

- R1 Name pattern: one fixed pattern per own-model agent (OpenCode `<provider>/<model>`, Codex and Antigravity per F8). A non-matching name is refused in web and CLI with the agent and the pattern. A matching name is kept as typed.
- R2 Settings, web: a "Models" block per own-model agent found on this computer. Add (checked against R1), remove. A name already saved is not saved twice. Removing a name leaves items, roles, experts and AI help that use it unchanged.
- R3 Model places, web: the model list shows saved names first, then Orca's models, each once. "New model" takes a typed name, Use picks and saves it. A refused name saves nothing. Places use the shared E2 `MatrixPickers`. Own-model agents never show "Agent only".
- R4 Command line: `pernix settings models` lists, adds and removes saved names (`--quote` for the foreman). `pernix agents` marks saved names `(saved)`, and `--json` gives `saved: true`. Other commands accept a matching name even when it is not saved. They never save it.
- R5 Names outside Orca's list: a matching name is not refused for an own-model agent, by `ModelMissing`, by the expert check, or at start. Pernix does not claim the account has the name.
- R6 Model reaches the agent: OpenCode names are checked against `opencode models --standalone` before start, and an unlisted name fails the start. Antigravity start failures name the agent and model. Codex starts as before and shows its own error at its first question. The OpenCode model reaches the agent without a file in the worktree, repo or OpenCode config.
- R7 Effort: a fixed set per agent, or none. OpenCode offers none (K1). Codex: low, medium, high, xhigh, max (K3). Antigravity: low, medium, high, xhigh (K2). A chosen Antigravity effort on a name ending in a suffix such as `-high` is refused.
- R8 Compatibility: names with `/`, upper case or more than 32 bytes are stored as a short `px-` code plus a dictionary file that older Pernix never opens (C1 O1). Older Pernix keeps every repo readable and loses no other data.
- R9 Safe start command: a name reaches the agent through `shell_word`, so it runs unchanged and cannot change the command.

## Human choices

- C1 O1: new names work at once. Older Pernix shows a `px-…` code in place of the name and may start OpenCode on its own default model. No switch.
- C2 O1: efforts offered for Codex and Antigravity, no `ultra`. The exact sets are K2 and K3.

The approval reads: "I approve the designs with O1 for both."

## Size changes

- `web/src/item/edit.tsx`: recorded 42472 to 43739. Reason: the NewModel line (D17) and the Select head slot.
- `assign.js` dropped from `ENTRY_PRELOADS`. Its code now sits in the Pickers chunk.
- `web/src/system/OwnModels.tsx`: new, recorded 25315, with its `LAZY_IMPORTS` line.

## PROTOCOL 13 -> 14

Foreman ruling: v0.0.29 ships with protocol 13 before this item merges, and a 13 CLI would misread the new error variants. This overrides the "`PROTOCOL` stays 13" line of `tasks.md`.

`PROTOCOL` is 14 in `crates/pernix-api/src/lib.rs` and `crates/pernix-cli/src/conn.rs`. A 13 CLI reads the new `RuleError::OwnModel` (`crates/pernix-model/src/error.rs:227`) and `ModelNotKnown` (`crates/pernix-model/src/error.rs:230`) as an internal error. Other additions decode safely: serde defaults in `wire.rs`, `Option` for own, and unknown keys are ignored.

## Known gaps

- Windows: a start is refused when the name cannot be quoted. Covered by code only, no Windows run.
- Antigravity idle-wait note has no test.
- Gate at the spec head, failing tests (not fixed in this task):
  - `pernix-cli` `tests/alloc.rs` `clap_parse_largest_form`: 2045 allocations, budget 2024. Failed twice.
  - `pernix-cli` `tests/parity.rs`: `every_cli_route_has_a_form` (the three `/api/settings/models` routes have no command), `clap_leaves_match_forms` (`settings models` has no FORMS row), `stop_route_covered_by_daemon_stop_svc_row` (80 against 77). Failed twice.
  - `pernix-daemon` `tests/agents.rs` `matrix_read_returns_all_entries`: the matrix JSON has the new `saved` and `own` fields the test does not expect. Failed twice.
  - Web e2e `ai-help.spec.ts:48` (desktop and mobile), `experts.spec.ts:625` (desktop and mobile), `foreman.spec.ts:92` (desktop and mobile): fail twice.
  - Web e2e `messages.spec.ts:111` (mobile): failed once, passed on rerun. Random.

## Z1 old release check

Placeholder: the coordinator pastes the Z1 report here.

## After the release (foreman)

Placeholder: the foreman fills this in after the release.

## Rulings after design approval

`design.md` stays the approved bytes (`97c6c3a58`, committed approved as `58f1c083c`). Later revisions `c54854ebe` and `8a6ab717b` are not approved. Where `design.md` and K1-K5 differ, K1-K5 win. Foreman's rulings, verbatim:

> K1. OpenCode: no effort offered (V2). Name check with `opencode models --standalone` only. Entries that already hold a model with an effort stay readable and are passed as today.
>
> K2. Antigravity efforts: low, medium, high, xhigh. NO max: the human said so, and agy refuses it: `invalid model selection (--model "gemini-helium" --effort "max"): gemini-helium has no "max" effort (available: low, medium, high, xhigh)`, before any call. Gemini Carbon has no xhigh: agy refuses in the same way, R6.5 shows it. The suffix list for the conflict check keeps all suffixes.
>
> K3. Codex efforts: low, medium, high, xhigh, max (codex debug models lists max for gpt-6-luna and nearly all others). No ultra.
>
> K4. Refusal and hint texts as in picture 1 ("Antigravity takes a-z, 0-9, . and -"), Codex in the same way.
>
> K5. Model ids for the tests and examples as agy gives them: gemini-helium, gemini-4-hydrogen.

