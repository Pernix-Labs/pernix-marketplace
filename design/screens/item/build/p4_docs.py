"""Screen 4: Spec docs. Requirements, Design and Tasks on the Docs tab, with approvals."""
from shell import *  # noqa: F403

PAGE = "04 Spec docs"

REQ = [("h1", "Requirements: watch command"),
       ("h2", "Goal"),
       ("p", "An agent learns about every change to the items it watches without polling and without "
             "orca terminal send."),
       ("h2", "Must"),
       ("ul", ["R1. pernix watch prints one line per change to a watched item made by someone else.",
               "R2. Creating or changing an item subscribes the terminal agent that did it.",
               "R3. A re-arm or a daemon restart replays exactly what the watcher missed.",
               "R4. The foreman can watch by project or repo, so new items reach it."]),
       ("h2", "Out of scope"),
       ("ul", ["Delivery through orca terminal send.", "A web UI for subscriptions."])]
DESIGN = [("h1", "Design: watch command"),
          ("p", "Each watcher keeps a durable cursor in ~/.pernix/state.db. Events coalesce per item and "
                "heartbeats never wake anyone."),
          ("h2", "Cursor and replay"),
          ("code", ["$ pernix watch --item it_c41d9e2b07",
                    "it_c41d9e2b07 thread t_02 reply by you",
                    "it_c41d9e2b07 doc design approved by foreman"]),
          ("quote", "“Decide behaviour, do not expose internal switch state as UI text.” Standing ruling."),
          ("table", [["Identity", "Survives"], ["pane key", "Orca restart"], ["pty id", "Terminal re-attach"],
                     ["handle", "Nothing; re-resolved on every event"]])]
TASKS = [("h1", "Tasks: watch command"),
         ("p", "Live progress from the item branch. The assignee ticks a box when the task's commit is pushed."),
         ("tasks", [(True, "1. Subscription store and cursor"), (True, "2. Auto-watch on create and update"),
                    (True, "3. Self-exclusion by handle"), (True, "4. Query watches for the foreman"),
                    (True, "5. Cursor replay after restart"), (False, "6. Orca mail lines over the socket"),
                    (False, "7. --agy forwarding"), (False, "8. SessionStart arm-watch reminder"),
                    (False, "9. Docs and CLI help")])]

HEADER_TEXT = {  # Doc header's built-in text, per state
    "Pending review": ("Design", "Submitted by claude · 3h ago · waits for you"),
    "Approved": ("Design", "Approved by you · 14 Nov 14:05 · in the UI · hash 4e1b9c0"),
    "Approved verbally": ("Design", "Approved by foreman for you · quote: “design looks good, go” · 14:10"),
    "Changed after approval": ("Design", "Edited after approval · back to Draft · approval kept in history"),
}


def doc_header(parent, state, doc, meta, letter, approve=None):
    h = I("Doc header", parent, {"State": state}, fillw=True)
    t, m = HEADER_TEXT[state]
    mp = {t: doc, m: meta, "@Doc pip": {"Letter": letter}}
    if approve:
        mp["Approve design"] = approve
    ov(h, mp)
    return h


def doc_header_m(parent, state, doc, meta, letter, approve=None):
    """Mobile doc header: the system's Doc header has no mobile size, so it is composed from its parts."""
    c = card(parent, gap=12, pad=14, name="Doc header · Mobile")
    r = row(c, 10, cross="min")
    pip(r, {"Pending review": "Pending review", "Changed after approval": "Draft"}.get(state, "Approved"), letter)
    t = col(r, 2)
    T(t, doc, "heading-14", "ink")
    T(t, meta, "caption-12", "caution-600" if state == "Changed after approval" else "ink-2", fill=True)
    if state == "Pending review":
        btn(c, approve or f"Approve {doc.lower()}", "Primary", "Touch", fillw=True)
        btn(c, "Request changes", "Secondary", "Touch", fillw=True)
    return c


def doc_tabs(parent, pips, active):
    bar = F(parent, "Doc switcher", d="h", gap=16, sh="fill", cross="center")
    for (st, letter), nm in zip(zip(pips, "RDT"), ("Requirements", "Design", "Tasks")):
        r = row(bar, 10, nm, fill=False)
        pip(r, st, letter)
        I("Tab", r, {"Label": nm, "Show count": False, "State": "Active" if nm == active else "Default"})
    return bar


def docs_body(main, st, mobile):
    doc_tabs(main, st["pips"], st["doc"])
    if st.get("empty"):
        e = I("Empty state", main, {"Size": "Mobile" if mobile else "Page", "Title": "Tasks comes after Design",
                                    "Body": "claude writes Tasks once Design is approved. Approval goes Requirements, then Design, then Tasks."},
              fillw=True)
        slot(e, "Action", "Button", {"Variant": "Secondary", "Size": "Touch" if mobile else "Sm", "Label": "Open Design"})
        return
    (doc_header_m if mobile else doc_header)(main, st["hstate"], st["doc"], st["meta"], st["doc"][0], st.get("approve"))
    md(main, st["md"], pad=16 if mobile else 28)


def notes_docs():
    return notes("04 Spec docs", [
        ("What the tab shows", [
            "Requirements, Design and Tasks of a Spec item, rendered as markdown by the daemon. Each has a pip: missing, draft, pending review, approved, changes requested.",
            "The doc header holds the doc's state, the approval record (who, how, when, doc hash) and the actions you may take.",
            "Tasks shows live progress from the item branch while the item is In Progress."]),
        ("Approval rules", [
            "Approval is sequential: Design after Requirements, Tasks after Design. Specifying → In Progress needs all three approved.",
            "A doc in the Auto Approve set is approved by the foreman after it reads it. Any other doc waits for you.",
            "You approve in the UI or verbally through the foreman, who records your quote. Both go through the daemon with the doc hash.",
            "Request changes asks for a reason, sets the doc to changes requested and posts the reason as a thread on the item.",
            "An edit to an approved doc resets it to draft and shows Edited after approval. The old approval stays in History."]),
        ("Auto Approve and Auto Merge", [
            "Only you edit the Auto Approve set and Auto Merge. The foreman cannot grant itself a gate; agents see them read-only.",
            "Auto Approve: any subset of Requirements, Design, Tasks. New Spec items start with all three (default decided at implementation).",
            "Auto Merge on: the foreman merges once CI is green. Off: the merge waits for you as Waiting on you.",
            "Both lock when the item is Done or Abandoned."]),
        ("Mobile", [
            "Doc switcher and header stack above the doc. Request changes and the Auto Approve picker open as bottom sheets."]),
    ])


def build_page():
    pg = page(PAGE)
    notes_docs()
    W = WATCH
    base = dict(status="Specifying", pips=["Approved", "Pending review", "Missing"], flags=[("Waiting on you", "3h")],
                actions=[("Secondary", "Move to…")])
    states = [
        ("Design waits for you", item(W, **base), dict(pips=base["pips"], doc="Design", hstate="Pending review",
                                                         meta="Submitted by claude · 3h ago · waits for you", md=DESIGN), True),
        ("Requirements approved in the UI", item(W, **base), dict(pips=base["pips"], doc="Requirements", hstate="Approved",
                                                                  meta="Approved by you · 15 Nov 16:20 · in the UI · hash 8c03d1e", md=REQ), False),
        ("Design approved verbally", item(W, **dict(base, pips=["Approved", "Approved", "Pending review"], flags=[("Waiting on foreman", "4m")])),
         dict(pips=["Approved", "Approved", "Pending review"], doc="Design", hstate="Approved verbally",
              meta="Approved by foreman for you · quote: “design looks good, go” · 16 Nov 10:42", md=DESIGN), False),
        ("Requirements edited after approval", item(W, **dict(base, pips=["Draft", "Pending review", "Missing"], flags=[])),
         dict(pips=["Draft", "Pending review", "Missing"], doc="Requirements", hstate="Changed after approval",
              meta="Edited by claude after approval · back to Draft · approval kept in history", md=REQ), False),
        ("Tasks waits for Design", item(W, **base), dict(pips=base["pips"], doc="Tasks", empty=True), False),
        ("Tasks live progress", item(W, status="In Progress", pips=["Approved"] * 3, actions=[("Secondary", "Move to…")]),
         dict(pips=["Approved"] * 3, doc="Tasks", hstate="Approved", meta="Approved by foreman · auto approve · 16 Nov 11:03 · 5 of 9 done",
              md=TASKS), False),
    ]
    for i, (label, it, st, main_state) in enumerate(states):
        f, m, _ = desktop(pg, f"04 Spec docs · Desktop · {label} · Light", i, it, tab="Docs", dark=main_state)
        docs_body(m, st, False)
        f, m = mobile(pg, f"04 Spec docs · Mobile · {label} · Light", i, it, tab="Docs", dark=main_state)
        docs_body(m, st, True)
        tabbar(f)

    i = len(states)
    it = item(W, **base)
    st = states[0][2]
    f, m, _ = desktop(pg, "04 Spec docs · Desktop · Request changes · Light", i, it, tab="Docs", fixed=900)
    docs_body(m, st, False)
    dialog(f, "Request changes to Design?", "claude gets your reason in a new thread and revises the doc. "
           "Design goes back to changes requested.",
           [("Textarea", {"State": "Filled", "Label": "What should change", "Helper": "Posted as a thread on it_c41d9e2b07.",
                          "Value": "Keep the cursor per handle, not per terminal. Terminals churn after an Orca restart."})],
           [("Secondary", "Cancel"), ("Primary", "Request changes")])
    f, m = mobile(pg, "04 Spec docs · Mobile · Request changes · Light", i, it, tab="Docs", fixed=852)
    docs_body(m, st, True)
    sheet(f, "Request changes to Design?",
          [("Textarea", {"State": "Filled", "Size": "Touch", "Label": "What should change",
                         "Helper": "Posted as a thread on it_c41d9e2b07.",
                         "Value": "Keep the cursor per handle, not per terminal."})],
          "Request changes")

    i += 1
    f, m, sd = desktop(pg, "04 Spec docs · Desktop · Editing Auto Approve · Light", i, item(it, auto_open=True), tab="Docs")
    docs_body(m, st, False)
    f, m = mobile(pg, "04 Spec docs · Mobile · Editing Auto Approve · Light", i, it, tab="Docs", fixed=852)
    docs_body(m, st, True)
    sheet(f, "Auto Approve", [("Menu item", {"Kind": "Multi", "State": "Selected", "Size": "Touch", "Label": "Requirements", "Meta": ""}),
                              ("Menu item", {"Kind": "Multi", "State": "Selected", "Size": "Touch", "Label": "Design", "Meta": ""}),
                              ("Menu item", {"Kind": "Multi", "State": "Default", "Size": "Touch", "Label": "Tasks", "Meta": ""})],
          "Save", "Cancel")
