---
status: approved
createdAt: 2026-12-26T05:51:39Z
updatedAt: 2026-12-26T05:53:13Z
approvedAt: 2026-12-26T05:53:13Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Experts for all projects on this computer

**Spec ID:** 2026-12-26-global-experts

Scope: what a person sees or runs, on built code with fakes. Left to unit and integration tests, not here:

- `ask` and going on with a chat, needs a scripted Orca terminal: R1.8, R3.1 for `ask`, R3.7, R4.1, R4.4, R4.5 for `ask`.
- Rights and hidden instructions, needs an agent caller: R1.5, R6.1.
- Restart, unreadable entry: R1.6, R1.7. Two project experts with one name: R3.3.
- `copy --project` without key: part of R5.3. axe runs.

## Preconditions

Both rigs:

- Fakes only. Never real `orca`, `claude`, `agy`, `opencode`, or installed pernixd. `HOME` scratch. `CLAUDE_CONFIG_DIR` and every `ORCA_*` unset. `PATH` = dir `F`, then system dirs. `F/claude` answers only `auth status --json` with `{"loggedIn":true}`, else exit 2. `command -v claude` must print `F/claude` before a rig starts, else stop.
- Headless Playwright only. Look at every capture. Formats: desktop 1440x900 light, same dark, phone 393x852 light.
- Texts: this design's "New texts", else experts design Appendix B.

**Rig S (screens):** `web/dist` on e2e fake server `web/e2e/fake`, data as in the design pictures.

**Rig D (behaviour):** scratch copy of `crates/pernix-daemon/examples/web_host.rs`, never committed. Real pernixd code, embedded web, fake Orca, scratch data. Prints `ui`, `data`, `item`, ends itself after 15 min: start fresh per case. Changes in the copy:

- Clone's `pernix.machine` = `mac-b`, set before first start.
- Two items in two projects: `<P1>` with item `<I>`, `<P2>`.
- After creating items: stop daemon, append chat X to `consultations.jsonl` of `<I>` (JSON lines in the shape of `ConsultLine`, `crates/pernix-model/src/consult.rs`), commit on the scratch clone's `pernix` branch, start daemon again.
- Chat X: expert `Global`, name "PostgreSQL DBA", machine `mac-7f3a`, `rev` an id unknown here, two answered turns (`started`, `sent`, `ended` each).

Sign in with built `pernix --data-dir <data> open --no-browser`. `pernix` below = built CLI with that `--data-dir`, caller is human.

## Cases

### TC1 Built screens match design pictures

Covers: R2.1-R2.4, R2.6, R4.3, R4.8, R5.2, R5.8

Rig S. Bring each built screen to the picture's state, in all three formats, compare side by side.

| Pictures | State |
| --- | --- |
| `P1-choose-*` | Settings, Experts, "Applies to" open |
| `P1-list-*` | "All projects on this computer" chosen, experts there |
| `P2-copy-*` | Copy window of "PostgreSQL DBA" |
| `P3-new-*` | New expert for all projects |
| `P4-chat-*` | chat of a global expert from `mac-7f3a` |

1. Compare all pictures.
2. Measure both "Applies to" fields in Settings (role agents, Experts), desktop.
3. `P3` state: type a description, Fill in.
4. Open a chat of a project expert.
5. No projects at all: open Settings.

Expected: 1 layout, texts, order, sizes, colours match. Report names every difference. Allowed, foreman corrections after the pictures: row and window button "Copy to project", window title "Copy PostgreSQL DBA to a project", field "Project", line "The copy belongs to the project, also on your other computers. The original stays.", width of "Applies to". Nothing clipped or overlapping, three row buttons fit on phone. 2 both 260 px, chosen "All projects on this computer" not cut. 3 fields filled as for a project. 4 "Expert", no computer. 5 all-projects choice active, New expert usable, no "Copy to project" on rows.

### TC2 Manage global experts in Settings and CLI

Covers: R1.1-R1.4, R2.2, R2.3, R2.5, R6.2, R6.4

Rig D. Settings open on "All projects on this computer", no reload in any step.

1. New expert "Seed", every field by hand. Create expert.
2. New expert "seed". Create expert. Cancel, Discard.
3. `pernix expert add Seed --project <P1> --about "Seeds." --persona "You know seeds."`.
4. `pernix expert add Files --global --about "Files." --persona "You know files." --reason "first one"`.
5. Edit "Seed" in Settings: new instructions. Save.
6. `pernix expert list --global`, `show Seed --global`, each as text and `--json`. `list --global --project <P1>`.
7. `pernix expert edit Files --global --about "All files."`, then `rm Files --global`. Remove "Seed" in Settings.
8. `pernix expert list --global`. Read `experts` in `<data>/settings.json`. Search the scratch clone's `pernix` branch for "Files".

Expected: 1 row "Added by you". 2 approved name error, input kept until Discard. 3 accepted. 4 row "Files" appears with its reason. 5 row stays "Added by you". 6 both experts, marked global in text and JSON, new instructions in `show`, project's "Seed" absent. Last call: usage error, exit 2. 7 row text changes, then rows go. 8 approved empty text. Every add, edit and remove still in the file with author and time, reason "first one" kept. No hit in the branch.

### TC3 Project expert wins

Covers: R3.1, R3.2, R3.4-R3.6, R6.3, R6.4

Rig D. "DBA" added with `--global` and with `--project <P1>`, different `--about`. "Files" only with `--global`.

1. `pernix expert list --project <P1>`, text and `--json`. Same for `<P2>`.
2. `pernix expert show DBA --project <P1>`.
3. `pernix expert edit Files --project <P1> --about "x"`, then `rm Files --project <P1>`.
4. `pernix expert rm DBA --project <P1>`. `show DBA --project <P1>`, `list --item <I>`.

Expected: 1 `<P1>`: "DBA" once, project's text, "Files" marked global. `<P2>`: both global. JSON `scope` agrees. 2 clash line first, then project's expert with "For: this project". 3 both refused, text names `--global`, "Files" unchanged. 4 global "DBA" in both.

### TC4 Copy into a project

Covers: R5.1-R5.5, R5.7, R5.8

Rig D. "DBA" with `--global`, model and effort not the presets.

1. Settings, all projects: "Copy to project" on "DBA". Cancel. Open again, choose `<P2>`, Copy to project.
2. "Applies to" `<P2>`. Open Edit on "DBA". Open `<P2>`'s project History.
3. Copy "DBA" to `<P2>` again, from Settings, then `pernix expert copy DBA --project <P2>`.
4. `pernix expert copy DBA --project <P1>`.
5. Edit global "DBA": new instructions. `show DBA --project <P2>`, `show DBA --global`.
6. Repeat step 1 on phone with a second global expert.

Expected: 1 Cancel changes nothing. Copy closes window, global row stays. 2 all six values equal the original, History has added line with actor and time. 3 window shows name error and stays open, CLI refused with same reason, `<P2>` still has one "DBA", History unchanged. 4 copy in `<P1>`. 5 only the global one changed. 6 works, project selectable by tap.

### TC5 Expert that lives on another computer

Covers: R4.2, R4.3, R4.5-R4.8, R5.6

Rig D, chat X. No expert added yet.

1. Open `<I>`, open chat X.
2. `pernix expert log --item <I>`, text and `--json`.
3. `pernix expert list --item <I>`, `show "PostgreSQL DBA" --item <I>`, each as text and `--json`.
4. `pernix expert copy "PostgreSQL DBA" --project <P2> --item <I>`, then without `--item`.
5. `pernix expert add "PostgreSQL DBA" --global --about "Here." --persona "You are a DBA."`. Repeat steps 1 and 3.

Expected: 1 both turns readable in full, "Expert from mac-7f3a". 2 same turns, name with "(from mac-7f3a)", JSON `from`. 3 "(only on mac-7f3a)". `show`: "PostgreSQL DBA lives only on mac-7f3a.", agent and last asked, no instructions. JSON of both carries the computer. 4 refused both times, first text names `mac-7f3a`, second is the "No expert named" text, `<P2>` has no new expert. 5 `list` and `show` give the global expert here, name once, chat X still "Expert from mac-7f3a". `mac-b` and the hostname nowhere in outputs or dialog.

## Changelog

- 2026-12-26: first draft.
