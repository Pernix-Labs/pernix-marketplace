"""The item page frame shared by every screen: header, notice, tabs, main column, details panel."""
from kit import *  # noqa: F403

DEFAULT_ID = "it_3f9a01c2d4"   # the id the Breadcrumb and Mobile header components show

WATCH = {
    "id": "it_c41d9e2b07", "type": "Spec", "title": "Watch command with cursor replay",
    "agent": "claude · opus-5.5", "handle": "term_8ca9cf", "branch": "pernix/watch-cursor-replay",
    "project": "pernix-marketplace", "repo": "Pernix-Labs/pernix-marketplace",
}
CACHE = {
    "id": "it_3f9a01c2d4", "type": "One-Off", "title": "Fix CI cache key on Windows runners",
    "agent": "opencode · gpt-5.1", "handle": "term_51e0b2", "branch": "pernix/ci-cache-key-windows",
    "project": "pernix-marketplace", "repo": "Pernix-Labs/pernix-marketplace",
}


def item(base, **kw):
    d = dict(base)
    d.update(kw)
    return d


def tab_list(it, mobile):
    t = [("Overview", None)]
    if it["type"] == "Spec":
        t.append(("Docs", "3"))
    t += [("Threads", it.get("threads", "3")), ("Reports", it.get("reports"))]
    if not mobile:
        t += [("History", None), ("Assignments", it.get("runs", "1"))]
    return t


def tabs(parent, it, active, mobile):
    bar = F(parent, "Tabs", d="h", gap=16 if mobile else 20, pad=[0, 4, 0, 4], sh="fill",
            stroke="border", sides=[0, 0, 1, 0])
    for lab, cnt in tab_list(it, mobile):
        p = {"Label": lab, "Show count": cnt is not None,
             "State": "Active" if lab == active else ("Disabled" if lab == "Reports" and cnt is None and it.get("no_reports") else "Default"),
             "Size": "Md"}
        if cnt:
            p["Count"] = cnt
        I("Tab", bar, p)
    return bar


def meta_row(parent, it, mobile):
    m = row(parent, 8, "Meta", wrap=mobile)
    I("Type badge", m, {"Type": it["type"]})
    T(m, it["id"], "mono-12", "ink-2")
    status(m, it["status"])
    if it["type"] == "Spec" and it.get("pips"):
        p = row(m, 3, "Doc pips", fill=False)
        for st, letter in zip(it["pips"], "RDT"):
            pip(p, st, letter)
    for f_, age in it.get("flags", []):
        flag(m, f_, age)
    return m


def actions(parent, it, size):
    a = row(parent, 8, "Actions", fill=False)
    for spec in it.get("actions", []):
        v, lab = spec[0], spec[1]
        st = spec[2] if len(spec) > 2 else "Default"
        btn(a, lab, v, size, st, fillw=size == "Touch")
    if size != "Touch":
        I("Icon button", a, {"Variant": "Secondary", "Size": "Sm"}, nm="More")
    return a


def desktop(pg, name, rowi, it, tab="Overview", dark=False, fixed=None, side=True):
    f = screen(pg, name, "Desktop", rowi, dark, fixed)
    I("Top bar", f, {"State": it.get("bar", "Connected")}, fillw=True)
    body = F(f, "Page", d="v", gap=16, pad=[20, 32, 48, 32], sh="fill")
    bc = I("Breadcrumb", body)
    if it["id"] != DEFAULT_ID:
        ov(bc, {DEFAULT_ID: it["id"]})
    hd = row(body, 24, "Header", cross="max")
    left = col(hd, 8, "Title block")
    meta_row(left, it, False)
    T(left, it["title"], "title-20", "ink", fill=True)
    actions(hd, it, "Sm")
    if it.get("banner"):
        banner(body, *it["banner"])
    tabs(body, it, tab, False)
    cols = row(body, 24, "Columns", cross="min")
    main = col(cols, 16, "Main")
    sd = col(cols, 12, "Details", w=360) if side else None
    if sd is not None:
        details(sd, it)
    return f, main, sd


def mobile(pg, name, rowi, it, tab="Overview", dark=False, fixed=None):
    f = screen(pg, name, "Mobile", rowi, dark, fixed)
    h = I("Mobile header", f, {"Kind": "Detail"}, fillw=True)
    if it["id"] != DEFAULT_ID:
        ov(h, {DEFAULT_ID: it["id"]})
    body = F(f, "Page", d="v", gap=12, pad=[16, 16, 24, 16], sh="fill")
    meta_row(body, it, True)
    T(body, it["title"], "heading-16", "ink", fill=True)
    if it.get("actions"):
        a = col(body, 8, "Actions")
        for spec in it["actions"][:2]:
            btn(a, spec[1], spec[0], "Touch", spec[2] if len(spec) > 2 else "Default", fillw=True)
    if it.get("banner"):
        banner(body, *it["banner"])
    tabs(body, it, tab, True)
    main = col(body, 12, "Main")
    return f, main


def tabbar(f):
    """The mobile tab bar closes every mobile frame (in the app it stays fixed at the bottom)."""
    F(f, "Spacer", w=393, h=1, sv="fill")
    I("Mobile tab bar", f, {"Active": "Board"}, fillw=True)


def details(sd, it):
    c = card(sd, "Details", gap=14)
    a = kv(c, "Assignee")
    kind = it.get("assignee_kind", "Agent" if it.get("assigned", True) else "Unassigned")
    if kind == "Agent":
        assignee(a, "Agent", it["agent"], "Full", it.get("live", f"{it['handle']} · working"), it.get("liveness"))
    elif kind == "Human":
        assignee(a, "Human", "You", "Full", "avataraps, aps-forvox")
    else:
        assignee(a, "Unassigned", "Unassigned", "Full", it.get("unassigned_detail", f"Next start: {it['agent']}"))
    kv(c, "Agent and model", "None while you hold it" if kind == "Human" else f"{it['agent']} · effort medium")
    kv(c, "Project", it["project"])
    kv(c, "Repo", it["repo"])
    kv(c, "Branch", it["branch"] if it.get("branch_shown", True) else it.get("branch_text", "Created on start"), mono=it.get("branch_shown", True))
    kv(c, "Skips", it.get("skips", "None"))
    kv(c, "Created", it.get("created", "by you · 14 Nov 09:12"))
    if it["type"] == "Spec":
        approvals(sd, it)


def approvals(parent, it, size="Md"):
    locked = it["status"] in ("Done", "Abandoned")
    c = card(parent, "Approvals", gap=14)
    ms = I("Multi-select", c, {"State": "Disabled" if locked else ("Open" if it.get("auto_open") else "Filled"), "Size": size, "Label": "Auto Approve",
                               "Helper": "The foreman approves these docs after reading them. You approve the rest."},
           fillw=True)
    if locked:
        cmd("instance.setProperties", {"ids": [ms], "properties": {"Value": it.get("auto", "Requirements, Design")}})
    else:
        ov(ms, {"pernix-marketplace": "Requirements", "+2": "Design"})
    if it.get("auto_open") and not locked:
        menu = F(c, "Auto Approve menu", d="v", gap=2, pad=6, fill="surface", stroke="border", r=12, shadow="shadow-2", sh="fill")
        for lab, on in (("Requirements", True), ("Design", True), ("Tasks", False)):
            I("Menu item", menu, {"Kind": "Multi", "State": "Selected" if on else "Default", "Label": lab, "Meta": ""}, fillw=True)
    I("Toggle row", c, {"State": "Locked" if locked else "Default", "Value": it.get("merge", "Off"),
                        "Label": "Auto Merge",
                        "Description": "The foreman merges once CI is green." if it.get("merge") == "On"
                        else "The foreman asks you before it merges this item's PR."}, fillw=True)
    return c


def mobile_details(main, it):
    c = card(main, "Details", gap=12)
    a = kv(c, "Assignee", keyw=88)
    kind = it.get("assignee_kind", "Agent" if it.get("assigned", True) else "Unassigned")
    if kind == "Agent":
        assignee(a, "Agent", it["agent"], "Full", it.get("live", f"{it['handle']} · working"), it.get("liveness"))
    elif kind == "Human":
        assignee(a, "Human", "You", "Full", "avataraps, aps-forvox")
    else:
        assignee(a, "Unassigned", "Unassigned", "Full", it.get("unassigned_detail", f"Next start: {it['agent']}"))
    kv(c, "Project", f"{it['project']}", keyw=88)
    kv(c, "Skips", it.get("skips", "None"), keyw=88)
    if it["type"] == "Spec":
        approvals(main, it, "Touch")


# ---------------------------------------------------------------- overview blocks
DESC = [
    ("p", "Agents run pernix watch and get one line per change they did not make. The watch never polls "
          "and never uses orca terminal send."),
    ("h3", "Acceptance"),
    ("ul", ["A daemon restart replays exactly what each watcher missed.",
            "Changes made by the watcher's own handle are not printed.",
            "Heartbeats never wake anyone."]),
]
DESC_CACHE = [
    ("p", "The Windows job misses the cargo cache on every run because the key hashes Cargo.lock with CRLF "
          "line endings. Normalise the lock file before hashing."),
    ("ul", ["Cache hit on the second Windows run.", "No change to the macOS and Linux keys."]),
]


def description(main, it, blocks=None, w=None):
    c = md(main, blocks or (DESC if it["type"] == "Spec" else DESC_CACHE), pad=20, w=w)
    return c


def deps(main, rows_, title="Dependencies", mobile=False):
    c = card(main, title, gap=0, meta=None if mobile else "Gate point decides what waits")
    for i, (iid, title_, gate, st, done) in enumerate(rows_):
        if mobile:
            r = F(c, "Dependency", d="v", gap=6, pad=[10, 0, 10, 0], sh="fill",
                  stroke="hairline" if i else None, sides=[1, 0, 0, 0] if i else None)
            a = row(r, 8)
            I("Item cite", a, {"Id": iid})
            status(a, st)
            icon(a, "check" if done else "lock")
            T(r, title_, "label-13", "ink", fill=True)
            T(r, gate, "mono-12", "ink-2")
            continue
        r = F(c, "Dependency", d="h", gap=10, pad=[10, 0, 10, 0], sh="fill", cross="center",
              stroke="hairline" if i else None, sides=[1, 0, 0, 0] if i else None)
        I("Item cite", r, {"Id": iid})
        T(r, title_, "label-13", "ink", fill=True, maxl=1)
        T(r, gate, "mono-12", "ink-2")
        status(r, st)
        icon(r, "check" if done else "lock")
    return c


def attachments(main, files):
    c = card(main, "Attachments", gap=0, meta=f"{len(files)} files")
    for i, (nm, meta) in enumerate(files):
        r = F(c, "File", d="h", gap=10, pad=[9, 0, 9, 0], sh="fill", cross="center",
              stroke="hairline" if i else None, sides=[1, 0, 0, 0] if i else None)
        icon(r, "attach")
        T(r, nm, "mono-12", "ink", fill=True, maxl=1)
        T(r, meta, "caption-12", "ink-2")
    return c


def history(main, events, title="History", meta=None):
    c = card(main, title, gap=0, meta=meta)
    for i, (t, who, what) in enumerate(events):
        r = F(c, "Event", d="h", gap=12, pad=[9, 0, 9, 0], sh="fill", cross="min",
              stroke="hairline" if i else None, sides=[1, 0, 0, 0] if i else None)
        T(r, t, "mono-12", "ink-2")
        tx = col(r, 2, "Text")
        T(tx, what, "label-13", "ink", fill=True)
        T(tx, who, "caption-12", "ink-2", fill=True)
    return c


def stage(main, title, meta, rows_, foot=None):
    c = card(main, title, gap=12, meta=meta)
    for k, v in rows_:
        val = kv(c, k)
        if callable(v):
            v(val)
        else:
            T(val, v, "label-13", "ink", fill=True)
    if foot:
        T(c, foot, "caption-12", "ink-2", fill=True)
    return c
