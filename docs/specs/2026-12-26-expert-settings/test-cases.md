---
status: approved
createdAt: 2026-12-26T01:07:14Z
updatedAt: 2026-12-26T05:03:04Z
approvedAt: 2026-12-26T05:03:36Z
---

# Test cases: Create and edit experts in Settings, with an AI prompt box

**Spec ID:** 2026-12-26-expert-settings

Scope: what a person sees or runs, on built code with fakes. Left to unit and integration tests (design), not here: R3.12 (item agent refused), R3.13 (no clock), hard kill of pernixd with `assist.json` leftover (R3.9), Windows job object, stale Orca list gives `unknown` (R4.3, daemon side), axe runs.

## Preconditions

Both rigs:

- Fakes only. Never real `claude`, `orca`, or installed pernixd. `HOME` scratch. `CLAUDE_CONFIG_DIR` and every `ORCA_*` unset. `PATH` = dir `F`, then system dirs. `command -v claude` must print `F/claude` before a rig starts, else stop.
- Headless Playwright. Look at every capture. Formats: desktop 1440x900 light, same dark, phone 393x852 light.
- Texts "as approved" = experts design Appendix B screens 1 and 2, plus "New texts" of this design. Row marks use agent display name (foreman): "Can't run: Claude is signed out on this computer", "Can't run: OpenCode is not installed on this computer".

**Rig S (screens):** `web/dist` on e2e fake server `web/e2e/fake`.

- Project `pernix-marketplace`, first in list: experts "PostgreSQL DBA" (Claude, Sonnet, by human) and "GCP solutions architect" (Claude, Opus, by foreman, reason "design of it_5d43fb0b0c runs on GCP"), field values as in attached pictures. Second project: no experts.

**Rig D (behaviour):** `web_host` example (`crates/pernix-daemon/examples/web_host.rs`): real pernixd code, embedded web, fake Orca, scratch data. It prints `ui` and `data`, ends itself after 15 min: start fresh per case. Sign in with built `pernix --data-dir <data> open --no-browser`. `<P>` = its project, `pernix` below = built CLI with that `--data-dir`.

- `F/claude`, script by QA, reads and writes only beside itself (pernixd clears its env):
  - `auth status --json`: prints `{"loggedIn":true}` or `false`, from file `auth`.
  - `-p …`: appends argv, stdin, cwd, cwd listing, own pid to `log`, starts one long-lived child and logs its pid, blocks while file `hold` exists, ends child, prints file `reply`, exits with code in file `code`.
- Replies, `claude -p` JSON with `structured_output`: `A` = "PostgreSQL DBA", about, instructions, `claude`, `sonnet-5.5`, `high`. `B` = other name, about, instructions, model `opus-5.5`, effort `low`. `BAD` = no `structured_output`.
- Default: signed in, reply `A`, code 0, no `hold`.
- "Run gone" = both logged pids dead, logged cwd deleted, no `<data>/assist.json`.

## Cases

### TC1 Built screens match attached pictures

Covers: R1.1, R1.2, R2.2, R2.6, R3.1, R3.4

Rig S. Download the six pictures from it_ca183094ec. Bring each built screen to the same state and format, compare side by side.

| Picture | State |
| --- | --- |
| `P1-list-desktop-light.png` | Experts group, both rows |
| `P1-list-phone.png` | same |
| `P1-list-signed-out-desktop-light.png` | Claude signed out |
| `P2-filling-phone.png` | New expert, run held open |
| `P2-filled-desktop-dark.png` | New expert after a reply |
| `P3-edit-phone.png` | Edit "PostgreSQL DBA" |

Then capture these five states in the two formats without a picture. Open Agent list in New expert, in all three.

Expected: layout, texts, order, sizes, colours match. Report names every difference. Only allowed one: picture 3 says "claude", build says "Claude". Filling: "Filling in…" looks disabled, Stop looks like a clickable button, not mistakable for each other in any format. Agent list: Claude only, logo in list and field. Nothing clipped or overlapping.

Needs real claude: nothing.

### TC2 Experts group follows project, live changes, errors

Covers: R1.1, R1.3-R1.6

Rig S.

1. Settings. "Applies to": pick second project, then back.
2. Another client adds, then removes an expert. No reload.
3. Experts read fails. Reload. Let it work again, click Retry.
4. Server down. Hover and keyboard-focus New expert, Edit, Remove.

Expected: 1 list of project names, no "All projects on this computer", empty text as approved, then rows back. 2 row comes and goes. 3 "Can't load the experts." with Retry, then rows. 4 all three disabled, reason shown.

Needs real claude: nothing.

### TC3 Create, edit, rename, remove by hand

Covers: R1.2, R1.7, R2.1-R2.4, R2.6, R2.7

Rig D. Rename `F/claude` away: form must work without it. Desktop, repeat step 2 on phone.

1. `pernix expert add Seed --project <P> --about "Seeds." --persona "You know seeds." --reason "first one"`.
2. New expert: fill every field by hand, model and effort not the presets. Create expert.
3. New expert: name `seed`, "Ask it about" over 200 characters. Create expert. Fix one field, try again, then Cancel and Discard.
4. Edit Seed: change name to "Seed 2" and instructions. Save. Reopen Edit. Open project History.
5. Remove on "Seed 2": Cancel, then again Remove.

Expected: 2 row "Added by you", `pernix expert show` gives all six values. 3 approved text at the refused field, all input kept, nothing stored. 4 row "Seed 2" still "Added by you: first one", form holds new values, History has added and changed line. 5 approved question first. Cancel keeps row, Remove drops it.

Needs real claude: nothing.

### TC4 Close with unsaved input

Covers: R2.5

Rig S, desktop and phone.

1. New expert, touch nothing, close.
2. New expert, type only in the description. Close by X, by Escape, by Cancel, each time Keep editing. Then click outside.
3. Close, Discard. Open New expert.
4. Edit an expert, change one field, close, Discard. Open Edit.

Expected: 1 closes, no question. 2 X, Escape, Cancel: question with this design's text every time, input stays. Click outside: form stays open, no question, input kept. 3 empty form. 4 stored values.

Needs real claude: nothing.

### TC5 Fill in writes only what person left alone

Covers: R3.1-R3.6, R3.14, R3.15

Rig D.

1. New expert. Look at focus and Fill in button. Type a description with unique word `zebra-417`.
2. Create `hold`. Fill in. While open, type Name "My DBA". Remove `hold`.
3. Reply `B`. Fill in.
4. Clear Name. Fill in.
5. Change every field by hand. Fill in.
6. Before saving: `pernix expert list --project <P>`, search `<data>` and pernixd's output for `zebra-417`, read `log` and fake Orca's log. Then Create expert.

Expected: 1 focus in description, Fill in disabled while it is empty. 2 Name "My DBA" stays, the other five hold `A`. 3 those five hold `B`, Name stays. 4 Name holds `B`. 5 no field changes, line "Nothing changed. What you entered stays." 6 no expert, no hit. Each run: stdin holds the description and no repo, item or project data, `--tools` empty, cwd empty and deleted after. No Orca terminal created. Create stores the form's values.

Needs real claude, cannot run here: real reply is useful and fits the schema, real binary accepts the D1 flags.

### TC6 Everything that ends a run

Covers: R3.4, R3.7-R3.9, R3.11

Rig D, `hold` present throughout, fresh form per step.

1. Fill in, Stop, at once Fill in again.
2. While open, Fill in from a second tab.
3. Close first tab. Fill in from second tab again.
4. Close that form with X, Discard.
5. Fill in, end `web_host` by closing its stdin.

Expected: 1 focus on Stop while filling, then on Fill in. First run gone, fields unchanged, second starts without error. 2 "Another fill-in is running. Try again when it ends.", input stays, first run goes on. 3 first tab's run gone, second tab's starts. 4 run gone. 5 run gone.

Needs real claude, cannot run here: real process and whatever it starts end the same way.

### TC7 Failed fill-in

Covers: R2.7, R3.10

Rig D. Description typed, Name typed. After each step undo the cause, Fill in again.

1. Rename `F/claude` away. Fill in.
2. `auth` false, code 1. Fill in.
3. Reply `BAD`. Fill in.
4. `hold`, Fill in, cut the page's connection (Playwright proxy or route), restore.

Expected: 1-3 approved text for that cause (missing, signed out, bad reply). 4 "Lost the connection to Pernix. Try again." Each: description and fields as before, retry fills the form. Capture step 2 in all three formats: error readable, nothing clipped.

Needs real claude, cannot run here: exit code and output of a really signed-out `claude`.

### TC8 Can't run marks come and go

Covers: R4.1-R4.5

1. Rig S: Claude signed out, plus one extra expert with agent OpenCode, not installed. All three formats.
2. Rig S: availability `unknown`, then availability read fails.
3. Rig D: `auth` false before first Settings visit, one expert. Open Settings. Edit and save the expert.
4. Set `auth` true. Hide the tab, show it again. No reload, no restart.

Expected: 1 each row its own mark, both exact foreman texts, never "claude" or "opencode" in lower case. Edit and Remove enabled. 2 rows, no mark. 3 mark there, save works. 4 mark gone.

OpenCode row only on rig S: real pernixd takes `claude` experts only (F6).

Needs real claude, cannot run here: real sign-out and sign-in.

### TC9 CLI: rename, draft, availability

Covers: R5.1-R5.4

Rig D, one expert "Seed".

1. `auth` false: `pernix expert list --project <P>` and `show Seed`, each as text and `--json`. `auth` true, again.
2. `pernix expert edit Seed --name "Seed 2" --project <P>`. `show "Seed 2" --json`.
3. `pernix expert draft "A PostgreSQL DBA"`, then `--json`, then prompt on stdin with `-`. `expert list`.
4. `hold`, `expert draft "x"`, Ctrl-C.
5. `pernix expert add --help`, `rm --help`, `edit --help`. `pernix expert rm "Seed 2" --project <P>`.

Expected: 1 text "(can't run: claude is signed out)", JSON `availability` with `state` and `reason`, then neither text nor signed-out state. 2 only name changed. 3 six fields of `A`, instructions last in text, valid JSON, no new expert. 4 run gone. 5 `--name` on `edit` only, other flags as in `ce4fa843`, `rm` works.

Needs real claude, cannot run here: real draft from the CLI.

### TC10 Expert chat dialog unchanged, leftovers of #270

Covers: R6.1-R6.3

1. Rig S on `ce4fa843`, then on this build: item page with expert chats, open a short and a long chat, all three formats. Note focused element. Close by X, Escape, click outside.
2. Search `web/src` for `:has(.px-xc__talk)`. Read focus code of `web/src/item/ExpertChats.tsx`.
3. Read doc comments of `closed` and `seal` in `crates/pernix-engine/src/consult.rs`.

Expected: 1 same size, position, scroll, focus on Close, same focus return, no visible difference. 2 no hit, no document-wide query. 3 each comment stands above its own function.

Needs real claude: nothing.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: TC4 step 2, click outside keeps form open without question (foreman ruling msg_34393ee7fe89, QA run 1 `fail:case`).
