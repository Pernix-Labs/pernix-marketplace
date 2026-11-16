"""App chrome and the board, shared by every screen: top bar, filter bar, columns, cards, mobile list, overlays."""
from lib import F, T, R, setp, inst, slot, fill, asg, frame
import common
from common import NEEDS
SKEY = lambda s: s.lower().replace(" ", "-")  # noqa: E731
DOCS = {"A": "Approved", "P": "Pending review", "D": "Draft", "M": "Missing", "C": "Changes requested"}
DW, DH, MW, MH = 1440, 900, 393, 852


# ---------------------------------------------------------------- data
def it(id_, typ, title, flags=(), asg="un", docs="", state="Default"):
    return dict(id=id_, type=typ, title=title, flags=list(flags), asg=asg, docs=docs, state=state)


BOARD = [  # (status, total, cards) in lifecycle order; 38 items
    ("Draft", 3, [
        it("it_b7e41f02a8", "One-Off", "Research: ask the Orca team for an agent list --json", [("Waiting on you", "6h")]),
        it("it_0e9c6a51f3", "Spec", "Service units for launchd, Task Scheduler and systemd", docs="MMM"),
        it("it_d3a90f6e12", "Spec", "Footprint soak in a nightly workflow", docs="MMM"),
    ]),
    ("Planned", 4, [
        it("it_92fd3a6b18", "Spec", "Store: orphan branch worktree bootstrap", [("Blocked", "1d")], docs="MMM"),
        it("it_29f7c4b0ea", "Spec", "Migrate plan.md and registry.md onto the board",
           [("Blocked", "2d"), ("Waiting on you", "40m")], docs="MMM"),
        it("it_74b2d8e0c5", "One-Off", "Windows pass: orca repo add and restart", asg="you"),
        it("it_c7a2e9104b", "One-Off", "Copy assisted-review into the Pernix plugin"),
    ]),
    ("Specifying", 2, [
        it("it_3f9a01c2d4", "Spec", "Watch command with cursor replay", [("Waiting on you", "3h")], "co", "PDM"),
        it("it_f08e3b1d67", "Spec", "Release bootstrap with a checksum manifest", [("Waiting on you", "1d")], "oc",
           "APD"),
    ]),
    ("In Progress", 3, [
        it("it_e2d94a0c6b", "Spec", "Model rules and transitions", asg="co", docs="AAA"),
        it("it_5b19d0e7c2", "One-Off", "Install ledger keyed by marketplace", [("Attention", "12m")], "cx"),
        it("it_a0c3f81e56", "Spec", "Orca reader with recorded fixtures", [("Paused", "20m")], "ag", "AAA"),
    ]),
    ("Code Review", 2, [
        it("it_6f12b9d470", "Spec", "Engine API on two listeners", [("Waiting on foreman", "25m")], "cs", "AAA"),
        it("it_d81f4a2c90", "One-Off", "Fix watch re-arm after a daemon restart", asg="cx"),
    ]),
]
RAIL = {"Draft": "3", "Planned": "4", "Specifying": "2", "In Progress": "3", "Code Review": "2", "QA": "2", "PR": "3",
        "Done": "18", "Abandoned": "1"}   # 38 items
RAIL_MANY = {"Draft": "3", "Planned": "5", "Specifying": "2", "In Progress": "4", "Code Review": "6", "QA": "5",
             "PR": "9", "Done": "101", "Abandoned": "7"}   # 142 items
RAIL_FILTERED = {"Draft": "1", "Planned": "1", "Specifying": "2", "In Progress": "1", "Code Review": "0", "QA": "0",
                 "PR": "1", "Done": "0", "Abandoned": "0"}   # 6 of 38

MANY = [  # scrolled to the end of the board; 142 items
    ("Code Review", 6, [
        it("it_6f12b9d470", "Spec", "Engine API on two listeners", [("Waiting on foreman", "25m")], "cs", "AAA"),
        it("it_d81f4a2c90", "One-Off", "Fix watch re-arm after a daemon restart", asg="cx"),
        it("it_2c7e90b4f1", "One-Off", "Seal check on cold start", asg="co"),
        it("it_8d03f6a2e7", "Spec", "SSE client with resume tokens", asg="ag", docs="AAA"),
    ], 2),
    ("QA", 5, [
        it("it_a6e3f20d94", "Spec", "CLI route parity test", [("Attention", "12m")], "co", "AAA"),
        it("it_17b4c9e0d2", "One-Off", "Union merge for JSONL threads", asg="cx"),
        it("it_e05a8d3c61", "Spec", "Doc approval records with hashes", asg="cs", docs="AAA"),
        it("it_4f9b2e71a0", "One-Off", "Fetch every 5 min, push every 60 s", asg="oc"),
    ], 1),
    ("PR", 9, [
        it("it_1c8f5b7e20", "One-Off", "Fix CI cache key on Windows", [("Waiting on you", "2d")], "cx"),
        it("it_4ac61e9b25", "One-Off", "Embed the web app with ETag and CSP", [("Waiting on you", "1d")], "co"),
        it("it_8b21e0f7a3", "One-Off", "Copy install.sh with the per-marketplace ledger", [("Waiting on you", "5h")],
           "cs"),
        it("it_6a2d4c8e10", "Spec", "Idempotency keys on every write", asg="co", docs="AAA"),
    ], 5),
    ("Done", 101, [
        it("it_5d0a7c3e91", "One-Off", "Key the agy install ledger by marketplace", asg="co", state="Read-only"),
        it("it_c02e8f7b45", "Spec", "Item file format with flat frontmatter", asg="cs", docs="AAA", state="Read-only"),
        it("it_93b1e5d0a8", "One-Off", "Research: storage options for item data", asg="oc", state="Read-only"),
        it("it_0f6c2a9d37", "Spec", "Random ids unique across machines", asg="co", docs="AAA", state="Read-only"),
    ], 97),
    ("Abandoned", 7, [
        it("it_e6b02d9f48", "One-Off", "SQLite index for items", asg="un", state="Read-only"),
        it("it_71d8a3c0e5", "Spec", "Agents tree view", asg="un", docs="DMM", state="Read-only"),
        it("it_b4e2f19c06", "One-Off", "Short item numbers like #12", asg="un", state="Read-only"),
    ], 4),
]

FILTERED = [  # Project pernix-marketplace +1, Flag Waiting on you, Mine, text "watch": 6 of 38
    ("Draft", 1, [it("it_b31e6d0f94", "One-Off", "Research: watch Orca orchestration mail over the socket",
                     [("Waiting on you", "2h")])]),
    ("Planned", 1, [it("it_7e0b2c4d81", "Spec", "Arm-watch reminder in the SessionStart hook",
                       [("Waiting on you", "40m")], docs="MMM")]),
    ("Specifying", 2, [
        it("it_3f9a01c2d4", "Spec", "Watch command with cursor replay", [("Waiting on you", "3h")], "co", "PDM"),
        it("it_95c2a7e1d3", "Spec", "Watch forwarding to Antigravity", [("Waiting on you", "1d")], "ag", "APD"),
    ]),
    ("In Progress", 1, [it("it_c41d9e2b07", "One-Off", "Auto-watch on create and mutate", [("Waiting on you", "25m")],
                           "cx")]),
    ("Code Review", 0, []),
]


# ---------------------------------------------------------------- chrome
def topbar(parent, state="Connected", active="Board", needs=NEEDS):
    return common.top_bar(parent, active, state, needs)


def chip(parent_slot_inst, lab, val=None, state="Default", first=False):
    if val is None:
        return slot(parent_slot_inst, "Controls", "Filter chip", {"Kind": "Toggle", "State": state, "Label": lab},
                    replace=first)
    return slot(parent_slot_inst, "Controls", "Filter chip", {"Kind": "Menu", "State": state, "Label": lab,
                                                              "Value": val}, replace=first)


def filterbar(parent, search=None, chips=None, mine=False, count="38 items", clear=False, open_=None):
    chips = chips or {}
    fb = inst("Filter bar", parent, {"State": "Applied" if clear else "Default", "Count": count}, fillw=True)
    slot(fb, "Controls", "Search", {"State": "Filled" if search else "Default", "Value": search or "Search items"})
    for lab in ("Project", "Repo", "Type", "Flag"):
        val = chips.get(lab)
        st = "Open" if open_ == lab else ("Applied" if val else "Default")
        chip(fb, lab, val or "All", st)
    chip(fb, "Mine", None, "Applied" if mine else "Default")
    return fb


def rail(parent, pos="Start", counts=None):
    return inst("Board rail", parent, dict({"Position": pos}, **(counts or RAIL)), fillw=True)


def menu(parent, items, x, y, search=None, footer=True, w=280, kind="Multi", note=None):
    m = inst("Menu", parent, {"Show search": bool(search), "Show footer": footer, **({"Search": search} if search else {})})
    setp(m, absolute=True, x=x, y=y, width=w)
    first = True
    if note:
        slot(m, "Items", "Paragraph", {"Style": "Caption", "Text": note}, replace=True, fillw=True)
        first = False
    for lab, meta, st in items:
        slot(m, "Items", "Menu item", {"Kind": kind, "State": st, "Size": "Md", "Label": lab, "Meta": meta},
             replace=first, fillw=True)
        first = False
    return m


# ---------------------------------------------------------------- cards and columns
def fill_card(c, d):
    props = {"Type": d["type"], "State": d["state"], "Id": d["id"], "Title": d["title"],
             "Show flags": bool(d["flags"])}
    common.core.cmd("instance.setProperties", {"ids": [c], "properties": props})
    for i, (flag, age) in enumerate(d["flags"]):
        slot(c, "Flags", "Flag chip", {"Flag": flag, "Age": age}, replace=i == 0)
    slot(c, "Assignee", "Assignee", asg(d["asg"]))
    if d["type"] == "Spec" and d["docs"]:
        for i, (letter, code) in enumerate(zip("RDT", d["docs"])):
            slot(c, "Docs", "Doc pip", {"State": DOCS[code], "Letter": letter}, replace=i == 0)
    return c


def column(parent, status, count, cards, state="Default", more=0, offline=False, hint=None, empty=False):
    c = inst("Column", parent, dict({"State": state}, **({"Message": hint} if hint else {})))
    slot(c, "Header", "Column header", {"Status": status, "Count": str(count)}, fillw=True)
    first = True
    for d in cards:
        if offline:
            d = dict(d, state="Offline")
        fill_card(slot(c, "Cards", "Item card", replace=first), d)
        first = False
    if empty:
        slot(c, "Cards", "Empty state", {"Size": "Column", "Title": "No items", "Body": f"Nothing in {status}."})
        first = False
    if more:
        slot(c, "Cards", "Button", {"Variant": "Ghost", "Size": "Sm", "Label": f"Show {more} more"},
             replace=first, fillw=True)
        first = False
    if first:  # filtered empty column: a quiet line, no empty state
        slot(c, "Cards", "Paragraph", {"Style": "Caption", "Text": "None match the filters."}, fillw=True)
    return c


def board_area(parent):
    return F(parent, "Board", d="h", gap=12, pad=[8, 16, 16, 16], sh="fill", sv="fill", cross="min", clip=True)


def board_columns(parent, cols=BOARD, offline=False, overrides=None):
    b = board_area(parent)
    overrides = overrides or {}
    for spec in cols:
        status, count, cards = spec[:3]
        more = spec[3] if len(spec) > 3 else 0
        o = overrides.get(status, {})
        column(b, status, count, o.get("cards", cards), o.get("state", "Default"), more, offline, o.get("hint"),
               o.get("empty", False))
    return b


def board_loading(parent):
    b = board_area(parent)
    for status, n in (("Draft", 3), ("Planned", 2), ("Specifying", 1), ("In Progress", 2), ("Code Review", 1)):
        c = inst("Column", b)
        slot(c, "Header", "Column header", {"Status": status, "Count": ""}, fillw=True)
        for i in range(n):
            slot(c, "Cards", "Skeleton card", replace=i == 0)
    return b


def offline_banner(parent, size="Desktop"):
    b = inst("Banner", parent, {"Tone": "Error", "Size": size, "Title": "Can't reach pernixd",
                                "Body": "Showing data from 14:02. Changes are off until it reconnects."}, fillw=True)
    slot(b, "Action", "Button", {"Variant": "Secondary", "Size": "Sm", "Label": "Retry now"})
    return b


def desktop_board(fr, state="Normal", top="Connected", active="Board", **kw):
    """Fills a 1440 frame with the app in one of the board states."""
    topbar(fr, top, active)
    if state == "Filtered":
        filterbar(fr, "watch", {"Project": "pernix-marketplace +1", "Flag": "Waiting on you"}, True,
                  "6 of 38 items", True, kw.get("open_"))
        rail(fr, counts=RAIL_FILTERED)
        board_columns(fr, FILTERED)
    elif state == "Empty":
        filterbar(fr, count="0 items")
        area = F(fr, "Board", d="v", pad=48, sh="fill", sv="fill", main="center", cross="center")
        e = inst("Empty state", area, {"Size": "Page"})
        slot(e, "Action", "Button", {"Variant": "Primary", "Label": "New item"})
    elif state == "Loading":
        filterbar(fr, count="Loading items")
        board_loading(fr)
    elif state == "Many":
        filterbar(fr, count="142 items")
        rail(fr, "End", RAIL_MANY)
        board_columns(fr, MANY)
    elif state == "Offline":
        filterbar(fr)
        n = F(fr, "Notice", d="v", pad=[8, 16, 0, 16], sh="fill")
        offline_banner(n)
        rail(fr)
        board_columns(fr, BOARD, offline=True)
    elif state == "No data":
        area = F(fr, "Board", d="v", pad=48, sh="fill", sv="fill", main="center", cross="center")
        inst("Error page", area, {"Size": "Desktop"})
    elif state == "Drag":
        filterbar(fr)
        rail(fr)
        planned = [c for c in BOARD[1][2] if c["id"] != "it_c7a2e9104b"]
        board_columns(fr, BOARD, overrides={
            "Draft": {"state": "Drop allowed", "hint": "Drop to move back to Draft"},
            "Planned": {"cards": planned},
            "In Progress": {"state": "Drop rejected",
                            "hint": "Needs an assignee. Assign it first, or ask the foreman to start it."}})
        card = inst("Item card", fr)
        fill_card(card, dict(BOARD[1][2][3], state="Dragging"))
        setp(card, absolute=True, x=16 + 3 * 284 + 24, y=600)
    else:
        filterbar(fr, **kw.get("filter", {}))
        rail(fr)
        board_columns(fr, BOARD)
    return fr


# ---------------------------------------------------------------- mobile
def mobile_top(fr, offline=False, kind="Root", title=None):
    return common.mobile_top(fr, kind, "Offline" if offline else "Connected", title)


def tabbar(fr, active="Board", needs=NEEDS):
    return common.tab_bar(fr, active, needs)


def filter_row(parent, applied=None, search=None):
    ap = bool(applied)
    p = {"State": "Applied" if ap else "Default"}
    if ap:
        p["Count"] = str(len(applied))
    f = inst("Filter row", parent, p, fillw=True)
    slot(f, "Search", "Search", {"State": "Filled" if search else "Default", "Size": "Touch",
                                 "Value": search or "Search items"}, fillw=True)
    first = True
    for lab, val in applied or ():
        if val is None:
            slot(f, "Applied", "Filter chip", {"Kind": "Toggle", "State": "Applied", "Label": lab}, replace=first)
        else:
            slot(f, "Applied", "Filter chip", {"Kind": "Menu", "State": "Applied", "Label": lab, "Value": val},
                 replace=first)
        first = False
    return f


MOBILE_APPLIED = [("Project", "pernix-marketplace +1"), ("Flag", "Waiting on you"), ("Mine", None)]


def mobile_list(fr):
    return F(fr, "List", d="v", gap=8, pad=[4, 16, 16, 16], sh="fill", sv="fill", clip=True)


def mcard(parent, d):
    c = inst("Item card · Mobile", parent, fillw=True)
    return fill_card(c, d)


def mobile_board(fr, state="Normal"):
    mobile_top(fr, offline=state in ("Offline", "No data"))
    if state == "No data":
        area = F(fr, "Content", d="v", pad=16, sh="fill", sv="fill", main="center", cross="center")
        inst("Error page", area, {"Size": "Mobile"}, fillw=True)
        tabbar(fr)
        return fr
    if state == "Filtered":
        filter_row(fr, MOBILE_APPLIED, "watch")
    else:
        filter_row(fr)
    lst = mobile_list(fr)
    if state == "Empty":
        inst("Status switcher", lst, {"Status": "Draft", "Count": "0"}, fillw=True)
        e = inst("Empty state", lst, {"Size": "Mobile"}, fillw=True)
        slot(e, "Action", "Button", {"Variant": "Primary", "Size": "Touch", "Label": "New item"})
    elif state == "Loading":
        inst("Status switcher", lst, {"Status": "In Progress", "Count": ""}, fillw=True)
        for _ in range(4):
            inst("Skeleton card", lst, fillw=True)
    elif state == "Many":
        inst("Status switcher", lst, {"Status": "Done", "Count": "101"}, fillw=True)
        for d in MANY[3][2]:
            mcard(lst, d)
        inst("Button", lst, {"Variant": "Ghost", "Size": "Touch", "Label": "Show 97 more"}, fillw=True)
    elif state == "Filtered":
        inst("Status switcher", lst, {"Status": "Specifying", "Count": "2"}, fillw=True)
        for d in FILTERED[2][2]:
            mcard(lst, d)
    elif state == "Offline":
        offline_banner(lst, "Mobile")
        inst("Status switcher", lst, {"Status": "In Progress", "Count": "3"}, fillw=True)
        for d in BOARD[3][2]:
            mcard(lst, dict(d, state="Offline"))
    elif state == "Planned":
        inst("Status switcher", lst, {"Status": "Planned", "Count": "4"}, fillw=True)
        for d in BOARD[1][2]:
            mcard(lst, d)
    else:
        inst("Status switcher", lst, {"Status": "In Progress", "Count": "3"}, fillw=True)
        for d in BOARD[3][2]:
            mcard(lst, d)
    tabbar(fr)
    return fr


# ---------------------------------------------------------------- overlays
def desktop_overlay(name, x, y, build_bg):
    """A 1440 × 900 viewport: the app underneath, the scrim, then what goes on top (centred)."""
    fr = frame(name, x, y, DW, DH, main="center", cross="center")
    bg = F(fr, "App", d="v", w=DW, h=DH, fill="canvas", clip=True)
    setp(bg, absolute=True, x=0, y=0)
    build_bg(bg)
    sc = R(fr, DW, DH, fill="scrim", name="Scrim")
    setp(sc, absolute=True, x=0, y=0)
    return fr


def mobile_overlay(name, x, y, build_bg):
    fr = frame(name, x, y, MW, MH, main="max")
    bg = F(fr, "App", d="v", w=MW, h=MH, fill="canvas", clip=True)
    setp(bg, absolute=True, x=0, y=0)
    build_bg(bg)
    sc = R(fr, MW, MH, fill="scrim", name="Scrim")
    setp(sc, absolute=True, x=0, y=0)
    return fr


def sheet(parent, title, body, buttons=(), sub=None):
    """Bottom sheet. body: list of (component, props) for the Body slot, or a layout function (slot content)."""
    p = {"Heading": title, "Show summary": bool(sub), "Show footer": bool(buttons)}
    if sub:
        p["Summary"] = sub
    b = inst("Bottom sheet", parent, p, fillw=True)
    fill_body(b, "Body", body, MW - 32)
    for i, (variant, label, st) in enumerate(buttons):
        slot(b, "Footer", "Button", {"Variant": variant, "State": st, "Size": "Touch", "Label": label},
             replace=i == 0, fillw=True)
    return b


def fill_body(i, slot_name, body, w):
    if callable(body):
        return fill(i, slot_name, f"{slot_name} · {id(body)}", w, body)
    for k, (comp_, props) in enumerate(body):
        slot(i, slot_name, comp_, props, replace=k == 0, fillw=True)


def dialog(parent, size, title, desc, body, buttons):
    w = 400 if size == "Sm" else 560
    d = inst("Dialog", parent, {"Size": size, "Heading": title, "Summary": desc})
    fill_body(d, "Body", body, w - 48)
    for i, (variant, label, st) in enumerate(buttons):
        slot(d, "Footer", "Button", {"Variant": variant, "State": st, "Size": "Md", "Label": label}, replace=i == 0)
    return d
