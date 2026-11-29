Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen). Where they differ, this file describes what shipped.

# Closeout: 2026-11-29-web-w5

Spec branch head at closeout: `7990d6ae` (tasks 1-13 merged, task 3 rework 1 merged, closeout `6d70a872`, FU9 one-off `7990d6ae`). Base: main `7a7174f`. Sources: requirements.md, design.md ("Requirement-to-test table", D1-D15, DV1-DV7), [baseline.md](./baseline.md), [journal.md](./journal.md), `git log 7a7174f..7990d6ae`, `web/scripts/check-size.mjs` at `7990d6ae` (unchanged since `eb54e51c`), and the coordinator's closeout inputs (coordinator ruling, journal 2026-11-29T09:37:54Z).

## 1. Requirement to test

Every test name below was found with `grep -nF '<name>' <file>` at `7990d6ae`, the review fix 1 (RF1, review round 1 F1-F5) names at the RF1 commit, and the review fix 2 (RF2, review round 2 P1, P2, P4, section 8) names at the RF2 commit. Names built from a template literal are quoted by their fixed text. Web paths are relative to `web/`. Rust paths are relative to the repo root.

| Criterion | Tests (file: name) |
|---|---|
| R1.1 | `e2e/project.spec.ts`: "project page reads by stored name; desktop columns; mobile tabs with counts" |
| R1.2 | `e2e/project.spec.ts`: "charter shown with version, who, when", "charter empty state"; `e2e/project-charter.spec.ts`: "charter empty: write the first charter (H, writable)"; `src/project/editor.test.tsx`: "first charter: base null, no resolves" |
| R1.3 | `e2e/project-charter.spec.ts`: "edit charter: Write/Preview, Save sends base and one key per opening, view changes from reread"; `src/project/editor.test.tsx`: "one key across retries of one opening" |
| R1.4 | `e2e/project-charter.spec.ts`: "stale save keeps draft, shows current beside it"; `src/project/editor.test.tsx`: "stale keeps the draft: a new current rev or a stale-charter refusal", "a rebase takes the current rev and conflicts with a new key", "a failed pre-save read keeps the draft and sends nothing"; `e2e/project-charter.spec.ts`: "mobile: the charter draft survives a tab switch (F1)"; RF1: `e2e/project-charter.spec.ts`: "the charter draft survives opening and cancelling or finishing Add ruling, Add context, Retire and Remove (F1)", "a failed reread while editing keeps the editor and its draft; Save succeeds after recovery (F2)"; `e2e/project.spec.ts`: "Switch project with the charter editor open asks before discarding the draft (F4)"; RF2: `e2e/project.spec.ts`: "the Project nav link with the charter editor open asks before discarding the draft (P1)" |
| R1.5, C1 | `e2e/project.spec.ts`: "conflict notice lists version, who, when and text, also offline and with no member repo (F3)" (RF1, was "conflict notice lists versions"); `e2e/project-charter.spec.ts`: "conflicts shown in full before Save; Save resolves every shown conflict"; `src/project/editor.test.tsx`: "a conflict leaving the view drops from seen; Save resolves only the remaining ones (F5)" (RF1) |
| NFR Reliability | RF1: `e2e/project-charter.spec.ts`: "the charter draft survives opening and cancelling or finishing Add ruling, Add context, Retire and Remove (F1)", "a failed reread while editing keeps the editor and its draft; Save succeeds after recovery (F2)"; `e2e/project.spec.ts`: "Switch project with the charter editor open asks before discarding the draft (F4)"; RF2: `e2e/project.spec.ts`: "the Project nav link with the charter editor open asks before discarding the draft (P1)" |
| C2 case A | `e2e/project-charter.spec.ts`: "winning version arrives while editing: Save refused stale, draft kept" |
| C2 case B | `e2e/project-charter.spec.ts`: "losing version arrives while editing: Save blocked, new text shown, next Save resolves full set"; `src/project/editor.test.tsx`: "a new conflict blocks Save; the next Save resolves the full current set" |
| C3 | `e2e/project-history.spec.ts`: "losing texts stay in history after resolve"; `e2e/fake.spec.ts`: "project conflicts: case A, case B, emitProject frame, history keeps losing texts" |
| R1.6 | `e2e/project.spec.ts`: "rulings: verbatim quote, who, given, source words, item link, served order"; `src/project/text.test.ts`: "source words" |
| R1.7 | `e2e/project.spec.ts`: "add ruling sends add-ruling without source; quote and item errors under field" |
| R1.8 | `e2e/project.spec.ts`: "retire ruling confirms, leaves list from answer"; `e2e/project-history.spec.ts`: "more reads before=<last id>, empty page hides more; retired ruling in history"; RF2: `e2e/project.spec.ts`: "Retire and Remove buttons are named after their row (P4)" |
| R1.9 | `e2e/project.spec.ts`: "context path is text, link opens new tab noopener noreferrer, non-http link is text"; `src/project/text.test.ts`: "webLink: http(s) with a host and no credentials only" |
| R1.10 | `e2e/project.spec.ts`: "add context path or link with why; remove confirms"; RF2: `e2e/project.spec.ts`: "Retire and Remove buttons are named after their row (P4)" |
| R1.11 | `e2e/project.spec.ts`: "write shows summary and rereads; held < repos shows notice" |
| R1.12 | `e2e/project.spec.ts`: "refusals in plain words: human-only, not-found, unavailable, bad-request"; `src/project/text.test.ts`: "refusal per code, in plain words" |
| R1.13 | `e2e/project.spec.ts`: "no member repo disables writes", "unreadable repos named", "name outside key shape: note, repos and items shown"; `src/project/useProject.test.ts`: "bad-request project is the key error; others are failed" |
| R1.14 | `e2e/project.spec.ts`: "project frame for shown key rereads; other key no read"; `e2e/project-history.spec.ts`: "frame rereads first page only; with more loaded shows reload"; `src/project/useProject.test.ts`: "rereads on a frame for its name only; malformed frames change nothing", "resync rereads; close unsubscribes", "latest read wins over an older reply that lands later"; `src/client/stream.test.ts`: "project frame dispatches px-project, no handler call, neighbours unchanged" |
| R1.15 | `e2e/project.spec.ts`: "offline: readable, every write control disabled"; RF2: `e2e/project.spec.ts`: "offline, Discard in the switch confirm still works: the draft is local (P2)"; `src/item/confirm.test.tsx`: "local-only confirm stays enabled offline, with no reconnect hint (P2)" |
| R1.16 | `e2e/project.spec.ts`: "11 Loading: skeleton cards, no spinner", "read fails: Can't load with Retry, repos and items shown" |
| R1.17 | `e2e/project.spec.ts`: "Switch project: replaces the URL, keeps board filters"; RF2: `e2e/project.spec.ts`: "offline, Discard in the switch confirm still works: the draft is local (P2)"; `src/item/confirm.test.tsx`: "local-only confirm stays enabled offline, with no reconnect hint (P2)" |
| R2.1 | `e2e/project-history.spec.ts`: "history lists kinds, who, when, texts, imported"; `src/project/text.test.ts`: "eventText per kind" |
| R2.2 | `e2e/project-history.spec.ts`: "more reads before=<last id>, empty page hides more; retired ruling in history"; `e2e/fake.spec.ts`: "project read: key shape, unknown key, history paging" |
| R2.3, R2.5 | `e2e/project.spec.ts`: "key != name: items, repos, counts and Open on the board use the name" |
| R2.4 | `e2e/project.spec.ts`: "rename limit shown in help text"; section 5 of this file |
| R3.1 | `e2e/dag-override.spec.ts`: "dag-cap banner offers Override to H while writable; body says you or the foreman"; `src/item/header-actions.test.tsx`: "dag truth table", "buttons: Override danger, Take back merge approval secondary" |
| R3.2 | `e2e/dag-override.spec.ts`: "one coord preselected; several coords none; blank reason keeps confirm disabled"; `src/item/confirm.test.tsx`: "copy, reason field and one radio per escalated, live coord in document order", "several coords: none chosen, Confirm disabled even with a reason", "one coord preselected; blank reason keeps Confirm disabled; sends reason and coord" |
| R3.3 | `e2e/dag-override.spec.ts`: "confirm sends dag override with one key per opening; closes on 200"; `src/item/confirm.test.tsx`: "opening sends the dag override with the trimmed reason; one key per opening" |
| R3.4 | `e2e/dag-override.spec.ts`: "refusal keeps dialog open with reason"; `src/item/confirm.test.tsx`: "dagText per refusal; others use the daemon message", "opening: dag refusal through dagText, other rules through ruleText" |
| R4.1-R4.3 | `e2e/system.spec.ts`: "host, socket, terminals with items present and absent"; `src/system/model.test.ts`: "R4.2, R4.3: socket path and terminals with items, present and absent, every state" |
| R4.4 | `e2e/assign.spec.ts`: "Last push with age present and absent, current and history" |
| R5.1 | `e2e/revoke.spec.ts`: "Take back shown when permission set, hidden when merged, terminal or unset"; `src/item/header-actions.test.tsx`: "revoke truth table: permission set and not merged, on a writable live item" |
| R5.2 | `e2e/revoke.spec.ts`: "confirm sends revoke-merge with one key; control goes; history reads Merge permission revoked", "fake refuses revoke-merge after merge"; `src/item/confirm.test.tsx`: "sends revoke-merge; refusal through ruleText" |
| R5.3 | `e2e/revoke.spec.ts`: "refusal shown through ruleText" |
| R6.1, R6.2 | The web viewer is always H (F3, Q1 O1, DV4). Disabled-when-not-writable per action: `e2e/project.spec.ts`: "offline: readable, every write control disabled", "no member repo disables writes"; `src/item/header-actions.test.tsx`: "dag truth table", "revoke truth table: permission set and not merged, on a writable live item" |
| R6.3 web | Human-only: `e2e/project-charter.spec.ts`: "human-only 403 on save-charter shown, state unchanged"; `e2e/project.spec.ts`: "human-only 403 on retire-ruling shown, state unchanged"; `e2e/revoke.spec.ts`: "human-only 403 on revoke-merge shown, state unchanged". H-or-FM: `e2e/project.spec.ts`: "actor-not-allowed on add-ruling and add-context shown"; `e2e/dag-override.spec.ts`: "actor-not-allowed on dag override shown"; `e2e/project.spec.ts`: "actor-not-allowed on remove-context shown, state unchanged" |
| R6.3 server | Existing, no Rust change: `crates/pernix-rules/tests/project.rs`: `charter_human_only`, `ruling_actor_table`, `context_actor_table`; `crates/pernix-rules/tests/pr.rs`: `actor_table` (row `RevokeMerge` H only); `crates/pernix-rules/tests/dag.rs`: `override_needs_fm_or_h_and_reason`; `crates/pernix-daemon/tests/commands.rs`: `ui_override_grants_round`, `ui_override_refusals`. Run in the coordinator's evidence job (section 7) |
| R7.1 | `e2e/axe.spec.ts`: "has no WCAG 2.1 A/AA violations" (no `EXCLUDED` list at head) |
| R7.2 | `src/board/board.test.tsx`: "cardName order contains visible text"; `e2e/board.spec.ts`: "card name states each fact once; Assignee and DocPips add no text of their own", "CSS-drawn avatar and pip letters show in forced colors at 200 %"; `src/ui/atoms.test.tsx`: "DocPips draws R D T from data-i with each gate"; axe `/board` |
| R7.3 | `e2e/axe.spec.ts`: "has no WCAG 2.1 A/AA violations" on `/items/new` and every PAGES entry with a `Select`, light and dark |
| R8.1, R8.2 | `e2e/a11y.spec.ts`: "no horizontal scroll at 1440, 393 and 320" (Docs view, line 815, unchanged), macOS and both Linux containers in task 11 (section 4) |
| R9.1-R9.3 | `e2e/drag.spec.ts`: "entries without moves read the item once per gesture" `--repeat-each=50`, baseline and after on macOS and Linux (section 4); `src/move/flow.test.ts`: "no re-read once the gesture sends: its own move's event and resync (D15)" |
| R10.1 | `e2e/w5-lazy.spec.ts`: "/project fetches no editor, dialogs, confirm or history chunk until the gesture", "item page fetches no confirm chunk until ", ": a failed chunk shows "; `check-size` groups (section 2) |
| R10.2-R10.4 | No test. Commit messages carry entry bytes and raised caps (section 2), RK1 measured in task 1. Gap: `c0803142` (task 2), `cd286105` and `b9087dca` (task 3), `eb54e51c` (task 13) and `7990d6ae` (FU9 one-off) record no entry bytes in their messages (section 2) |
| R11.1 | All e2e above, desktop and mobile projects, `e2e/test.ts` console and CSP check |
| R11.2 | `e2e/axe.spec.ts`: "axe W5: " over `W5_STATES` (charter view, charter empty, editor, editor with conflict, new-conflict guard, rulings, add ruling, retire confirm, context, add context, remove confirm, history, mobile tabs: rulings, mobile tabs: context, DAG override dialog, revoke confirm, System with host, socket, terminals, Assignments with push time), light and dark |
| R11.3 | `e2e/fake.spec.ts`: "project read: key shape, unknown key, history paging", "project commands: stale, resolves, idempotent retry, not-found, overrides", "project conflicts: case A, case B, emitProject frame, history keeps losing texts" |
| R11.4 | `scripts/check-pm.test.mjs`: "no package-lock.json in web/ or the workflows", "no npm or npx invocation in web/ or the workflows"; `crates/pernix-svc/tests/tripwire.rs`: `not_live`, `select_refuses_without_fake`; `cargo xtask gen-ts` then `git diff --exit-code web/src/api` in the evidence job (section 7) |
| R11.5 | Linux web job in the coordinator's evidence run (section 7). Tasks 2, 11 and 12 ran `ubuntu:24.04` non-root for the R8 and R9 tests |
| R11.6 | design.md "Requirement-to-test table"; this section |

## 2. Bundle

### 2.1 Entry per commit

Entry is `check-size.mjs` gzip level 9.

| Commit | Task | Entry before -> after (B) | ENTRY_BUDGET | Note |
|---|---|---|---|---|
| `fea08117` | 1 | 40926 -> 40956 | 40960 | RK1: D2 window event +30. O-a (`StreamHandlers.onProject` + `live.ts`) measured 40960, not kept. Foreman msg_32ec97959397 |
| `c0803142` | 2 | 40956 -> 40956 | 40960 | baseline.md only |
| `cd286105`, `b9087dca` | 3 | 40956 -> 40956 | 40960 | e2e fake only, no `web/src` change, no bytes in message |
| `8cb491e3` | 4 | 40956 -> 40960 | 40960 | hash churn, fits the budget, no S1 use |
| `222d97a3` | 5 | 40960 -> 41011 | 41011 | E1 +50 (shared Tabs and MarkdownHtml chunks in the preload map, foreman msg_c954d5f4954d), +1 hash churn (S1, msg_4be56e0160d1) |
| `4c42e180` | 6 | 41011 -> 41011 | 41011 | editor text as props keeps a shared runtime chunk off the entry (+37 avoided) |
| `605d8474` | 7 | 41011 -> 41008 | 41011 | |
| `5569f299` | 8 | 41008 -> 41011 | 41011 | shared Radio chunk in the preload map +3, within budget (coordinator ruling, journal 2026-11-29T08:25:48Z) |
| `75d44817` | 9 | 41011 -> 41011 | 41011 | |
| `9c475fd0` | 10 | 41011 -> 41084 | 41085 | entry +73, ENTRY_BUDGET +74, card name (CSS letters +19, assigneeName +19, name order +23, separators +13), removal pass found no saving, foreman msg_a90966489a15 |
| `c72edde8` | 11 | 41084 -> 41083 | 41085 | |
| `bcc0ae21` | 12 | 41083 -> 41083 | 41085 | |
| `eb54e51c` | 13 | 41083 -> 41080 | 41085 | 41080 from the coordinator (journal 2026-11-29T09:34:57Z). The commit message records no entry bytes, against R10.2 |
| `7990d6ae` | 14 (FU9 one-off) | 41080 -> 41080 | 41085 | e2e only, no `web/src` change, no bytes in message |
| `f5fbd811` | review fix 1 | 41080 -> 41080 | 41085 | F1-F5 |
| `cfee5482` | review fix 2 | 41080 -> 41079 | 41085 | P1, P2, P4, hash churn |

Entry at head 41079 B of 41085 B. S1 hash-churn allowance used: 1 of 64 B. ENTRY_BUDGET path: 40960 -> 41011 (task 5, E1 +50 and S1 +1) -> 41085 (task 10, ENTRY_BUDGET +74 for an entry delta of +73).

### 2.2 Caps raised

Start is `7a7174f`, end is `7990d6ae` (`web/scripts/check-size.mjs`, unchanged since `eb54e51c`), plus the RF1 and RF2 steps (review fixes 1 and 2, measured overrun of their own code). Each step is `task: value`. Reasons: "entry" = the route includes the entry, raised by the entry delta; "churn" = chunk-hash churn with no source change in that chunk; "code" = measured overrun of the task's own code (RL1). C ruled caps to measured values in tasks 1 (msg_32ec97959397), 4 (coordinator ruling, journal 2026-11-29T07:20:35Z), 8 (coordinator ruling, journal 2026-11-29T08:25:48Z) and 12; tasks 5 and 10 follow the foreman entry rulings.

| Cap | Start | Steps | End | Reason |
|---|---|---|---|---|
| ENTRY_BUDGET | 40960 | 5: 41011, 10: 41085 | 41085 | section 2.1 |
| route /board | 41257 | 1: 41288, 4: 41289, 5: 41342, 10: 41416 | 41416 | entry, churn |
| route /items/:id | 60801 | 5: 60951, 8: 61046, 10: 61113, 12: 61118 | 61118 | entry, code (8 confirm), churn |
| route /items/new | 64939 | 1: 64952, 4: 64956, 5: 65112, 7: 65113, 8: 65128, 10: 65203 | 65203 | entry, churn, code (8 Radio split) |
| route /items/:id/edit | 64939 | 1: 64952, 4: 64956, 5: 65112, 7: 65113, 8: 65128, 10: 65203 | 65203 | as /items/new |
| route /items/:id/threads | 67475 | 5: 67609, 7: 67612, 8: 67710, 10: 67775, 12: 67780 | 67780 | entry, code (8), churn |
| route /items/:id/threads+compose | 72276 | 5: 72416, 7: 72418, 8: 72517, 10: 72581, 12: 72588 | 72588 | entry, code (8), churn |
| route /items/:id+stage | 65361 | 5: 65516, 8: 65619, 10: 65682, 12: 65687 | 65687 | entry, code (8), churn |
| route /items/:id/docs | 64384 | 5: 64531, 7: 64538, 8: 64645, 10: 64708, 12: 64716 | 64716 | entry, code (8), churn |
| route /items/:id/reports | 63782 | 5: 63933, 8: 64036, 10: 64104, 12: 64106 | 64106 | entry, code (8), churn |
| route /items/:id/attachments/:at | 71022 | 5: 71158, 7: 71161, 8: 71265, 10: 71334, 12: 71340 | 71340 | entry, code (8), churn |
| route /items/:id/attachments/:at+note | 76024 | 5: 76164, 7: 76170, 8: 76275, 10: 76342, 12: 76351 | 76351 | entry, code (8), churn |
| route /needs-you | 47210 | 1: 47236, 4: 47242, 5: 47293, 8: 47295, 10: 47375 | 47375 | entry, churn |
| route /project | 48172 | 1: 48194, 4: 48261, 5: 51017, 6: 52967, 7: 53459, 8: 53467, 9: 53487, 10: 53584, 12: 53589, RF1: 53668, RF2: 53823 | 53823 | entry, code (4-7 project page, 9 shared system/model chunk, RF1 F1-F5, RF2 P1 P4), churn |
| route /system | 51101 | 1: 51123, 4: 51127, 5: 51179, 7: 51182, 8: 51190, 9: 51240, 10: 51328 | 51328 | entry, churn, code (9 read fields) |
| route /items/:id/assignments | 65920 | 5: 66243, 7: 66245, 8: 66343, 9: 66348, 10: 66465 | 66465 | entry, code (8, 9), churn |
| group src/form/FormPage.tsx | 24013 | 5: 24101, 7: 24105, 8: 24117, 10: 24118 | 24118 | churn, code (8 Radio split) |
| group src/item/ItemPage.tsx | 17333 | 8: 17400 | 17400 | code (8 dag and revoke triggers) |
| group src/item/approvals.tsx | 3282 | 7: 3283, 10: 3284 | 3284 | churn |
| group src/item/confirm.tsx | 3167 | 8: 4994, 10: 4998 | 4998 | code (8 dag and revoke), churn |
| group src/needs/NeedsPage.tsx | 6287 | 10: 6290 | 6290 | churn |
| group src/project/ProjectPage.tsx | 7246 | 4: 7301, 5: 10006, 6: 11956, 7: 12451, 8: 12456, 9: 12476, 10: 12500, 12: 12506, RF1: 12588, RF2: 12744 | 12744 | code (4-7, 9 shared system/model, RF1 F1-F4, RF2 P1 P4), churn |
| group src/project/CharterEditor.tsx | new | 6: 5171, 7: 5189, 8: 5191, 10: 5193, 12: 5196, RF1: 5206, RF2: 5209 | 5209 | code (6, 7 F1/F2, RF1 F5), churn |
| group src/project/dialogs.tsx | new | 6: 3489, 7: 3511 | 3511 | code (6), churn |
| group src/project/History.tsx | new | 7: 889, 8: 891 | 891 | code (7), churn |
| group src/system/SystemPage.tsx | 10175 | 8: 10179, 9: 10229, 10: 10243 | 10243 | churn, code (9) |
| group src/assign/AssignTab.tsx | 9555 | 8: 9560, 9: 9596, 10: 9615 | 9615 | churn, code (9) |

Unchanged at head: every other `CAPS` entry, including `src/docs/DocsTab.tsx` 8617 (task 11 measured 6676 -> 6678 B, no raise) and `ROUTE_BUDGET`.

### 2.3 RK1

Task 1 measured the `event: project` forwarding before anything built on it: D2 (window `MessageEvent("px-project")`) 40926 -> 40956 B (+30), O-a 40960 B (+34). Foreman msg_32ec97959397 ruled D2 committed at 40956 B, and the card-name entry change in task 10 to ask with the smallest correct change plus removable bytes. Live update is not weakened.

## 3. Deviations

From design.md:
- **DV1 (R1.4).** "Load the current version beside the draft" is a read-only reveal plus an explicit rebase. The draft is never replaced.
- **DV2 (R1.5, C2 case B).** The daemon does not refuse a save when a losing conflict arrives after the editor opened. The web guard blocks Save instead (foreman msg_138317c3b89a). The residual race between the pre-save GET and the POST is accepted. Rust follow-up in section 6.
- **DV3 (R1.14).** History rereads its first page on a frame only while no "more" page is loaded, else offers "Reload history".
- **DV4 (R6.2).** Human-only controls are never hidden, because the web has no non-H viewer (F3). Disabled state comes from `writable` and repos only.
- **DV5 (R3.4).** Unlisted DAG refusal kinds show the daemon message.
- **DV6 (R1.9).** Context links use `webLink` (http and https). `item/pr.https` stays https-only.
- **DV7 (DF3).** Take back merge approval sits in the header action slot.

Found in tasks:
- **DV8 (D7, task 7).** `History` props are `{frame, read, text, mobile}`, not the design's `{name, frame}`, so the history chunk imports no shared project module (no new shared chunk).
- **DV9 (D7, task 7).** The live-change line reads "New changes." plus a "Reload history" button, with no trailing period on the button text.
- **DV10 (Error Handling 7, task 7).** A failed history chunk or read reads "Can't load history", not "Can't load this dialog".
- **DV11 (D14, task 11).** The fix is `flex-wrap: wrap` on `.px-dochead__actions` only. `min-width: 0` on its children was not needed.
- **DV12 (D12, task 10, C O2).** The avatar initial and R/D/T pip letters are drawn with CSS `::before` from `data-i`, so they are no longer DOM text. `ui/Assignee` exports `assigneeName`, used by `Assignee` and `cardName`.
- **DV13 (D8, task 7).** On mobile the charter editor stays mounted and hidden across tab switches (fix F1), so the draft survives.
- **DV14 (D3, task 5).** `project/text.ts` carries `whoText` and `dayTime`, copies of `actorText` and `dayTimeText`, so the route adds no shared chunk. A vitest pins them to the originals (foreman msg_c954d5f4954d). Debt in section 6.

Files widened beyond task lists (C rulings, named in commit messages):
- Tasks 1, 4, 5, 6, 7, 8, 9, 10, 12: `web/scripts/check-size.test.mjs` cap pins.
- Task 5 (C O3): `web/e2e/a11y.spec.ts` and `web/e2e/budget.spec.ts` open a key-shaped project (no DL1 400); B8 waits for the project read.
- Task 7: `web/src/project/CharterEditor.tsx`, `web/src/project/editor.test.tsx`, `web/e2e/project-charter.spec.ts` for task 6 fixes F1 and F2.
- Task 8 (coordinator ruling, journal 2026-11-29T08:21:14Z): `web/src/item/ConfirmDialog.tsx` optional `blocked` prop; `web/e2e/tasks-progress.spec.ts` expects the new dag-cap body.
- Task 10 (C O2): `web/src/ui/Avatar.tsx`, `web/src/ui/DocPips.tsx`, `web/src/ui/Assignee.tsx` with their CSS and tests.
- Task 13: `web/src/system/system.css` for the muted-word contrast fix.
- RF2: `web/src/item/ConfirmDialog.tsx` optional `local` prop (P2); `web/e2e/project-charter.spec.ts` F1 test finds Retire and Remove by name prefix, since P4 names them per row.

Pre-existing defects fixed:
- W4 `.px-sys__word--muted` / `.px-sys__v--muted` used `--ink-3` (3.91:1 light, 4.33:1 dark), found by the W5 axe scan. Now `--ink-2` (task 13).
- Task 6 F1: switching mobile tab with the charter editor open lost the draft. Task 6 F2: a failed pre-save read still POSTed. Both fixed in task 7.

## 4. Causes found

**D14 (R8).** Element: `.px-dochead__actions`, a nowrap flex row. Cause: task 11 ran the precedent container method (foreman msg_6dfa0ad2c234), which installs `build-essential` and `pkg-config`. `build-essential` pulls `fonts-dejavu-core` into `ubuntu:24.04`, so fontconfig resolves DejaVu Sans. "Request changes" + "Approve" at touch size then measure 291.6 px, the actions' right edge sits at 324.6 px at 320, and the Docs view scrolls to 325. Reproduced 3/3 filtered and in one full run at both `7a300eb` and `7a7174f` in task 11 (baseline.md section 2). Task 2's recorded apt set was `curl git ca-certificates xz-utils` only, with no `build-essential` or `pkg-config`, so no DejaVu was installed and WenQuanYi Zen Hei resolved. That is why the two apt runs differ and task 2 did not reproduce it. Fix: `flex-wrap: wrap` on `.px-dochead__actions` (`web/src/docs/docs.css`). Task 11 verify: reverting gives 325, the fix gives 320 with DejaVu; passes on macOS and both Linux containers.

**D15 (R9).** Cause (race): the fake emits the status `ev` for the gesture's own move right after the command reply, and `readPath()` in `web/src/move/flow.ts` read the item again on that event before the board closed the gesture, giving 3 reads instead of 2. Confirmed with temporary request timestamps (not committed). Fix: `readPath()` reads nothing once the gesture has a send, for `ev` and resync alike.

| `drag.spec.ts:581` `--repeat-each=50` | macOS | Linux `ubuntu:24.04` non-root |
|---|---|---|
| Baseline at `7a7174f` (task 2) | 4/50 failed | 11/50 failed |
| After `bcc0ae21` (task 12) | 0/50 failed | 0/50 failed |

`retries: 0`, no wait lengthened, no skip, fixme or slow.

## 5. Stated limits

- **Rename limit (R2.4).** After an Orca project rename, items and project data keep the old name. The new name's page shows no items, charter, rulings or context until new ones are written there. The old name's data stays readable from the CLI (`--project <old>`) and the board filter, not from this page's project selector. The page states the short form in its selector help line.
- **DL1** (project-store). An Orca project whose name fails the key shape (for example holds a space) has no project data. The page says so and still shows repos and items (R1.13).
- **DL2** (project-store). Two Orca projects with one display name share one key, as their items do.
- **SL1** (project-store). The page shows own-login data only. A colleague's charter, rulings or context in a shared repo are not shown.
- **SL4** (project-store). Two clones with no shared repo of the project see different project data.

## 6. Follow-ups

- **FU1 Rust (C2).** `save-charter` refuses when `resolves` != the full conflict set, closing the DV2 residual race (foreman msg_138317c3b89a).
- **FU2 NG7 footprint footer.** System footprint footer needs `SystemStatus` footprint fields (Rust).
- **FU3 NG7 charter image upload.** Needs a project attachment route (Rust).
- **FU4 Stable project id** (project-store FU5). Needs Rust and a store `SCHEMA` bump. Removes the rename limit.
- **FU5 Entry size.** Make `text/rules.ts` lazy as an entry-size candidate (foreman msg_a90966489a15).
- **FU6 Debt.** Two helper copies in `web/src/project/text.ts` (`dayTime`, `whoText`) pinned by a drift test (foreman msg_c954d5f4954d).
- **FU7 a11y.** DocHead and stages pips still expose the letters R/D/T as StaticText under `role=img` (pre-existing, outside task 10 files).
- **FU8 Watch.** Perf B5 board drag long-task test failed once in one full run in task 8 verification (untouched code), passed on rerun.
- FU9 closed by `7990d6ae` (`test(web): actor-not-allowed on remove-context e2e (FU9)`).
- **FU10 Commit record.** `c0803142`, `cd286105`, `b9087dca`, `eb54e51c` and `7990d6ae` messages have no entry bytes (R10.2). Entry 41080 B at `eb54e51c` is the coordinator's figure.
- **FU11 Key per opening (review round 1 F6).** `web/src/project/dialogs.tsx:18` and `web/src/item/confirm.tsx` (opening): the key per opening stays the same while fields stay editable; after a lost reply plus an edit, every retry gets idempotency-conflict; H must cancel and reopen.
- **FU12 Fake shape checks (review round 1 F7).** `web/e2e/fake/server.ts` `projectWrite` skips the daemon's shape checks (context path/link/why, quote/body sizes) and accepts writes with repos 0 (daemon: unavailable "project repo"). No current e2e found that passes on the fake and would fail on the daemon. Review round 2 P3: `GET /api/project` in `web/e2e/fake/server.ts` `project()` returns not-found for every project not seeded with `setProject`, while the daemon (`crates/pernix-engine/src/project.rs:588` `project_known`) serves an empty view for any project in Orca rows. No current test asserts on the difference.
- **FU13 Toast over the mobile sheet (found in RF2).** On mobile, the "Reconnecting to pernixd…" info toast (`.px-toasts`) covers the bottom sheet footer and intercepts a tap on the switch confirm's Discard. The P2 e2e presses Enter on Discard for that reason.
- **FU14 Confirm chunk offline (found in RF2).** P2 skips the writable gate, but `item/ConfirmDialog` is a lazy chunk. If it was never loaded before the daemon went away, the switch confirm shows "Can't load this dialog" offline. The P2 e2e loads it online first.

## 7. CI evidence

Local run at `1574c40`, macOS plus Linux `ubuntu:24.04` non-root, recorded in `docs/specs/2026-11-29-web-w5/evidence-local.md` (commit `84c3a2f3`). No job was rerun.

| Job | Host | Totals |
|---|---|---|
| cargo | macOS | 4534 passed, 0 failed, 12 ignored |
| cargo | Linux | 4537 passed, 0 failed, 10 ignored |
| web | macOS and Linux | vitest 1400 passed. Playwright 1372 passed, 94 skipped, 0 failed, 0 flaky on each |
| embed | macOS | 12 passed, 1 skipped, 0 failed |
| check | Linux | 453 tests, 452 passed, 0 failed, 1 skipped |
| windows | macOS host | cross-clippy only, no Windows tests |

Service tripwire: 4 of 4 passed in all four cargo workspace runs. `e2e/drag.spec.ts:581` passed 50 of 50 on both hosts. DocHead at 320: scrollWidth 320 at innerWidth 320 on Linux with DejaVu Sans. Of 66 steps, 65 exited 0. Step 32, a font recording step outside build.yml, exited 127 because the precedent apt set does not install `fc-list`.

## 8. Review round 2

Independent review round 2 (final) at `f5fbd811`. Round 1 F1, F2, F3 and F5 are fixed at cause. F4 was fixed for the Select path only, and P1 covers the rest. Fix commit: `cfee5482`. Each test below failed at `f5fbd811` and passes at `cfee5482`.

| Finding | Fix | Test |
|---|---|---|
| P1 important | `editing` holds the key of the project the editor was opened on, and the editor shows only on that project. While it is open, a router leave guard (`setLeaveGuard`) asks with the F4 confirm before any move off the project (nav Project link, back/forward, another page). Moves inside the project pass. Discard follows the move. Cancel keeps the page and the draft. | `e2e/project.spec.ts`: "the Project nav link with the charter editor open asks before discarding the draft (P1)", desktop and mobile |
| P2 nit | `Confirm` takes `local`, which skips the writable gate and the reconnect hint. Only the switch confirm passes it. | `e2e/project.spec.ts`: "offline, Discard in the switch confirm still works: the draft is local (P2)"; `src/item/confirm.test.tsx`: "local-only confirm stays enabled offline, with no reconnect hint (P2)" |
| P3 nit | No code. Extends FU12. | none |
| P4 nit | Retire and Remove carry an `aria-label` with the quote or the target: `Retire ruling “<quote>”`, `Remove context <path or link>`. The visible text starts the name (WCAG 2.5.3). | `e2e/project.spec.ts`: "Retire and Remove buttons are named after their row (P4)"; axe unchanged |

Entry: 41080 -> 41079 B (budget 41085, chunk-hash churn). Caps raised by measured overrun: section 2.2.
