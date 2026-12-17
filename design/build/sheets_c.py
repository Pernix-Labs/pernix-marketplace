"""Pages: table and list, thread, markdown, dialogs, bottom sheets, popovers and toasts, banners, empty and error
states, and the cover."""
from core import *  # noqa: F403
from sheets_a import ICON, ICONS, LIB, page, sheet, section, notes, menu
import sheets_d


def icon_glyph(parent, name, tok):
    box = F(parent, "Icon", w=16, h=16)
    V(box, ICONS[name][0], tok, filled=ICONS[name][1])
    return box


# ---------------------------------------------------------------- table and list
COLS = [("Id", 132), ("Title", None), ("Status", 120), ("Assignee", 170), ("Flags", 170), ("Updated", 80)]


def select_cell(parent, val, h):
    cell = F(parent, "Select", d="h", w=28, h=h, cross="center")
    I(LIB["Checkbox"][(val, "Default")], cell, {"Label": ""})


def table_row(state, sel="None"):
    fill = {"Hover": "fill-hover", "Selected": "accent-25"}.get(state, "surface")
    f = F(None, f"State={state}, Select={sel}", d="h", gap=16, pad=[0, 16, 0, 16], w=1100, h=44, fill=fill,
          stroke="hairline", sides=[0, 0, 1, 0], cross="center")
    if state == "Selected":
        R(f, 2, 44, fill="accent-solid", name="Selected bar")
        setp(f, padding=[0, 16, 0, 0])
    if sel != "None":
        select_cell(f, sel, 44)
    idt = T(f, "it_3f9a01c2d4", "mono-12", "ink-2", w=132)
    title = T(f, "Watch command with cursor replay", "label-13", "ink", fill=True, maxl=1)
    st = F(f, "Status", d="h", w=120)
    I(LIB["Status chip"]["Specifying"], st)
    asg = F(f, "Assignee", d="h", w=170)
    I(LIB["Assignee"][("Agent", "Compact")], asg)
    fl = F(f, "Flags", d="h", gap=4, w=170)
    I(LIB["Flag chip"]["Waiting on you"], fl)
    up = T(f, "3h ago", "caption-12", "ink-2", w=80, align="right")
    c = comp(f)
    tprop(c, "Id", idt)
    tprop(c, "Title", title)
    tprop(c, "Updated", up)
    slot(st, "Status")
    slot(asg, "Assignee")
    slot(fl, "Flags")
    return c


def list_row(state, sel="None"):
    outer = F(None, f"State={state}, Select={sel}", d="h", gap=0, w=393,
              fill="fill-active" if state == "Pressed" else "surface", stroke="hairline", sides=[0, 0, 1, 0],
              cross="min")
    if sel != "None":
        cell = F(outer, "Select", d="h", w=44, h=44, pad=[14, 0, 0, 16], cross="min")
        I(LIB["Checkbox"][(sel, "Default")], cell, {"Label": ""})
    f = F(outer, "Content", d="v", gap=6, pad=[12, 16, 12, 16 if sel == "None" else 8], sh="fill")
    top = F(f, "Top", d="h", gap=8, sh="fill", cross="center")
    idt = T(top, "it_3f9a01c2d4", "mono-12", "ink-2")
    F(top, "Spacer", d="h", sh="fill", h=1)
    up = T(top, "3h ago", "caption-12", "ink-2")
    title = T(f, "Watch command with cursor replay", "touch-15-strong", "ink", fill=True, maxl=2)
    meta = F(f, "Meta", d="h", gap=6, sh="fill", wrap=True, cgap=6, cross="center")
    I(LIB["Status chip"]["Specifying"], meta)
    I(LIB["Flag chip"]["Waiting on you"], meta)
    I(LIB["Assignee"][("Agent", "Compact")], meta)
    c = comp(outer)
    tprop(c, "Id", idt)
    tprop(c, "Title", title)
    tprop(c, "Updated", up)
    slot(meta, "Meta")
    return c


def row_component(size, title_style):
    """Generic list row inside a panel: leading slot, title, detail, meta, trailing slot."""
    mob = size == "Mobile"
    f = F(None, f"Size={size}, Style={title_style}", d="h", gap=10, pad=[10, 0, 10, 0], w=343 if mob else 640,
          stroke="hairline", sides=[0, 0, 1, 0], cross="center")
    lead = F(f, "Leading", d="h", gap=6, cross="center")
    I(ICON["attach"], lead)
    tx = F(f, "Text", d="v", gap=2, sh="fill")
    st = ("mono-12" if title_style == "Mono" else ("touch-15-strong" if mob else "label-13"))
    t = T(tx, "design-notes.md" if title_style == "Mono" else "Store: orphan branch worktree bootstrap", st, "ink",
          fill=True, maxl=2 if mob else 1)
    d = T(tx, "Added by you · 14 Nov 09:20", "caption-12", "ink-2", fill=True)
    m = T(f, "4 KB", "caption-12", "ink-2")
    trail = F(f, "Trailing", d="h", gap=8, cross="center")
    I(LIB["Status chip"]["Done"], trail)
    c = comp(f)
    tprop(c, "Title", t)
    tprop(c, "Detail", d)
    tprop(c, "Meta", m)
    bprop(c, "Show detail", d, True)
    bprop(c, "Show meta", m, True)
    bprop(c, "Show leading", lead, True)
    bprop(c, "Show trailing", trail, True)
    slot(lead, "Leading")
    slot(trail, "Trailing")
    return c


def kv_row(value, size):
    mob = size == "Mobile"
    f = F(None, f"Kind={value}, Size={size}", d="h", gap=12, pad=[2, 0, 2, 0], w=343 if mob else 320, cross="min")
    k = T(f, "Branch", "caption-12" if not mob else "label-13", "ink-2", w=96 if mob else 120)
    if value == "Slot":
        v = F(f, "Value", d="h", sh="fill")
        I(LIB["Assignee"][("Agent", "Full")], v)
    else:
        v = T(f, "pernix/watch-cursor-replay" if value == "Mono" else "pernix-marketplace",
              "mono-12" if value == "Mono" else "label-13", "ink", fill=True)
    c = comp(f)
    tprop(c, "Key", k)
    if value == "Slot":
        slot(v, "Value")
    else:
        tprop(c, "Value", v)
    return c


def panel(size):
    mob = size == "Mobile"
    f = F(None, f"Size={size}", d="v", gap=12, pad=16 if mob else 20, w=361 if mob else 640, fill="surface",
          stroke="border", r=8)
    hd = F(f, "Header", d="h", gap=8, sh="fill", cross="center")
    t = T(hd, "Dependencies", "heading-14", "ink")
    cnt = F(hd, "Count", d="h", pad=[1, 6, 1, 6], r=999, fill="sunken", cross="center")
    n = T(cnt, "2", "micro-11", "ink-2")
    F(hd, "Spacer", d="h", sh="fill", h=1)
    m = T(hd, "Gate point decides what waits", "caption-12", "ink-2")
    act = F(hd, "Action", d="h", gap=8, cross="center")
    I(LIB["Button"][("Ghost", "Default", "Sm")], act, {"Label": "Add"})
    body = F(f, "Body", d="v", gap=0, sh="fill")
    for title in ("Store: orphan branch worktree bootstrap", "Engine API on two listeners"):
        I(LIB["Row"][(size, "Text")], body, {"Title": title}, fillw=True)
    c = comp(f)
    tprop(c, "Title", t)
    tprop(c, "Count", n)
    tprop(c, "Meta", m)
    bprop(c, "Show header", hd, True)
    bprop(c, "Show action", act, True)
    bprop(c, "Show count", cnt, False)
    bprop(c, "Show meta", m, True)
    slot(act, "Action")
    slot(body, "Body")
    return c


def section_header(size):
    mob = size == "Mobile"
    f = F(None, f"Size={size}", d="v", gap=4, w=361 if mob else 1100)
    top = F(f, "Top", d="h", gap=8, sh="fill", cross="center")
    t = T(top, "Merge permission", "heading-14", "ink")
    cnt = F(top, "Count", d="h", pad=[1, 6, 1, 6], r=999, fill="sunken", cross="center")
    n = T(cnt, "3", "micro-11", "ink-2")
    F(top, "Spacer", d="h", sh="fill", h=1)
    act = F(top, "Action", d="h", gap=8, cross="center")
    I(LIB["Button"][("Primary", "Default", "Sm")], act, {"Label": "Approve 3 merges"})
    d = T(f, "CI is green and QA passed. The foreman merges once you approve.", "caption-12", "ink-2", fill=True)
    c = comp(f)
    tprop(c, "Title", t)
    tprop(c, "Count", n)
    tprop(c, "Description", d)
    bprop(c, "Show count", cnt, True)
    bprop(c, "Show description", d, True)
    bprop(c, "Show action", act, True)
    slot(act, "Action")
    return c


def skeleton(shape):
    w, h, r = {"Line": (240, 10, 3), "Title": (160, 14, 3), "Block": (320, 64, 6), "Circle": (28, 28, 999)}[shape]
    f = F(None, f"Shape={shape}", w=w, h=h, fill="sunken", r=r)
    return comp(f)


def tables():
    pg = page("06.1 Table and list")
    s = sheet(pg, "06.1", "Table and list", "Tables list items outside the board (Needs you, search results, "
              "assignments, history). On mobile every table becomes a list of stacked rows.")
    body = section(s, "Table header · Select", d="v", note="Select adds the select-all checkbox column for tables "
                    "with bulk actions: Off, On, or Mixed when only some rows are chosen.")
    th = {}
    for sel in ("None", "Off", "On", "Mixed"):
        hd = F(None, f"Select={sel}", d="h", gap=16, pad=[0, 16, 0, 16], w=1100, h=36, fill="surface-inset",
               stroke="border", sides=[0, 0, 1, 0], cross="center")
        if sel != "None":
            select_cell(hd, sel, 36)
        for name, w in COLS:
            T(hd, name, "eyebrow-10", "ink-2", w=w, fill=w is None, align="right" if name == "Updated" else None)
        th[sel] = comp(hd)
    LIB["Table header"] = th
    combine(list(th.values()), "Table header", body, cols=1, gap=8)
    body = section(s, "Table row · State × Select", d="v", note="Text properties Id, Title, Updated; slots Status, "
                    "Assignee, Flags. 44 high. Selected adds the 2 px accent bar. Select Off or On adds the row "
                    "checkbox for bulk actions.")
    LIB["Table row"] = {(st, sel): table_row(st, sel) for sel in ("None", "Off", "On")
                        for st in ("Default", "Hover", "Selected")}
    combine(list(LIB["Table row"].values()), "Table row", body, cols=1, gap=8)
    body = section(s, "Table in use", d="v")
    tbl = F(body, "Table", d="v", w=1100, fill="surface", stroke="border", r=8, clip=True)
    I(LIB["Table header"]["None"], tbl)
    rows = [("it_c41d9e2b07", "Watch command with cursor replay", "Specifying", ("Waiting on you", "3h"), "3h ago", "Default"),
            ("it_1c8f5b7e20", "Fix CI cache key on Windows", "PR", ("Waiting on you", "40m"), "41m ago", "Hover"),
            ("it_92fd3a6b18", "Store: orphan branch worktree bootstrap", "Planned", ("Blocked", "1d"), "1d ago", "Selected"),
            ("it_a6e3f20d94", "Engine API on two listeners", "QA", ("Attention", "12m"), "12m ago", "Default")]
    for idt, title, st, (fk, age), up, state in rows:
        r = I(LIB["Table row"][(state, "None")], tbl, {"Id": idt, "Title": title, "Updated": up})
        slot_insert(r, "Status", LIB["Status chip"][st], replace=True)
        slot_insert(r, "Flags", LIB["Flag chip"][fk], {"Age": age}, replace=True)
    body = section(s, "List row (mobile) · State × Select", d="v")
    LIB["List row"] = {(st, sel): list_row(st, sel) for sel in ("None", "Off", "On") for st in ("Default", "Pressed")}
    combine(list(LIB["List row"].values()), "List row", body, cols=2, gap=16)
    body = section(s, "Section header · Size", d="v", note="Heads a group of rows on a page (Needs you groups, "
                    "repos). Text properties Title, Count, Description; slot Action; booleans Show count, Show "
                    "description, Show action.")
    LIB["Section header"] = {z: section_header(z) for z in ("Desktop", "Mobile")}
    combine(list(LIB["Section header"].values()), "Section header", body, cols=1, gap=16)
    body = section(s, "Row · Size × Style", d="v", note="The generic row inside a panel: dependencies, attachments, "
                    "history events, CI checks, context links, rulings, repos. Slots Leading and Trailing; text "
                    "properties Title, Detail, Meta; booleans to hide each part. "
                    "Rows carry a hairline under them. Style Mono for paths, files and repos.")
    LIB["Row"] = {(z, t): row_component(z, t) for z in ("Desktop", "Mobile") for t in ("Text", "Mono")}
    combine(list(LIB["Row"].values()), "Row", body, cols=2, gap=16)
    body = section(s, "Key-value row · Kind × Size", d="v", note="Label and value pairs in a details panel. Kind "
                    "Text, Mono (ids, branches, paths, SHAs) or Slot (an Assignee or chips).")
    LIB["Key-value row"] = {(v, z): kv_row(v, z) for z in ("Desktop", "Mobile") for v in ("Text", "Mono", "Slot")}
    combine(list(LIB["Key-value row"].values()), "Key-value row", body, cols=3, gap=16)
    body = section(s, "Panel · Size", d="v", note="The card that holds a page section: surface, border, r-md. Text "
                    "properties Title, Count, Meta; slots Action and Body; booleans Show header, Show count, Show "
                    "meta. Desktop pads 20, Mobile 16.")
    LIB["Panel"] = {z: panel(z) for z in ("Desktop", "Mobile")}
    combine(list(LIB["Panel"].values()), "Panel", body, cols=2, gap=24)
    body = section(s, "Skeleton · Shape", d="h", note="Loading placeholders on sunken. Resize the instance to the "
                    "text or block it stands for.")
    LIB["Skeleton"] = {z: skeleton(z) for z in ("Line", "Title", "Block", "Circle")}
    combine(list(LIB["Skeleton"].values()), "Skeleton", body, cols=4, gap=24)
    notes("Table and list", [
        ("Rules", ["Columns: Id (mono), Title (fills), Status, Assignee compact, Flags, Updated (relative, right "
                   "aligned). Hide Assignee and Flags below 1024.",
                   "Rows are 44 high with hairline dividers; the table has a border and r-md corners.",
                   "Clicking a row opens the item. Selected rows (keyboard focus, multi-select for bulk actions) "
                   "show accent-25 and the accent bar.",
                   "Needs you is this table sorted oldest first, with a bulk Approve merges action for PR items.",
                   "Mobile: List row with the title on its own line; tapping opens the item.",
                   "Lists of things that are not items (repos, files, events, checks) use Row inside a Panel, and "
                   "label and value pairs use Key-value row."]),
    ])


# ---------------------------------------------------------------- thread
def thread_post(kind, state):
    f = F(None, f"Kind={kind}, State={state}", d="h", gap=10, pad=[12, 12, 12, 12], w=560,
          fill="accent-25" if state == "Unread" else None, r=8, opacity=0.6 if state == "Sending" else None)
    if kind == "System":
        icon_glyph(f, "history", "ink-3")
        body = F(f, "Body", d="v", gap=2, sh="fill")
        t = T(body, "claude moved it_c41d9e2b07 from Specifying to In Progress.", "caption-12", "ink-2", fill=True)
        m = T(body, "14:02 · daemon", "caption-12", "ink-3")
        c = comp(f)
        tprop(c, "Body", t)
        tprop(c, "Meta", m)
        return c
    av = I(LIB["Avatar"][("claude" if kind == "Agent" else "Human", "Md")], f, name="Avatar")
    col_ = F(f, "Content", d="v", gap=4, sh="fill")
    head = F(col_, "Header", d="h", gap=8, sh="fill", cross="center")
    a = T(head, "opus-5.5" if kind == "Agent" else "You", "label-13-strong", "ink")
    m = T(head, "term_8ca9cf · 14:02" if kind == "Agent" else "14:05", "mono-12" if kind == "Agent" else "caption-12",
          "ink-2")
    if kind == "Agent":
        nr = F(head, "No reply", d="h", pad=[1, 6, 1, 6], r=3, fill="sunken")
        T(nr, "No reply needed", "micro-11", "ink-2")
    body = T(col_, "Cursor offsets live in state.db per watcher. A restart replays from the last acknowledged event."
             if kind == "Agent" else "Agreed. Keep the cursor per handle, not per terminal.", "body-14", "ink", fill=True)
    att = F(col_, "Attachments", d="h", gap=8, sh="fill", wrap=True, cgap=8, pad=[4, 0, 0, 0])
    I(LIB["Image thumb"]["Post"], att)
    if state == "Failed":
        er = F(col_, "Error", d="h", gap=6, cross="center")
        icon_glyph(er, "alert", "negative-600")
        T(er, "Not sent.", "caption-12", "negative-600")
        T(er, "Retry", "caption-12", "accent-ink")
    if state == "Sending":
        T(col_, "Sending…", "caption-12", "ink-2")
    c = comp(f)
    tprop(c, "Author", a)
    tprop(c, "Meta", m)
    tprop(c, "Body", body)
    bprop(c, "Show attachments", att, False)
    slot(att, "Attachments")
    if kind == "Agent":
        bprop(c, "No reply needed", nr, True)
        swap(c, "Avatar", av)
    return c


def thread_header(state, size="Desktop"):
    mob = size == "Mobile"
    f = F(None, f"State={state}, Size={size}", d="h" if not mob else "v", gap=10 if not mob else 8,
          pad=[10, 12, 10, 12] if not mob else [12, 16, 12, 16], w=393 if mob else 560, fill="surface-inset",
          stroke="hairline", sides=[0, 0, 1, 0], cross="center" if not mob else "min")
    top = F(f, "Title row", d="h", gap=10, sh="fill", cross="center") if mob else f
    icon_glyph(top, "thread", "ink-2")
    t = T(top, "Where does the watch cursor live?", "heading-14", "ink", fill=True, maxl=1 if not mob else 2)
    meta = F(f, "Meta", d="h", gap=10, sh="fill", cross="center") if mob else f
    turn = age = None
    if state == "Your turn":
        tc = F(meta, "Turn", d="h", gap=5, pad=[2, 8, 2, 7], r=999, fill="flag/waiting-wash", cross="center")
        dot(tc, "flag/waiting-ink", 6)
        T(tc, "Waiting on you", "micro-11", "flag/waiting-ink")
        age = T(tc, "20m", "micro-11", "flag/waiting-ink")
        setp(age, opacity=0.75)
    elif state == "Agent's turn":
        tc = F(meta, "Turn", d="h", gap=5, pad=[2, 8, 2, 7], r=999, stroke="control", fill="surface", cross="center")
        dot(tc, "info-600", 6)
        turn = T(tc, "claude's turn", "micro-11", "ink")
    else:
        tc = F(meta, "Turn", d="h", gap=5, pad=[2, 8, 2, 7], r=999, fill="positive-50", cross="center")
        icon_glyph(tc, "check", "positive-600")
        T(tc, "Resolved", "micro-11", "positive-600")
    n = T(meta, "4 posts", "caption-12", "ink-2")
    if mob:
        F(meta, "Spacer", d="h", sh="fill", h=1)
    b = I(LIB["Button"][("Ghost", "Default", "Sm")], meta, {"Label": "Reopen" if state == "Resolved" else "Resolve"})
    c = comp(f)
    tprop(c, "Title", t)
    tprop(c, "Count", n)
    if turn:
        tprop(c, "Turn", turn)
    if age:
        tprop(c, "Age", age)
    bprop(c, "Show action", b, True)
    return c


def composer(state, size):
    w = 560 if size == "Desktop" else 393
    f = F(None, f"State={state}, Size={size}", d="v", gap=8, pad=12, w=w, fill="surface",
          stroke="border" if size == "Desktop" else None, sides=None, r=8 if size == "Desktop" else 0)
    if state == "Read-only":
        row = F(f, "Sealed", d="h", gap=8, sh="fill", cross="center")
        icon_glyph(row, "lock", "ink-2")
        m = T(row, "This item is Done. Threads are read-only; start a follow-up item to continue.", "caption-12",
              "ink-2", fill=True)
        c = comp(f)
        tprop(c, "Message", m)
        return c
    box, dr, att = sheets_d.composer_box(f, state, size, 72 if size == "Desktop" else 88)
    foot = F(f, "Footer", d="h", gap=8, sh="fill", cross="center")
    nr = I(LIB["Checkbox"][("Off", "Default")], foot, {"Label": "No reply needed"})
    F(foot, "Spacer", d="h", sh="fill", h=1)
    act = F(foot, "Actions", d="h", gap=8, cross="center")
    ready = state in ("Focus", "Preview")
    I(LIB["Button"][("Primary", "Default" if ready else "Disabled", "Md" if size == "Desktop" else "Touch")],
      act, {"Label": "Reply"})
    c = comp(f)
    tprop(c, "Draft", dr)
    bprop(c, "Show no reply", nr, True)
    bprop(c, "Show attachments", att, state in ("Uploading", "Upload failed"))
    slot(act, "Actions")
    slot(att, "Attachments")
    return c


def thread_row(state):
    f = F(None, f"State={state}", d="h", gap=10, pad=[10, 12, 10, 12], w=560,
          fill={"Hover": "fill-hover", "Selected": "accent-25"}.get(state, "surface"), stroke="hairline",
          sides=[0, 0, 1, 0], cross="center")
    if state == "Selected":
        R(f, 2, 40, fill="accent-solid", name="Selected bar")
        setp(f, padding=[10, 12, 10, 0])
    icon_glyph(f, "thread", "ink-2")
    tx = F(f, "Text", d="v", gap=2, sh="fill")
    t = T(tx, "Where does the watch cursor live?", "label-13-strong", "ink", fill=True, maxl=1)
    ex = T(tx, "claude: Cursor offsets live in state.db per watcher…", "caption-12", "ink-2", fill=True, maxl=1)
    if state == "Unread":
        dot(f, "accent-solid", 8, name="Unread")
    fl = F(f, "Flags", d="h", gap=4, cross="center")
    I(LIB["Flag chip"]["Waiting on you"], fl, {"Age": "20m"})
    n = T(f, "4", "mono-12", "ink-2")
    c = comp(f)
    tprop(c, "Title", t)
    tprop(c, "Excerpt", ex)
    tprop(c, "Count", n)
    slot(fl, "Flags")
    bprop(c, "Show flags", fl, True)
    return c


def thread():
    pg = page("06.2 Thread")
    s = sheet(pg, "06.2", "Thread", w=1840, desc="Every top-level comment opens a thread; replies stay inside it. Thread post, "
              "thread header with whose turn it is, reply composer, thread list row and item cite.")
    body = section(s, "Thread post · Kind × State", d="v",
                    note="Text properties Author, Meta, Body (rendered markdown). Agent posts may carry No reply needed "
                         "(boolean). Images posted with the message sit under it: slot Attachments with Image thumb "
                         "Post, shown by Show attachments.")
    LIB["Thread post"] = {}
    for kind in ("Human", "Agent"):
        for st in ("Default", "Unread", "Sending", "Failed"):
            LIB["Thread post"][(kind, st)] = thread_post(kind, st)
    LIB["Thread post"][("System", "Default")] = thread_post("System", "Default")
    combine(list(LIB["Thread post"].values()), "Thread post", body, cols=2, gap=16)
    body = section(s, "Thread header · State × Size", d="v", note="Text properties Title, Count, Turn (whose turn, "
                    "for an agent), Age (how long it has waited on you). Show action hides Resolve or Reopen on a "
                    "frozen thread. Mobile stacks the title over the turn.")
    LIB["Thread header"] = {(st, z): thread_header(st, z) for z in ("Desktop", "Mobile")
                            for st in ("Your turn", "Agent's turn", "Resolved")}
    combine(list(LIB["Thread header"].values()), "Thread header", body, cols=3, gap=12)
    body = section(s, "Reply composer · State × Size", d="v", note="The markdown editor (06.4) with the thread "
                    "footer. Text property Draft (placeholder, source, or rendered text in Preview); slot Actions "
                    "(Reply, or Post for a new thread); slot Attachments with Show attachments for images being "
                    "uploaded; Show no reply hides the No reply needed checkbox. Read-only has text property Message.")
    LIB["Composer"] = {(st, z): composer(st, z) for z in ("Desktop", "Mobile")
                       for st in ("Default", "Focus", "Preview", "Uploading", "Upload failed", "Read-only")}
    combine(list(LIB["Composer"].values()), "Composer", body, cols=3, gap=16)
    body = section(s, "Thread row · State", d="v", note="One row per thread in the Threads tab, newest activity "
                    "first. Slot Flags (Waiting on you, or a turn chip) with Show flags; Selected marks the open "
                    "thread.")
    LIB["Thread row"] = {st: thread_row(st) for st in ("Default", "Hover", "Unread", "Selected")}
    combine(list(LIB["Thread row"].values()), "Thread row", body, cols=1, gap=12)
    body = section(s, "Item cite", d="h")
    f = F(None, "Item cite", d="h", gap=4, pad=[1, 6, 1, 4], r=3, fill="accent-50", cross="center")
    icon_glyph(f, "link", "accent-ink")
    t = T(f, "it_92fd3a6b18", "mono-12", "accent-ink")
    c = comp(f)
    tprop(c, "Id", t)
    LIB["Item cite"] = c
    cmd("node.reparent", {"ids": [f], "parent": body})
    body = section(s, "Assembled thread", d="v")
    th = F(body, "Thread", d="v", w=560, fill="surface", stroke="border", r=8, clip=True)
    I(LIB["Thread header"][("Your turn", "Desktop")], th, fillw=True)
    posts = F(th, "Posts", d="v", gap=0, pad=[4, 4, 4, 4], sh="fill")
    I(LIB["Thread post"][("Human", "Default")], posts, {"Body": "Where should the watch cursor live: state.db or "
                                                        "the item files?"}, fillw=True)
    I(LIB["Thread post"][("Agent", "Default")], posts, {"No reply needed": False}, fillw=True)
    I(LIB["Thread post"][("System", "Default")], posts, fillw=True)
    I(LIB["Composer"][("Default", "Desktop")], th, fillw=True)
    notes("Thread", [
        ("Rules", ["A new comment always opens a new thread with a title; replies never start threads.",
                   "Whose turn: after a post, the turn passes to the other side unless the post is marked No reply "
                   "needed. Your turn raises the Waiting on you flag on the item, with its age.",
                   "Resolve closes a thread for everyone; anyone may reopen it until the item is Done.",
                   "Retries are idempotent: a retried post never appears twice. Failed posts keep their text and "
                   "offer Retry.",
                   "A thread belongs to one item and may cite others with the Item cite.",
                   "System posts record transitions inside threads only when the transition answered the thread.",
                   "Done and Abandoned freeze threads: the composer renders Read-only."]),
    ])


# ---------------------------------------------------------------- markdown
def md_block(parent, w=720):
    d = F(parent, "Markdown sample", d="v", gap=14, pad=32, w=w, fill="surface", stroke="border", r=8)
    T(d, "Design: watch command", "md-h1", "ink", fill=True)
    p = T(d, "Agents run pernix watch and get one line per change they did not make. The watch never polls and "
          "never uses orca terminal send.", "body-14", "ink", fill=True)
    T(d, "Cursor and replay", "md-h2", "ink", fill=True)
    T(d, "Each watcher keeps a durable cursor. A re-arm or a daemon restart replays exactly what it missed.",
      "body-14", "ink", fill=True)
    lst = F(d, "List", d="v", gap=4, pad=[0, 0, 0, 4], sh="fill")
    for li in ("Events coalesce per item.", "Heartbeats never wake anyone.", "Mail lines come from the Orca socket."):
        T(lst, "•  " + li, "body-14", "ink", fill=True)
    T(d, "Tasks", "md-h3", "ink", fill=True)
    tasks = F(d, "Task list", d="v", gap=6, sh="fill")
    for val, li in (("On", "1. Subscription store and cursor"), ("On", "2. Self-exclusion by handle"),
                    ("Off", "3. --agy forwarding")):
        I(LIB["Checkbox"][(val, "Default")], tasks, {"Label": li})
    inl = F(d, "Inline", d="h", gap=4, cross="center", sh="fill", wrap=True, cgap=4)
    T(inl, "Run", "body-14", "ink")
    ic = F(inl, "Inline code", d="h", pad=[1, 5, 1, 5], r=3, fill="sunken")
    T(ic, "pernix watch --json", "mono-12", "ink")
    T(inl, "or read the", "body-14", "ink")
    T(inl, "storage report", "body-14", "accent-ink", deco="underline")
    T(inl, "and see", "body-14", "ink")
    I(LIB["Item cite"], inl, {"Id": "it_92fd3a6b18"})
    code = F(d, "Code block", d="v", pad=[12, 14, 12, 14], sh="fill", fill="surface-inset", stroke="border", r=6)
    T(code, "$ pernix watch --item it_c41d9e2b07\nit_c41d9e2b07 thread t_02 reply by you\n"
            "it_c41d9e2b07 doc design approved by foreman", "mono-13", "ink", fill=True)
    q = F(d, "Quote", d="h", gap=12, sh="fill")
    R(q, 3, 44, fill="control", name="Bar")
    T(q, "Replays are exact: a watcher never sees an event twice or misses one.", "body-14", "ink-2", fill=True)
    tb = F(d, "Table", d="v", sh="fill", stroke="border", r=6, clip=True)
    for i, (a, b) in enumerate((("Gate point", "Meaning"), ("until start", "Blocks starting the item"),
                                ("until implement", "Blocks In Progress"), ("until merge", "Blocks the merge"))):
        row = F(tb, "Row", d="h", gap=16, pad=[8, 12, 8, 12], sh="fill", fill="surface-inset" if i == 0 else None,
                stroke="hairline" if i < 3 else None, sides=[0, 0, 1, 0] if i < 3 else None)
        T(row, a, "label-13-strong" if i == 0 else "mono-12", "ink", w=180)
        T(row, b, "label-13-strong" if i == 0 else "label-13", "ink", fill=True)
    return d


def code_block():
    f = F(None, "Code block", d="v", pad=[12, 14, 12, 14], w=640, fill="surface-inset", stroke="border", r=6)
    t = T(f, "$ pernix watch --item it_c41d9e2b07", "mono-13", "ink", fill=True)
    c = comp(f)
    tprop(c, "Code", t)
    return c


def quote_block():
    f = F(None, "Quote", d="h", gap=12, w=640)
    R(f, 3, 22, fill="control", name="Bar")
    t = T(f, "Keep the cursor per handle, not per terminal.", "body-14", "ink-2", fill=True)
    c = comp(f)
    tprop(c, "Text", t)
    return c


DOC_STATES = {  # state: (pip, record, record ink)
    "Missing": ("Missing", "Not written yet. The assignee writes it in Specifying.", "ink-2"),
    "Draft": ("Draft", "Being written by claude · last edit 20m ago", "ink-2"),
    "Pending review": ("Pending review", "Submitted by claude · 3h ago · waits for you", "ink-2"),
    "Approved": ("Approved", "Approved by you · 14 Nov 14:05 · in the UI · hash 4e1b9c0", "ink-2"),
    "Changes requested": ("Changes requested", "You asked for changes · 2h ago · see the thread", "negative-600"),
    "Changed after approval": ("Draft", "Edited after approval · back to Draft · approval kept in history",
                               "caution-600"),
}


def doc_header(state, doc, size):
    mob = size == "Mobile"
    pst, rec, rink = DOC_STATES[state]
    f = F(None, f"State={state}, Doc={doc}, Size={size}", d="h" if not mob else "v", gap=12,
          pad=[12, 16, 12, 16], w=361 if mob else 720, fill="surface", stroke="border", r=8,
          cross="center" if not mob else "min")
    top = F(f, "Doc", d="h", gap=12, sh="fill", cross="center")
    fill, stroke, pink, dash = {"Missing": (None, "control", "ink-3", [2, 2]),
                                "Draft": ("sunken", "control", "ink-2", None),
                                "Pending review": ("caution-50", "caution-600", "caution-600", None),
                                "Approved": ("positive-600", None, "on-solid", None),
                                "Changes requested": ("negative-50", "negative-600", "negative-600", None)}[pst]
    p = F(top, "Pip", d="h", w=18, h=18, r=3, fill=fill, stroke=stroke, dash=dash, main="center", cross="center")
    T(p, doc[0], "micro-11", pink, align="center")
    tx = F(top, "Text", d="v", gap=2, sh="fill")
    T(tx, doc, "heading-14", "ink")
    r = T(tx, rec, "caption-12", rink, fill=True)
    act = F(f, "Actions", d="h" if not mob else "v", gap=8, sh="fill" if mob else None)
    if state == "Pending review":
        for a in ((f"Approve {doc.lower()}", "Request changes") if mob else ("Request changes", f"Approve {doc.lower()}")):
            b = I(LIB["Button"][("Primary" if a.startswith("Approve") else "Secondary", "Default",
                                 "Touch" if mob else "Sm")], act, {"Label": a})
            if mob:
                setp(b, sizingH="fill")
    c = comp(f)
    tprop(c, "Record", r)
    slot(act, "Actions")
    bprop(c, "Show actions", act, state == "Pending review")
    return c


def markdown():
    pg = page("06.3 Markdown")
    s = sheet(pg, "06.3", "Markdown", w=2400, desc="How descriptions, Spec docs (Requirements, Design, Tasks), review and QA "
              "reports and thread posts render. Markdown is sanitized and rendered by the daemon; the UI only styles it.")
    body = section(s, "Content styles", d="h", gap=40)
    md_block(body)
    legend = F(body, "Legend", d="v", gap=10, w=520)
    for k, v in (("# Heading", "Pernix/md-h1, 22/30, 24 above, 8 below"),
                 ("## Heading", "Pernix/md-h2, 18/26, 20 above"), ("### Heading", "Pernix/md-h3, 15/22, 16 above"),
                 ("Paragraph, lists", "Pernix/body-14, 22 line height, 14 between blocks, list indent 4 + bullet"),
                 ("- [x] task", "Checkbox On/Off, read-only in rendered docs; live progress on the Tasks doc"),
                 ("`code`", "mono-12 on sunken, r-xs"), ("```block```", "mono-13 on surface-inset, border, r-sm"),
                 ("> quote", "3 px control bar, ink-2 text"), ("[link](…)", "accent-ink, underlined"),
                 ("it_… mention", "Item cite chip, opens the item"), ("| table |", "Table borders, header on "
                                                                          "surface-inset")):
        row = F(legend, k, d="h", gap=12, sh="fill")
        T(row, k, "mono-12", "ink", w=150)
        T(row, v, "caption-12", "ink-2", fill=True)
    body = section(s, "Code block and Quote", d="h", gap=24, note="Text properties Code and Text. Use them inside "
                    "rendered markdown; a doc's content never quotes rulings or rules as decoration.")
    LIB["Code block"] = code_block()
    LIB["Quote"] = quote_block()
    cmd("node.reparent", {"ids": [LIB["Code block"], LIB["Quote"]], "parent": body})
    body = section(s, "Doc header (Spec docs) · State × Doc × Size", d="v",
                    note="Sits above a rendered Spec doc: the doc's pip and name, the approval record (text property "
                         "Record) and the actions the viewer may take (slot Actions, shown only while the doc waits "
                         "for you). The record names who approves: you, or the foreman for a doc in Auto Approve. "
                         "Approved verbally is Approved with the quote in the record.")
    dh = {(st, doc, z): doc_header(st, doc, z) for z in ("Desktop", "Mobile") for doc in ("Requirements", "Design", "Tasks")
          for st in DOC_STATES}
    LIB["Doc header"] = dh
    combine(list(dh.values()), "Doc header", body, cols=3, gap=12)
    notes("Markdown", [
        ("Rules", ["Rendered markdown is 720 max wide on desktop and full width minus 16 px gutters on mobile.",
                   "Code blocks scroll horizontally; they never wrap.",
                   "Links open in a new tab. Item ids become Item cites automatically.",
                   "Images and attachments render inline up to 720 wide with a caption from the alt text."]),
        ("Spec docs", ["Approval is sequential: Requirements, then Design, then Tasks. A later doc shows no "
                       "actions and says what it waits for until the earlier doc is approved.",
                       "A doc in the Auto Approve set is approved by the foreman after it reads it; its record says "
                       "Waits for the foreman, never waits for you, and it shows no actions. A doc outside the set "
                       "waits for you with Request changes and Approve.",
                       "Verbal approval through the foreman records the quote, shown in the header.",
                       "An edit to an approved doc resets it to Draft and says so in the header."]),
    ])


# ---------------------------------------------------------------- dialogs
def dialog_shell(size):
    w = 400 if size == "Sm" else 560
    f = F(None, f"Size={size}", d="v", w=w, fill="surface", stroke="border", r=12, shadow="shadow-3", clip=True)
    hd = F(f, "Header", d="h", gap=12, pad=[20, 16, 8, 24], sh="fill")
    tx = F(hd, "Text", d="v", gap=4, sh="fill")
    t = T(tx, "Abandon it_92fd3a6b18?", "heading-16", "ink", fill=True)
    ds = T(tx, "The item becomes read-only. Its threads freeze and its assignment ends.", "body-14", "ink-2", fill=True)
    cl = F(hd, "Close", d="h", w=28, h=28, r=6, main="center", cross="center")
    icon_glyph(cl, "close", "ink-2")
    bd = F(f, "Body", d="v", gap=12, pad=[8, 24, 20, 24], sh="fill")
    T(bd, "Body slot", "caption-12", "ink-3")
    ft = F(f, "Footer", d="h", gap=8, pad=[12, 24, 12, 24], sh="fill", fill="surface-inset", stroke="border",
           sides=[1, 0, 0, 0], main="max", cross="center")
    I(LIB["Button"][("Secondary", "Default", "Md")], ft, {"Label": "Cancel"})
    I(LIB["Button"][("Primary", "Default", "Md")], ft, {"Label": "Confirm"})
    c = comp(f)
    tprop(c, "Heading", t)
    tprop(c, "Summary", ds)
    slot(bd, "Body")
    slot(ft, "Footer")
    return c


def paragraph(style):
    st, ink = {"Body": ("body-14", "ink-2"), "Label": ("label-13", "ink"), "Strong": ("label-13-strong", "ink"),
               "Caption": ("caption-12", "ink-2"), "Mono": ("mono-12", "ink-2")}[style]
    f = F(None, f"Style={style}", d="h", w=360)
    t = T(f, "claude's assignment ends with reason dropped. The branch and its pushed commits stay."
          if style != "Mono" else "it_92fd3a6b18 · Planned", st, ink, fill=True)
    c = comp(f)
    tprop(c, "Text", t)
    return c


def check_row(res, size):
    f = F(None, f"Result={res}, Size={size}", d="h", gap=8, w=360, cross="min")
    icon_glyph(f, "check" if res == "Pass" else "close", "positive-600" if res == "Pass" else "negative-600")
    t = T(f, "Requirements, Design and Tasks approved" if res == "Pass" else "An assignee. Start it from Planned, "
          "or assign it first.", "label-13" if size == "Md" else "body-14", "ink" if res == "Pass" else "negative-600",
          fill=True)
    c = comp(f)
    tprop(c, "Text", t)
    return c


def precondition(parent, ok, text):
    row = F(parent, "Precondition", d="h", gap=8, sh="fill", cross="min")
    icon_glyph(row, "check" if ok else "close", "positive-600" if ok else "negative-600")
    T(row, text, "label-13", "ink" if ok else "negative-600", fill=True)


def dialogs():
    pg = page("07.1 Dialogs")
    s = sheet(pg, "07.1", "Dialogs", "Dialog shell · Size, and the transition dialogs built from it: abandon with "
              "reason, override with reason, failed preconditions, confirm a backward move.")
    body = section(s, "Dialog · Size", d="h", gap=24, note="Text properties Heading, Summary; slots Body and "
                    "Footer. Sm 400 for confirms, Md 560 for forms.")
    LIB["Dialog"] = {z: dialog_shell(z) for z in ("Sm", "Md")}
    combine(list(LIB["Dialog"].values()), "Dialog", body, cols=2, gap=24)
    body = section(s, "Paragraph · Style", d="v", note="Plain text for Body slots of dialogs, sheets and panels "
                    "(text property Text). Set the instance to fill the slot width.")
    LIB["Paragraph"] = {st: paragraph(st) for st in ("Body", "Label", "Strong", "Caption", "Mono")}
    combine(list(LIB["Paragraph"].values()), "Paragraph", body, cols=5, gap=16)
    body = section(s, "Check row · Result × Size", d="v", note="One precondition the daemon checked, pass or fail "
                    "(text property Text). Touch uses body-14 for sheets.")
    LIB["Check row"] = {(r, z): check_row(r, z) for z in ("Md", "Touch") for r in ("Pass", "Fail")}
    combine(list(LIB["Check row"].values()), "Check row", body, cols=2, gap=16)
    body = section(s, "Transition dialogs", d="h", gap=24, wrap=True)

    def example(title, desc, size, fill_body, primary, kind="Primary", disabled=False):
        w = 400 if size == "Sm" else 560
        f = F(body, title, d="v", w=w, fill="surface", stroke="border", r=12, shadow="shadow-3", clip=True)
        hd = F(f, "Header", d="h", gap=12, pad=[20, 16, 8, 24], sh="fill")
        tx = F(hd, "Text", d="v", gap=4, sh="fill")
        T(tx, title, "heading-16", "ink", fill=True)
        T(tx, desc, "body-14", "ink-2", fill=True)
        cl = F(hd, "Close", d="h", w=28, h=28, r=6, main="center", cross="center")
        icon_glyph(cl, "close", "ink-2")
        bd = F(f, "Body", d="v", gap=12, pad=[8, 24, 20, 24], sh="fill")
        fill_body(bd)
        ft = F(f, "Footer", d="h", gap=8, pad=[12, 24, 12, 24], sh="fill", fill="surface-inset", stroke="border",
               sides=[1, 0, 0, 0], main="max", cross="center")
        if primary != "Got it":  # an information-only dialog has a single button
            I(LIB["Button"][("Secondary", "Default", "Md")], ft, {"Label": "Cancel"})
        I(LIB["Button"][(kind, "Disabled" if disabled else "Default", "Md")], ft, {"Label": primary})

    def abandon(bd):
        I(LIB["Textarea"][("Filled", "Md")], bd, {"Label": "Reason", "Value": "Superseded by it_c41d9e2b07, which "
                                                  "covers the cursor work.", "Helper": "Required. Kept in history."},
          fillw=True)
        I(LIB["Select"][("Filled", "Md")], bd, {"Label": "Superseded by (optional)", "Value": "it_c41d9e2b07 · Watch "
                                                "command", "Helper": "Links the two items."}, fillw=True)
    example("Abandon it_92fd3a6b18?", "It becomes read-only. Threads freeze and the assignment ends.", "Md", abandon,
            "Abandon item", "Danger")

    def override(bd):
        n = F(bd, "Context", d="v", gap=6, pad=12, sh="fill", fill="caution-50", r=8)
        T(n, "Code Review rejected this item 3 times. The round cap hands it to the foreman.", "label-13",
          "caution-600", fill=True)
        I(LIB["Textarea"][("Default", "Md")], bd, {"Label": "Reason", "Value": "Why pass the cap?",
                                                   "Helper": "Required. Shown in history with your name."}, fillw=True)
    example("Override the round cap", "Lets it_6f12b9d470 enter Code Review round 4.", "Md", override,
            "Override", "Danger", disabled=True)

    def failed(bd):
        T(bd, "Moving it_92fd3a6b18 to In Progress needs:", "label-13-strong", "ink", fill=True)
        precondition(bd, True, "Requirements, Design and Tasks approved")
        precondition(bd, False, "An assignee. Start it from Planned, or assign it first.")
        precondition(bd, False, "it_e2d94a0c6b merged (dependency, until implement)")
    example("Can't move to In Progress", "The daemon rejected the move. Nothing changed.", "Sm", failed, "Got it")

    def back(bd):
        I(LIB["Assignee"][("Agent", "Full")], bd)
        T(bd, "claude's assignment ends with reason dropped. The branch and its pushed commits stay.", "label-13",
          "ink-2", fill=True)
    example("Move back to Planned?", "This drops the current assignment.", "Sm", back, "Move to Planned")

    body = section(s, "Dialog over the app", d="h", note="Scrim covers the whole viewport; the dialog centres and "
                    "traps focus. Escape and the close button cancel.")
    fr = F(body, "Viewport", d="v", w=960, h=420, fill="canvas", r=8, stroke="border", main="center", cross="center",
           clip=True)
    sc = R(fr, 960, 420, fill="scrim", name="Scrim")
    setp(sc, absolute=True, x=0, y=0)
    I(LIB["Dialog"]["Sm"], fr)
    notes("Dialogs", [
        ("Actor rules per transition", [
            "Abandon: you, or the foreman for items it created that nobody approved, or any item with the human's quoted words. Reason required.",
            "Override (round cap or a rule with an override path): you or the foreman. Reason required; "
            "the primary stays disabled until a reason is typed.",
            "Move back to Planned or Draft: you or the foreman. Confirms because it ends an assignment.",
            "Failed precondition: shown when the daemon rejects a move; lists every precondition with pass or fail."]),
        ("Rules", ["One primary in the footer, right-aligned; Cancel to its left. Danger only for destructive acts.",
                   "Dialogs never stack. A dialog that needs a choice from a list opens a menu, not a second dialog.",
                   "Mobile renders every dialog as a bottom sheet (sheet 07.2) with stacked full-width buttons."]),
    ])


# ---------------------------------------------------------------- bottom sheets
def sheet_shell(parent, title, body_fn, primary=None, secondary=None, name="Bottom sheet", desc=None):
    f = F(parent, name, d="v", w=393, fill="surface", r=12, shadow="shadow-3", clip=True)
    setp(f, cornerRadius=[12, 12, 0, 0])
    hd = F(f, "Handle", d="h", pad=[8, 0, 4, 0], sh="fill", main="center")
    R(hd, 36, 4, fill="control", r=2, name="Grip")
    tr = F(f, "Title row", d="h", gap=8, pad=[4, 8, 8, 16], sh="fill", cross="center")
    tx = F(tr, "Text", d="v", gap=2, sh="fill")
    t = T(tx, title, "heading-16", "ink", fill=True)
    ds = T(tx, desc or "One line on what happens.", "body-14", "ink-2", fill=True)
    if desc is None and name != "Bottom sheet":
        setp(ds, visible=False)
    cb = F(tr, "Close", d="h", w=44, h=44, r=6, main="center", cross="center")
    icon_glyph(cb, "close", "ink-2")
    bd = F(f, "Body", d="v", gap=16, pad=[4, 16, 16, 16], sh="fill")
    body_fn(bd)
    ft = F(f, "Footer", d="v", gap=8, pad=[12, 16, 0, 16], sh="fill", stroke="border", sides=[1, 0, 0, 0])
    if primary:
        I(LIB["Button"][("Primary", "Default", "Touch")], ft, {"Label": primary}, fillw=True)
        if secondary:
            I(LIB["Button"][("Secondary", "Default", "Touch")], ft, {"Label": secondary}, fillw=True)
    else:
        setp(ft, visible=False)
    F(f, "Safe area", sh="fill", h=34)
    return f, t, bd, ds, ft


def move_target(st, state):
    k = st.lower().replace(" ", "-")
    ok = state == "Allowed"
    r = F(None, f"Status={st}, State={state}", d="h", gap=10, pad=[8, 8, 8, 8], w=361, r=6, cross="center",
          fill="surface" if ok else "surface-inset")
    setp(r, minHeight=52)
    swatch(r, f"status/{k}-ink" if ok else "ink-disabled", 8)
    tx = F(r, "Text", d="v", gap=1, sh="fill")
    T(tx, st, "touch-15-strong", "ink" if ok else "ink-disabled")
    rule = T(tx, "Reopens scope" if ok else "Needs an assignee", "caption-12", "ink-2" if ok else "ink-disabled",
             fill=True)
    icon_glyph(r, "chevron-right" if ok else "lock", "ink-2" if ok else "ink-disabled")
    c = comp(r)
    tprop(c, "Rule", rule)
    return c


def phone(parent, name):
    fr = F(parent, name, d="v", w=393, h=852, fill="canvas", main="max", clip=True, r=12, stroke="border")
    sc = R(fr, 393, 852, fill="scrim", name="Scrim")
    setp(sc, absolute=True, x=0, y=0)
    return fr


def bottom_sheets():
    pg = page("07.2 Bottom sheets")
    s = sheet(pg, "07.2", "Bottom sheets", "Mobile replaces popovers, menus and dialogs with bottom sheets. Sheet "
              "shell, then the select sheet, the filter sheet, the move-to sheet and a confirm sheet, each at 393 wide.")
    body = section(s, "Bottom sheet shell", d="h", note="Grip, Heading with close, optional Summary, Body slot, "
                    "and a Footer slot for stacked Touch buttons (primary or danger on top), above the 34 px safe "
                    "area. Booleans Show summary and Show footer. Hosts name their texts Heading and Summary so "
                    "they never pass a Title or Description to the instances in their slots. Top corners r-lg.")
    f, t, bd, ds, ft = sheet_shell(None, "Sheet title", lambda b: T(b, "Body slot", "caption-12", "ink-3"),
                                   "Primary action", "Secondary action")
    c = comp(f)
    tprop(c, "Heading", t)
    tprop(c, "Summary", ds)
    bprop(c, "Show summary", ds, False)
    bprop(c, "Show footer", ft, True)
    slot(bd, "Body")
    slot(ft, "Footer")
    LIB["Bottom sheet"] = c
    cmd("node.reparent", {"ids": [f], "parent": body})
    body = section(s, "Move target · Status × State", d="v", note="One row of the Move to… sheet (text property "
                    "Rule: what the move does, or why it is locked).")
    mt = {(st, sa): move_target(st, sa) for st in STATUS for sa in ("Allowed", "Locked")}
    LIB["Move target"] = mt
    combine(list(mt.values()), "Move target", body, cols=3, gap=12)
    body = section(s, "In use", d="h", gap=32, wrap=True)

    def select_body(b):
        for lab, st in (("claude", "Selected"), ("opencode", "Default"), ("antigravity", "Default"), ("codex", "Default")):
            I(LIB["Menu item"][("Single", st, "Touch")], b, {"Label": lab, "Meta": ""}, fillw=True)
        setp(b, gap=2)
    sheet_shell(phone(body, "Select sheet"), "Agent", select_body)

    def filter_body(b):
        I(LIB["Multi-select"][("Filled", "Touch")], b, {"Label": "Project", "Helper": "Orca projects."}, fillw=True)
        I(LIB["Multi-select"][("Default", "Touch")], b, {"Label": "Repo", "Value": "All repos", "Helper": "Repos of the chosen projects."},
          fillw=True)
        row = F(b, "Mine", d="h", gap=12, sh="fill", cross="center")
        tx = F(row, "Text", d="v", gap=2, sh="fill")
        T(tx, "Mine", "touch-15-strong", "ink")
        T(tx, "Assigned to you or waiting on you.", "caption-12", "ink-2", fill=True)
        I(LIB["Toggle"][("On", "Default", "Touch")], row)
        T(b, "Type", "label-13-strong", "ink")
        ty = F(b, "Type", d="h", gap=8, sh="fill")
        I(LIB["Filter chip"][("Toggle", "Applied")], ty, {"Label": "Spec"})
        I(LIB["Filter chip"][("Toggle", "Default")], ty, {"Label": "One-Off"})
    sheet_shell(phone(body, "Filter sheet"), "Filters", filter_body, "Show 6 items", "Reset filters")

    def move_body(b):
        T(b, "it_92fd3a6b18 · Planned", "mono-12", "ink-2")
        for st, ok, why in (("Draft", True, "Reopens scope"), ("Specifying", False, "Needs an assignee"),
                            ("In Progress", False, "Spec items pass Specifying first"),
                            ("Abandoned", True, "Asks for a reason")):
            k = st.lower().replace(" ", "-")
            r = F(b, st, d="h", gap=10, pad=[0, 8, 0, 8], h=52, sh="fill", r=6, cross="center",
                  fill="surface" if ok else "surface-inset")
            swatch(r, f"status/{k}-ink" if ok else "ink-disabled", 8)
            tx = F(r, "Text", d="v", gap=1, sh="fill")
            T(tx, st, "touch-15-strong", "ink" if ok else "ink-disabled")
            T(tx, why, "caption-12", "ink-2" if ok else "ink-disabled", fill=True)
            icon_glyph(r, "chevron-right" if ok else "lock", "ink-2" if ok else "ink-disabled")
        setp(b, gap=4)
    sheet_shell(phone(body, "Move sheet"), "Move to…", move_body)

    def confirm_body(b):
        T(b, "claude's assignment ends with reason dropped. The branch and its pushed commits stay.", "body-14",
          "ink-2", fill=True)
    sheet_shell(phone(body, "Confirm sheet"), "Move back to Planned?", confirm_body, "Move to Planned", "Cancel")
    notes("Bottom sheets", [
        ("Rules", ["Every select, menu, filter popover and dialog becomes a bottom sheet under 640 px.",
                   "Sheets open to content height, up to 90 % of the viewport, then the body scrolls under a sticky "
                   "title and footer.",
                   "Dismiss: close button, tap on the scrim, or drag the grip down. A sheet with unsaved input asks "
                   "before closing.",
                   "Footer buttons stack full width, primary on top; the footer sits above the safe area.",
                   "Move to… lists every status in lifecycle order; disallowed targets stay visible, locked, with "
                   "the rule as the second line."]),
    ])


# ---------------------------------------------------------------- popovers, tooltips, toasts, banners
def toast(tone):
    tok, icon = {"Success": ("positive-600", "check"), "Error": ("negative-600", "alert"),
                 "Info": ("info-600", "info")}[tone]
    f = F(None, f"Tone={tone}", d="h", gap=10, pad=[10, 10, 10, 14], w=360, fill="surface", stroke="border", r=8,
          shadow="shadow-2", cross="center")
    icon_glyph(f, icon, tok)
    t = T(f, {"Success": "Design approved. Tasks is next.", "Error": "Couldn't reach pernixd. Nothing changed.",
              "Info": "Start requested. The foreman will pick it up."}[tone], "label-13", "ink", fill=True)
    act = F(f, "Action", d="h", cross="center")
    I(LIB["Button"][("Ghost", "Default", "Sm")], act, {"Label": "Retry" if tone == "Error" else "Undo"
                                                       if tone == "Success" else "View"})
    c = comp(f)
    tprop(c, "Message", t)
    slot(act, "Action")
    bprop(c, "Show action", act, True)
    return c


def banner(tone, size="Desktop"):
    spec = {"Info": ("info-50", "info-600", "info", "Edited on two machines",
                     "Kept the title from mac-studio at 14:05. The other value is in history."),
            "Warning": ("caution-50", "caution-600", "alert", "Paused by fleet pause",
                        "Last pushed 4e1b9c0. Resume from the foreman."),
            "Error": ("negative-50", "negative-600", "alert", "Can't reach pernixd",
                      "Showing data from 14:02. Changes are off until it reconnects."),
            "Success": ("positive-50", "positive-600", "check", "Merged",
                        "PR #41 merged into main. Cleanup is running."),
            "Sealed": ("sunken", "ink-2", "seal", "Done · sealed 14 Nov",
                       "This item is read-only. Start a follow-up item to continue.")}[tone]
    wash, ink, icon, title, body = spec
    mob = size == "Mobile"
    f = F(None, f"Tone={tone}, Size={size}", d="h", gap=10, pad=[12, 12, 12, 14], w=361 if mob else 720, fill=wash,
          r=8, cross="min")
    icon_glyph(f, icon, ink)
    tx = F(f, "Text", d="v", gap=2 if not mob else 8, sh="fill")
    t = T(tx, title, "label-13-strong", ink, fill=True)
    b = T(tx, body, "label-13", "ink", fill=True)
    act = F(tx if mob else f, "Action", d="h")
    I(LIB["Button"][("Secondary", "Default", "Sm")], act, {"Label": {"Error": "Retry", "Info": "View history",
                                                                    "Warning": "Open project", "Success": "Open PR",
                                                                    "Sealed": "New follow-up"}[tone]})
    c = comp(f)
    tprop(c, "Title", t)
    tprop(c, "Body", b)
    slot(act, "Action")
    bprop(c, "Show action", act, True)
    return c


def feedback():
    pg = page("07.3 Popovers, tooltips, toasts")
    s = sheet(pg, "07.3", "Popovers, tooltips, toasts", "Floating surfaces on desktop. All use shadow-2 and r-lg "
              "(tooltips r-sm).")
    body = section(s, "Tooltip · Placement", d="h", gap=24)
    tt = {}
    for pl in ("Top", "Bottom"):
        f = F(None, f"Placement={pl}", d="v", cross="center")
        if pl == "Bottom":
            V(F(f, "Arrow", w=12, h=6), "M0 6 L6 0 L12 6 Z", "ink", filled=True)
        bx = F(f, "Box", d="h", pad=[6, 10, 6, 10], r=6, fill="ink")
        t = T(bx, "Needs an assignee before In Progress.", "caption-12", "canvas")
        if pl == "Top":
            V(F(f, "Arrow", w=12, h=6), "M0 0 L12 0 L6 6 Z", "ink", filled=True)
        c = comp(f)
        tprop(c, "Text", t)
        tt[pl] = c
    LIB["Tooltip"] = tt
    combine(list(tt.values()), "Tooltip", body, cols=2, gap=24)
    body = section(s, "Popover", d="h", gap=24, note="The menu popover from 02.3 is the main popover. A content "
                    "popover holds a short read-only panel, here a dependency's detail.")
    pop = F(None, "Popover", d="v", gap=10, pad=16, w=320, fill="surface", stroke="border", r=12, shadow="shadow-2")
    row = F(pop, "Top", d="h", gap=8, sh="fill", cross="center")
    T(row, "it_e2d94a0c6b", "mono-12", "ink-2")
    I(LIB["Status chip"]["In Progress"], row)
    t = T(pop, "Model rules and transitions", "heading-14", "ink", fill=True)
    T(pop, "Blocks this item until implement: In Progress waits for it to merge.", "caption-12", "ink-2", fill=True)
    I(LIB["Assignee"][("Agent", "Compact")], pop)
    c = comp(pop)
    tprop(c, "Title", t)
    LIB["Popover"] = c
    cmd("node.reparent", {"ids": [pop], "parent": body})
    body = section(s, "Toast · Tone", d="v", note="Bottom right on desktop, above the tab bar on mobile. Auto-hide "
                    "after 5 s except Error, which stays until dismissed. Slot Action with Show action: a toast "
                    "that only reports (Reconnecting) has no action.")
    LIB["Toast"] = {t: toast(t) for t in ("Success", "Error", "Info")}
    combine(list(LIB["Toast"].values()), "Toast", body, cols=3, gap=16)
    notes("Popovers, tooltips, toasts", [
        ("Rules", ["Tooltips name a rule or an icon; one line, no actions. Every disabled control that blocks a "
                   "transition has one.",
                   "Toasts confirm what the daemon did; they never ask a question. One at a time, newest replaces.",
                   "Popovers open on click, close on Escape or click outside. On mobile they become bottom sheets."]),
    ])

    pg = page("08.1 Banners")
    s = sheet(pg, "08.1", "Banners", "Inline banners sit at the top of the area they talk about: the board, or the "
              "item page under its header. Tone × content, with an Action slot.")
    body = section(s, "Banner · Tone × Size", d="v", note="Text properties Title, Body; slot Action with Show "
                    "action. Desktop keeps the action at the right; Mobile (361, inside 16 px gutters) puts it under "
                    "the text.")
    LIB["Banner"] = {(t, z): banner(t, z) for z in ("Desktop", "Mobile")
                     for t in ("Info", "Warning", "Error", "Success", "Sealed")}
    combine(list(LIB["Banner"].values()), "Banner", body, cols=1, gap=12)
    body = section(s, "Item notices built from Banner", d="v")
    for tone, title, txt, act in (
            ("Error", "Tampered after sealing", "2 files differ from the seal: item.md, threads/t_02.jsonl.",
             "Show changes"),
            ("Sealed", "Abandoned by you · 15 Nov", "“Superseded by it_c41d9e2b07.” This item is read-only.",
             "Open it_c41d9e2b07"),
            ("Info", "Start requested", "Waiting for the foreman to start claude · opus-5.5.", "Cancel request")):
        b = I(LIB["Banner"][(tone, "Desktop")], body, {"Title": title, "Body": txt})
        slot_insert(b, "Action", LIB["Button"][("Secondary", "Default", "Sm")], {"Label": act}, replace=True)
    notes("Banners", [
        ("Uses", ["Error: daemon unreachable (board), tampered seal (item).",
                  "Warning: paused, failing CI kept in PR.",
                  "Info: two-machine edit kept the last writer (the losing values are in history); start requested.",
                  "Success: merged and cleaning up. Sealed: Done or Abandoned, read-only."]),
        ("Rules", ["At most one banner per area; the most severe wins and the rest go to history.",
                   "Banners are not dismissable while their condition holds.",
                   "Mobile banners are full width inside 16 px gutters; the action moves under the text."]),
    ])


# ---------------------------------------------------------------- empty, loading, error
def empty_state(size):
    pad = {"Page": 48, "Column": 16, "Mobile": 32}[size]
    w = {"Page": 480, "Column": 256, "Mobile": 361}[size]
    f = F(None, f"Size={size}", d="v", gap=10, pad=pad, w=w, cross="center",
          stroke="border" if size == "Column" else None, dash=[4, 3] if size == "Column" else None, r=8)
    ic = g = None
    if size != "Column":
        ic = F(f, "Icon", d="h", w=40, h=40, r=999, fill="sunken", main="center", cross="center")
        g = I(ICON["board"], ic, name="Glyph")
    t = T(f, "No items yet" if size != "Column" else "No items", "heading-16" if size != "Column" else "label-13-strong",
          "ink" if size != "Column" else "ink-2", align="center", fill=True)
    b = T(f, "The foreman adds items as it plans. You can add one too, or run pernix item create." if size != "Column"
          else "Nothing in Code Review.", "body-14" if size != "Column" else "caption-12", "ink-2", align="center",
          fill=True)
    act = F(f, "Action", d="h", gap=8)
    if size != "Column":
        I(LIB["Button"][("Primary", "Default", "Touch" if size == "Mobile" else "Md")], act, {"Label": "New item"})
    c = comp(f)
    tprop(c, "Title", t)
    tprop(c, "Body", b)
    slot(act, "Action")
    bprop(c, "Show action", act, size != "Column")
    if ic:
        swap(c, "Icon", g)
        bprop(c, "Show icon", ic, True)
    return c


def states():
    pg = page("08.2 Empty, loading, error")
    s = sheet(pg, "08.2", "Empty, loading, error", "What every area shows when there is nothing, not yet, or no "
              "connection. Empty state · Size, skeletons and the error page. The offline board uses the Error banner (08.1).")
    body = section(s, "Empty state · Size", d="h", gap=24, note="Text properties Title, Body; slot Action with "
                    "Show action; instance swap Icon (any Icon/*) with Show icon.")
    LIB["Empty state"] = {z: empty_state(z) for z in ("Page", "Column", "Mobile")}
    combine(list(LIB["Empty state"].values()), "Empty state", body, cols=3, gap=24)
    body = section(s, "Empty states in use", d="h", gap=24, wrap=True)
    nm = I(LIB["Empty state"]["Page"], body, {"Title": "No items match", "Body": "6 filters hide all 38 items."})
    slot_insert(nm, "Action", LIB["Button"][("Secondary", "Default", "Md")], {"Label": "Clear filters"}, replace=True)
    ny = I(LIB["Empty state"]["Page"], body, {"Title": "Nothing needs you", "Body": "Approvals, thread turns and "
                                              "merges that wait on you land here."})
    slot_insert(ny, "Action", LIB["Button"][("Ghost", "Default", "Md")], {"Label": "Open the board"}, replace=True)
    body = section(s, "Loading", d="h", gap=12, note="Skeletons keep the layout of what is coming. No spinners on "
                    "first load; a spinner appears only inside a button that waits.")
    for n in (3, 2, 1):
        colf = F(body, "Column loading", d="v", gap=8, pad=8, w=272, fill="sunken", r=8)
        hd = F(colf, "Header", d="h", gap=6, pad=4, cross="center")
        R(hd, 8, 8, fill="control", r=4, name="Dot")
        R(hd, 70, 8, fill="control", r=3, name="Bar")
        for _ in range(n):
            I(LIB["Skeleton card"], colf)
    body = section(s, "Error page · Size", d="h", gap=24, note="When the daemon has never answered this session, "
                    "there is no last data to show. Text properties Title, Body, Command, Footnote; slot Action.")
    ep = {}
    for size, w in (("Desktop", 720), ("Mobile", 361)):
        f = F(None, f"Size={size}", d="v", gap=12, pad=40 if size == "Desktop" else 24, w=w, cross="center",
              fill="surface", stroke="border", r=12)
        ic = F(f, "Icon", d="h", w=40, h=40, r=999, fill="negative-50", main="center", cross="center")
        icon_glyph(ic, "alert", "negative-600")
        t = T(f, "Can't reach pernixd", "heading-16", "ink", align="center", fill=True)
        b = T(f, "The Pernix daemon is not answering on this machine. It starts at login; check it from a terminal.",
              "body-14", "ink-2", align="center", fill=True)
        code = F(f, "Command", d="h", pad=[8, 12, 8, 12], fill="surface-inset", stroke="border", r=6)
        cm = T(code, "pernix daemon status", "mono-13", "ink")
        act = F(f, "Action", d="h", gap=8)
        I(LIB["Button"][("Primary", "Default", "Md" if size == "Desktop" else "Touch")], act, {"Label": "Retry now"})
        ft = T(f, "Retrying in 5 s", "caption-12", "ink-2")
        c = comp(f)
        tprop(c, "Title", t)
        tprop(c, "Body", b)
        tprop(c, "Command", cm)
        tprop(c, "Footnote", ft)
        bprop(c, "Show command", code, True)
        bprop(c, "Show footnote", ft, True)
        slot(act, "Action")
        ep[size] = c
    LIB["Error page"] = ep
    combine(list(ep.values()), "Error page", body, cols=2, gap=24)
    notes("Empty, loading, error", [
        ("Rules", ["Empty states say what would be here and how it gets here, with at most one action.",
                   "No matches is different from empty: it names the filters and offers Clear filters.",
                   "An empty column shows the dashed Column empty state only while filters are off; with filters on "
                   "it shows nothing, so filtered boards stay calm.",
                   "Offline with last data: keep the board, dim the cards, show the Error banner, disable writes.",
                   "Never offline with no data: the Error page, retrying with backoff (5 s, 10 s, 30 s)."]),
    ])


# ---------------------------------------------------------------- cover
def cover():
    pg = page("00 Cover")
    cmd("page.move", {"id": pg, "index": 0})
    s = F(None, "00 Cover", d="v", gap=32, pad=64, fill="canvas", w=1440, x=0, y=0)
    hdr = F(s, "Header", d="h", gap=16, cross="center")
    mark = F(hdr, "Mark", d="h", w=56, h=56, r=14, fill="accent-solid", main="center", cross="center")
    V(mark, "M19 40 L19 16 L31 16 A7 7 0 0 1 31 30 L19 30", "on-solid", sw=4)
    tx = F(hdr, "Title", d="v", gap=4)
    T(tx, "Pernix: Agent Mission Control", "title-20", "ink")
    T(tx, "Design system · light and dark · desktop and mobile", "body-14", "ink-2")
    T(s, "A board built for agents and the one human who runs them. Graphite neutrals and dense layout from Orca; "
         "the ink ladder, washes with dot and word, and flat bordered surfaces from the Forvox backoffice; an iris "
         "accent of its own. Every screen is built only from what these pages define.", "body-14", "ink", w=880)
    grid = F(s, "Principles", d="h", gap=16, sh="fill")
    for h, b in (("Status is never colour alone", "Status: square chip with its word. Flags: pill, dot, word and age."),
                 ("One primary per view", "The next forward action for the item, nothing else in accent."),
                 ("Behaviour over switches", "Labels say what happens, never an internal flag name."),
                 ("Read-only is visible", "Locks name their rule. Done items show the seal."),
                 ("Same app on a phone", "Responsive to 393; sheets replace popovers; 44 px targets.")):
        c = F(grid, h, d="v", gap=6, pad=16, sh="fill", fill="surface", stroke="border", r=8)
        T(c, h, "heading-14", "ink", fill=True)
        T(c, b, "caption-12", "ink-2", fill=True)
    idx = F(s, "Index", d="h", gap=48, sh="fill")
    for colname, items in (("Foundations", ["01.1 Colour", "01.2 Type", "01.3 Spacing, radius, elevation", "01.4 Icons"]),
                           ("Controls", ["02.1 Buttons", "02.2 Text fields", "02.3 Selects and menus",
                                         "02.4 Choice controls"]),
                           ("Items", ["03.1 Status, flags, pips", "03.2 Assignee and avatars", "04.1 Item card",
                                      "04.2 Board column"]),
                           ("Navigation and content", ["05.1 Navigation", "05.2 Tabs and segmented", "05.3 Filter bar",
                                                       "06.1 Table and list", "06.2 Thread", "06.3 Markdown"]),
                           ("Overlays and feedback", ["07.1 Dialogs", "07.2 Bottom sheets",
                                                      "07.3 Popovers, tooltips, toasts", "08.1 Banners",
                                                      "08.2 Empty, loading, error"])):
        c = F(idx, colname, d="v", gap=6, sh="fill")
        T(c, colname, "eyebrow-10", "ink-2")
        for it in items:
            T(c, it, "label-13", "ink")
    T(s, "Each page: Notes on the left (outside the design), the Light sheet with the main components, the Dark sheet "
         "(instances in dark mode) on the right.", "caption-12", "ink-2", w=880)
    T(s, f"System version {VERSION}. Every screens file embeds this version; its cover says which.", "mono-12",
      "ink-2", w=880)


def build():
    tables()
    ed = sheets_d.editor()
    thread()
    markdown()
    sheets_d.annotation()
    cmd("page.move", {"id": ed, "index": 19})  # 06.4 after 06.3 (index 0 is the default page, deleted later)
    dialogs()
    bottom_sheets()
    feedback()
    states()
    cover()
