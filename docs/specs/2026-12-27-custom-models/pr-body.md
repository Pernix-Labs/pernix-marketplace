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
- `src/system/ExpertForm.tsx`: recorded 38975 to 40055 (gzip, lazy group only, entry unchanged). Reason: the CSS of the visual fixes in `web/src/assign/pickers.css` (phone height of the New model Use button) and `web/src/system/settings.css` (desktop name line, Add edge). Approved by the foreman (O1).

## PROTOCOL 13 -> 14

Foreman ruling: v0.0.29 ships with protocol 13 before this item merges, and a 13 CLI would misread the new error variants. This overrides the "`PROTOCOL` stays 13" line of `tasks.md`.

`PROTOCOL` is 14 in `crates/pernix-api/src/lib.rs` and `crates/pernix-cli/src/conn.rs`. A 13 CLI reads the new `RuleError::OwnModel` (`crates/pernix-model/src/error.rs:227`) and `ModelNotKnown` (`crates/pernix-model/src/error.rs:230`) as an internal error. Other additions decode safely: serde defaults in `wire.rs`, `Option` for own, and unknown keys are ignored.

## Known gaps

- Windows: a start is refused when the name cannot be quoted. Covered by code only, no Windows run.
- Antigravity idle-wait note has no test.
- Full gate green at f8a18b6c1. The fixes are listed under Fixed during the final gate.
- Random: `messages.spec.ts:111` (mobile) failed once in an earlier run, passed on rerun, and did not fail in the final run.

## Z1 old release check

Run on head 480b7f86 with throwaway tests in scratch copies of the branch and of tag v0.0.28 (v0.0.29 is not tagged yet). The full record is `built/z1-report.md`.

1. The branch build wrote own names through its CLI into a scratch repo and data dir: 27 commands, all exit 0. The names were OpenCode `openai/gpt-6-luna` and `lmstudio/google/gemma-4-26b-a4b`, Codex `gpt-6-luna` and Antigravity `gemini-helium`. They reached items, roles, experts, AI help and settings.
2. The v0.0.28 build opened that repo and data dir, read everything and made one title edit.
3. The branch build opened the result again.

Result on v0.0.28:

- All reads exit 0. There is no Corrupt or Unreadable error, and the unreadable list is empty.
- Names outside the old grammar (those with `/`) show as `px-` codes. Plain names show as names.
- The title edit changed only the item title line, its revision and one history line. The `px-` lines, the expert files, the model dictionary and `settings.json` stayed byte-identical.
- After the title edit, the branch build read every name back: 17 commands, all exit 0, and no `px-` code in any output.

Not covered: DAG picks, actor model, start-requested history and consultations, since they need a start. A global settings write by v0.0.28 is also not covered, because its only write was in the repo and it has no global expert or AI help forms.

## Z2 real starts (foreman)

Passed with the real Orca and OpenCode, model `opencode/deepseek-v4.1-flash-free`, in a throwaway worktree of the sandbox repo. The recorded Orca calls ran as recorded; only handles, worktree and task id were replaced. The record is `built/z2-result.md` (not committed). The Z2 replay gate on the verdict is lifted.

1. Start 1, role: OpenCode opened as "Pernix-Qa · DeepSeek V4.1 Flash", the task began, and worker_done named the model.
2. Start 2, expert: two questions in one chat, one answer, given as the PostgreSQL expert. The quoting of `--command` held in a real shell.
3. Start 3, names: `opencode models --standalone` lists the exact name, and the name plus one letter is not listed.

Not tried: a follow-up after a finished answer (the second question came in while the first turn still ran), and exit or closing of the terminal.

The expert_ask test uses the real `<repoId>::<path>` form of `ORCA_WORKTREE_ID` (`id:r1::/wt/one`, `crates/pernix-cli/tests/expert_ask.rs`), so the fix 965eeb8f7 is guarded. Expected to fail on the code before 965eeb8f7; that run was not repeated for this closeout.

## After the release (foreman)

Run these on the installed release with a real Orca. `<m>` is an OpenCode model that `opencode models --standalone` lists.

1. Role start: `pernix role start <item> <role> --spec-file <brief> --use-agent opencode --use-model <m>`, where `<role>` is product, architect, teamlead or qa. Expected: exit 0 and `started <role> for <item>: opencode <m>`. The worker runs on `<m>`.
2. Expert ask: `pernix expert ask "<expert>" --item <item> "<question>"` for an expert set to agent `opencode` with model `<m>`. Expected: exit 0 and the expert answers. The OpenCode check runs in the worktree folder (fixed in 965eeb8f7, see below).
3. Spike start: `pernix item start <spike>` for a Spike with agent `opencode` and a model that `opencode models --standalone` does not list, for example `<m>` with one letter added. Expected: refused before any worktree or terminal is created, with `OpenCode does not list model <name>. Check the name: opencode models`.
4. Saved name: `pernix settings models add opencode <m>`. Expected: exit 0 and `opencode  <m>`. `pernix agents` then marks `<m>` as `(saved)`, and a role start with `--use-model <m>` starts as in step 1.

Replay: the foreman replays the recorded Orca calls in `built/z2-calls.md` before the verdict. The record covers an OpenCode role start and a first and follow-up expert ask, taken with a fake Orca at head 035bb3a1f. The expert ask part predates 965eeb8f7, so its first ask shows the old worktree id bug.

## Fixed during the final gate

- 965eeb8f7: the expert ask OpenCode check ran in the Orca worktree id (`<repoId>::<path>`), which is not a folder, so a start with an OpenCode expert model failed before any Orca call. The check now runs in the worktree root that ask already resolved. The expert_ask test lists the model from a fake opencode and asserts the check ran in the repo folder.
- c66fe5e9f, the other gate fixes:
  - CLI: saved-model routes in the forms table. Settings args are deferred to keep the alloc clap parse budget (`clap_parse_largest_form`).
  - Parity: route count 80, with the three `/api/settings/models` routes.
  - Daemon agents test: the matrix view carries own and saved names.
  - E2e: Codex takes own names, and the Models section waits on the agent list. The ai-help, experts and foreman specs follow D15, D16 and D18.

## Notes

- Saved names of an agent this build does not know are dropped from settings on the next save (the engine's settings save, `own_models`).
- `settings models rm` for an agent without a row exits 0 and changes nothing.
- On main, `crates/pernix-rules/src/project.rs:166` orders project events by (at, random id). Two edits of one expert in the same millisecond can apply in the wrong order. This dates from #40 and is not part of this item.
- Beyond design D6, the dictionaries are also interned after every fetch merge (`merge_in`), so a name that arrives from another machine is known without a restart (review round 1, F1).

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

