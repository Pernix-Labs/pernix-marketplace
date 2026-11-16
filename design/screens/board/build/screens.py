"""The five screens. Each page: Notes at x 0, then one row per state (Desktop at x 600, Mobile beside it), then the
Dark rows."""
from lib import F, T, setp, frame, dark, inst, slotins, tweak, ASG, cmd, glyph, part
import app
from app import DW, DH, MW, MH
import notes as N

XD, XM = 600, 600 + DW + 80


class Rows:
    def __init__(self, step=DH + 120):
        self.y, self.step = 0, step

    def next(self, step=None):
        y = self.y
        self.y += step or self.step
        return y


def board():
    N.board()
    rows = Rows()
    states = [("Normal", "Normal"), ("Empty", "Empty"), ("Loading", "Loading"), ("Many items", "Many"),
              ("Filtered", "Filtered"), ("Daemon unavailable", "Offline"),
              ("Daemon unavailable, no data", "No data"), ("Drag rejected", "Drag")]
    for label, st in states:
        y = rows.next()
        fd = frame(f"01 Board · Desktop · {label}", XD, y, DW, DH)
        app.desktop_board(fd, st, top="Offline" if st in ("Offline", "No data") else "Connected")
        if st == "Drag":
            fm = app.mobile_overlay(f"01 Board · Mobile · {label}", XM, y, lambda bg: app.mobile_board(bg, "Planned"))
            app.sheet(fm, "Move to…", move_body)
        else:
            fm = frame(f"01 Board · Mobile · {label}", XM, y, MW, MH)
            app.mobile_board(fm, st)
        if st == "Normal":
            light = (fd, fm)
    y = rows.next()
    dark(light[0], "01 Board · Desktop · Normal · Dark", XD, y)
    dark(light[1], "01 Board · Mobile · Normal · Dark", XM, y)


def move_body(b):
    from lib import dot, glyph
    T(b, "it_c7a2e9104b · Planned", "mono-12", "ink-2")
    for st, ok, why in (("Draft", True, "Reopens scope"),
                        ("Specifying", False, "Only Spec items write docs"),
                        ("In Progress", False, "Needs an assignee. Assign it first, or ask the foreman to start it."),
                        ("Abandoned", True, "Asks for a reason")):
        k = st.lower().replace(" ", "-")
        r = F(b, st, d="h", gap=10, pad=[8, 8, 8, 8], sh="fill", r=6, cross="center",
              fill="surface" if ok else "surface-inset")
        setp(r, minHeight=52)
        dot(r, f"status/{k}-ink" if ok else "ink-disabled", 8)
        tx = F(r, "Text", d="v", gap=1, sh="fill")
        T(tx, st, "touch-15-strong", "ink" if ok else "ink-disabled")
        T(tx, why, "caption-12", "ink-2" if ok else "negative-600" if st == "In Progress" else "ink-disabled",
          fill=True)
        glyph(r, "chevron-right" if ok else "lock", "ink-2" if ok else "ink-disabled")
    setp(b, gap=4)




# ================================================================ 02 Filter bar
PROJECTS = [("pernix-marketplace", "24", "Selected"), ("claude-marketplace", "11", "Selected"),
            ("forvox-services", "3", "Default")]
REPOS = [("Pernix-Labs/pernix-marketplace", "24", "Selected"), ("avataraps/claude-marketplace", "11", "Default")]
FLAGS = [("Blocked", "4", "Default"), ("Waiting on you", "7", "Selected"), ("Waiting on foreman", "2", "Default"),
         ("Needs attention", "1", "Default"), ("Paused", "1", "Default"), ("Tampered", "0", "Disabled")]
FB_Y = 52 + 52 + 4  # top bar + filter bar + gap


def filter_bar():
    N.filter_bar()
    rows = Rows()
    proj = {"Project": "pernix-marketplace +1"}

    def d_menu(label, filt, open_, count, items, x, search, note=None):
        def build(fd):
            app.desktop_board(fd, "Normal", filter=dict(chips=filt, count=count, clear=bool(filt), open_=open_))
            app.menu(fd, items, x, FB_Y, search=search, note=note)
        return build

    desk = [
        ("Default", lambda fd: app.desktop_board(fd, "Normal")),
        ("Project menu", d_menu("Project", proj, "Project", "35 of 38 items", PROJECTS, 272, "Filter projects")),
        ("Repo menu", d_menu("Repo", proj, "Repo", "35 of 38 items", REPOS, 508, "Filter repos",
                             "Repos of the chosen projects.")),
        ("Flag menu", d_menu("Flag", dict(proj, Flag="Waiting on you"), "Flag", "7 of 38 items", FLAGS, 704, None)),
        ("Applied", lambda fd: app.desktop_board(fd, "Filtered")),
        ("No match", d_nomatch),
    ]
    mob = {
        "Default": lambda fm: app.mobile_board(fm, "Normal"),
        "Applied": lambda fm: app.mobile_board(fm, "Filtered"),
        "No match": m_nomatch,
    }
    msheets = {
        "Filter sheet": ("Filters", filter_sheet_body, [("Primary", "Show 6 items", "Default"),
                                                        ("Secondary", "Reset filters", "Default")]),
        "Project menu": ("Project", lambda b: sheet_items(b, PROJECTS), [("Primary", "Done", "Default"),
                                                                         ("Secondary", "Clear", "Default")]),
        "Repo menu": ("Repo", lambda b: sheet_items(b, REPOS, "Repos of pernix-marketplace and claude-marketplace."),
                      [("Primary", "Done", "Default"), ("Secondary", "Clear", "Default")]),
        "Flag menu": ("Flag", lambda b: sheet_items(b, FLAGS), [("Primary", "Done", "Default"),
                                                                ("Secondary", "Clear", "Default")]),
    }
    order = ["Default", "Filter sheet", "Project menu", "Repo menu", "Flag menu", "Applied", "No match"]
    dmap = dict(desk)
    for label in order:
        y = rows.next()
        if label in dmap:
            fd = frame(f"02 Filter bar · Desktop · {label}", XD, y, DW, DH)
            dmap[label](fd)
            if label == "Applied":
                light_d = fd
        if label in mob:
            fm = frame(f"02 Filter bar · Mobile · {label}", XM, y, MW, MH)
            mob[label](fm)
            if label == "Applied":
                light_m = fm
        else:
            title, body, buttons = msheets[label]
            fm = app.mobile_overlay(f"02 Filter bar · Mobile · {label}", XM, y, lambda bg: app.mobile_board(bg))
            app.sheet(fm, title, body, buttons)
    y = rows.next()
    dark(light_d, "02 Filter bar · Desktop · Applied · Dark", XD, y)
    dark(light_m, "02 Filter bar · Mobile · Applied · Dark", XM, y)


def d_nomatch(fd):
    app.topbar(fd)
    app.filterbar(fd, "cursor replay", {"Project": "forvox-services", "Type": "One-Off"}, True, "0 of 38 items", True)
    area = F(fd, "Board", d="v", pad=48, sh="fill", sv="fill", main="center", cross="center")
    e = inst("Empty state", area, {"Size": "Page", "Title": "No items match", "Body": "4 filters hide all 38 items."})
    slotins(e, "Action", "Button", {"Variant": "Secondary", "Label": "Clear filters"}, replace=True)


def m_nomatch(fm):
    app.mobile_top(fm)
    app.filter_row(fm, [("Project", "forvox-services"), ("Type", "One-Off"), ("Mine", None)], "cursor replay")
    area = F(fm, "Content", d="v", pad=16, sh="fill", sv="fill", main="center", cross="center")
    e = inst("Empty state", area, {"Size": "Mobile", "Title": "No items match", "Body": "4 filters hide all 38 items."},
             fillw=True)
    slotins(e, "Action", "Button", {"Variant": "Secondary", "Size": "Touch", "Label": "Clear filters"}, replace=True)
    app.tabbar(fm)


def sheet_items(b, items, note=None):
    if note:
        T(b, note, "caption-12", "ink-2", fill=True)
    lst = F(b, "Items", d="v", gap=2, sh="fill")
    for lab, meta, st in items:
        inst("Menu item", lst, {"Kind": "Multi", "State": st, "Size": "Touch", "Label": lab, "Meta": meta}, fillw=True)


def filter_sheet_body(b):
    tweak("Multi-select", b, {"State": "Filled", "Size": "Touch", "Label": "Project", "Helper": "Orca projects."},
          texts=[("+2", "+1")], fillw=True)
    inst("Multi-select", b, {"State": "Default", "Size": "Touch", "Label": "Repo", "Value": "All repos",
                             "Helper": "Repos of the chosen projects."}, fillw=True)
    row = F(b, "Mine", d="h", gap=12, sh="fill", cross="center")
    tx = F(row, "Text", d="v", gap=2, sh="fill")
    T(tx, "Mine", "touch-15-strong", "ink")
    T(tx, "Assigned to you or waiting on you.", "caption-12", "ink-2", fill=True)
    inst("Toggle", row, {"Value": "On", "Size": "Touch"})
    for title, chips in (("Type", (("Spec", False), ("One-Off", False))),
                         ("Flag", (("Blocked", False), ("Waiting on you", True), ("Waiting on foreman", False),
                                   ("Needs attention", False), ("Paused", False), ("Tampered", False)))):
        g = F(b, title, d="v", gap=8, sh="fill")
        T(g, title, "label-13-strong", "ink")
        w = F(g, "Chips", d="h", gap=8, cgap=8, wrap=True, sh="fill")
        for lab, on in chips:
            inst("Filter chip", w, {"Kind": "Toggle", "State": "Applied" if on else "Default", "Label": lab})


# ================================================================ 07 Create and edit item
FORMS = {
    "Create One-Off": dict(
        head="New item", crumb="New item", primary="Create item", type="One-Off",
        title=("Focus", "Windows pass: orca repo add and restart"),
        desc=("Filled", "Run orca repo add for pernix-marketplace on the Windows box, restart Orca, and confirm the "
                        "board lists the repo."),
        project=("Filled", "pernix-marketplace", "Prefilled from the board filter."),
        repo=("Filled", "Pernix-Labs/pernix-marketplace", "The item lives in this repo's board."),
        agent=("Filled", "claude", "From the Pernix agent matrix."), model=("Filled", "opus-5.5", "Models of claude."),
        effort=("Filled", "medium", "Passed to the worker."),
        assignee=("Filled", "You", "Only you can run this on the Windows box."),
        deps=[], skips={"Code Review": "Off", "QA": "Off", "PR": "Off"}),
    "Create Spec": dict(
        head="New item", crumb="New item", primary="Create item", type="Spec",
        title=("Filled", "Watch command with cursor replay"),
        desc=("Filled", "pernix watch prints one line per change made by someone else. A durable cursor per watcher "
                        "replays what it missed after a re-arm or a daemon restart."),
        project=("Filled", "pernix-marketplace", "Prefilled from the board filter."),
        repo=("Filled", "Pernix-Labs/pernix-marketplace", "The item lives in this repo's board."),
        agent=("Filled", "claude", "From the Pernix agent matrix."), model=("Filled", "opus-5.5", "Models of claude."),
        effort=("Filled", "medium", "Passed to the worker."),
        assignee=("Default", "Unassigned", "Set when the foreman starts it."),
        deps=[("it_e2d94a0c6b", "Model rules and transitions", "until implement", "Filled",
               "In Progress waits until it is implemented.")],
        skips={"Code Review": "Off", "QA": "Off", "PR": "Off"},
        approve=("Filled", "Requirements, Design and Tasks: the foreman approves after reading."),
        merge=("Off", "Default", "The foreman asks you before it merges this item's PR.")),
    "Validation errors": dict(
        head="New item", crumb="New item", primary="Create item", type="Spec",
        banner=("Error", "3 fields need a fix", "Nothing was created."),
        title=("Error", "Title", "A title is required."),
        desc=("Filled", "Embed the built web app in pernixd with ETag, compression and a strict CSP."),
        project=("Filled", "pernix-marketplace", "Prefilled from the board filter."),
        repo=("Filled", "Pernix-Labs/pernix-marketplace", "The item lives in this repo's board."),
        agent=("Filled", "opencode", "From the Pernix agent matrix."),
        model=("Error", "opus-5.5", "opencode has no model opus-5.5."),
        effort=("Filled", "high", "Passed to the worker."),
        assignee=("Default", "Unassigned", "Set when the foreman starts it."),
        deps=[("it_3f9a01c2d4", "Watch command with cursor replay", "until merge", "Error",
               "it_3f9a01c2d4 already waits on this item. That would be a cycle.")],
        skips={"Code Review": "Off", "QA": "Off", "PR": "Off"},
        approve=("Filled", "Requirements, Design and Tasks: the foreman approves after reading."),
        merge=("Off", "Default", "The foreman asks you before it merges this item's PR.")),
    "Edit · Planned": dict(
        head="Edit it_92fd3a6b18", crumb="it_92fd3a6b18", primary="Save changes", type="Spec", status="Planned",
        title=("Filled", "Store: orphan branch worktree bootstrap"),
        desc=("Filled", "Create the pernix orphan branch, check it out as a linked worktree at .pernix/ and hide it "
                        "from main through .git/info/exclude."),
        project=("Read-only", "pernix-marketplace", "Fixed after create."),
        repo=("Read-only", "Pernix-Labs/pernix-marketplace", "Fixed after create."),
        agent=("Filled", "claude", "From the Pernix agent matrix."), model=("Filled", "opus-5.5", "Models of claude."),
        effort=("Filled", "high", "Passed to the worker."),
        assignee=("Default", "Unassigned", "Set when the foreman starts it."),
        deps=[("it_e2d94a0c6b", "Model rules and transitions", "until implement", "Filled",
               "Blocked: In Progress waits until it is implemented.")],
        skips={"Code Review": "Off", "QA": "Off", "PR": "Off"},
        approve=("Filled", "Requirements, Design and Tasks: the foreman approves after reading."),
        merge=("On", "Default", "The foreman merges once CI is green and QA passed.")),
    "Edit · In Progress": dict(
        head="Edit it_e2d94a0c6b", crumb="it_e2d94a0c6b", primary="Save changes", type="Spec", status="In Progress",
        type_locked=True,
        banner=("Info", "Assigned to claude", "Agent, model, effort and type are locked while it is "
                "assigned. Move it back to Planned to change them."),
        title=("Filled", "Model rules and transitions"),
        desc=("Filled", "Types, ids, statuses, transitions, flags, doc gates, Done immutability and dependency "
                        "cycles, with table and property tests."),
        project=("Read-only", "pernix-marketplace", "Fixed after create."),
        repo=("Read-only", "Pernix-Labs/pernix-marketplace", "Fixed after create."),
        agent=("Read-only", "claude", "Locked while assigned."), model=("Read-only", "opus-5.5", "Locked while assigned."),
        effort=("Read-only", "high", "Locked while assigned."),
        assignee=("Read-only", "claude · term_8ca9cf", "Set by the foreman's start."),
        deps=[], skips={"Code Review": "Off", "QA": "Off", "PR": "Off"},
        approve=("Disabled", "All three docs are approved, so the set is locked."),
        merge=("Off", "Default", "The foreman asks you before it merges this item's PR.")),
}


def form(parent, f, touch):
    sz = "Touch" if touch else "Md"
    if f.get("banner"):
        tone, title, body = f["banner"]
        b = inst("Banner", parent, {"Tone": tone, "Title": title, "Body": body}, fillw=True)
        if tone == "Info":
            slotins(b, "Action", "Button", {"Variant": "Secondary", "Size": "Sm", "Label": "Move to Planned"},
                    replace=True)
        else:
            slotins(b, "Action", ASG["empty"], replace=True)
    if touch:
        main = side = parent
    else:
        cols = F(parent, "Columns", d="h", gap=24, sh="fill", cross="min")
        main = F(cols, "Main", d="v", gap=20, pad=24, sh="fill", fill="surface", stroke="border", r=8)
        side = F(cols, "Details", d="v", gap=24, pad=24, w=560, fill="surface", stroke="border", r=8)

    g = F(main, "Type", d="v", gap=8, sh="fill")
    T(g, "Type", "label-13-strong", "ink")
    rr = F(g, "Options", d="h", gap=20)
    for t in ("One-Off", "Spec"):
        inst("Radio", rr, {"Value": "On" if f["type"] == t else "Off",
                           "State": "Disabled" if f.get("type_locked") else "Default", "Label": t})
    T(g, "Locked once the item is assigned." if f.get("type_locked") else
      "Spec items get Requirements, Design and Tasks to approve.", "caption-12", "ink-2", fill=True)
    st, val = f["title"][:2]
    inst("Input", main, {"State": st, "Size": sz, "Label": "Title", "Value": val if st != "Error" else "",
                         "Helper": f["title"][2] if st == "Error" else "Up to 120 characters."}, fillw=True)
    st, val = f["desc"]
    inst("Textarea", main, {"State": st, "Size": sz, "Label": "Description", "Value": val,
                            "Helper": "Markdown. Preview before saving."}, fillw=True)

    def group(title):
        g = F(side, title, d="v", gap=12, sh="fill")
        T(g, title, "heading-14", "ink")
        return g

    def pair(g, a, b):
        row = F(g, "Row", d="h" if not touch else "v", gap=12, sh="fill", cross="min")
        for label, (st, val, helper) in (a, b):
            inst("Select", row, {"State": st, "Size": sz, "Label": label, "Value": val, "Helper": helper}, fillw=True)

    pair(group("Where"), ("Project", f["project"]), ("Repo", f["repo"]))
    g = group("Who works on it")
    pair(g, ("Agent", f["agent"]), ("Model", f["model"]))
    pair(g, ("Effort", f["effort"]), ("Assignee", f["assignee"]))

    g = group("Dependencies")
    for did, dtitle, gate, st, helper in f["deps"]:
        d = F(g, "Dependency", d="v", gap=8, pad=12, sh="fill", stroke="border", r=8)
        top = F(d, "Item", d="h", gap=8, sh="fill", cross="center")
        inst("Item cite", top, {"Id": did})
        T(top, dtitle, "label-13", "ink", fill=True, maxl=1)
        inst("Icon button", top, {"Size": "Touch" if touch else "Sm"})
        inst("Select", d, {"State": st, "Size": sz, "Label": "Gate point", "Value": gate, "Helper": helper},
             fillw=True)
    if not f["deps"]:
        T(g, "None. This item can start without waiting on another.", "caption-12", "ink-2", fill=True)
    inst("Button", g, {"Variant": "Secondary", "Size": "Touch" if touch else "Sm", "Label": "Add dependency"},
         fillw=touch)

    g = group("Stages")
    sk = F(g, "Skips", d="h" if not touch else "v", gap=20)
    for label, v in f["skips"].items():
        inst("Checkbox", sk, {"Value": v, "Label": f"Skip {label}"})
    T(g, "Report-only items skip all three and go from In Progress to Done.", "caption-12", "ink-2", fill=True)

    if f["type"] == "Spec":
        g = group("Approvals")
        row = F(g, "Row", d="h" if not touch else "v", gap=16, sh="fill", cross="min")
        st, helper = f["approve"]
        tweak("Multi-select", row, {"State": st, "Size": sz, "Label": "Auto Approve", "Helper": helper},
              texts=[("pernix-marketplace", "Requirements"), ("All projects", "Requirements, Design, Tasks")],
              fillw=True)
        v, st, desc = f["merge"]
        inst("Toggle row", row, {"Value": v, "State": st, "Label": "Auto Merge", "Description": desc}, fillw=True)
        T(g, "Only you change these.", "caption-12", "ink-2", fill=True)


def create_edit():
    N.create_edit()
    rows = Rows(2500)
    for label, f in FORMS.items():
        y = rows.next()
        fd = frame(f"07 Create and edit item · Desktop · {label}", XD, y, DW)
        app.topbar(fd, primary=False)
        pg = F(fd, "Page", d="v", gap=20, pad=[24, 32, 40, 32], sh="fill")
        tweak("Breadcrumb", pg, texts=[("it_3f9a01c2d4", f["crumb"])])
        hd = F(pg, "Header", d="h", gap=12, sh="fill", cross="center")
        T(hd, f["head"], "title-20", "ink")
        if f.get("status"):
            inst("Status chip", hd, {"Status": f["status"]})
        F(hd, "Spacer", d="h", sh="fill", h=1)
        inst("Button", hd, {"Variant": "Secondary", "Label": "Cancel"})
        inst("Button", hd, {"Variant": "Primary", "Label": f["primary"]})
        form(pg, f, False)

        fm = frame(f"07 Create and edit item · Mobile · {label}", XM, y, MW)
        app.mobile_top(fm, kind="Detail", title=f["crumb"])
        pg = F(fm, "Page", d="v", gap=20, pad=[16, 16, 24, 16], sh="fill")
        hd = F(pg, "Header", d="h", gap=8, sh="fill", cross="center")
        T(hd, f["head"], "title-20", "ink")
        if f.get("status"):
            inst("Status chip", hd, {"Status": f["status"]})
        form(pg, f, True)
        ft = F(fm, "Footer", d="v", gap=8, pad=[12, 16, 34, 16], sh="fill", fill="surface", stroke="border",
               sides=[1, 0, 0, 0])
        inst("Button", ft, {"Variant": "Primary", "Size": "Touch", "Label": f["primary"]}, fillw=True)
        inst("Button", ft, {"Variant": "Secondary", "Size": "Touch", "Label": "Cancel"}, fillw=True)
        if label == "Create Spec":
            light = (fd, fm)
    y = rows.next()
    dark(light[0], "07 Create and edit item · Desktop · Create Spec · Dark", XD, y)
    dark(light[1], "07 Create and edit item · Mobile · Create Spec · Dark", XM, y)


# ================================================================ 09 Transition dialogs
def abandon_body(touch, missing=False):
    sz = "Touch" if touch else "Md"

    def fn(b):
        if missing:
            inst("Textarea", b, {"State": "Default", "Size": sz, "Label": "Reason", "Value": "Why drop it?",
                                 "Helper": "Required. Kept in history."}, fillw=True)
        else:
            inst("Textarea", b, {"State": "Filled", "Size": sz, "Label": "Reason",
                                 "Value": "Superseded by it_c41d9e2b07, which covers the cursor work.",
                                 "Helper": "Required. Kept in history."}, fillw=True)
        inst("Select", b, {"State": "Default" if missing else "Filled", "Size": sz, "Label": "Superseded by (optional)",
                           "Value": "Choose an item" if missing else "it_c41d9e2b07 · Auto-watch on create",
                           "Helper": "Links the two items."}, fillw=True)
    return fn


def override_body(touch):
    def fn(b):
        bn = inst("Banner", b, {"Tone": "Warning", "Title": "Round cap reached",
                                "Body": "Code Review rejected it 3 times. It now waits on the foreman."}, fillw=True)
        slotins(bn, "Action", ASG["empty"], replace=True)
        inst("Textarea", b, {"State": "Filled", "Size": "Touch" if touch else "Md", "Label": "Reason",
                             "Value": "Findings left are style only. Round 3 approved the logic.",
                             "Helper": "Required. Shown in history with your name."}, fillw=True)
    return fn


def failed_body(touch):
    def fn(b):
        T(b, "Moving it_3f9a01c2d4 to In Progress needs:", "label-13-strong", "ink", fill=True)
        app.precondition(b, True, "An assignee: claude · opus-5.5", touch)
        app.precondition(b, False, "Requirements approved. It is pending your review.", touch)
        app.precondition(b, False, "Design and Tasks approved", touch)
        app.precondition(b, False, "it_e2d94a0c6b implemented (dependency, until implement)", touch)
    return fn


def back_body(touch):
    def fn(b):
        inst("Assignee", b, {"Kind": "Agent", "Density": "Full"})
        T(b, "claude's assignment ends with reason dropped. The branch and its pushed commits stay.",
          "body-14" if touch else "label-13", "ink-2", fill=True)
    return fn


DIALOGS = [
    ("Abandon", "Md", "Abandon it_92fd3a6b18?", "It becomes read-only. Threads freeze and the assignment ends.",
     abandon_body, [("Secondary", "Cancel", "Default"), ("Danger", "Abandon item", "Default")]),
    ("Abandon, reason missing", "Md", "Abandon it_92fd3a6b18?",
     "It becomes read-only. Threads freeze and the assignment ends.", lambda t: abandon_body(t, True),
     [("Secondary", "Cancel", "Default"), ("Danger", "Abandon item", "Disabled")]),
    ("Override", "Md", "Override the round cap", "Lets it_6f12b9d470 enter Code Review round 4.", override_body,
     [("Secondary", "Cancel", "Default"), ("Danger", "Override", "Default")]),
    ("Failed precondition", "Sm", "Can't move to In Progress", "The daemon rejected the move. Nothing changed.",
     failed_body, [("Primary", "Got it", "Default")]),
    ("Move back", "Sm", "Move it_e2d94a0c6b back to Planned?", "This drops the current assignment.", back_body,
     [("Secondary", "Cancel", "Default"), ("Primary", "Move to Planned", "Default")]),
]


def transitions():
    N.transitions()
    rows = Rows()
    for label, size, title, desc, body, buttons in DIALOGS:
        y = rows.next()
        fd = app.desktop_overlay(f"09 Transition dialogs · Desktop · {label}", XD, y, lambda bg: app.desktop_board(bg))
        app.dialog(fd, size, title, desc, body(False), buttons)
        fm = app.mobile_overlay(f"09 Transition dialogs · Mobile · {label}", XM, y, lambda bg: app.mobile_board(bg))
        # mobile: primary first, stacked
        app.sheet(fm, title, body(True), list(reversed(buttons)), sub=desc)
        if label == "Abandon":
            light = (fd, fm)
    y = rows.next()
    dark(light[0], "09 Transition dialogs · Desktop · Abandon · Dark", XD, y)
    dark(light[1], "09 Transition dialogs · Mobile · Abandon · Dark", XM, y)


# ================================================================ 10 Needs you
def row(id_, title, status, asg, age, upd):
    return dict(id=id_, title=title, status=status, asg=asg, age=age, upd=upd)


MERGES = [row("it_1c8f5b7e20", "Fix CI cache key on Windows", "PR", "cx", "2d", "2d ago"),
          row("it_4ac61e9b25", "Embed the web app with ETag and CSP", "PR", "co", "1d", "1d ago"),
          row("it_8b21e0f7a3", "Copy install.sh with the per-marketplace ledger", "PR", "cs", "5h", "5h ago")]
GROUPS = [
    ("Merge permission", "CI is green and QA passed. The foreman merges once you approve.", MERGES),
    ("Doc approval", "A Spec doc outside Auto Approve waits for your review.", [
        row("it_f08e3b1d67", "Release bootstrap with a checksum manifest: Design", "Specifying", "oc", "1d", "1d ago"),
        row("it_3f9a01c2d4", "Watch command with cursor replay: Requirements", "Specifying", "co", "3h", "3h ago")]),
    ("Proposal waiting for your go", "The foreman proposed it. Planned once you say go.", [
        row("it_b7e41f02a8", "Research: ask the Orca team for an agent list --json", "Draft", "un", "6h", "6h ago")]),
    ("Your turn in a thread", "The last post asks you.", [
        row("it_29f7c4b0ea", "Migrate plan.md and registry.md onto the board", "Planned", "un", "40m", "40m ago")]),
]


def table_row(parent, r, touch, check=None):
    line = F(parent, "Row", d="h", sh="fill", cross="min" if touch else "center", fill="surface",
             stroke=None if touch else "hairline", sides=None if touch else [0, 0, 1, 0])
    if check is not None:
        cell = F(line, "Select", d="h", w=44, h=44, pad=[14, 0, 0, 0] if touch else 0,
                 main="center", cross="min" if touch else "center")
        inst("Checkbox", cell, {"Value": check, "Label": ""})
    if touch:
        lr = inst("List row", line, {"Id": r["id"], "Title": r["title"], "Updated": r["upd"]}, fillw=True)
        slotins(lr, "Meta", "Status chip", {"Status": r["status"]}, replace=True)
        slotins(lr, "Meta", "Flag chip", {"Flag": "Waiting on you", "Age": r["age"]})
        slotins(lr, "Meta", ASG[r["asg"]])
    else:
        tr = inst("Table row", line, {"Id": r["id"], "Title": r["title"], "Updated": r["upd"]}, fillw=True)
        slotins(tr, "Status", "Status chip", {"Status": r["status"]}, replace=True)
        slotins(tr, "Assignee", ASG[r["asg"]], replace=True)
        slotins(tr, "Flags", "Flag chip", {"Flag": "Waiting on you", "Age": r["age"]}, replace=True)


def needs_page(parent, touch, checks=("On", "On", "On"), merges=MERGES, empty=False):
    pg = F(parent, "Page", d="v", gap=24, pad=[16, 16, 24, 16] if touch else [24, 32, 40, 32], sh="fill")
    hd = F(pg, "Header", d="v", gap=4, sh="fill")
    hr = F(hd, "Title", d="h", gap=8, cross="center")
    T(hr, "Needs you", "title-20", "ink")
    groups = [] if empty else [(t, n, merges if t == "Merge permission" else rs) for t, n, rs in GROUPS]
    groups = [g for g in groups if g[2]]
    total = sum(len(g[2]) for g in groups)
    if total:
        inst("Count badge", hr, {"Tone": "Alert", "Count": str(total)})
    T(hd, "Everything waiting on you, oldest first.", "body-14", "ink-2", fill=True)
    if empty:
        area = F(pg, "Empty", d="v", pad=48, sh="fill", cross="center")
        e = inst("Empty state", area, {"Size": "Mobile" if touch else "Page", "Title": "Nothing needs you",
                                       "Body": "Approvals, thread turns and merges that wait on you land here."},
                 fillw=touch)
        slotins(e, "Action", "Button", {"Variant": "Ghost", "Size": "Touch" if touch else "Md",
                                        "Label": "Open the board"}, replace=True)
        return pg
    for title, note, rs in groups:
        sec = F(pg, title, d="v", gap=10, sh="fill")
        top = F(sec, "Head", d="h", gap=8, sh="fill", cross="center")
        T(top, title, "heading-14", "ink")
        inst("Count badge", top, {"Tone": "Neutral", "Count": str(len(rs))})
        merge = title == "Merge permission"
        n = sum(1 for c in checks[:len(rs)] if c == "On") if merge else 0
        if merge and not touch:
            F(top, "Spacer", d="h", sh="fill", h=1)
            inst("Button", top, {"Variant": "Primary", "State": "Default" if n else "Disabled",
                                 "Label": f"Approve {n} merge{'s' if n != 1 else ''}"})
        T(sec, note, "caption-12", "ink-2", fill=True)
        tbl = F(sec, "Table", d="v", sh="fill", fill="surface", stroke="border", r=8, clip=True)
        if not touch:
            hl = F(tbl, "Header", d="h", sh="fill", cross="center", fill="surface-inset")
            if merge:
                cell = F(hl, "Select", d="h", w=44, h=36, main="center", cross="center")
                allv = "On" if n == len(rs) else ("Off" if n == 0 else "Mixed")
                inst("Checkbox", cell, {"Value": allv, "Label": ""})
            inst("Table header", hl, fillw=True)
        for i, r in enumerate(rs):
            table_row(tbl, r, touch, checks[i] if merge else None)
        if merge and touch:
            inst("Button", sec, {"Variant": "Primary", "Size": "Touch", "State": "Default" if n else "Disabled",
                                 "Label": f"Approve {n} merge{'s' if n != 1 else ''}"}, fillw=True)
    return pg


def needs_you():
    N.needs_you()
    rows = Rows(1700)
    states = ["Normal", "Partial selection", "Confirm", "Approved", "Empty"]
    for label in states:
        y = rows.next()
        checks = ("On", "Off", "On") if label in ("Partial selection", "Confirm") else ("On", "On", "On")
        merges = MERGES[1:2] if label == "Approved" else MERGES
        if label == "Approved":
            checks = ("On",)
        needs = {"Approved": "5", "Empty": "0"}.get(label, app.NEEDS)
        empty = label == "Empty"

        def dbuild(fr, checks=checks, merges=merges, needs=needs, empty=empty):
            app.topbar(fr, active="Needs you", needs=needs, primary=empty)
            needs_page(fr, False, checks, merges, empty)

        def mbuild(fr, checks=checks, merges=merges, needs=needs, empty=empty, toast=False):
            app.mobile_top(fr)
            needs_page(fr, True, checks, merges, empty)
            if toast:
                tw = F(fr, "Toast", d="v", pad=[0, 16, 12, 16], sh="fill")
                inst("Toast", tw, {"Tone": "Success",
                                   "Message": "2 merges approved. The foreman merges when checks are green."},
                     fillw=True)
            app.tabbar(fr, "Needs you", needs)

        if label == "Confirm":
            fd = app.desktop_overlay(f"10 Needs you · Desktop · {label}", XD, y,
                                     lambda bg: dbuild(bg))
            app.dialog(fd, "Sm", "Approve 2 merges?", "The foreman merges each PR once its checks are green.",
                       confirm_body(False), [("Secondary", "Cancel", "Default"), ("Primary", "Approve 2 merges", "Default")])
            fm = app.mobile_overlay(f"10 Needs you · Mobile · {label}", XM, y, lambda bg: mbuild(bg))
            app.sheet(fm, "Approve 2 merges?", confirm_body(True),
                      [("Primary", "Approve 2 merges", "Default"), ("Secondary", "Cancel", "Default")],
                      sub="The foreman merges each PR once its checks are green.")
            continue
        fd = frame(f"10 Needs you · Desktop · {label}", XD, y, DW)
        setp(fd, minHeight=DH)
        dbuild(fd)
        if label == "Approved":
            t = inst("Toast", fd, {"Tone": "Success",
                                   "Message": "2 merges approved. The foreman merges when checks are green."})
            setp(t, absolute=True, x=DW - 24 - 420, y=DH - 24 - 64)
        fm = frame(f"10 Needs you · Mobile · {label}", XM, y, MW)
        setp(fm, minHeight=MH)
        mbuild(fm, toast=label == "Approved")
        if label == "Normal":
            light = (fd, fm)
    y = rows.next()
    dark(light[0], "10 Needs you · Desktop · Normal · Dark", XD, y)
    dark(light[1], "10 Needs you · Mobile · Normal · Dark", XM, y)


def confirm_body(touch):
    def fn(b):
        for r in (MERGES[0], MERGES[2]):
            line = F(b, "Item", d="h", gap=8, sh="fill", cross="center")
            inst("Item cite", line, {"Id": r["id"]})
            T(line, r["title"], "body-14" if touch else "label-13", "ink", fill=True)
        T(b, "Your permission is recorded in each item's history. Undo stays open for 5 s.",
          "body-14" if touch else "label-13", "ink-2", fill=True)
    return fn


SCREENS = [("01 Board", board), ("02 Filter bar", filter_bar), ("07 Create and edit item", create_edit),
           ("09 Transition dialogs", transitions), ("10 Needs you", needs_you)]
