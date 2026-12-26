---
status: pending-review
createdAt: 2026-12-26T00:57:55Z
updatedAt: 2026-12-26T03:35:59Z
approvedAt: 2026-12-26T01:04:15Z
---

# Design: Create and edit experts in Settings, with an AI prompt box

**Spec ID:** 2026-12-26-expert-settings
**Requirements:** [requirements.md](./requirements.md)
**Base:** [experts design](../2026-12-24-experts/design.md): screens 1 and 2, Appendix B, D7a, D13. Only differences stand here.

## Overview

Settings gets Experts group over existing `ProjectView.experts` and project commands. Prompt box: one streaming request to pernixd, which runs headless `claude -p`. Request open = run open: closing it ends the run, so no run id, no stop route. Availability: own cached route, never part of a page read.

```mermaid
sequenceDiagram
  participant F as Form or CLI
  participant A as pernixd route
  participant R as Assist run thread
  participant C as claude -p
  F->>A: POST /api/experts/draft {prompt, form}
  A->>R: take the one slot
  R->>C: spawn, empty temp dir, prompt on stdin
  A-->>F: 200, blank line every keepalive
  alt reply
    C-->>R: structured_output
    R-->>F: {"draft": ...}
  else Stop, form closed, tab gone, Ctrl-C
    F--xA: connection closes
    A->>R: cancel
    R->>C: kill process group, reap, delete dir
  end
```

## Decisions

- **D1. Headless, no Orca (closes D13's open question).** As R3.2 says. Command of experts A.1, called by absolute path: `claude -p --safe-mode --model haiku --effort low --tools '' --permission-mode dontAsk --permission-prompts none --output-format json --json-schema <schema> --system-prompt-file <file>`, prompt on stdin. `assist_agent()` returns this choice (it_0554371ed7 changes it later). Env cleared to `HOME`, `PATH`, `USER`, `LANG`, `TMPDIR` (Windows: also `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `SystemRoot`).
- **D2. Finding claude (F7).** One finder, used by run and sign-in read: absolute dirs of pernixd's `PATH`, then `$HOME/.local/bin` (own installer's place). No login shell. `TOOLS` in `crates/pernix-svc/src/capture.rs` gains `"claude"`, last: other tools' order stays. Capture has one caller, `crates/pernix-cli/src/svc.rs:382`. Captured `PATH` applies from next `pernix daemon install`, which missing text names. Claude's own dir is put first on the child's `PATH`.
- **D3. Request is the run (R3.4, R3.7, R3.8).** Response streams: blank line per keepalive, then one JSON line. Client closes connection → hyper drops body → guard sets cancel. Stop button and form close: `AbortController.abort()`. CLI: Ctrl-C ends process, so socket. Network lost without close: run ends when OS gives up on connection, which can take minutes. Stated limit, no clock of ours.
- **D4. One slot per pernixd (R3.11, R3.13).** Run on own `std::thread`: blocking pool has 2 threads (`crates/pernix-api/src/lib.rs`), an endless run would take half. `form`: random id made when form opens. Same `form` as open run: old run is cancelled and reaped, new one starts (Stop then Fill in, or retry after lost network, never sees "another"). Other `form`: 409. So a second tab truthfully reads "Another fill-in is running", until first tab stops, closes, or pernixd restarts. Slot is free only after reap.
- **D5. End everything it started (R3.7, R3.9).** Unix: child leads own process group, kill goes to group. Windows: job object, kill on close. pernixd stop: cancel, reap, before exit. pernixd killed hard: `<data>/assist.json` holds pid, pid start time, temp dir. Next start kills that group only if start time matches, then deletes dir and file. Windows job dies with pernixd.
  - Dependencies: `libc` 0.2.191 and `windows-sys` 0.61.2 are already in `Cargo.lock`. `pernix-store` uses them, `windows-sys` with feature `Win32_System_JobObjects`. No new crate enters the tree.
- **D6. Who (R3.12).** `On::Both`. Human or foreman actor, else 403 with approved "Only the human or the foreman can change experts. Ask the foreman." Existing `PERNIX_EXPERT_RUN` guard refuses experts.
- **D7. Reply.** Schema fields: `name`, `description`, `instructions`, `agent` (`EXPERT_AGENTS`), `model`, `effort`. Model and effort enums from agent matrix; no models known → both left out. pernixd checks reply with `ExpertName::parse`, `check_description`, `check_persona` and matrix. Any miss: bad reply, nothing returned. Prompt cap: route's JSON cap, no UI limit.
- **D8. What Fill in may write (R3.5, R3.14, R3.15).** Each field holds `{value, mine}`. `mine` = person changed it. Starts false, presets of agent, model, effort included. Input or pick sets true. Clearing to empty sets false. Fill in writes fields with `mine === false`, read at reply time, and leaves them false. Model and effort change by Agent pick: not `mine`. Order agent, model, effort: value not offered by the agent and model now in form is skipped, so a picked model never gets an impossible effort.
  - "Nothing changed" line shows when no field's value differs after the reply, so also when only untouched presets were written with the same value.
- **D9. Availability (R4).** `GET /api/experts/availability` → per expert agent `ok | not-installed | signed-out | unknown`.
  - Installed: Orca agent matrix already in memory. Agent absent counts only for matrix source `orca` or `agents-only`. `stale`, `unavailable` → `unknown`.
  - Signed in: `claude auth status --json`, found per D2, 30 s kill limit (query, not a run). pernixd can't find claude but Orca lists it → `unknown`: experts start in Orca terminals, so it may run.
  - **When read:** Experts group mounts with at least one expert, tab gets visible again, Retry, `pernix expert list|show`. Never by `GET /api/project`, no timer.
  - **Fresh:** `ok` kept 5 min. `signed-out` and `unknown` never kept: person signs in, returns to tab, mark goes (R4.5). Parallel reads share one process. Successful Fill in stores `ok`, signed-out Fill in drops it.
  - UI shows rows at once, mark arrives after. `unknown` or failed read: no mark. Sign-in is per agent, and experts run on claude only (F6): signed out marks every row.
- **D10. Creator (R1.2, R1.7).** `ExpertView` gains `added: {by, at, reason?}` from chain's add event, whose id is the expert's id: fold keeps a reference to it next to `def_ev` (`crates/pernix-engine/src/project.rs`). Nothing new stored. `by`, `at`, `reason` keep last-change meaning. `added.reason` visible to all readers, as `reason` today.
- **D11. Project choice.** Settings has no current project. "Applies to" lists projects by name, first one chosen. Approved "This project" would name nothing here. "All projects on this computer" is absent (NG1).
- **D12. Dialog options (R6.2).** `Dialog` and `BottomSheet` gain `contentHeight?: boolean` (`fit` is taken: `DialogSize`) and `initialFocus?: "close"`: shared component focuses its own Close button in place of `startTarget`. `contentHeight` keeps today's look: dialog `height: auto`, sheet `calc(100% - 64px)` with growing body (`web/src/item/expert-chats.css:109-117`). Expert chat uses both, expert form on phone uses `contentHeight` (strip of page above the sheet, as approved). `:has(.px-xc__talk)` rules and document-wide Close query (`web/src/item/ExpertChats.tsx:129`) go.

- **D14. Layout and focus, found while rendering.**
  - Phone row: Edit and Remove under the text. Approved phone picture has Edit only, R1.1 and R2.4 need Remove there too.
  - Phone form: Agent on its own line, Model and Effort below. Three in a row cut "Claude" to "Cl…".
  - "Ask it about": `Textarea` of one line that grows, as in approved phone picture. Line breaks become spaces. One line: same height as Name.
  - Mark: colours `--flag-waiting-wash` and `--flag-waiting-ink`, own class. `FlagChip` untouched.
  - Fill in is disabled while the description is empty. New expert opens with focus in the description, Edit in Name. While filling, focus goes to Stop, then back to Fill in: a disabled button would lose it.

## Code reuse

- **Child runner** (`crates/pernix-store/src/child.rs`): pipes, cancel, reap. Extended by group kill and "no limit".
- **Spawn rule** (`crates/pernix-daemon/tests/nospawn.rs`): engine and api may not spawn. Run lives in `pernix-store`.
- **SSE pump** (`crates/pernix-api/src/sse.rs`): keepalive and stall pattern of the stream.
- **Commands** `AddExpert`, `EditExpert` (takes `name`), `RmExpert`, and `useProject` live reads: unchanged.
- **Settings** (`web/src/system/`): `Group`, `Line`, "Applies to" `Select`, skeletons and Retry as `Agents`.
- **Matrix pickers** (`web/src/assign/Pickers.tsx`), `Avatar`, `Select`, `Menu`.

## Components and interfaces

### Backend

- `crates/pernix-store/src/assist.rs` (new): `find_claude`, `Run::start(prompt, schema) -> Run`, cancel, `signed_in`, `clear_leftover(data)`.
- `crates/pernix-api/src/assist.rs` (new): slot, both routes, availability cache on injected `Clock`. Rows in `ROUTES`.
- `crates/pernix-engine/src/project.rs`: `added` in expert view.
- `crates/pernix-engine/src/consult.rs`: move two doc lines above `closed` (R6.1).
- `PROTOCOL` stays: only additions.

### CLI

- `expert edit <name> --name <new>`: rename. Flag on `edit` only: `add` shares `ExpertWrite` (`crates/pernix-cli/src/cli.rs:354`), so `edit` gets own args with `ExpertWrite` flattened.
- `expert draft "<prompt>" [--json]`, `-` reads stdin. Text output: one labelled line per field, instructions last. Saves nothing. Sets no read timeout, unlike other project calls (`crates/pernix-cli/src/project.rs:338`).
- `expert list`, `show`: text `(can't run: claude is signed out)`. `--json`: each expert gains `availability: {state, reason}`. Replaces `installed()`, which today calls an agent missing while Orca's list is only unavailable.

### Web

- `web/src/system/Experts.tsx`: group, rows, remove confirm.
- `web/src/system/ExpertForm.tsx`: New and Edit, loaded lazily on click: entry's static graph gains nothing.
- `web/src/system/expertForm.ts`: pure field state of D8.
- `SelectOption.avatar` → `Menu` item shows `Avatar`. Start card list shows logos too, as approved.
- Close with unsaved input: Discard dialog of `web/src/ui/guard.tsx`, body text as parameter. Closing also aborts run.

## Data and wire changes

- `POST /api/experts/draft {prompt, form}`. Before start: 403 (not allowed), 409 (new error kind `draft-busy`), 503 (new kind `claude-missing`). After: 200 stream, last line `{"draft": ExpertDraft}` or `{"error": "signed-out" | "bad-reply"}`. Line missing: connection lost.
- `GET /api/experts/availability`.
- `ExpertView.added`. TS types `ExpertDraft`, `ExpertAvailability`.
- `<data>/assist.json`: only while a run is open. Prompt is in no file and no log.

## Screens that change

New pictures to human, each desktop light, desktop dark, phone. Rendered headless with Playwright from a scratch prototype on the real web components and the e2e fake server:

1. **P1. Settings, Experts group.** Differences: "Applies to" names projects (D11), signed-out mark, Remove on phone. Pictures: `P1-list`, `P1-list-signed-out` (every row marked, D9), `P1-empty`.
2. **P2. New expert.** Differences: Stop while filling, "Nothing changed" line, phone order of Agent, Model, Effort. Pictures: `P2-idle`, `P2-filling`, `P2-error` (signed out), `P2-filled`, `P2-nothing-changed`.
3. **P3. Edit expert.** Approved texts, no prompt box. Picture: `P3-edit`.

Not rendered: load error, field errors, remove and discard dialogs.

Start card agent list: approved picture exists, unchanged. Expert chat dialog: must look the same, no new picture.

New texts, all others from Appendix B:

| Where | Text |
| --- | --- |
| Row mark, signed out | Can't run: claude is signed out on this computer |
| Group load error | Can't load the experts. (button: Retry) |
| Button beside "Filling in…" | Stop |
| Nothing written | Nothing changed. What you entered stays. |
| Connection lost during run | Lost the connection to Pernix. Try again. |
| Fill in fails for any other reason (run can't start, claude not missing) | Couldn't fill in the form. Try again or fill it in yourself. |
| Close with unsaved input | Discard changes? Your changes to this expert are not saved. Buttons: Keep editing, Discard (app's own dialog, "item" becomes "expert") |

## Error handling

| Case | Result |
| --- | --- |
| claude not found | "Pernix can't find Claude. …", prompt and fields stay |
| Run can't start for another reason | Existing error kind, "Couldn't fill in the form. Try again or fill it in yourself.", prompt and fields stay. CLI prints the reason the server gives |
| Exit not 0 or `is_error` | `claude auth status`: signed out → signed-out text, else bad reply |
| Reply misses schema or field rules | Bad-reply text |
| Other form's run open | "Another fill-in is running. …" |
| Name taken, field refused at save | Reason at field, input stays |
| Expert removed elsewhere while edited | Save refused, input stays |
| Project write clash, offline | As other project commands, input stays |
| claude hangs | Runs until person stops it, closes form, or pernixd restarts |

## Unit tests

- `capture.rs`: claude dir captured.
- `pernix-store` assist, fake claude: reply parsed, grandchild dead after cancel, leftover with other start time not killed.
- `expertForm.ts`: untouched preset written, typed field kept, second Fill in, nothing to write.
- Availability: stale matrix gives `unknown`, `signed-out` read again, `ok` kept (injected clock).

## Integration tests

- Daemon with fake claude that blocks on a file, no sleeps: closed connection ends process and frees slot, other form 409, same form replaces, item agent 403, stop leaves no process.
- CLI: rename, draft text and JSON, list and show availability.
- QA covers end to end.

## Open questions

None for human so far.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: pictures rendered. Gaps fixed: D14 layout and focus, signed out marks every row (D9), "Nothing changed" text and rule (D8), option name `contentHeight` (D12), lock file line (D5).
- 2026-12-26: foreman ruling msg_bb19f7eb0cd9: text and error row for a run that can't start for a reason other than missing claude.
