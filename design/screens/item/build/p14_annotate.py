"""Screen 14: Markdown annotation. A markdown attachment (Spec doc or custom .md) rendered with source line numbers;
the human highlights passages, leaves notes and sends them with Request changes."""
from shell import *  # noqa: F403
from p4_docs import doc_tabs

PAGE = "14 Markdown annotation"
CMD = "pernix item notes it_c41d9e2b07 design.md"

# (style, source lines, text): design.md as rendered, one Doc line per block
DOC = [("Heading", "1", "Design: watch command"),
       ("Body", "3", "Each watcher keeps a durable cursor in ~/.pernix/state.db. Events coalesce per item and "
                     "heartbeats never wake anyone."),
       ("Heading", "5", "Cursor and replay"),
       ("Code", "7–9", "$ pernix watch --item it_c41d9e2b07\nit_c41d9e2b07 thread t_02 reply by you\n"
                       "it_c41d9e2b07 doc design approved by foreman"),
       ("Body", "11", "A replay never delivers an event twice and never skips one."),
       ("Heading", "13", "Identity"),
       ("Bullet", "15", "•  pane key: survives an Orca restart."),
       ("Bullet", "16", "•  pty id: survives a terminal re-attach."),
       ("Bullet", "17", "•  handle: survives nothing; re-resolved on every event.")]
CUSTOM = [("Heading", "1", "Notes from the watch spike"),
          ("Body", "3", "Polling the Orca socket every 2 s cost 4 % of a core. A blocking read costs nothing."),
          ("Heading", "5", "Open questions"),
          ("Bullet", "7", "•  Should mail lines go through the same watch?"),
          ("Bullet", "8", "•  Can a watcher survive a laptop sleep without a replay storm?"),
          ("Body", "10", "Measured on macOS 26 with 40 watched items.")]

# note: (marker, lines, excerpt, note)
NOTES = [("1", "3", "Each watcher keeps a durable cursor in ~/.pernix/state.db.",
          "Say what happens to the cursor when state.db is deleted. Replay from zero, or start at now?"),
         ("2", "7–9", "$ pernix watch --item it_c41d9e2b07 …",
          "Show the --json output too. The foreman parses it, not the text lines."),
         ("3", "17", "handle: survives nothing; re-resolved on every event.",
          "Keep the cursor per handle, not per terminal. Terminals churn after an Orca restart.")]
CNOTES = [("1", "7", "Should mail lines go through the same watch?",
           "Yes, one watch. Put mail lines behind --mail so agents opt in.")]


def doc(main, lines, mobile, marks, active=None, selecting=None, bar_after=None):
    """The rendered file. marks: {source lines: marker}; active: marker in focus; selecting: lines being selected."""
    z = "Mobile" if mobile else "Desktop"
    c = card(main, gap=6, pad=16 if mobile else 24, name="Document")
    for style, ln, text in lines:
        st = "Default"
        p = {"Style": style, "Size": z, "Lines": ln, "Text": text}
        if ln in marks:
            st = "Active" if marks[ln] == active else "Highlighted"
            p["Marker"] = marks[ln]
        if ln == selecting:
            st = "Selecting"
        p["State"] = st
        I("Doc line", c, p, fillw=True)
        if ln == bar_after and not mobile:
            r = row(c, 0, "Selection", pad=[4, 0, 4, 52], fill=True)
            I("Selection bar", r, {"Size": "Desktop", "Lines": f"Line {ln} selected"})
    return c


def note(parent, n, state, mobile, meta="You · 14:12"):
    mk, ln, ex, body = n
    p = {"State": state, "Size": "Mobile" if mobile else "Desktop", "Marker": mk,
         "Lines": f"Line {ln}" if "–" not in ln else f"Lines {ln}", "Excerpt": ex, "Meta": meta}
    if state in ("New", "Editing"):
        if state == "Editing":
            p["Draft"] = body.replace("per handle", "**per handle**")
    else:
        p["Note"] = body
    return I("Note card", parent, p, fillw=True)


def send(parent, state, mobile, count="3", cmd_=CMD):
    p = {"State": state, "Size": "Mobile" if mobile else "Desktop"}
    if state != "Read-only" and (not mobile or state == "Sent"):
        p["Command"] = cmd_
    if state == "Sent":
        p["Summary"] = f"Changes requested with {count} notes · 14:20"
    elif mobile and state != "Read-only":
        p["Summary"] = "No notes yet" if state == "Empty" else f"{count} notes"
    b = I("Request changes bar", parent, p, fillw=True)
    if state in ("Ready", "Sending") and not mobile and count != "3":
        ov(b, {"Request changes · 3 notes": f"Request changes · {count} notes"})
    return b


# state: (label, file kind, notes shown, note states, send state, doc marks, active, selecting)
STATES = [
    ("Empty", "spec", 0, None, "Empty"),
    ("Selecting a passage", "spec", 0, "select", "Empty"),
    ("Adding a note", "spec", 0, "new", "Empty"),
    ("With notes", "spec", 3, "list", "Ready"),
    ("Editing a note", "spec", 3, "edit", "Ready"),
    ("Note deleted", "spec", 2, "deleted", "Ready"),
    ("Sending", "spec", 3, "list", "Sending"),
    ("Sent", "spec", 3, "sent", "Sent"),
    ("Custom markdown file", "custom", 1, "list", "Ready"),
    ("Read-only, item Done", "done", 3, "readonly", "Read-only"),
]


def view(pg, i, label, kind, n, mode, send_state):
    W = WATCH
    if kind == "done":
        it = item(W, status="Done", pips=["Approved"] * 3, actions=[], live="Ended · merged · 15 Nov", liveness="Idle",
                  banner=("Sealed", "Done · sealed 15 Nov", "This item is read-only. Its notes stay as the record.",
                          "New follow-up"))
    else:
        it = item(W, status="Specifying", pips=["Approved", "Changes requested" if mode == "sent" else "Pending review",
                                                 "Missing"],
                  flags=[] if mode == "sent" else [("Waiting on you", "3h")], actions=[("Secondary", "Move to…")])
    lines = CUSTOM if kind == "custom" else DOC
    notes_ = CNOTES if kind == "custom" else NOTES
    if mode == "deleted":
        notes_ = [NOTES[0], NOTES[2]]
    marks = {x[1]: x[0] for x in notes_[:n]}
    active = {"list": "2", "edit": "2", "new": None}.get(mode)
    if kind == "custom":
        active = "1"
    if mode == "new":
        marks = {"3": "1"}
        active = "1"
    selecting = "3" if mode == "select" else None
    dark = label == "With notes"
    tab = "Overview" if kind == "custom" else "Docs"
    pips = it["pips"]
    hstate = "Changes requested" if mode == "sent" else ("Approved" if kind == "done" else "Pending review")
    record = {"Pending review": "Submitted by claude · 3h ago · waits for you",
              "Changes requested": "You requested changes with 3 notes · 14:20 · claude notified",
              "Approved": "Approved by you · 15 Nov 10:02 · in the UI · hash 4e1b9c0"}[hstate]
    for mob in (False, True):
        name = f"14 Markdown annotation · {'Mobile' if mob else 'Desktop'} · {label} · Light"
        if mob:
            f, main = mobile(pg, name, i, it, tab=tab, dark=dark)
        else:
            f, main, side = desktop(pg, name, i, it, tab=tab, dark=dark, side="custom")
        z = "Mobile" if mob else "Desktop"
        if kind == "custom":
            r = I("Row", main, {"Size": z, "Style": "Mono", "Title": "design-notes.md",
                                "Detail": "Attachment · added by you · 4 KB", "Show detail": True, "Show meta": False,
                                "Show trailing": True}, fillw=True)
            slot(r, "Trailing", "Button", {"Variant": "Secondary", "Size": "Touch" if mob else "Sm",
                                           "Label": "Close"})
        else:
            doc_tabs(main, pips, "Design", mob)
            h = I("Doc header", main, {"State": hstate, "Doc": "Design", "Size": z, "Record": record,
                                       "Show actions": hstate == "Pending review" and not mob}, fillw=True)
            if hstate == "Pending review" and not mob:
                slot(h, "Actions", "Button", {"Variant": "Secondary", "Size": "Sm", "Label": "Approve design"})
        doc(main, lines, mob, marks, active, selecting, bar_after=selecting)
        shown = notes_[:n]
        if not mob:
            pn = card(side, "Notes", gap=10, meta={"sent": "3 sent", "readonly": "3 sent"}.get(mode, f"{n} drafts"))
            if mode in (None, "select"):
                e = I("Empty state", pn, {"Size": "Column", "Title": "No notes yet",
                                          "Body": "Select a passage in the document, then Add note. A note covers "
                                                  "whole source lines."}, fillw=True)
                cmd("instance.setProperties", {"ids": [e], "properties": {"Show action": False}})
            elif mode == "new":
                note(pn, ("1", "3", NOTES[0][2], ""), "New", False, "You · now")
            for nn in shown:
                st = {"sent": "Sent", "readonly": "Read-only"}.get(mode, "Active" if nn[0] == active else "Default")
                if mode == "edit" and nn[0] == "2":
                    st = "Editing"
                note(pn, nn, st, False, "You · 15 Nov 14:12" if mode == "readonly" else "You · 14:12")
            send(side, send_state, False, str(len(shown)) if shown else "3")
            if mode == "deleted":
                t = I("Toast", f, {"Tone": "Success", "Message": "Note on lines 7–9 deleted."})
                setp(t, absolute=True, x=24, y=900 - 24 - 56)
        else:
            dock = F(f, "Docked", d="v", gap=8, pad=[8, 16, 0, 16], sh="fill", fill="canvas")
            if mode == "new":
                note(dock, ("1", "3", NOTES[0][2], ""), "New", True, "You · now")
            elif mode in ("list", "edit") and shown:
                nn = [x for x in shown if x[0] == active][0]
                note(dock, nn, "Editing" if mode == "edit" else "Active", True)
            elif mode == "deleted":
                I("Toast", dock, {"Tone": "Success", "Message": "Note on lines 7–9 deleted."}, fillw=True)
            if mode == "select":
                I("Selection bar", f, {"Size": "Mobile", "Lines": "Line 3 selected"}, fillw=True)
            else:
                send(f, send_state, True, str(len(shown)) if shown else "3")


def notes_annotate():
    return notes("14 Markdown annotation", [
        ("Where it opens", [
            "Clicking a markdown attachment opens this view: Requirements, Design or Tasks on the Docs tab, or any .md file in Attachments (custom file). Images open full size instead.",
            "Spec docs: Request changes on the doc header opens this view. It is the only way to request changes on a doc, and the notes are the reason. Approve stays in the doc header."]),
        ("Highlight and note", [
            "Select text in the rendered document. The highlight snaps to the whole source lines it covers; the gutter shows them, and the Selection bar offers Add note.",
            "A note is markdown, written with the markdown editor. Each note gets a number, shown on its highlight and its card.",
            "Until they are sent, notes are drafts only you see. Edit and Delete sit on each card; Delete shows Undo."]),
        ("Request changes", [
            "Request changes sends every draft note in one request through the daemon. A Spec doc becomes Changes requested and its pip turns red; a custom file keeps its notes on the attachment.",
            "Agents watching the item are notified on their watch, with the CLI command that reads the notes: " + CMD + ".",
            "That command's output lists each note with the line numbers that were highlighted, for example: design.md:3, design.md:7-9 and design.md:17, each followed by the excerpt and the note.",
            "The assignee revises the file and resubmits; the doc returns to Pending review with a new hash. Sent notes stay on the old version in History."]),
        ("Read-only", [
            "Sent notes cannot be edited. On a Done or Abandoned item the view is read-only: highlights and notes show, nothing can be added or sent."]),
        ("Mobile", [
            "The document is full width. A long press selects; the Selection bar docks at the bottom with Add note. The note in focus docks above the Request changes bar."]),
        ("CLI", [
            "pernix item notes <id> <file> prints the notes; --json adds the line range, excerpt, author and time of each. Agents can also leave notes: pernix item note <id> <file> --lines 7-9 --body-file note.md."]),
    ])


def build_page():
    pg = page(PAGE)
    notes_annotate()
    for i, (label, kind, n, mode, send_state) in enumerate(STATES):
        view(pg, i, label, kind, n, mode, send_state)
