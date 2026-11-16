#!/usr/bin/env python3
"""Builds design/screens/system/system.figcraft: the app shell, Project page, System status and First open screens.

Run: python3 design/screens/system/build.py && design/screens/system/export.sh

It starts from design/pernix.figcraft (read only) so every instance links to the design system's own components,
reuses the node helpers of design/build/core.py, and adds four screen pages. Nested overrides inside instances
(active nav item, connection state, footer button labels) need the instance ids, so the script runs twice: the first
run reports the ids, the second appends the overrides and writes the file.
"""
import json
import os
import subprocess
import sys

sys.dont_write_bytecode = True  # keep design/build free of __pycache__
HERE = os.path.dirname(os.path.abspath(__file__))
DESIGN = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(DESIGN, "build"))
import core  # noqa: E402
from core import F, T, R, dot, setp, cmd, CMDS, BIND, STY  # noqa: E402
from sheets_a import notes, ICONS  # noqa: E402

BASE = os.path.join(DESIGN, "pernix.figcraft")
OUT = os.path.join(HERE, "system.figcraft")
DW, MW, GAP = 1440, 393, 100
MOBILE_Y = 2400

# ------------------------------------------------------------------ design-system lookup


def fc_run(script, out=None):
    path = os.path.join(HERE, ".script.json")
    with open(path, "w") as f:
        json.dump(script, f)
    args = ["figcraft-cli", "run", path, "--in", BASE, "--no-system-fonts"] + (["--out", out] if out else [])
    r = subprocess.run(args, capture_output=True, text=True)
    os.remove(path)
    lines = [json.loads(l) for l in r.stdout.splitlines() if l.startswith("{")]
    bad = [l for l in lines if not l.get("ok")]
    if bad or r.returncode:
        sys.exit(f"figcraft-cli failed: {bad[:3]} {r.stderr[-1500:]}")
    return lines


SETS = {}
for c in fc_run([{"command": "component.list", "params": {}}])[0]["result"]:
    if "=" not in c["name"]:  # sets and single components; the lowest id is the Light main
        SETS[c["name"]] = min(SETS.get(c["name"], 1 << 30), c["id"])


def I(name, parent, props=None, fillw=False, name_as=None):
    ref = cmd("instance.create", {"component": SETS[name], "parent": parent, "x": 0, "y": 0})
    if props:
        cmd("instance.setProperties", {"ids": [ref], "properties": props})
    if fillw:
        setp(ref, sizingH="fill")
    if name_as:
        setp(ref, name=name_as)
    return ref


def icon(parent, name, tok=None):
    ref = I("Icon/" + name, parent)
    if tok:
        ovb(ref, 1, "stroke", tok)
    return ref


def slot_in(inst, slot, name, props=None, replace=True):
    ref = cmd("instance.slotInsert", {"id": inst, "slot": slot, "component": SETS[name], "replace": replace})
    if props:
        cmd("instance.setProperties", {"ids": [ref], "properties": props})
    return ref


# nested overrides, resolved after the first run: (instance step, id offset, command, params)
OVR = []


def ovp(inst, off, props):
    OVR.append((inst, off, "instance.setProperties", {"properties": props}))


def ovs(inst, off, **kw):
    OVR.append((inst, off, "node.set", kw))


def ovst(inst, off, style):
    OVR.append((inst, off, "style.apply", {"style": "Pernix/" + style}))


def ovb(inst, off, field, tok):
    OVR.append((inst, off, "variable.bind", {"field": field, "variable": "color/" + tok}))


# ------------------------------------------------------------------ shell

TOPBAR_NAV = {"Board": 7, "Needs you": 11, "Project": 17, "System": 21}
TAB_GLYPH = {"Board": (5, 6), "Needs you": (10, 13), "Project": (17, 18), "System": (22, 23)}


def top_bar(parent, active="Board", conn="Connected"):
    tb = I("Top bar", parent, {"State": "Offline" if conn == "Offline" else "Connected"}, fillw=True)
    if active != "Board":
        ovp(tb, TOPBAR_NAV["Board"], {"State": "Default"})
        ovp(tb, TOPBAR_NAV[active], {"State": "Active"})
    if conn == "Reconnecting":
        ovp(tb, 26, {"State": "Reconnecting"})
        ovp(tb, 29, {"State": "Disabled"})
    return tb


def top_bar_bare(parent):
    """Top bar before a session exists: logo only. Gap: Top bar has no signed-out variant."""
    tb = top_bar(parent)
    for off in (6, 26, 29, 31):  # Nav, Connection, New item, Avatar
        ovs(tb, off, visible=False)
    return tb


def tab_bar(parent, active="Board"):
    tb = I("Mobile tab bar", parent, {"Active": "Needs you" if active == "Needs you" else "Board"}, fillw=True)
    if active in ("Project", "System"):
        for k, tok in (("Board", "ink-2"), (active, "accent-ink")):
            v, t = TAB_GLYPH[k]
            ovb(tb, v, "stroke", tok)
            ovb(tb, t, "fill", tok)
    return tb


def mobile_header(parent, conn="Connected", bare=False):
    mh = I("Mobile header", parent, {"Kind": "Root"}, fillw=True)
    if conn != "Connected":
        ovp(mh, 6, {"State": conn})
    if conn != "Connected" or bare:
        ovb(mh, 11, "stroke", "ink-disabled")
    if bare:
        ovs(mh, 6, visible=False)
        ovs(mh, 9, visible=False)
    return mh


FRAMES = {}   # page ref -> list of (frame ref, row, name)
DARK = []     # (page ref, frame ref, dark name, dx)


def place(pg, kind, name):
    row = FRAMES.setdefault((pg["$step"], kind), [])
    w = DW if kind == "Desktop" else MW
    x = 600 + len(row) * (w + GAP)
    y = 0 if kind == "Desktop" else MOBILE_Y
    return x, y, row


def desktop(pg, num, screen, state, active=None, conn="Connected", dark=False, bare=False):
    name = f"{num} {screen} · Desktop · {state}"
    x, y, row = place(pg, "Desktop", name)
    fr = F(None, name, d="v", w=DW, fill="canvas", x=x, y=y, clip=True)
    setp(fr, minHeight=900)
    if bare:
        top_bar_bare(fr)
    elif active:
        top_bar(fr, active, conn)
    row.append(fr)
    if dark:
        DARK.append((pg, "Desktop", fr, name + " · Dark"))
    return fr


OUTER = {}  # page container step -> mobile frame


def mobile(pg, num, screen, state, active=None, conn="Connected", dark=False, bare=False, header=True,
           overlay=False):
    """Returns the page container; the frame (for the tab bar and overlays) is outer(container)."""
    name = f"{num} {screen} · Mobile · {state}"
    x, y, row = place(pg, "Mobile", name)
    fr = F(None, name, d="v", w=MW, fill="canvas", x=x, y=y, clip=True, main="spaceBetween")
    if overlay:  # a sheet over the page: the frame is the phone viewport
        setp(fr, sizingV="fixed", height=852)
    else:
        setp(fr, minHeight=852)
    pc = F(fr, "Page", d="v", sh="fill")
    OUTER[pc["$step"]] = fr
    if header:
        mobile_header(pc, conn, bare)
    row.append(fr)
    if dark:
        DARK.append((pg, "Mobile", fr, name + " · Dark"))
    return pc


def outer(pc):
    return OUTER[pc["$step"]]


def body(fr, pad=(32, 48, 48, 48), gap=24):
    return F(fr, "Body", d="v", gap=gap, pad=list(pad), sh="fill")


def mbody(fr, gap=16, pad=(16, 16, 24, 16)):
    return body(fr, pad, gap)


def end_mobile(pc, active):
    tab_bar(outer(pc), active)


# ------------------------------------------------------------------ building blocks


def card(parent, title=None, sh="fill", w=None, pad=20, gap=14, meta=None, count=None):
    c = F(parent, title or "Card", d="v", gap=gap, pad=pad, fill="surface", stroke="border", r=8, sh=sh, w=w)
    hd = None
    if title:
        hd = F(c, "Header", d="h", gap=8, sh="fill", cross="center")
        T(hd, title, "heading-14")
        if count:
            I("Count badge", hd, {"Tone": "Neutral", "Count": count})
        F(hd, "Spacer", d="h", sh="fill", h=1)
    if meta:
        T(c, meta, "caption-12", "ink-2", fill=True)
    return c, hd


def page_head(parent, eyebrow, title, meta=None, right=None):
    h = F(parent, "Page header", d="h", gap=16, sh="fill", cross="max")
    tx = F(h, "Title", d="v", gap=4, sh="fill")
    T(tx, eyebrow, "eyebrow-10", "ink-2")
    T(tx, title, "title-20", fill=True)
    if meta:
        T(tx, meta, "label-13", "ink-2", fill=True)
    return h


def state_word(parent, tok, text, st="label-13-strong", c="ink"):
    f = F(parent, "State", d="h", gap=6, cross="center")
    dot(f, tok, 7)
    T(f, text, st, c)
    return f


def kv(parent, k, v, mono=False, kw=150, vc="ink"):
    row = F(parent, k, d="h", gap=12, sh="fill", cross="min")
    T(row, k, "label-13", "ink-2", w=kw)
    T(row, v, "mono-12" if mono else "label-13", vc, fill=True)
    return row


def divider(parent):
    return R(parent, 10, 1, fill="hairline", name="Divider", sh="fill")


def skel(parent, w, h=10, sh=None):
    return R(parent, w, h, fill="sunken", r=3, name="Skeleton", sh=sh)


def code_chip(parent, text):
    c = F(parent, "Command", d="h", pad=[6, 12, 6, 12], fill="surface-inset", stroke="border", r=6, cross="center")
    T(c, text, "mono-13", "ink")
    return c


def overlay(fr, w, h, main):
    """Scrim layer over the whole viewport; the dialog or sheet is its auto layout child."""
    o = F(fr, "Overlay", d="v", w=w, h=h, fill="scrim", main=main, cross="center")
    setp(o, absolute=True, x=0, y=0)
    return o


def float_at(ref, x, y):
    setp(ref, absolute=True, x=x, y=y)


def empty_icon(es, icon_name):
    """Gap: Empty state has no icon property and its board glyph cannot be overridden, so non-board uses hide it."""
    ovs(es, 1, visible=False)


# ------------------------------------------------------------------ 00 App shell

COLS = [("Planned", "4", [("Spec", "it_92fd3a6b18", "Store: orphan branch worktree bootstrap"),
                          ("One-Off", "it_5e07c1d9b2", "Probe orchestration.inbox over the runtime socket")]),
        ("In Progress", "3", [("Spec", "it_c41d9e2b07", "Watch command with cursor replay"),
                              ("Spec", "it_a6e3f20d94", "Engine API on two listeners")]),
        ("Code Review", "1", [("One-Off", "it_1c8f5b7e20", "Fix CI cache key on Windows")]),
        ("QA", "2", [("Spec", "it_7b3e90a1c5", "CLI with route parity test")])]


def board_columns(parent, state="Default", n=4):
    row = F(parent, "Columns", d="h", gap=16, sh="fill", cross="min")
    for st, cnt, cards in COLS[:n]:
        col = I("Column", row, {"State": "Default"})
        slot_in(col, "Header", "Column header", {"Status": st, "Count": cnt})
        first = True
        for typ, iid, title in cards:
            if state == "Loading":
                slot_in(col, "Cards", "Skeleton card", replace=first)
            else:
                slot_in(col, "Cards", "Item card", {"Type": typ, "State": state, "Id": iid, "Title": title},
                        replace=first)
            first = False
    return row


MCARDS = [("Spec", "it_c41d9e2b07", "Watch command with cursor replay"),
          ("Spec", "it_a6e3f20d94", "Engine API on two listeners"),
          ("One-Off", "it_3d58e2a0f1", "Restart Orca on the Windows host")]


def mobile_board(b, state="Default"):
    I("Filter row", b, {"State": "Default"}, fillw=True)
    I("Status switcher", b, {"Status": "In Progress", "Count": "3"}, fillw=True)
    lst = F(b, "Cards", d="v", gap=8, sh="fill", pad=[0, 12, 0, 12])
    for typ, iid, title in MCARDS:
        I("Item card · Mobile", lst, {"Type": typ, "State": state, "Id": iid, "Title": title}, fillw=True)


def shell_page():
    pg = cmd("page.add", {"name": "00 App shell and navigation"})
    S = "App shell"
    for state, conn in (("Connected", "Connected"), ("Reconnecting", "Reconnecting"), ("Offline", "Offline")):
        fr = desktop(pg, "00", S, state, "Board", conn, dark=state == "Connected")
        if conn == "Offline":
            ban = I("Banner", fr, {"Tone": "Error", "Title": "Can't reach pernixd",
                                   "Body": "Showing data from 14:02. Changes are off until it reconnects."}, fillw=True)
            setp(ban, cornerRadius=0)
        I("Filter bar", fr, {"State": "Default"}, fillw=True)
        b = body(fr, pad=(8, 24, 32, 24))
        board_columns(b, "Offline" if conn == "Offline" else "Default")
        if conn == "Reconnecting":
            t = I("Toast", fr, {"Tone": "Info", "Message": "Connection dropped. Reconnecting to pernixd…"})
            ovs(t, 4, visible=False)
            float_at(t, 24, 836)

    for state, conn in (("Connected", "Connected"), ("Reconnecting", "Reconnecting"), ("Offline", "Offline")):
        fr = mobile(pg, "00", S, state, conn=conn, dark=state == "Connected")
        if conn == "Offline":
            ban = I("Banner", fr, {"Tone": "Error", "Title": "Can't reach pernixd",
                                   "Body": "Showing data from 14:02. Changes are off until it reconnects."}, fillw=True)
            setp(ban, cornerRadius=0)
            ovs(ban, 6, visible=False)
        b = mbody(fr, gap=10, pad=(0, 0, 16, 0))
        mobile_board(b, "Offline" if conn == "Offline" else "Default")
        setp(b, padding=[0, 0, 16, 0])
        end_mobile(fr, "Board")
        if conn == "Reconnecting":
            t = I("Toast", outer(fr), {"Tone": "Info", "Message": "Reconnecting to pernixd…"})
            ovs(t, 4, visible=False)
            setp(t, sizingH="fixed", width=361)
            float_at(t, 16, 852 - 91 - 62)

    notes("App shell and navigation", [
        ("Regions", ["Desktop: top bar (logo, four destinations, connection, New item, you) over the page body. "
                     "No side bar. Board pages add the filter bar under the top bar.",
                     "Mobile (under 640 px): root header (logo, connection, New) on top, the page in one column, "
                     "and the tab bar with the same four destinations at the bottom. Item pages swap the root "
                     "header for the detail header (back, id, more).",
                     "The same web app serves both layouts. There is no separate mobile app and no sign-in screen."]),
        ("Destinations", ["Board: every item on one merged board for both of your GitHub logins, shown as You.",
                          "Needs you: items waiting on you. Its badge is the only alert count in the app.",
                          "Project: charter, standing rulings and context of one Orca project (screen 11).",
                          "System: daemon, Orca connection and repo sync (screen 12)."]),
        ("Connection", ["Connected: live. Changes stream in without a refresh.",
                        "Reconnecting: the event stream dropped. The app retries every second for up to 10 s and "
                        "keeps the last data on screen. New item and every other write are off meanwhile.",
                        "Offline: retries failed. The red banner says since when the data is stale; cards render "
                        "read-only; the app keeps retrying every 5 s and recovers without a reload.",
                        "The CLI does not depend on the UI connection; agents keep working while the UI is offline."]),
        ("Who sees what", ["Only you use the UI. Agents use the pernix CLI over the same daemon, so every UI "
                           "action also exists as a command.",
                           "The avatar menu holds the theme (light, dark, system) and Copy pernix open. "
                           "There is no sign-out: closing the session is pernix session revoke."]),
    ])
    return pg


# ------------------------------------------------------------------ 11 Project

CHARTER = [
    ("K1", "One board with one item per planned piece of work, used by you and by agents through the CLI."),
    ("K3", "Statuses follow a transition table the daemon enforces. A One-Off never enters Specifying."),
    ("K4", "An item in progress always has an assignee: an agent handle or you."),
    ("K8", "Done and Abandoned items are immutable. Follow-ups are new linked items."),
    ("K11", "Spec items carry Auto Approve for Requirements, Design and Tasks, and an Auto Merge toggle."),
    ("K14", "Anything the UI can do, the pernix CLI can do."),
    ("K15", "pernix watch tells agents about changes they did not make, without polling."),
    ("K16", "Item files live in git per developer, on the pernix data branch of each repo."),
]
RULINGS = [
    ("“All designs should respect the design system.”", "You · 16 Nov 21:40 · in a thread on", "it_d20a7c5e91"),
    ("“A One-Off never enters Specifying.”", "You · 16 Nov 19:05 · recorded by the foreman from", "it_f265caa171"),
    ("“Do not expose internal switch state as UI text.”", "You · 15 Nov 11:12 · in a thread on", "it_8c2e41f0a7"),
    ("“The foreman holds approvals unless I say otherwise.”", "You · 14 Nov 09:30 · added in the UI", None),
]
CONTEXT = [("link", "pernix/brief.md", "Your brief, verbatim"),
           ("link", "pernix/proposal.md", "Product model and spec breakdown"),
           ("link", "docs/research/workflow-model.md", "Statuses, flags, doc gates"),
           ("link", "docs/research/storage.md", "Data branch and file format"),
           ("external", "github.com/Pernix-Labs/pernix-marketplace", "Repository")]
COUNTS = [("Draft", "6"), ("Planned", "9"), ("Specifying", "2"), ("In Progress", "3"), ("Code Review", "1"),
          ("QA", "2"), ("PR", "1"), ("Done", "13"), ("Abandoned", "1")]
PMETA = "Orca project · repo Pernix-Labs/pernix-marketplace · 38 items"


def charter_md(parent):
    T(parent, "Goal", "md-h2", fill=True)
    T(parent, "Ship Pernix: Agent Mission Control as one plugin and one platform on Orca. It replaces the "
              "foreman's plan.md and registry.md with a board that agents and you share.", "body-14", fill=True)
    T(parent, "Charter points", "md-h3", fill=True)
    lst = F(parent, "Points", d="v", gap=8, sh="fill")
    for k, v in CHARTER:
        r = F(lst, k, d="h", gap=12, sh="fill")
        T(r, k, "mono-12", "ink-2", w=36)
        T(r, v, "body-14", fill=True)


def charter_card(parent, mobile=False):
    c, hd = card(parent, None if mobile else "Charter", meta=None if mobile else
                 "Edited by you · 16 Nov 14:05 · 22 points, 8 shown")
    if hd is not None:
        I("Button", hd, {"Variant": "Secondary", "State": "Default", "Size": "Sm", "Label": "Edit charter"})
    charter_md(c)
    return c


def ruling(parent, quote, meta, cite, last=False):
    r = F(parent, "Ruling", d="v", gap=6, sh="fill", pad=[12, 0, 12, 0], stroke=None if last else "hairline",
          sides=None if last else [0, 0, 1, 0])
    q = F(r, "Quote", d="h", gap=12, sh="fill")
    R(q, 3, 22, fill="control", name="Bar")
    T(q, quote, "body-14", fill=True)
    m = F(r, "Meta", d="h", gap=6, sh="fill", wrap=True, cgap=4, cross="center", pad=[0, 0, 0, 15])
    T(m, meta, "caption-12", "ink-2")
    if cite:
        I("Item cite", m, {"Id": cite})
    return r


def rulings_card(parent, mobile=False):
    c, hd = card(parent, None if mobile else "Standing rulings", count=None if mobile else "4", gap=4)
    if hd is not None:
        I("Button", hd, {"Variant": "Ghost", "State": "Default", "Size": "Sm", "Label": "Add ruling"})
    for i, (q, m, ci) in enumerate(RULINGS):
        ruling(c, q, m, ci, last=i == len(RULINGS) - 1)
    return c


def context_card(parent, mobile=False):
    c, hd = card(parent, None if mobile else "Context", count=None if mobile else "5", gap=2)
    if hd is not None:
        I("Button", hd, {"Variant": "Ghost", "State": "Default", "Size": "Sm", "Label": "Add"})
    for ic, path, desc in CONTEXT:
        r = F(c, path, d="h", gap=10, sh="fill", pad=[8, 0, 8, 0], cross="min")
        icon(r, ic, "accent-ink")
        tx = F(r, "Text", d="v", gap=2, sh="fill")
        T(tx, path, "mono-12", "accent-ink", fill=True)
        T(tx, desc, "caption-12", "ink-2", fill=True)
    return c


def about_cards(parent):
    c, _ = card(parent, "Repos")
    r = F(c, "Repo", d="v", gap=4, sh="fill")
    T(r, "Pernix-Labs/pernix-marketplace", "mono-12", fill=True)
    state_word(r, "positive-600", "Synced 40 s ago", "caption-12", "ink-2")
    c, _ = card(parent, "Items by status", gap=10)
    g = F(c, "Counts", d="h", gap=8, sh="fill", wrap=True, cgap=8)
    for st, n in COUNTS:
        f = F(g, st, d="h", gap=4, cross="center")
        I("Status chip", f, {"Status": st})
        T(f, n, "caption-12", "ink-2")
    I("Button", c, {"Variant": "Ghost", "State": "Default", "Size": "Sm", "Label": "Open on the board"})


def project_select(parent, state="Filled", size="Md", w=None, value="pernix-marketplace"):
    s = I("Select", parent, {"State": state, "Size": size, "Label": "Project", "Value": value,
                             "Helper": ""})
    ovs(s, 6, visible=False)
    if w:
        setp(s, width=w)
    return s


PROJECTS = [("pernix-marketplace", "38", "Selected"), ("claude-marketplace", "112", "Default"),
            ("forvox-services", "24", "Default")]


def project_desktop(pg, state):
    fr = desktop(pg, "11", "Project", state, "Project", dark=state == "Normal")
    b = body(fr)
    h = page_head(b, "Project", "pernix-marketplace" if state != "Empty" else "new-plugin",
                  PMETA if state != "Empty" else "Orca project · repo avataraps/new-plugin · 0 items")
    project_select(h, "Open" if state == "Switch project" else "Filled", value="new-plugin" if state == "Empty"
                   else "pernix-marketplace")
    cols = F(b, "Columns", d="h", gap=24, sh="fill", cross="min")
    main = F(cols, "Main", d="v", gap=24, sh="fill")
    side = F(cols, "Side", d="v", gap=24, w=360)
    if state == "Loading":
        for n in (3, 2):
            c, _ = card(main)
            skel(c, 160, 14)
            for i in range(n * 2):
                skel(c, 10, 10, sh="fill")
        for n in (2, 1):
            c, _ = card(side)
            skel(c, 120, 14)
            for i in range(n * 2):
                skel(c, 10, 10, sh="fill")
        return fr
    if state == "Empty":
        c, _ = card(main, "Charter")
        es = I("Empty state", c, {"Size": "Page", "Title": "No charter yet",
                                  "Body": "The charter holds the goal and the points every item is checked against. "
                                          "Write it, or ask the foreman to draft one from your brief."})
        setp(es, sizingH="fill")
        empty_icon(es, "folder")
        ovp(es, 7, {"Variant": "Secondary", "Label": "Write charter"})
        c, _ = card(main, "Standing rulings")
        es = I("Empty state", c, {"Size": "Column", "Title": "No rulings yet",
                                  "Body": "Rulings you give the foreman land here with your exact words."})
        setp(es, sizingH="fill")
        c, _ = card(side, "Context")
        es = I("Empty state", c, {"Size": "Column", "Title": "No context documents",
                                  "Body": "Link briefs, reports and docs agents should read first."})
        setp(es, sizingH="fill")
        return fr
    if state == "Editing charter":
        c, hd = card(main, "Charter", meta="Markdown. Saving keeps the previous version in the project history.")
        I("Segmented", hd, {"Options": "Write | Preview"})
        ta = I("Textarea", c, {"State": "Focus", "Size": "Md", "Label": "Charter", "Helper": "22 points",
                               "Value": "## Goal\nShip Pernix: Agent Mission Control as one plugin and one platform "
                                        "on Orca.\n### Charter points\n- K1 One board with one item per planned "
                                        "piece of work…"}, fillw=True)
        ft = F(c, "Footer", d="h", gap=8, sh="fill", main="max")
        I("Button", ft, {"Variant": "Secondary", "State": "Default", "Size": "Md", "Label": "Cancel"})
        I("Button", ft, {"Variant": "Primary", "State": "Default", "Size": "Md", "Label": "Save charter"})
    else:
        charter_card(main)
    rulings_card(main)
    context_card(side)
    about_cards(side)
    if state == "Switch project":
        m = F(fr, "Project menu", d="v", gap=2, pad=6, w=280, fill="surface", stroke="border", r=12,
              shadow="shadow-2")
        for name, n, st in PROJECTS:
            I("Menu item", m, {"Kind": "Single", "State": st, "Size": "Md", "Label": name, "Meta": n}, fillw=True)
        float_at(m, DW - 48 - 280, 186)
    return fr


def project_mobile(pg, state):
    tabs = {"Charter": "Charter", "Rulings": "Rulings", "Context": "Context", "Editing charter": "Charter",
            "Switch project": "Charter", "Empty": "Charter"}[state]
    fr = mobile(pg, "11", "Project", state, dark=state == "Charter", overlay=state == "Switch project")
    b = mbody(fr)
    page_head(b, "Project", "pernix-marketplace" if state != "Empty" else "new-plugin",
              PMETA if state != "Empty" else "Orca project · 0 items")
    project_select(b, "Filled", "Touch", w=361, value="new-plugin" if state == "Empty" else "pernix-marketplace")
    tb = F(b, "Tabs", d="h", gap=16, sh="fill", stroke="border", sides=[0, 0, 1, 0])
    for lab, cnt in (("Charter", None), ("Rulings", None if state == "Empty" else "4"),
                     ("Context", None if state == "Empty" else "5")):
        p = {"State": "Active" if lab == tabs else "Default", "Size": "Touch", "Label": lab, "Show count": bool(cnt)}
        if cnt:
            p["Count"] = cnt
        I("Tab", tb, p)
    if state == "Empty":
        es = I("Empty state", b, {"Size": "Mobile", "Title": "No charter yet",
                                  "Body": "Write the goal and the points every item is checked against, or ask the "
                                          "foreman to draft them from your brief."}, fillw=True)
        empty_icon(es, "folder")
        ovp(es, 7, {"Variant": "Secondary", "Label": "Write charter"})
    elif state == "Rulings":
        rulings_card(b, mobile=True)
        I("Button", b, {"Variant": "Secondary", "State": "Default", "Size": "Touch", "Label": "Add ruling"},
          fillw=True)
    elif state == "Context":
        context_card(b, mobile=True)
        about_cards(b)
    elif state == "Editing charter":
        I("Segmented", b, {"Options": "Write | Preview"})
        I("Textarea", b, {"State": "Focus", "Size": "Touch", "Label": "Charter", "Helper": "Markdown",
                          "Value": "## Goal\nShip Pernix as one plugin and one platform on Orca.\n### Charter "
                                   "points"}, fillw=True)
        I("Button", b, {"Variant": "Primary", "State": "Default", "Size": "Touch", "Label": "Save charter"},
          fillw=True)
        I("Button", b, {"Variant": "Secondary", "State": "Default", "Size": "Touch", "Label": "Cancel"},
          fillw=True)
    else:
        T(b, "Edited by you · 16 Nov 14:05 · 22 points", "caption-12", "ink-2", fill=True)
        charter_card(b, mobile=True)
        I("Button", b, {"Variant": "Secondary", "State": "Default", "Size": "Touch", "Label": "Edit charter"},
          fillw=True)
    end_mobile(fr, "Project")
    if state == "Switch project":
        sh = I("Bottom sheet", overlay(outer(fr), MW, 852, "max"), {"Title": "Project"})
        ovs(sh, 10, visible=False)
        first = True
        for name, n, st in PROJECTS:
            mi = slot_in(sh, "Body", "Menu item", {"Kind": "Single", "State": st, "Size": "Touch", "Label": name,
                                                   "Meta": n}, replace=first)
            setp(mi, sizingH="fill")
            first = False
    return fr


def project_page():
    pg = cmd("page.add", {"name": "11 Project"})
    for st in ("Normal", "Editing charter", "Switch project", "Empty", "Loading"):
        project_desktop(pg, st)
    for st in ("Charter", "Rulings", "Context", "Editing charter", "Switch project", "Empty"):
        project_mobile(pg, st)
    notes("Project page", [
        ("What it is", ["One page per Orca project. It replaces the header of plan.md: the charter, the standing "
                        "rulings and the context documents agents read before they plan or build.",
                        "Project means the Orca project. Its repos are listed under Repos; the board's project "
                        "filter uses the same list.",
                        "Switching project here changes only this page. It does not touch the board filters."]),
        ("Charter", ["Markdown with a goal and numbered points (K1, K2, …). Items and reviews cite points by "
                     "number.",
                     "You edit it in the UI or with pernix project charter edit. The foreman may propose a new "
                     "version; it waits in a thread on the project until you accept it.",
                     "Every save is a history event with the previous text. Nothing is lost."]),
        ("Standing rulings", ["A ruling is your decision, quoted word for word, with when and where you gave it "
                              "(UI, thread on an item, or verbal to the foreman).",
                              "The foreman records verbal rulings with your quote; you can add one in the UI. Only "
                              "you can retire a ruling. Retired rulings leave the list and stay in history.",
                              "Agents receive the active rulings with every dispatch prompt."]),
        ("Context", ["Pointers, not copies: repo paths on the default branch or external links, each with one "
                     "line on why it matters.",
                     "You and the foreman may add or remove context. Agents read but do not edit it."]),
        ("States", ["Empty: a new Orca project with no charter. The board still works without one.",
                    "Loading shows skeleton blocks; no spinner.",
                    "Offline: the page stays readable, edit actions are off (shell rules)."]),
    ])
    return pg


# ------------------------------------------------------------------ 12 System status

REPOS = [
    ("Pernix-Labs/pernix-marketplace", "pernix-marketplace", "avataraps", "40 s ago", "3 min ago", "38",
     ("positive-600", "In sync")),
    ("avataraps/claude-marketplace", "claude-marketplace", "avataraps", "1 min ago", "3 min ago", "112",
     ("positive-600", "In sync")),
    ("Forvox/forvox-services", "forvox-services", "aps-forvox", "Not pushed", "4 min ago", "24",
     ("info-600", "Local commits only")),
    ("~/notes", "notes", "—", "—", "—", "—", ("ink-3", "Skipped: not a git repo")),
]
RCOLS = [("Repo", 270), ("Orca project", 170), ("Data user", 110), ("Last push", 110), ("Last fetch", 110),
         ("Items", 60), ("State", None)]


def repos_table(parent, degraded=False):
    t = F(parent, "Repos table", d="v", sh="fill", fill="surface", stroke="border", r=8, clip=True)
    hd = F(t, "Header", d="h", gap=16, pad=[10, 16, 10, 16], sh="fill", fill="surface-inset", stroke="hairline",
           sides=[0, 0, 1, 0])
    for name, w in RCOLS:
        if w:
            T(hd, name, "eyebrow-10", "ink-2", w=w)
        else:
            T(hd, name, "eyebrow-10", "ink-2", fill=True)
    for i, (repo, proj, user, push, fetch, items, st) in enumerate(REPOS):
        if degraded and i == 0:
            push, st = "Failed 6 min ago", ("negative-600", "Push failing")
        row = F(t, repo, d="h", gap=16, pad=[0, 16, 0, 16], h=44, sh="fill", cross="center",
                stroke="hairline" if i < len(REPOS) - 1 else None, sides=[0, 0, 1, 0])
        T(row, repo, "mono-12", "ink" if items != "—" else "ink-2", w=270, maxl=1)
        T(row, proj, "label-13", w=170, maxl=1)
        T(row, user, "mono-12", "ink-2", w=110)
        T(row, push, "label-13", "negative-600" if push.startswith("Failed") else "ink-2", w=110)
        T(row, fetch, "label-13", "ink-2", w=110)
        T(row, items, "label-13", "ink-2", w=60)
        cell = F(row, "State", d="h", sh="fill")
        state_word(cell, st[0], st[1], "label-13", "ink")
    return t


def footprint(parent, mobile=False):
    f = F(parent, "Footprint", d="h" if not mobile else "v", gap=24 if not mobile else 6,
          pad=[12, 16, 12, 16], sh="fill", fill="surface-inset", stroke="border", r=8, wrap=not mobile,
          cgap=6 if not mobile else None)
    T(f, "Footprint", "eyebrow-10", "ink-2")
    for k, v in (("CPU", "0.04 % of a core · target under 0.15 %"), ("Memory", "21 MB · target under 40 MB"),
                 ("Idle tick", "0 allocations"), ("In memory", "174 items · cold scan 38 ms")):
        r = F(f, k, d="h", gap=6, cross="center")
        T(r, k, "caption-12", "ink-2")
        T(r, v, "mono-12", "ink")
    return f


def daemon_card(parent, w=None, sh="fill"):
    c, hd = card(parent, "Daemon", sh=sh, w=w)
    state_word(hd, "positive-600", "Healthy")
    kv(c, "Version", "0.1.0 · 3f9a01c", mono=True)
    kv(c, "Up since", "13 Nov 09:12 · 3 d 4 h")
    kv(c, "Web UI", "127.0.0.1:4417", mono=True)
    kv(c, "CLI socket", "~/.pernix/pernixd.sock", mono=True)
    kv(c, "Starts at login", "Yes · launchd")
    return c


def orca_card(parent, down=False, w=None, sh="fill"):
    c, hd = card(parent, "Orca", sh=sh, w=w)
    if down:
        state_word(hd, "negative-600", "Not reachable")
        kv(c, "Runtime socket", "No answer since 14:31", vc="negative-600")
        kv(c, "Last good read", "6 min ago")
        kv(c, "Terminals", "Unknown", vc="ink-2")
        kv(c, "Projects", "3 · from the last read")
    else:
        state_word(hd, "positive-600", "Connected")
        kv(c, "Runtime socket", "~/.orca/runtime.sock", mono=True)
        kv(c, "Last read", "1 s ago")
        kv(c, "Terminals", "14 · 6 with Pernix items")
        kv(c, "Projects", "3")
    return c


def sync_card(parent, degraded=False, w=None, sh="fill"):
    c, hd = card(parent, "Sync", sh=sh, w=w)
    if degraded:
        state_word(hd, "negative-600", "1 repo failing")
    else:
        state_word(hd, "positive-600", "Up to date")
    kv(c, "Repos scanned", "3 of 4 · 1 skipped")
    kv(c, "Last push", "Failed 6 min ago" if degraded else "40 s ago",
       vc="negative-600" if degraded else "ink")
    kv(c, "Last fetch", "3 min ago")
    kv(c, "Waiting to push", "7 commits" if degraded else "0 commits")
    kv(c, "Your logins", "avataraps, aps-forvox", mono=True)
    return c


def system_banner(parent, kind, mobile=False):
    if kind == "Degraded":
        b = I("Banner", parent, {"Tone": "Warning", "Title": "Push to Pernix-Labs/pernix-marketplace is failing",
                                 "Body": "GitHub refused the login avataraps (token expired). Items are saved and "
                                         "committed here; your other machine sees them after the next push."},
              fillw=True)
        ovp(b, 7, {"Label": "Retry push"})
    else:
        b = I("Banner", parent, {"Tone": "Warning", "Title": "Orca is not answering",
                                 "Body": "The board and the CLI keep working. Liveness shows the last known state "
                                         "and start requests wait until Orca is back."}, fillw=True)
        ovp(b, 7, {"Label": "Retry"})
    if mobile:
        ovs(b, 6, visible=False)
    return b


def system_desktop(pg, state):
    fr = desktop(pg, "12", "System status", state, "System", conn="Offline" if state == "Daemon unreachable"
                 else "Connected", dark=state == "Healthy")
    b = body(fr)
    if state == "Daemon unreachable":
        b2 = F(b, "Center", d="v", sh="fill", cross="center", pad=[48, 0, 0, 0])
        I("Error page", b2, {"Size": "Desktop"})
        return fr
    h = page_head(b, "System", "pernixd on mac-studio", "Checking…" if state == "Loading" else
                  "Checked 2 s ago · refreshes every 5 s")
    I("Button", h, {"Variant": "Secondary", "State": "Default", "Size": "Md", "Label": "Copy report"})
    if state == "Loading":
        row = F(b, "Cards", d="h", gap=24, sh="fill", cross="min")
        for _ in range(3):
            c, _ = card(row)
            skel(c, 120, 14)
            for i in range(5):
                skel(c, 10, 10, sh="fill")
        c, _ = card(b)
        for i in range(4):
            skel(c, 10, 14, sh="fill")
        return fr
    if state in ("Degraded", "Orca disconnected"):
        system_banner(b, "Degraded" if state == "Degraded" else "Orca")
    row = F(b, "Cards", d="h", gap=24, sh="fill", cross="min")
    daemon_card(row)
    orca_card(row, down=state == "Orca disconnected")
    sync_card(row, degraded=state == "Degraded")
    sec = F(b, "Repos", d="v", gap=10, sh="fill")
    hr = F(sec, "Header", d="h", gap=8, sh="fill", cross="center")
    T(hr, "Repos", "heading-14")
    I("Count badge", hr, {"Tone": "Neutral", "Count": "4"})
    repos_table(sec, degraded=state == "Degraded")
    footprint(b)
    return fr


def repo_list(parent, degraded=False):
    c, _ = card(parent, "Repos", count="4", gap=0, pad=[16, 16, 4, 16])
    for i, (repo, proj, user, push, fetch, items, st) in enumerate(REPOS):
        if degraded and i == 0:
            push, st = "Failed 6 min ago", ("negative-600", "Push failing")
        r = F(c, repo, d="v", gap=4, sh="fill", pad=[12, 0, 12, 0], stroke="hairline" if i < 3 else None,
              sides=[0, 0, 1, 0])
        T(r, repo, "mono-12", fill=True)
        state_word(r, st[0], st[1], "label-13", "ink")
        if items != "—":
            T(r, f"{proj} · {items} items · data user {user}", "caption-12", "ink-2", fill=True)
            pushed = {"Not pushed": "Never pushed"}.get(push, "Push failed 6 min ago" if push.startswith("Failed")
                                                        else "Pushed " + push)
            T(r, f"{pushed} · fetched {fetch}", "caption-12",
              "negative-600" if push.startswith("Failed") else "ink-2", fill=True)
    return c


def system_mobile(pg, state):
    fr = mobile(pg, "12", "System status", state, conn="Offline" if state == "Daemon unreachable" else "Connected",
                dark=state == "Healthy")
    b = mbody(fr)
    if state == "Daemon unreachable":
        I("Error page", b, {"Size": "Mobile"}, fillw=True)
        end_mobile(fr, "System")
        return fr
    page_head(b, "System", "pernixd on mac-studio", "Checked 2 s ago")
    if state in ("Degraded", "Orca disconnected"):
        system_banner(b, "Degraded" if state == "Degraded" else "Orca", mobile=True)
        I("Button", b, {"Variant": "Secondary", "State": "Default", "Size": "Touch",
                        "Label": "Retry push" if state == "Degraded" else "Retry"}, fillw=True)
    daemon_card(b)
    orca_card(b, down=state == "Orca disconnected")
    sync_card(b, degraded=state == "Degraded")
    repo_list(b, degraded=state == "Degraded")
    footprint(b, mobile=True)
    end_mobile(fr, "System")
    return fr


def system_page():
    pg = cmd("page.add", {"name": "12 System status"})
    for st in ("Healthy", "Degraded", "Orca disconnected", "Daemon unreachable", "Loading"):
        system_desktop(pg, st)
    for st in ("Healthy", "Degraded", "Orca disconnected", "Daemon unreachable"):
        system_mobile(pg, st)
    notes("System status", [
        ("What it shows", ["Daemon: version and build, uptime, the loopback address of the web UI, the CLI socket "
                           "and whether it starts at login.",
                           "Orca: whether the runtime socket answers, when it last answered, and how many terminals "
                           "and projects Pernix sees.",
                           "Sync: repos scanned, last push and fetch across repos, commits waiting to push, and the "
                           "GitHub logins merged into You.",
                           "Repos: one row per Orca repo with its project, data user, last push, last fetch, item "
                           "count and state. Footprint: the daemon's own CPU, memory and allocation numbers."]),
        ("What each failure means for the board", [
            "Daemon unreachable: nothing loads and nothing changes. The page shows the error page and the command "
            "to check it; the CLI reports the same.",
            "Orca not answering: the board, threads, docs and approvals work. Liveness freezes at its last value "
            "and shows its age; start requests queue until Orca answers.",
            "Push failing for a repo: items stay saved and committed locally. Your other machine and colleagues do "
            "not see the changes until a push succeeds. The board shows nothing different.",
            "Fetch failing: you do not see changes made on your other machine. Local work is unaffected.",
            "Local commits only: the repo is not yours (for example an org repo), so the data branch is never "
            "pushed there (Q9 default b).",
            "Skipped: an Orca folder without git. It has no board items (decided by default 13)."]),
        ("Who may do what", ["Read-only for everyone except Retry push and Retry, which only re-run the next sync "
                             "or read now.",
                             "Copy report copies this page as text for a bug report. It holds no secrets: no "
                             "tokens and no cookie."]),
        ("Rules", ["Refreshes every 5 s while open, never in the background.",
                   "Footprint targets: under 0.15 % of a core, under 40 MB, zero allocations per unchanged Orca "
                   "tick. A miss turns the number caution-coloured; it never raises a flag on items."]),
    ])
    return pg


# ------------------------------------------------------------------ 13 First open and session


def opening_card(parent, mobile=False):
    c = F(parent, "Opening", d="v", gap=12, pad=32 if not mobile else 24, w=None if mobile else 440,
          sh="fill" if mobile else None, fill="surface", stroke="border", r=12, cross="center")
    m = F(c, "Mark", d="h", w=40, h=40, r=8, fill="accent-solid", main="center", cross="center")
    core.V(m, "M8 17 L8 7 L13 7 A3 3 0 0 1 13 13 L8 13", "on-solid", sw=2)
    T(c, "Opening your board", "heading-16", align="center")
    T(c, "Checking the one-time link from pernix open. This takes a moment.", "body-14", "ink-2", align="center",
      fill=True)
    bars = F(c, "Progress", d="v", gap=6, sh="fill", pad=[8, 24, 0, 24])
    skel(bars, 10, 6, sh="fill")
    T(c, "127.0.0.1:4417", "mono-12", "ink-3")
    return c


def link_dead(parent, size, fill=False):
    es = I("Empty state", parent, {"Size": size, "Title": "This link no longer works",
                                   "Body": "Each link from pernix open works once, within 60 seconds. Run it again in "
                                           "a terminal on this Mac to get a new one."})
    if fill:
        setp(es, sizingH="fill")
    empty_icon(es, "link")
    ovp(es, 7, {"Variant": "Secondary", "Label": "Copy pernix open"})
    return es


def session_ended_dialog(parent):
    d = I("Dialog", parent, {"Size": "Sm", "Title": "Your session ended",
                             "Description": "pernixd was reinstalled and this browser's session no longer counts. Your "
                                            "items are safe. Run pernix open in a terminal to continue."})
    ovs(d, 8, visible=False)
    ovs(d, 11, visible=False)
    ovp(d, 13, {"Label": "Copy pernix open"})
    return d


def session_page():
    pg = cmd("page.add", {"name": "13 First open and session"})
    S = "First open"
    fr = desktop(pg, "13", S, "Opening", dark=True, bare=True)
    b = body(fr, pad=(200, 48, 48, 48))
    setp(b, crossAlign="center")
    opening_card(b)

    fr = desktop(pg, "13", S, "Link no longer works", bare=True)
    b = body(fr, pad=(180, 48, 48, 48))
    setp(b, crossAlign="center")
    c = F(b, "Card", d="v", w=560, pad=24, fill="surface", stroke="border", r=12, cross="center")
    link_dead(c, "Page")

    fr = desktop(pg, "13", S, "Session ended", "Board", conn="Offline")
    I("Filter bar", fr, {"State": "Default"}, fillw=True)
    b = body(fr, pad=(8, 24, 32, 24))
    board_columns(b, "Offline")
    session_ended_dialog(overlay(fr, DW, 900, "center"))

    fr = desktop(pg, "13", S, "Daemon unreachable", bare=True)
    b = body(fr)
    setp(b, crossAlign="center", padding=[96, 48, 48, 48])
    I("Error page", b, {"Size": "Desktop"})

    fr = mobile(pg, "13", S, "Opening", dark=True, bare=True)
    b = mbody(fr, pad=(120, 16, 24, 16))
    opening_card(b, mobile=True)

    fr = mobile(pg, "13", S, "Link no longer works", bare=True)
    b = mbody(fr, pad=(96, 16, 24, 16))
    link_dead(b, "Mobile", fill=True)

    fr = mobile(pg, "13", S, "Session ended", conn="Offline", overlay=True)
    b = mbody(fr, gap=10, pad=(0, 0, 16, 0))
    mobile_board(b, "Offline")
    end_mobile(fr, "Board")
    sh = I("Bottom sheet", overlay(outer(fr), MW, 852, "max"), {"Title": "Your session ended"})
    ovs(sh, 9, characters="pernixd was reinstalled and this browser's session no longer counts. Your items are "
                          "safe. Run pernix open in a terminal to continue.")
    ovb(sh, 9, "fill", "ink-2")
    ovst(sh, 9, "body-14")
    ovs(sh, 9, sizingH="fill", textAutoResize="height")
    ovp(sh, 11, {"Label": "Copy pernix open"})
    ovs(sh, 13, visible=False)


    fr = mobile(pg, "13", S, "Daemon unreachable", bare=True)
    b = mbody(fr, pad=(48, 16, 24, 16))
    I("Error page", b, {"Size": "Mobile"}, fillw=True)

    notes("First open and session", [
        ("How you get in", ["There is no sign-in screen. pernix open (run by you, or by the plugin at session "
                            "start) prints and opens http://127.0.0.1:4417/open#t=<token>.",
                            "The page trades the token for a session cookie, removes the token from the address "
                            "bar, and lands on the board. You see Opening your board for that moment.",
                            "Mobile is the same web app in a narrow window on this Mac. Phone access over the "
                            "network is not in v1 and would add its own entry, not change this flow (Q1)."]),
        ("Token rules", ["A token works once and only within 60 s of being printed (proposed values).",
                         "The token sits after # so it never reaches server logs or the Referer header.",
                         "The daemon accepts it only on the loopback listener. A wrong, used or expired token "
                         "shows This link no longer works; the page never says which, so it leaks nothing."]),
        ("Session rules", ["The cookie is HttpOnly, SameSite=Strict, bound to 127.0.0.1:4417.",
                           "A session lasts until it is unused for 30 days, until pernix session revoke, or until "
                           "pernixd is reinstalled with a new key (proposed). A daemon restart keeps sessions.",
                           "When a request comes back unauthorised, the app keeps the last data on screen, turns "
                           "read-only and asks for a new link: a dialog on desktop, a bottom sheet on mobile.",
                           "Several browsers may hold sessions at once. They all act as you."]),
        ("States", ["Opening: no top bar destinations yet, no spinner; a skeleton bar marks progress.",
                    "Link no longer works: one Secondary action copies pernix open.",
                    "Session ended: modal over the stale board. The only action copies pernix open.",
                    "Daemon unreachable: the shared error page; it retries every 5 s and opens the board once "
                    "pernixd answers, if the token is still valid."]),
    ])
    return pg


# ------------------------------------------------------------------ run


def finish():
    for st, refs in STY.items():
        cmd("style.apply", {"ids": refs, "style": f"Pernix/{st}"})
    for (field, var), refs in BIND.items():
        cmd("variable.bind", {"ids": refs, "field": field, "variable": var})


def darks():
    rows = {}
    for key, fl in FRAMES.items():
        rows[key] = len(fl)
    for pg, kind, fr, name in DARK:
        w = DW if kind == "Desktop" else MW
        key = (pg["$step"], kind)
        n = rows[key]
        idx = FRAMES[key].index(fr)
        rows[key] += 1
        cmd("page.select", {"id": pg})
        cmd("edit.duplicate", {"ids": [fr], "dx": (n - idx) * (w + GAP), "dy": 0})
        cmd("node.set", {"name": name})
        cmd("variable.setMode", {"collection": "Pernix", "mode": "dark"})


def main():
    shell_page()
    project_page()
    system_page()
    session_page()
    light = list(CMDS)
    res = fc_run(light)
    ids = {r["step"]: r["result"].get("id") for r in res if isinstance(r.get("result"), dict)}
    for inst, off, command, params in OVR:
        base = ids[inst["$step"]]
        cmd(command, {"ids": [base + off], **params})
    finish()
    darks()
    fc_run(CMDS, OUT)
    print(f"{len(CMDS)} commands ok, {len(OVR)} overrides -> {os.path.relpath(OUT, os.path.dirname(DESIGN))}")


if __name__ == "__main__":
    main()
