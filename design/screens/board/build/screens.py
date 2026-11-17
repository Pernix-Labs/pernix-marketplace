"""The five screens. Each page: Notes at x 0, then one row per state (Desktop at x 600, Mobile beside it), then the
Dark rows."""
from lib import F, T, setp, frame, dark, inst, slot, fill, asg, cmd
import app
from lib import common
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
            app.sheet(fm, "Move to…", MOVE_BODY)
        else:
            fm = frame(f"01 Board · Mobile · {label}", XM, y, MW, MH)
            app.mobile_board(fm, st)
        if st == "Normal":
            light = (fd, fm)
    y = rows.next()
    dark(light[0], "01 Board · Desktop · Normal · Dark", XD, y)
    dark(light[1], "01 Board · Mobile · Normal · Dark", XM, y)


MOVE_BODY = [  # it_c7a2e9104b is a One-Off: Specifying is not a target it can reach, so it is not listed
    ("Paragraph", {"Style": "Mono", "Text": "it_c7a2e9104b · One-Off · Planned"}),
    ("Move target", {"Status": "Draft", "State": "Allowed", "Rule": "Reopens scope"}),
    ("Move target", {"Status": "In Progress", "State": "Locked",
                     "Rule": "Needs an assignee. Assign it first, or ask the foreman to start it."}),
    ("Move target", {"Status": "Code Review", "State": "Locked", "Rule": "Only after In Progress"}),
    ("Move target", {"Status": "Abandoned", "State": "Allowed", "Rule": "Asks for a reason"}),
]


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
        "Project menu": ("Project", sheet_items(PROJECTS), [("Primary", "Done", "Default"),
                                                            ("Secondary", "Clear", "Default")]),
        "Repo menu": ("Repo", sheet_items(REPOS, "Repos of pernix-marketplace and claude-marketplace."),
                      [("Primary", "Done", "Default"), ("Secondary", "Clear", "Default")]),
        "Flag menu": ("Flag", sheet_items(FLAGS), [("Primary", "Done", "Default"), ("Secondary", "Clear", "Default")]),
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
    e = inst("Empty state", area, {"Size": "Page", "Title": "No items match", "Body": "4 filters hide all 38 items.",
                                   "Icon": "Icon/filter"})
    slot(e, "Action", "Button", {"Variant": "Secondary", "Label": "Clear filters"})


def m_nomatch(fm):
    app.mobile_top(fm)
    app.filter_row(fm, [("Project", "forvox-services"), ("Type", "One-Off"), ("Mine", None)], "cursor replay")
    area = F(fm, "Content", d="v", pad=16, sh="fill", sv="fill", main="center", cross="center")
    e = inst("Empty state", area, {"Size": "Mobile", "Title": "No items match", "Body": "4 filters hide all 38 items.",
                                   "Icon": "Icon/filter"}, fillw=True)
    slot(e, "Action", "Button", {"Variant": "Secondary", "Size": "Touch", "Label": "Clear filters"})
    app.tabbar(fm)


def sheet_items(items, note=None):
    body = [("Paragraph", {"Style": "Caption", "Text": note})] if note else []
    return body + [("Menu item", {"Kind": "Multi", "State": st, "Size": "Touch", "Label": lab, "Meta": meta})
                   for lab, meta, st in items]


def multi(parent, label, tokens, helper, size="Touch", state="Filled"):
    m = inst("Multi-select", parent, {"State": state, "Size": size, "Label": label, "Helper": helper}, fillw=True)
    for i, (t, removable) in enumerate(tokens):
        slot(m, "Tokens", "Token", {"Removable": removable, "Size": size, "Token": t}, replace=i == 0)
    return m


def chips_group(parent, title, chips):
    g = inst("Field group", parent, {"Direction": "Row", "Group": title, "Show helper": False}, fillw=True)
    for i, (lab, on) in enumerate(chips):
        slot(g, "Options", "Filter chip", {"Kind": "Toggle", "State": "Applied" if on else "Default", "Label": lab},
             replace=i == 0)


def filter_sheet_body(b):
    setp(b, gap=16)
    multi(b, "Project", [("pernix-marketplace", "Yes"), ("+1", "No")], "Orca projects.")
    inst("Multi-select", b, {"State": "Default", "Size": "Touch", "Label": "Repo", "Value": "All repos",
                             "Helper": "Repos of the chosen projects."}, fillw=True)
    inst("Toggle row", b, {"State": "Default", "Value": "On", "Label": "Mine",
                           "Description": "Assigned to you or waiting on you."}, fillw=True)
    chips_group(b, "Type", (("Spec", False), ("One-Off", False)))
    chips_group(b, "Flag", (("Blocked", False), ("Waiting on you", True), ("Waiting on foreman", False),
                            ("Needs attention", False), ("Paused", False), ("Tampered", False)))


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
    "Description · image pasted, uploading": dict(
        head="New item", crumb="New item", primary="Create item", type="One-Off",
        title=("Filled", "Windows pass: orca repo add and restart"),
        desc=("Uploading", "Run `orca repo add` for pernix-marketplace on the Windows box, restart Orca, and "
                           "confirm the board lists the repo. The error I get today:"),
        project=("Filled", "pernix-marketplace", "Prefilled from the board filter."),
        repo=("Filled", "Pernix-Labs/pernix-marketplace", "The item lives in this repo's board."),
        agent=("Filled", "claude", "From the Pernix agent matrix."), model=("Filled", "opus-5.5", "Models of claude."),
        effort=("Filled", "medium", "Passed to the worker."),
        assignee=("Filled", "You", "Only you can run this on the Windows box."),
        deps=[], skips={"Code Review": "Off", "QA": "Off", "PR": "Off"}),
    "Description · upload failed": dict(
        head="New item", crumb="New item", primary="Create item", type="One-Off",
        title=("Filled", "Windows pass: orca repo add and restart"),
        desc=("Upload failed", "Run `orca repo add` for pernix-marketplace on the Windows box, restart Orca, and "
                               "confirm the board lists the repo. The error I get today:"),
        project=("Filled", "pernix-marketplace", "Prefilled from the board filter."),
        repo=("Filled", "Pernix-Labs/pernix-marketplace", "The item lives in this repo's board."),
        agent=("Filled", "claude", "From the Pernix agent matrix."), model=("Filled", "opus-5.5", "Models of claude."),
        effort=("Filled", "medium", "Passed to the worker."),
        assignee=("Filled", "You", "Only you can run this on the Windows box."),
        deps=[], skips={"Code Review": "Off", "QA": "Off", "PR": "Off"}),
    "Description · preview": dict(
        head="New item", crumb="New item", primary="Create item", type="One-Off",
        title=("Filled", "Windows pass: orca repo add and restart"),
        desc=("Preview", ""),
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
        approve=("Read-only", "All three docs are approved, so the set is locked."),
        merge=("Off", "Default", "The foreman asks you before it merges this item's PR.")),
}


def panel(parent, title, touch, fn, meta=None, w=None):
    z = "Mobile" if touch else "Desktop"
    p = {"Size": z, "Show header": bool(title), "Show meta": bool(meta)}
    if title:
        p["Title"] = title
    if meta:
        p["Meta"] = meta
    p["Show action"] = False
    pn = inst("Panel", parent, p, fillw=w is None)
    if w:
        setp(pn, width=w)
    inner = (w or (DW - 64 - 24 - 620 if not touch else MW - 32)) - (40 if not touch else 32)
    fill(pn, "Body", f"{title or 'Form'} · {z}", inner, fn, gap=16)
    return pn


def fgroup(parent, label=None, helper=None, direction="Row"):
    p = {"Direction": direction, "Show label": bool(label), "Show helper": bool(helper)}
    if label:
        p["Group"] = label
    if helper:
        p["Note"] = helper
    return inst("Field group", parent, p, fillw=True)


def form(parent, f, touch):
    sz = "Touch" if touch else "Md"
    if f.get("banner"):
        tone, title, body = f["banner"]
        b = inst("Banner", parent, {"Tone": tone, "Size": "Mobile" if touch else "Desktop", "Title": title,
                                    "Body": body, "Show action": tone == "Info"}, fillw=True)
        if tone == "Info":
            slot(b, "Action", "Button", {"Variant": "Secondary", "Size": "Sm", "Label": "Move to Planned"})
    if touch:
        main = side = parent
    else:
        cols = F(parent, "Columns", d="h", gap=24, sh="fill", cross="min")
        main = F(cols, "Main", d="v", gap=24, sh="fill")
        side = F(cols, "Details", d="v", gap=24, w=620)

    def main_body(b):
        g = fgroup(b, "Type", "Locked once the item is assigned." if f.get("type_locked") else
                   "Spec items get Requirements, Design and Tasks to approve.")
        for k, t in enumerate(("One-Off", "Spec")):
            slot(g, "Options", "Radio", {"Value": "On" if f["type"] == t else "Off",
                                         "State": "Disabled" if f.get("type_locked") else "Default", "Label": t},
                 replace=k == 0)
        st, val = f["title"][:2]
        inst("Input", b, {"State": st, "Size": sz, "Label": "Title", "Value": val if st != "Error" else "",
                          "Helper": f["title"][2] if st == "Error" else "Up to 120 characters."}, fillw=True)
        st, val = f["desc"]
        p = {"State": st, "Size": sz, "Label": "Description", "Show attachments": st in ("Uploading", "Upload failed"),
             "Helper": "terminal-error.png was not attached. Images up to 10 MB." if st == "Upload failed" else
             "Markdown. Paste, drop or attach images up to 10 MB."}
        if st != "Preview":
            p["Value"] = val
        if st == "Uploading":
            p["Value"] = val + "\n\n![terminal-error.png](uploading…)"
        e = inst("Markdown editor", b, p, fillw=True)
        if st in ("Uploading", "Upload failed"):
            slot(e, "Attachments", "Image upload", {"State": "Failed" if st == "Upload failed" else "Uploading",
                                                    "Size": "Touch" if touch else "Md", "Name": "terminal-error.png",
                                                    "Meta": "12.4 MB · limit is 10 MB" if st == "Upload failed"
                                                    else "Pasted · 64% of 1.2 MB"})
    panel(main, None, touch, main_body)

    def pair(a, c):
        def fn(b):
            g = fgroup(b)
            for k, (label, (st, val, helper)) in enumerate((a, c)):
                p = {"State": st, "Size": sz, "Label": label, "Value": val, "Helper": helper}
                who_ = val.split(" · ")[0]
                if label in ("Agent", "Assignee") and (who_ in common.AGENTS or val == "You"):
                    # the picker shows the agent's logo (or initial); an assignee drops the agent name beside a logo
                    p["Show avatar"] = True
                    p["Avatar"] = ("Avatar", {"Kind": "Human" if val == "You" else who_, "Size": "Sm"})
                    if label == "Assignee":
                        p["Value"] = common.agent_label(val)
                slot(g, "Options", "Select", p, replace=k == 0, fillw=touch)
        return fn

    panel(side, "Where", touch, pair(("Project", f["project"]), ("Repo", f["repo"])))

    def who(b):
        pair(("Agent", f["agent"]), ("Model", f["model"]))(b)
        pair(("Effort", f["effort"]), ("Assignee", f["assignee"]))(b)
    panel(side, "Who works on it", touch, who)

    def deps(b):
        for did, dtitle, gate, st, helper in f["deps"]:
            r = inst("Row", b, {"Size": "Mobile" if touch else "Desktop", "Style": "Text", "Title": dtitle,
                                "Show detail": False, "Show meta": False}, fillw=True)
            slot(r, "Leading", "Item cite", {"Id": did})
            slot(r, "Trailing", "Icon button", {"Variant": "Ghost", "Size": "Touch" if touch else "Sm"})
            inst("Select", b, {"State": st, "Size": sz, "Label": "Gate point", "Value": gate, "Helper": helper},
                 fillw=True)
        if not f["deps"]:
            inst("Paragraph", b, {"Style": "Caption", "Text": "None. This item can start without waiting on another."},
                 fillw=True)
        inst("Button", b, {"Variant": "Secondary", "Size": "Touch" if touch else "Sm", "Label": "Add dependency"},
             fillw=touch)
    panel(side, "Dependencies", touch, deps)

    def stages(b):
        g = fgroup(b, None, "Report-only items skip all three and go from In Progress to Done.",
                   "Column" if touch else "Row")
        for k, (label, v) in enumerate(f["skips"].items()):
            slot(g, "Options", "Checkbox", {"Value": v, "Label": f"Skip {label}"}, replace=k == 0)
    panel(side, "Stages", touch, stages)

    if f["type"] == "Spec":
        def approvals(b):
            st, helper = f["approve"]
            locked = st == "Read-only"
            multi(b, "Auto Approve", [(t, "No" if locked else "Yes") for t in ("Requirements", "Design", "Tasks")],
                  helper, sz, st)
            v, st2, desc = f["merge"]
            inst("Toggle row", b, {"Value": v, "State": st2, "Label": "Auto Merge", "Description": desc},
                 fillw=True)
        panel(side, "Approvals", touch, approvals, meta="Only you change these")


def create_edit():
    N.create_edit()
    rows = Rows(2500)
    for label, f in FORMS.items():
        y = rows.next()
        fd = frame(f"07 Create and edit item · Desktop · {label}", XD, y, DW)
        app.topbar(fd)
        pg = F(fd, "Page", d="v", gap=20, pad=[24, 32, 40, 32], sh="fill")
        crumb = {"Section": "Board", "Project": "pernix-marketplace", "Item": f["crumb"]}
        inst("Breadcrumb", pg, crumb)
        hd = F(pg, "Header", d="h", gap=12, sh="fill", cross="center")
        T(hd, f["head"], "title-20", "ink")
        if f.get("status"):
            inst("Status chip", hd, {"Status": f["status"]})
        F(hd, "Spacer", d="h", sh="fill", h=1)
        inst("Button", hd, {"Variant": "Secondary", "Label": "Cancel"})
        inst("Button", hd, {"Variant": "Primary", "Label": f["primary"]})
        form(pg, f, False)

        fm = frame(f"07 Create and edit item · Mobile · {label}", XM, y, MW)
        app.mobile_top(fm, kind="Form", title=f["head"])
        pg = F(fm, "Page", d="v", gap=16, pad=[16, 16, 24, 16], sh="fill")
        if f.get("status"):
            hd = F(pg, "Header", d="h", gap=8, sh="fill", cross="center")
            T(hd, f["crumb"], "mono-12", "ink-2")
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
    return [("Textarea", {"State": "Default" if missing else "Filled", "Size": sz, "Label": "Reason",
                          "Value": "Why drop it?" if missing else
                          "Superseded by it_c41d9e2b07, which covers the cursor work.",
                          "Helper": "Required. Kept in history."}),
            ("Select", {"State": "Default" if missing else "Filled", "Size": sz, "Label": "Superseded by (optional)",
                        "Value": "Choose an item" if missing else "it_c41d9e2b07 · Auto-watch on create",
                        "Helper": "Links the two items."})]


def override_body(touch):
    return [("Banner", {"Tone": "Warning", "Size": "Mobile" if touch else "Desktop", "Title": "Round cap reached",
                        "Body": "Code Review rejected it 3 times. It now waits on the foreman.", "Show action": False}),
            ("Textarea", {"State": "Filled", "Size": "Touch" if touch else "Md", "Label": "Reason",
                          "Value": "Findings left are style only. Round 3 approved the logic.",
                          "Helper": "Required. Shown in history with your name."})]


def failed_body(touch):
    z = "Touch" if touch else "Md"
    return [("Paragraph", {"Style": "Strong", "Text": "Moving it_3f9a01c2d4 to In Progress needs:"}),
            ("Check row", {"Result": "Pass", "Size": z, "Text": "An assignee: claude · opus-5.5"}),
            ("Check row", {"Result": "Fail", "Size": z, "Text": "Requirements approved. It is pending your review."}),
            ("Check row", {"Result": "Fail", "Size": z, "Text": "Design and Tasks approved"}),
            ("Check row", {"Result": "Fail", "Size": z,
                           "Text": "it_e2d94a0c6b implemented (dependency, until implement)"})]


def back_body(touch):
    from lib import assignee_props
    return [("Assignee", assignee_props("claude · opus-5.5", "Full", "term_8ca9cf · working · 2m")),
            ("Paragraph", {"Style": "Body" if touch else "Label",
                           "Text": "claude's assignment ends with reason dropped. The branch and its pushed commits "
                                   "stay."})]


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
    sel = check or "None"
    if touch:
        lr = inst("List row", parent, {"State": "Default", "Select": sel, "Id": r["id"], "Title": r["title"],
                                       "Updated": r["upd"]}, fillw=True)
        slot(lr, "Meta", "Status chip", {"Status": r["status"]})
        slot(lr, "Meta", "Flag chip", {"Flag": "Waiting on you", "Age": r["age"]}, replace=False)
        slot(lr, "Meta", "Assignee", asg(r["asg"]), replace=False)
    else:
        tr = inst("Table row", parent, {"State": "Default", "Select": sel, "Id": r["id"], "Title": r["title"],
                                        "Updated": r["upd"]}, fillw=True)
        slot(tr, "Status", "Status chip", {"Status": r["status"]})
        slot(tr, "Assignee", "Assignee", asg(r["asg"]))
        slot(tr, "Flags", "Flag chip", {"Flag": "Waiting on you", "Age": r["age"]})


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
                                       "Body": "Approvals, thread turns and merges that wait on you land here.",
                                       "Icon": "Icon/inbox"}, fillw=touch)
        slot(e, "Action", "Button", {"Variant": "Ghost", "Size": "Touch" if touch else "Md", "Label": "Open the board"})
        return pg
    for title, note, rs in groups:
        sec = F(pg, title, d="v", gap=10, sh="fill")
        merge = title == "Merge permission"
        n = sum(1 for c in checks[:len(rs)] if c == "On") if merge else 0
        label = f"Approve {n} merge{'s' if n != 1 else ''}"
        sh = inst("Section header", sec, {"Size": "Mobile" if touch else "Desktop", "Title": title,
                                          "Count": str(len(rs)), "Description": note,
                                          "Show action": merge and not touch}, fillw=True)
        if merge and not touch:
            slot(sh, "Action", "Button", {"Variant": "Primary", "Size": "Md", "State": "Default" if n else "Disabled",
                                          "Label": label})
        tbl = F(sec, "Table", d="v", sh="fill", fill="surface", stroke="border", r=8, clip=True)
        if not touch:
            allv = "On" if n == len(rs) else ("Off" if n == 0 else "Mixed")
            inst("Table header", tbl, {"Select": allv if merge else "None"}, fillw=True)
        for i, r in enumerate(rs):
            table_row(tbl, r, touch, checks[i] if merge else None)
        if merge and touch:
            inst("Button", sec, {"Variant": "Primary", "Size": "Touch", "State": "Default" if n else "Disabled",
                                 "Label": label}, fillw=True)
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
            app.topbar(fr, active="Needs you", needs=needs)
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
    z = "Mobile" if touch else "Desktop"

    def fn(b):
        for r in (MERGES[0], MERGES[2]):
            row = inst("Row", b, {"Size": z, "Style": "Text", "Title": r["title"], "Show detail": False,
                                  "Show meta": False, "Show trailing": False}, fillw=True)
            slot(row, "Leading", "Item cite", {"Id": r["id"]})
        inst("Paragraph", b, {"Style": "Body" if touch else "Label",
                              "Text": "Your permission is recorded in each item's history. Undo stays open for 5 s."},
             fillw=True)
    return fn


SCREENS = [("01 Board", board), ("02 Filter bar", filter_bar), ("07 Create and edit item", create_edit),
           ("09 Transition dialogs", transitions), ("10 Needs you", needs_you)]
