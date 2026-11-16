"""App chrome and the board, shared by every screen: top bar, filter bar, columns, cards, mobile list, overlays."""
from lib import (F, T, R, V, setp, cmd, inst, icon, glyph, slotins, tweak, part, ASG, frame, on_tmp, from_tmp,
                 nested)

NEEDS = "7"       # items with Waiting on you on the sample board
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
OFFSCREEN = [("QA", 2), ("PR", 3), ("Done", 18), ("Abandoned", 1)]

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
    ("Done", 112, [
        it("it_5d0a7c3e91", "One-Off", "Key the agy install ledger by marketplace", asg="co", state="Read-only"),
        it("it_c02e8f7b45", "Spec", "Item file format with flat frontmatter", asg="cs", docs="AAA", state="Read-only"),
        it("it_93b1e5d0a8", "One-Off", "Research: storage options for item data", asg="oc", state="Read-only"),
        it("it_0f6c2a9d37", "Spec", "Random ids unique across machines", asg="co", docs="AAA", state="Read-only"),
    ], 108),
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
def logo(parent, compact=False):
    f = F(parent, "Logo", d="h", gap=8, cross="center")
    mark = F(f, "Mark", d="h", w=24, h=24, r=6, fill="accent-solid", main="center", cross="center")
    V(mark, "M8 17 L8 7 L13 7 A3 3 0 0 1 13 13 L8 13", "on-solid", sw=2)
    T(f, "Pernix", "heading-14", "ink")
    if not compact:
        T(f, "Mission Control", "caption-12", "ink-2")
    return f


def topbar(parent, state="Connected", active="Board", needs=NEEDS, primary=True):
    """primary=False when the page has its own primary action: New item steps down to Secondary."""
    if active == "Board":
        nests = [("Count badge", {"Count": needs})]
        if not primary:
            nests.append(("Button", {"Variant": "Secondary"}))
        return tweak("Top bar", parent, {"State": state}, nests=nests, fillw=True)
    # gap: Top bar fixes Board as the active item, so other destinations compose it from the same parts
    on_tmp()
    f = F(None, "Top bar", d="h", gap=24, pad=[0, 24, 0, 24], w=1440, h=52, fill="surface", stroke="border",
          sides=[0, 0, 1, 0], cross="center")
    logo(f)
    nav = F(f, "Nav", d="h", gap=4, cross="center")
    for item in ("Board", "Needs you", "Project", "System"):
        inst("Nav item", nav, {"Item": item, "State": "Active" if item == active else "Default"})
    F(f, "Spacer", d="h", sh="fill", h=1)
    inst("Connection", f, {"State": state})
    inst("Button", f, {"Variant": "Primary" if primary else "Secondary",
                       "State": "Disabled" if state == "Offline" else "Default", "Label": "New item"})
    inst("Avatar", f, {"Kind": "Human", "Size": "Md", "Initial": "A"})
    if needs == "0":  # nothing waits: the badge goes
        cmd("select.byName", {"query": "Count badge"})
        cmd("node.set", {"visible": False})
    else:
        nested("Count badge", {"Count": needs})
    return from_tmp(f, parent, fillw=True)


def filterbar(parent, search=None, chips=None, mine=False, count="38 items", clear=False, open_=None):
    """Composed like the system's Filter bar, at full width and with per-chip values and states."""
    chips = chips or {}
    f = F(parent, "Filter bar", d="h", gap=8, pad=[10, 24, 10, 24], sh="fill", fill="canvas", cross="center")
    inst("Search", f, {"State": "Filled" if search else "Default", "Value": search or "Search items"})
    for lab in ("Project", "Repo", "Type", "Flag"):
        val = chips.get(lab)
        st = "Open" if open_ == lab else ("Applied" if val else "Default")
        inst("Filter chip", f, {"Kind": "Menu", "State": st, "Label": lab, "Value": val or "All"})
    inst("Filter chip", f, {"Kind": "Toggle", "State": "Applied" if mine else "Default", "Label": "Mine"})
    F(f, "Spacer", d="h", sh="fill", h=1)
    T(f, count, "caption-12", "ink-2")
    if clear:
        inst("Button", f, {"Variant": "Ghost", "Size": "Sm", "Label": "Clear filters"})
    return f


def menu(parent, items, x, y, search=None, footer=True, w=280, kind="Multi", note=None):
    m = F(parent, "Menu", d="v", gap=2, pad=6, w=w, fill="surface", stroke="border", r=12, shadow="shadow-2")
    setp(m, absolute=True, x=x, y=y)
    if search:
        sf = F(m, "Search", d="h", gap=8, pad=[0, 8, 0, 8], h=32, sv="fixed", sh="fill", stroke="control", r=6,
               cross="center", fill="surface")
        icon("search", sf)
        T(sf, search, "label-13", "ink-3", fill=True)
    if note:
        T(F(m, "Note", d="h", pad=[4, 8, 4, 8], sh="fill"), note, "caption-12", "ink-2", fill=True)
    for lab, meta, st in items:
        inst("Menu item", m, {"Kind": kind, "State": st, "Label": lab, "Meta": meta}, fillw=True)
    if footer:
        ft = F(m, "Footer", d="h", gap=8, pad=[6, 2, 0, 2], sh="fill", stroke="hairline", sides=[1, 0, 0, 0],
               main="spaceBetween", cross="center")
        inst("Button", ft, {"Variant": "Ghost", "Size": "Sm", "Label": "Clear"})
        inst("Button", ft, {"Variant": "Secondary", "Size": "Sm", "Label": "Done"})
    return m


# ---------------------------------------------------------------- cards and columns
def fill_card(c, d, mobile=False):
    props = {"Type": d["type"], "State": d["state"], "Id": d["id"], "Title": d["title"],
             "Show flags": bool(d["flags"])}
    cmd("instance.setProperties", {"ids": [c], "properties": props})
    for i, (flag, age) in enumerate(d["flags"]):
        slotins(c, "Flags", "Flag chip", {"Flag": flag, "Age": age}, replace=i == 0)
    slotins(c, "Assignee", ASG[d["asg"]], replace=True)
    if d["type"] == "Spec" and d["docs"]:
        for i, (letter, code) in enumerate(zip("RDT", d["docs"])):
            slotins(c, "Docs", "Doc pip", {"State": DOCS[code], "Letter": letter}, replace=i == 0)
    return c


def column(parent, status, count, cards, state="Default", more=0, offline=False, hint=None, empty=False):
    if hint:  # gap: the drop hint is fixed text in Column · Drop allowed
        c = tweak("Column", parent, {"State": state}, texts=[("Drop to move back to In Progress", hint)])
    else:
        c = inst("Column", parent, {"State": state})
    slotins(c, "Header", "Column header", {"Status": status, "Count": str(count)}, replace=True, fillw=True)
    first = True
    for d in cards:
        if offline:
            d = dict(d, state="Offline")
        fill_card(slotins(c, "Cards", "Item card", replace=first), d)
        first = False
    if empty:
        slotins(c, "Cards", "Empty state", {"Size": "Column", "Title": "No items",
                                            "Body": f"Nothing in {status}."}, replace=True)
        first = False
    if more:
        slotins(c, "Cards", "Button", {"Variant": "Ghost", "Size": "Sm", "Label": f"Show {more} more"},
                replace=first, fillw=True)
        first = False
    if first:  # filtered empty column: no cards and no empty state
        slotins(c, "Cards", ASG["empty"], replace=True)
    return c


def board_area(parent):
    return F(parent, "Board", d="h", gap=12, pad=16, sh="fill", sv="fill", cross="min", clip=True)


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
        slotins(c, "Header", "Column header", {"Status": status, "Count": ""}, replace=True, fillw=True)
        for i in range(n):
            slotins(c, "Cards", "Skeleton card", replace=i == 0)
    return b


def desktop_board(fr, state="Normal", top="Connected", active="Board", **kw):
    """Fills a 1440 frame with the app in one of the board states."""
    topbar(fr, top, active)
    if state == "Filtered":
        filterbar(fr, "watch", {"Project": "pernix-marketplace +1", "Flag": "Waiting on you"}, True,
                  "6 of 38 items", True, kw.get("open_"))
        board_columns(fr, FILTERED)
    elif state == "Empty":
        filterbar(fr, count="0 items")
        area = F(fr, "Board", d="v", pad=48, sh="fill", sv="fill", main="center", cross="center")
        e = inst("Empty state", area, {"Size": "Page"})
        slotins(e, "Action", "Button", {"Variant": "Secondary", "Label": "New item"}, replace=True)
    elif state == "Loading":
        filterbar(fr, count="Loading items")
        board_loading(fr)
    elif state == "Many":
        filterbar(fr, count="142 items")
        board_columns(fr, MANY)
    elif state == "Offline":
        filterbar(fr)
        n = F(fr, "Notice", d="v", pad=[8, 16, 0, 16], sh="fill")
        b = inst("Banner", n, {"Tone": "Error", "Title": "Can't reach pernixd",
                                "Body": "Showing data from 14:02. Changes are off until it reconnects."}, fillw=True)
        slotins(b, "Action", "Button", {"Variant": "Secondary", "Size": "Sm", "Label": "Retry now"}, replace=True)
        board_columns(fr, BOARD, offline=True)
    elif state == "No data":
        area = F(fr, "Board", d="v", pad=48, sh="fill", sv="fill", main="center", cross="center")
        inst("Error page", area, {"Size": "Desktop"})
    elif state == "Drag":
        filterbar(fr)
        planned = [c for c in BOARD[1][2] if c["id"] != "it_c7a2e9104b"]
        board_columns(fr, BOARD, overrides={
            "Draft": {"state": "Drop allowed", "hint": "Drop to move back to Draft"},
            "Planned": {"cards": planned},
            "In Progress": {"state": "Drop rejected"}})
        card = inst("Item card", fr)
        fill_card(card, dict(BOARD[1][2][3], state="Dragging"))
        setp(card, absolute=True, x=16 + 3 * 284 + 24, y=560)
    else:
        filterbar(fr, **kw.get("filter", {}))
        board_columns(fr, BOARD)
    return fr


# ---------------------------------------------------------------- mobile
def mobile_top(fr, offline=False, kind="Root", title=None):
    F(fr, "Status bar", sh="fill", h=47, fill="surface")
    texts = [("it_3f9a01c2d4", title)] if title else []
    nests = [("Connection", {"State": "Offline"})] if offline else []
    if texts or nests:
        return tweak("Mobile header", fr, {"Kind": kind}, texts=texts, nests=nests, fillw=True)
    return inst("Mobile header", fr, {"Kind": kind}, fillw=True)


def tabbar(fr, active="Board", needs=NEEDS):
    if needs == "0":
        on_tmp()
        r = inst("Mobile tab bar", None, {"Active": active})
        cmd("select.byName", {"query": "Count badge"})
        cmd("node.set", {"visible": False})
        return from_tmp(r, fr, fillw=True)
    return tweak("Mobile tab bar", fr, {"Active": active}, nests=[("Count badge", {"Count": needs})], fillw=True)


def filter_row(parent, applied=None, search=None):
    """Composed like the system's Filter row, with its own chips."""
    f = F(parent, "Filter row", d="v", gap=8, pad=[8, 16, 8, 16], sh="fill", fill="canvas")
    top = F(f, "Top", d="h", gap=8, sh="fill", cross="center")
    inst("Search", top, {"State": "Filled" if search else "Default", "Size": "Touch",
                         "Value": search or "Search items"}, fillw=True)
    ap = bool(applied)
    fb = F(top, "Filters", d="h", gap=6, pad=[0, 12, 0, 12], h=44, fill="accent-50" if ap else "surface",
           stroke=None if ap else "control", r=6, cross="center")
    icon("filter", fb)
    T(fb, "Filters", "touch-15-strong", "accent-ink" if ap else "ink")
    if ap:
        inst("Count badge", fb, {"Tone": "Accent", "Count": str(len(applied))})
        chips = F(f, "Applied", d="h", gap=6, sh="fill", wrap=True, cgap=6)
        for lab, val in applied:
            if val is None:
                inst("Filter chip", chips, {"Kind": "Toggle", "State": "Applied", "Label": lab})
            else:
                inst("Filter chip", chips, {"Kind": "Menu", "State": "Applied", "Label": lab, "Value": val})
    return f


MOBILE_APPLIED = [("Project", "pernix-marketplace +1"), ("Flag", "Waiting on you"), ("Mine", None)]


def mobile_list(fr):
    return F(fr, "List", d="v", gap=8, pad=[4, 16, 16, 16], sh="fill", sv="fill", clip=True)


def mcard(parent, d):
    c = inst("Item card · Mobile", parent, fillw=True)
    return fill_card(c, d, mobile=True)


def mobile_board(fr, state="Normal"):
    mobile_top(fr, offline=state in ("Offline", "No data"))
    if state == "No data":
        area = F(fr, "Content", d="v", pad=16, sh="fill", sv="fill", main="center", cross="center")
        inst("Error page", area, {"Size": "Mobile"})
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
        slotins(e, "Action", "Button", {"Variant": "Primary", "Size": "Touch", "Label": "New item"}, replace=True)
    elif state == "Loading":
        inst("Status switcher", lst, {"Status": "In Progress", "Count": ""}, fillw=True)
        for _ in range(4):
            inst("Skeleton card", lst, fillw=True)
    elif state == "Many":
        inst("Status switcher", lst, {"Status": "Done", "Count": "112"}, fillw=True)
        for d in MANY[3][2]:
            mcard(lst, d)
        inst("Button", lst, {"Variant": "Ghost", "Size": "Touch", "Label": "Show 108 more"}, fillw=True)
    elif state == "Filtered":
        inst("Status switcher", lst, {"Status": "Specifying", "Count": "2"}, fillw=True)
        for d in FILTERED[2][2]:
            mcard(lst, d)
    elif state == "Offline":
        b = inst("Banner", lst, {"Tone": "Error", "Title": "Can't reach pernixd",
                                 "Body": "Showing data from 14:02. Changes are off until it reconnects."}, fillw=True)
        slotins(b, "Action", "Button", {"Variant": "Secondary", "Size": "Sm", "Label": "Retry now"}, replace=True)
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
    """A 1440 × 900 viewport: the app underneath, the scrim, then what goes on top (returned frame centres it)."""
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


def sheet(parent, title, body_fn, buttons=(), sub=None):
    """Bottom sheet composed like the system's sheets (07.2): the Bottom sheet component fixes its footer buttons."""
    f = F(parent, "Bottom sheet", d="v", w=MW, sh="fill", fill="surface", r=12, shadow="shadow-3", clip=True)
    setp(f, cornerRadius=[12, 12, 0, 0])
    hd = F(f, "Handle", d="h", pad=[8, 0, 4, 0], sh="fill", main="center")
    R(hd, 36, 4, fill="control", r=2, name="Grip")
    tr = F(f, "Title row", d="h", gap=8, pad=[4, 8, 8, 16], sh="fill", cross="center")
    tx = F(tr, "Text", d="v", gap=2, sh="fill")
    T(tx, title, "heading-16", "ink", fill=True)
    if sub:
        T(tx, sub, "body-14", "ink-2", fill=True)
    cb = F(tr, "Close", d="h", w=44, h=44, r=6, main="center", cross="center")
    glyph(cb, "close", "ink-2")
    bd = F(f, "Body", d="v", gap=16, pad=[4, 16, 16, 16], sh="fill")
    body_fn(bd)
    if buttons:
        ft = F(f, "Footer", d="v", gap=8, pad=[12, 16, 34, 16], sh="fill", stroke="border", sides=[1, 0, 0, 0])
        for variant, label, st in buttons:
            inst("Button", ft, {"Variant": variant, "State": st, "Size": "Touch", "Label": label}, fillw=True)
    else:
        F(f, "Safe area", sh="fill", h=34)
    return f


def dialog(parent, size, title, desc, body_fn, buttons):
    w = 400 if size == "Sm" else 560
    d = inst("Dialog", parent, {"Size": size, "Title": title, "Description": desc})
    body = part(f"Dialog body · {title}", w - 48, body_fn)
    slotins(d, "Body", body, replace=True, fillw=True)
    for i, (variant, label, st) in enumerate(buttons):
        slotins(d, "Footer", "Button", {"Variant": variant, "State": st, "Size": "Md", "Label": label},
                replace=i == 0)
    return d


def precondition(parent, ok, text, touch=False):
    row = F(parent, "Precondition", d="h", gap=8, sh="fill", cross="min")
    glyph(row, "check" if ok else "close", "positive-600" if ok else "negative-600")
    T(row, text, "body-14" if touch else "label-13", "ink" if ok else "negative-600", fill=True)
